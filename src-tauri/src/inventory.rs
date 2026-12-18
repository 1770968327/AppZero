//! Inventory from both registry views and the current user's package catalogue.
//! No Win32_Product queries, shell interpolation or executing dropped files.
use crate::platform::*;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use windows::{
    ApplicationModel::{Package, PackageSignatureKind},
    Management::Deployment::PackageManager,
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0},
        System::Threading::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
    core::{BOOL, HSTRING, PCWSTR, PWSTR},
};
use winreg::{RegKey, enums::*};

pub const UNINSTALL_ROOTS: [&str; 4] = [
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    r"HKCU\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
];

#[derive(Default, Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub location: String,
    pub registry: String,
    pub command: String,
    pub icon: String,
    pub kind: String,
    pub package: String,
    pub family: String,
    pub bytes: u64,
    pub installed: String,
    pub arch: String,
    pub hidden: bool,
    pub system: bool,
    pub msi: bool,
    pub blocked: String,
    pub issue: String,
    pub changed: String,
    pub changed_at: i64,
    pub traced: bool,
    pub invalid: bool,
    pub date_source: String,
}
impl App {
    pub fn stable(&self) -> String {
        if self.kind == "store" { format!("pkg:{}", self.family) } else { self.id.clone() }
    }
    pub fn protected(&self) -> bool {
        !self.blocked.is_empty() || self.system || self.hidden
    }
    pub fn fingerprint(&self) -> String {
        digest(format!(
            "{:?}",
            (
                &self.id,
                &self.name,
                &self.publisher,
                &self.version,
                &self.location,
                &self.command,
                &self.registry,
                &self.blocked,
                self.hidden,
                self.msi
            )
        ))
    }
    pub fn owns_path(&self, p: &Path) -> bool {
        !self.location.is_empty() && Path::new(&self.location).parent().is_some() && within(p, &self.location)
    }
}

pub fn value(k: &RegKey, s: &str) -> String {
    k.get_value::<String, _>(s).unwrap_or_default().trim_matches(['\0', ' ', '\t', '\n', '\r']).to_owned()
}
fn date(raw: &str) -> String {
    let s = raw.replace(['-', '/', '.', ' '], "");
    if s.len() == 8
        && let Ok(d) = chrono::NaiveDate::parse_from_str(&s, "%Y%m%d")
    {
        return d.to_string();
    }
    String::new()
}
fn as_location(raw: &str) -> String {
    let s = expand(raw.trim_matches([' ', '"'])).replace('/', "\\");
    if local_path(Path::new(&s)) && s.len() > 3 { s.trim_end_matches('\\').to_owned() } else { String::new() }
}
pub fn icon_spec(raw: &str) -> (String, i32) {
    let s = raw.trim().trim_start_matches('@');
    let (file, index) =
        s.rsplit_once(',').and_then(|(p, n)| n.trim().parse::<i32>().ok().map(|i| (p, i))).unwrap_or((s, 0));
    (as_location(file), index)
}
pub fn split_program(raw: &str) -> Result<(String, String)> {
    ensure!(!raw.chars().any(|c| c.is_control() && c != '\t'), "命令包含异常字符");
    let s = expand(raw.trim());
    let (program, args) = if let Some(q) = s.strip_prefix('"') {
        q.split_once('"').context("卸载命令缺少右引号")?
    } else if let Some((i, _)) = s.as_bytes().windows(4).enumerate().find(|(i, b)| {
        b.eq_ignore_ascii_case(b".exe") && s.as_bytes().get(i + 4).is_none_or(u8::is_ascii_whitespace)
    }) {
        s.split_at(i + 4)
    } else {
        s.split_once(char::is_whitespace).unwrap_or((&s, ""))
    };
    ensure!(!program.is_empty(), "缺少可执行文件");
    Ok((program.to_string(), args.trim().to_owned()))
}

fn desktop_entry(sys: &System, root: &str, name: &str) -> Option<App> {
    let registry = format!(r"{}\{}", root, name);
    let key = sys.reg(&registry, KEY_READ).ok()?;
    let display = value(&key, "DisplayName");
    if display.is_empty() {
        return None;
    }
    let dword = |s| key.get_value::<u32, _>(s).unwrap_or_default();
    let command = value(&key, "UninstallString");
    let icon = value(&key, "DisplayIcon");
    let publisher = value(&key, "Publisher");
    let system = !value(&key, "ParentKeyName").is_empty()
        || !value(&key, "ParentDisplayName").is_empty()
        || ["update", "hotfix", "security update", "service pack"]
            .contains(&value(&key, "ReleaseType").to_lowercase().as_str());
    let hidden = dword("SystemComponent") == 1;
    let msi = dword("WindowsInstaller") == 1;
    let mut blocked = String::new();
    let lower = display.to_lowercase();
    if system {
        blocked = "系统更新或子组件".into()
    } else if hidden {
        blocked = "已隐藏的系统组件".into()
    } else if dword("NoRemove") == 1 {
        blocked = "发布者禁止移除".into()
    } else if [
        "webview2",
        "webview 2",
        "microsoft edge webview",
        "windows defender",
        "microsoft defender",
        "windows security",
        "windows 安全中心",
        "appzero",
    ]
    .iter()
    .any(|n| lower.contains(n))
    {
        blocked = "运行时、安全组件或净空自身受保护".into()
    }
    let mut location = as_location(&value(&key, "InstallLocation"));
    // An inferred installation directory is only a hint for lookup. The scanner
    // requires an explicit InstallLocation or a dedicated uninstaller as proof.
    if location.is_empty() {
        for file in [icon_spec(&icon).0, split_program(&command).map(|s| s.0).unwrap_or_default()] {
            let p = Path::new(&file);
            if local_path(p)
                && let Some(parent) = p.parent()
                && !sys.guarded(parent)
                && !within(parent, &sys.windows)
                && parent.components().count() > 2
            {
                location = text(parent);
                break;
            }
        }
    }
    let mut app = App {
        id: format!("reg:{}", registry.to_lowercase()),
        kind: "desktop".into(),
        registry,
        name: display,
        version: value(&key, "DisplayVersion"),
        arch: if root.contains("WOW6432Node") { "x86".into() } else { String::new() },
        installed: date(&value(&key, "InstallDate")),
        bytes: (dword("EstimatedSize") as u64) * 1024,
        location,
        icon,
        publisher,
        hidden,
        system,
        command,
        msi,
        blocked,
        ..App::default()
    };
    if let Err(reason) = launch_spec(sys, &app) {
        app.issue = reason.to_string();
        // A blocked command or an offline volume is not a missing uninstaller.
        app.invalid = !app.msi
            && (app.command.is_empty()
                || split_program(&app.command).is_ok_and(|(file, _)| {
                    let p = Path::new(&file);
                    local_path(p)
                        && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("exe"))
                        && !within(p, &sys.windows)
                        && plain(p).is_ok()
                        && p.try_exists().is_ok_and(|x| !x)
                        && p.ancestors().last().is_some_and(|r| r.is_dir())
                }));
    }
    if app.installed.is_empty() {
        if let Ok(info) = key.query_info() {
            let t = info.last_write_time;
            let ticks = ((t.dwHighDateTime as i64) << 32) | t.dwLowDateTime as i64;
            let ms = ticks / 10_000 - 11644473600000;
            if (315532800000..=now() + 86400000).contains(&ms) {
                app.installed = stamp(ms).chars().take(10).collect();
                app.date_source = "registry".into();
            }
        }
    } else {
        app.date_source = "installed".into();
    }
    Some(app)
}

pub fn desktop(sys: &System) -> Result<Vec<App>> {
    let mut result = Vec::new();
    let mut read = false;
    for root in UNINSTALL_ROOTS {
        if let Ok(k) = sys.reg(root, KEY_READ) {
            read = true;
            for name in k.enum_keys().flatten() {
                if let Some(a) = desktop_entry(sys, root, &name) {
                    result.push(a)
                }
            }
        }
    }
    ensure!(read || sys.is_lab(), "没有读取到软件注册表，已保留上一次记录");
    result.sort_by_cached_key(|a| a.name.to_lowercase());
    Ok(result)
}
fn store_entry(pkg: &Package) -> Option<App> {
    if pkg.IsFramework().unwrap_or(true)
        || pkg.IsResourcePackage().unwrap_or(true)
        || pkg.IsBundle().unwrap_or(false)
    {
        return None;
    }
    let id = pkg.Id().ok()?;
    let package = id.FullName().ok()?.to_string();
    let family = id.FamilyName().ok()?.to_string();
    let token = id.Name().ok()?.to_string();
    let mut name = pkg.DisplayName().unwrap_or_default().to_string();
    if name.is_empty() || name.starts_with("ms-resource:") {
        name = token.clone()
    }
    let version = id
        .Version()
        .map(|v| format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision))
        .unwrap_or_default();
    let location = pkg.InstalledPath().unwrap_or_default().to_string();
    let installed = pkg
        .InstalledDate()
        .map(|d| stamp(d.UniversalTime / 10_000 - 11644473600000).chars().take(10).collect())
        .unwrap_or_default();
    let arch = package.split('_').nth(2).unwrap_or("").to_string();
    let system = pkg.SignatureKind().map(|k| k == PackageSignatureKind::System).unwrap_or(true)
        || [
            "microsoft.windowsstore",
            "microsoft.storepurchaseapp",
            "microsoft.desktopappinstaller",
            "microsoft.sechealthui",
            "microsoft.windows.shellexperiencehost",
            "microsoft.windows.startmenuexperiencehost",
            "microsoftwindows.client",
        ]
        .iter()
        .any(|n| token.to_lowercase().starts_with(n));
    let blocked = if system { "Windows 系统或商店基础组件".into() } else { String::new() };
    Some(App {
        id: format!("pkg:{}", package),
        package,
        family,
        kind: "store".into(),
        name,
        version,
        location,
        installed,
        arch,
        system,
        blocked,
        publisher: pkg.PublisherDisplayName().unwrap_or_default().to_string(),
        date_source: "package".into(),
        ..App::default()
    })
}

pub fn store(sys: &System) -> Result<Vec<App>> {
    #[cfg(feature = "lab")]
    if sys.is_lab() {
        return crate::fixtures::store_apps(sys);
    }
    if sys.is_lab() {
        return Ok(vec![]);
    }
    let _apt = Apartment::init();
    let mgr = PackageManager::new()?;
    let packages = mgr.FindPackagesByUserSecurityId(&HSTRING::new())?;
    let mut result = vec![];
    for p in packages {
        if let Some(a) = store_entry(&p) {
            result.push(a)
        }
    }
    result.sort_by_cached_key(|a| a.name.to_lowercase());
    Ok(result)
}

pub fn refresh_one(sys: &System, app: &App) -> Result<Option<App>> {
    match app.kind.as_str() {
        "store" => Ok(store(sys)?.into_iter().find(|a| a.family.eq_ignore_ascii_case(&app.family))),
        "desktop" => {
            let (base, name) = app.registry.rsplit_once('\\').context("缺少注册表来源")?;
            ensure!(UNINSTALL_ROOTS.contains(&base), "未知注册表来源");
            let Some(parent) = sys.reg(base, KEY_READ).ok() else { bail!("无法验证卸载项来源") };
            match parent.open_subkey(name) {
                Ok(_) => Ok(Some(desktop_entry(sys, base, name).context("卸载项不完整")?)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.into()),
            }
        }
        _ => Ok(if !app.location.is_empty() && Path::new(&app.location).try_exists()? {
            Some(app.clone())
        } else {
            None
        }),
    }
}

#[derive(Debug)]
pub struct Launch {
    pub program: PathBuf,
    pub args: String,
}

pub fn launch_spec(sys: &System, app: &App) -> Result<Launch> {
    ensure!(app.kind == "desktop", "请使用对应的软件管理方式");
    ensure!(!app.command.is_empty() || app.msi, "没有登记卸载程序");
    let (program, args) = split_program(&app.command).unwrap_or_default();
    let p = PathBuf::from(&program);
    let file = p.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    if app.msi || file == "msiexec" || file == "msiexec.exe" {
        let code = app.registry.rsplit('\\').next().unwrap_or("");
        ensure!(
            code.len() == 38
                && code.starts_with('{')
                && code.ends_with('}')
                && uuid::Uuid::parse_str(code).is_ok(),
            "无法验证 MSI 产品编号"
        );
        ensure!(
            app.msi || args.to_ascii_lowercase().contains(&code.to_ascii_lowercase()),
            "卸载指令与产品编号不一致"
        );
        return Ok(Launch {
            program: sys.windows.join("System32").join("msiexec.exe"),
            args: format!("/x {}", code),
        });
    }
    ensure!(local_path(&p) && file.ends_with(".exe"), "需使用本地 EXE 卸载程序");
    ensure!(
        !within(&p, &sys.windows)
            && ![
                "cmd.exe",
                "powershell.exe",
                "pwsh.exe",
                "rundll32.exe",
                "regsvr32.exe",
                "mshta.exe",
                "cscript.exe",
                "wscript.exe",
                "python.exe",
                "pythonw.exe",
                "node.exe",
                "wmic.exe",
                "reg.exe",
                "wsl.exe",
                "bash.exe",
                "sh.exe",
                "explorer.exe",
                "java.exe",
                "dotnet.exe",
                "installutil.exe",
                "msbuild.exe"
            ]
            .contains(&file.as_str()),
        "此命令包含系统工具或脚本，请通过系统设置处理"
    );
    ensure!(
        !args.contains('\0') && !args.contains(r"\\") && !args.to_ascii_lowercase().contains("://"),
        "外部地址或远程命令需手动确认"
    );
    plain(&p)?;
    ensure!(p.is_file(), "卸载程序不存在");
    ensure!(std::env::current_exe().is_ok_and(|e| key(e) != key(&p)), "不能从卸载入口启动净空自身");
    Ok(Launch { program: p, args })
}

/// Bind the exact executable and argument string to the approved preview.
/// Keep the open handle (read sharing only) until ShellExecuteEx has
/// created the process. Release it before waiting for self-removal.
pub fn verified_file(spec: &Launch, job: &crate::task::Job) -> Result<(std::fs::File, String)> {
    use sha2::{Digest, Sha256};
    use std::{io::Read, os::windows::fs::OpenOptionsExt};
    plain(&spec.program)?;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&spec.program)
        .context("无法独占校验卸载程序，请稍后重试")?;
    ensure!(file.metadata()?.is_file(), "卸载程序类型已改变");
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    hasher.update(serde_json::to_vec(&(key(&spec.program), &spec.args, identity(&spec.program)?.0))?);
    loop {
        job.check()?;
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok((file, format!("{:x}", hasher.finalize())))
}

pub fn start(spec: &Launch, verb: Option<&str>) -> Result<windows::Win32::Foundation::HANDLE> {
    let _apt = Apartment::init();
    let file = wide(&spec.program);
    let params = wide(&spec.args);
    let verb_w = wide(verb.unwrap_or("open"));
    let mut exec = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: PCWSTR(verb_w.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    #[cfg(feature = "lab")]
    if spec.args.starts_with("--fixture-") {
        exec.nShow = 0;
    }
    unsafe {
        ShellExecuteExW(&mut exec)?;
    }
    ensure!(!exec.hProcess.is_invalid(), "无法取得进程句柄，请刷新软件清单确认");
    Ok(exec.hProcess)
}

pub fn wait(handle: windows::Win32::Foundation::HANDLE) -> Result<u32> {
    unsafe {
        let event = WaitForSingleObject(handle, INFINITE);
        let mut exit = 1;
        let code = GetExitCodeProcess(handle, &mut exit);
        let _ = CloseHandle(handle);
        ensure!(event == WAIT_OBJECT_0, "无法验证程序退出状态");
        code?;
        Ok(exit)
    }
}

/// Some uninstallers hand work to a second EXE and return early. Track
/// descendants while the primary is running and after it exits. Cancelling
/// the wait never terminates another process or permits automatic cleanup.
fn wait_uninstaller(handle: windows::Win32::Foundation::HANDLE, job: &crate::task::Job) -> Result<u32> {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    use windows::Win32::Foundation::WAIT_TIMEOUT;
    let pid = unsafe { GetProcessId(handle) };
    let mut processes = HashSet::from([pid]);
    let mut trace = crate::monitor::Trace::default();
    let mut exit = None;
    let mut report = None;
    let mut after = Instant::now();
    let result = (|| {
        loop {
            ensure!(!job.canceled(), "已停止等待，卸载程序可能仍在运行。请稍后刷新确认");
            if exit.is_none() {
                match unsafe { WaitForSingleObject(handle, 180) } {
                    WAIT_OBJECT_0 => {
                        let mut code = 0;
                        unsafe {
                            GetExitCodeProcess(handle, &mut code)?;
                        }
                        if !matches!(code, 0 | 3010 | 1641) {
                            return Ok(code);
                        }
                        exit = Some(code);
                        after = Instant::now();
                    }
                    WAIT_TIMEOUT => {}
                    _ => bail!("无法核对卸载程序状态，请刷新后检查"),
                }
            } else {
                thread::sleep(Duration::from_millis(230))
            }
            let active = if pid == 0 { 0 } else { crate::monitor::descendants(&mut processes, &mut trace) };
            if let Some(code) = exit {
                if active == 0 {
                    return Ok(code);
                }
                ensure!(after.elapsed().as_secs() < 300, "仍有关联进程运行，已暂停队列。请关闭后重新扫描");
            }
            let tick = (active, exit.is_some());
            if report != Some(tick) {
                job.report(
                    if exit.is_some() { "等待子进程完成" } else { "等待原厂卸载程序完成" },
                    format!("正在运行 {} 个关联进程", active),
                    0,
                    0,
                );
                report = Some(tick);
            }
        }
    })();
    unsafe {
        let _ = CloseHandle(handle);
    }
    result
}

pub fn uninstall(
    sys: &System,
    app: &App,
    expected: Option<&String>,
    job: &crate::task::Job,
) -> Result<String> {
    ensure!(!app.protected(), "受保护的软件不能卸载");
    let fresh = refresh_one(sys, app)?.context("该软件已不在清单中，请刷新")?;
    ensure!(fresh.fingerprint() == app.fingerprint(), "卸载信息已变化，请重新预演");
    let mut msg = "已卸载并核对登记状态".to_owned();
    if app.kind == "store" {
        #[cfg(feature = "lab")]
        if sys.is_lab() {
            return crate::fixtures::remove_store_fixture(sys, app);
        }
        ensure!(!sys.is_lab(), "测试模式不能移除真实商店应用");
        let _apt = Apartment::init();
        let mgr = PackageManager::new()?;
        let result = mgr.RemovePackageAsync(&HSTRING::from(&app.package))?.join()?;
        let err = result.ExtendedErrorCode()?;
        ensure!(err.is_ok(), "系统未移除此包。{}（{}）", result.ErrorText()?, err.message());
    } else {
        let spec = launch_spec(sys, &fresh)?;
        #[cfg(any(feature = "lab", test))]
        if let Some((dir, _)) = &sys.sandbox {
            ensure!(within(&spec.program, dir), "沙盒外禁止执行")
        }
        let (verified, fingerprint) = verified_file(&spec, job)?;
        job.check()?;
        ensure!(expected == Some(&fingerprint), "卸载程序文件已变化，已停止启动。请核实来源并重新预演");
        let child = start(&spec, None)?;
        drop(verified);
        let result = wait_uninstaller(child, job)?;
        match result {
            0 => {}
            3010 | 1641 => msg = "卸载程序提示需重启，已核对登记状态".into(),
            1602 => bail!("用户取消卸载"),
            code => bail!("卸载程序返回 {}，请刷新确认", code),
        }
    }
    job.report("正在复查卸载登记", "", 0, 0);
    for _ in 0..12 {
        ensure!(!job.canceled(), "已停止等待，请稍后刷新软件清单");
        if refresh_one(sys, app)?.is_none() {
            return Ok(msg);
        }
        std::thread::sleep(std::time::Duration::from_millis(350));
    }
    bail!("登记仍存在，卸载可能被取消、仍在运行或需要重启。已暂停清理")
}

#[derive(Serialize)]
pub struct WindowTarget {
    pub name: String,
    pub path: String,
    pub pid: u32,
}
unsafe extern "system" fn enumerate(hwnd: HWND, data: LPARAM) -> BOOL {
    unsafe {
        let list = &mut *(data.0 as *mut Vec<WindowTarget>);
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut title = [0; 512];
        if GetWindowTextW(hwnd, &mut title) == 0 {
            return BOOL(1);
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == std::process::id() {
            return BOOL(1);
        }
        if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut path = vec![0u16; 32768];
            let mut len = path.len() as u32;
            let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
            let _ = CloseHandle(h);
            if r.is_ok() {
                list.push(WindowTarget { name: unwide(&title), path: unwide(&path), pid })
            }
        }
        BOOL(1)
    }
}
/// Resolve only the visible top-level window under an explicit pointer pick.
pub fn at_cursor() -> Result<Option<WindowTarget>> {
    let mut point = windows::Win32::Foundation::POINT::default();
    let mut out = Vec::<WindowTarget>::new();
    unsafe {
        GetCursorPos(&mut point)?;
        let hwnd = GetAncestor(WindowFromPoint(point), GA_ROOT);
        if hwnd.0.is_null() {
            return Ok(None);
        }
        let _ = enumerate(hwnd, LPARAM((&mut out as *mut Vec<WindowTarget>) as isize));
    }
    Ok(out.pop())
}
pub fn windows() -> Result<Vec<WindowTarget>> {
    let mut out: Vec<WindowTarget> = vec![];
    unsafe {
        EnumWindows(Some(enumerate), LPARAM((&mut out as *mut Vec<WindowTarget>) as isize))?;
    }
    let mut seen = HashSet::new();
    out.retain(|e| seen.insert((e.name.clone(), e.path.clone())));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parsing_and_safety() {
        assert_eq!(
            split_program(r#""C:\Program Files\Demo\remove.exe" /silent"#).unwrap(),
            (r"C:\Program Files\Demo\remove.exe".into(), "/silent".into())
        );
        assert_eq!(split_program(r"D:\我的 工具\test.exe /u").unwrap().0, r"D:\我的 工具\test.exe");
        let sys = System::production().unwrap();
        let mut a = App { kind: "desktop".into(), ..Default::default() };
        for s in [
            r"cmd.exe /c echo",
            r"\\server\some.exe",
            r"C:\Windows\explorer.exe",
            r"C:\user\..\data.exe",
            r"msiexec.exe /i no",
        ] {
            a.command = s.into();
            assert!(launch_spec(&sys, &a).is_err())
        }
        a.registry = r"HKCU\{00112233-4455-6677-8899-aabbccddeeff}".into();
        a.command = r"MsiExec.exe /I{00112233-4455-6677-8899-aabbccddeeff} /OTHER".into();
        assert_eq!(launch_spec(&sys, &a).unwrap().args, "/x {00112233-4455-6677-8899-aabbccddeeff}");
    }
    #[test]
    fn read_real_catalogues_only() {
        let sys = System::production().unwrap();
        let d = desktop(&sys).unwrap();
        let s = store(&sys).unwrap();
        println!(
            "Desktop {} (regular {}, protected {}, invalid {}), Store {} (system {})",
            d.len(),
            d.iter().filter(|a| a.issue.is_empty() && !a.protected()).count(),
            d.iter().filter(|a| a.protected()).count(),
            d.iter().filter(|a| !a.issue.is_empty()).count(),
            s.len(),
            s.iter().filter(|a| a.protected()).count()
        );
        assert!(d.iter().all(|a| !a.name.is_empty()));
        let _ = windows().unwrap();
    }
}
