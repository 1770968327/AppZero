//! Startup inventory and reversible changes. Tasks/services are read through
//! Windows APIs, not localized command output. System services remain read-only.
use crate::{
    db::Db,
    execute::Outcome,
    inventory::{self, App},
    platform::*,
    registry::{self, Value},
    task::Job,
    tree,
    vault::{Change, Vault},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use windows::{
    Win32::{
        Foundation::VARIANT_BOOL,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
            Services::*,
            TaskScheduler::*,
            Variant::VARIANT,
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{BSTR, Interface, PCWSTR},
};
use winreg::{enums::*, types::ToRegValue};

const RUN: &str = r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
const SOURCES: [&str; 6] = [
    RUN,
    r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce",
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
    r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce",
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
    r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce",
];

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Component {
    pub id: String,
    pub name: String,
    pub category: String,
    pub source: String,
    pub scope: String,
    pub command: String,
    pub target: String,
    pub enabled: bool,
    pub missing: bool,
    pub blocked: String,
    pub publisher: String,
    pub linked: String,
    pub login: bool,
    pub status: String,
    pub backup: String,
    #[serde(skip)]
    pub raw: Option<Value>,
}
impl Component {
    fn complete(mut self, sys: &System, apps: &[App]) -> Self {
        self.id = digest(format!(
            "{}:{}:{}:{}:{}:{}",
            self.source, self.name, self.command, self.category, self.enabled, self.backup
        ));
        if self.target.is_empty()
            && let Ok((file, _)) = inventory::split_program(&self.command)
        {
            self.target = file
        }
        let p = Path::new(&self.target);
        if local_path(p) {
            self.missing = p.try_exists().is_ok_and(|v| !v);
            if let Some(a) = apps.iter().filter(|a| a.owns_path(p)).max_by_key(|a| a.location.len()) {
                self.linked = a.name.clone();
                if self.publisher.is_empty() {
                    self.publisher = a.publisher.clone()
                }
                if a.protected() {
                    self.blocked = "关联受保护的组件".into()
                }
            }
            if within(p, &sys.windows) && self.category != "service" {
                self.blocked = "Windows 系统项仅供查看".into()
            }
        }
        if self.category != "service"
            && [
                "windows security",
                "securityhealth",
                "windowsdefender",
                "windefend",
                "securityhealthsystray",
                "antivirus",
                "安全中心",
            ]
            .iter()
            .any(|s| self.name.to_lowercase().contains(s))
        {
            self.blocked = "系统安全组件受保护".into()
        }
        if self.status.is_empty() {
            self.status = if self.enabled { "已启用" } else { "已禁用" }.into()
        }
        self
    }
}

pub fn valid_source(path: &str) -> bool {
    SOURCES.contains(&path)
}
fn system_disabled(sys: &System, root: &str, name: &str, folder: bool) -> bool {
    let branch = if folder {
        "StartupFolder"
    } else if root.contains("WOW6432Node") {
        "Run32"
    } else {
        "Run"
    };
    let hive = if root.starts_with("HKLM") { "HKLM" } else { "HKCU" };
    let path =
        format!(r"{}\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{}", hive, branch);
    sys.reg(&path, KEY_READ)
        .ok()
        .and_then(|k| k.get_raw_value(name).ok())
        .is_some_and(|v| matches!(v.bytes.first(), Some(3 | 7)))
}
pub fn items(sys: &System, db: &Db, apps: &[App]) -> Result<Vec<Component>> {
    let mut result = vec![];
    for path in SOURCES {
        let Ok(k) = sys.reg(path, KEY_READ) else { continue };
        for (name, raw) in k.enum_values().flatten() {
            if name.is_empty() || !matches!(raw.vtype, REG_SZ | REG_EXPAND_SZ) {
                continue;
            }
            let command = inventory::value(&k, &name);
            let disabled = !path.ends_with("RunOnce") && system_disabled(sys, path, &name, false);
            let once = if path.ends_with("Once") { " · 一次" } else { "" };
            let scope = format!("{}{}", if path.starts_with("HKCU") { "当前用户" } else { "所有用户" }, once);
            let blocked = if disabled {
                "已由 Windows 禁用，请在系统启动设置中启用".to_owned()
            } else {
                String::new()
            };
            result.push(
                Component {
                    name,
                    scope,
                    source: path.into(),
                    category: "run".into(),
                    command,
                    enabled: !disabled,
                    blocked,
                    raw: Some(Value::from_raw(raw)),
                    ..Default::default()
                }
                .complete(sys, apps),
            );
        }
    }
    for (i, base) in sys.menus().iter().enumerate() {
        let dir = base.join("Startup");
        if !dir.is_dir() || plain(&dir).is_err() {
            continue;
        }
        let Ok(list) = fs::read_dir(&dir) else { continue };
        for e in list.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let disabled = system_disabled(sys, if i == 0 { "HKCU" } else { "HKLM" }, &name, true);
            let (target, args) = if p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("lnk")) {
                shortcut(&p).unwrap_or_default()
            } else {
                (text(&p), String::new())
            };
            let blocked = if disabled {
                "已由 Windows 禁用，请在系统启动设置中启用".into()
            } else if target.is_empty() {
                "无法解析启动内容，仅供查看".into()
            } else {
                String::new()
            };
            result.push(
                Component {
                    name,
                    command: format!(r#""{}" {}"#, target, args),
                    target,
                    category: "folder".into(),
                    source: text(p),
                    scope: if i == 0 { "个人启动文件夹" } else { "公共启动文件夹" }.into(),
                    enabled: !disabled,
                    blocked,
                    ..Default::default()
                }
                .complete(sys, apps),
            );
        }
    }
    for r in (Vault { sys, db }).records()?.into_iter().filter(|r| r.info.action == "disable") {
        result.push(
            Component {
                id: String::new(),
                name: r.info.app,
                source: r.info.source,
                command: r.command,
                enabled: false,
                category: if r.value.is_some() { "run" } else { "folder" }.into(),
                scope: "净空已停用".into(),
                backup: r.info.id,
                ..Default::default()
            }
            .complete(sys, apps),
        )
    }
    result.sort_by_cached_key(|e| e.name.to_lowercase());
    Ok(result)
}

fn scheduler() -> Result<ITaskService> {
    unsafe {
        let svc: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        let empty = VARIANT::default();
        svc.Connect(&empty, &empty, &empty, &empty)?;
        Ok(svc)
    }
}
fn describe_task(task: &IRegisteredTask) -> Result<Component> {
    unsafe {
        let name = task.Name()?.to_string();
        let source = task.Path()?.to_string();
        let mut author = BSTR::default();
        let def = task.Definition()?;
        let _ = def.RegistrationInfo()?.Author(&mut author);
        let mut target = BSTR::default();
        let mut params = BSTR::default();
        if let Ok(action) = def.Actions()?.get_Item(1)
            && let Ok(exec) = action.cast::<IExecAction>()
        {
            let _ = exec.Path(&mut target);
            let _ = exec.Arguments(&mut params);
        }
        let target = expand(&target.to_string());
        let command = if !target.is_empty() {
            format!(r#""{}" {}"#, target, params)
        } else {
            "组件处理程序".into()
        };
        let triggers = def.Triggers()?;
        let mut count = 0;
        triggers.Count(&mut count)?;
        let mut login = false;
        for i in 1..=count {
            if let Ok(t) = triggers.get_Item(i) {
                let mut typ = TASK_TRIGGER_TYPE2::default();
                if t.Type(&mut typ).is_ok() && matches!(typ, TASK_TRIGGER_LOGON | TASK_TRIGGER_BOOT) {
                    login = true
                }
            }
        }
        let blocked = if source.to_lowercase().starts_with(r"\microsoft\") || target.is_empty() {
            "系统计划任务只读".into()
        } else {
            String::new()
        };
        let enabled = task.Enabled()?.as_bool();
        let status = if task.State()? == TASK_STATE_RUNNING { "正在运行".into() } else { String::new() };
        Ok(Component {
            name,
            source,
            command,
            target,
            enabled,
            category: "task".into(),
            scope: if login { "登录或开机" } else { "计划任务" }.into(),
            publisher: author.to_string(),
            login,
            blocked,
            status,
            ..Default::default()
        })
    }
}
pub fn tasks(sys: &System, apps: &[App], job: &Job) -> Result<Vec<Component>> {
    if sys.is_lab() {
        return Ok(vec![]);
    }
    let _apt = Apartment::init();
    let svc = scheduler()?;
    let mut result = vec![];
    unsafe {
        let mut folders = vec![svc.GetFolder(&BSTR::from(r"\"))?];
        while let Some(folder) = folders.pop() {
            job.check()?;
            if let Ok(list) = folder.GetTasks(TASK_ENUM_HIDDEN.0) {
                for i in 1..=list.Count().unwrap_or_default() {
                    if let Ok(task) = list.get_Item(&VARIANT::from(i))
                        && let Ok(c) = describe_task(&task)
                    {
                        result.push(c.complete(sys, apps))
                    }
                }
            }
            if let Ok(sub) = folder.GetFolders(0) {
                for i in 1..=sub.Count().unwrap_or_default() {
                    if let Ok(child) = sub.get_Item(&VARIANT::from(i)) {
                        folders.push(child)
                    }
                }
            }
        }
    }
    result.sort_by_cached_key(|e| (!e.login, !e.blocked.is_empty(), e.name.to_lowercase()));
    Ok(result)
}
pub fn services(sys: &System, apps: &[App], job: &Job) -> Result<Vec<Component>> {
    if sys.is_lab() {
        return Ok(vec![]);
    }
    let mut list = vec![];
    let root = sys.reg(r"HKLM\SYSTEM\CurrentControlSet\Services", KEY_READ)?;
    let manager = unsafe { OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT) }.ok();
    for name in root.enum_keys().flatten() {
        if job.canceled() {
            break;
        }
        let Ok(k) = root.open_subkey(&name) else { continue };
        let ty = k.get_value::<u32, _>("Type").unwrap_or_default();
        if ty & 0x30 == 0 {
            continue;
        }
        let mut command = expand(&inventory::value(&k, "ImagePath"));
        if command.is_empty() {
            continue;
        }
        if command.starts_with(r"\SystemRoot\") {
            command = text(sys.windows.join(&command[12..]))
        }
        let display = inventory::value(&k, "DisplayName");
        let scope = match k.get_value::<u32, _>("Start").unwrap_or(6) {
            2 => "自动",
            3 => "手动",
            4 => "禁用",
            _ => "其他",
        };
        let mut state = SERVICE_STATUS::default();
        unsafe {
            if let Some(manager) = manager
                && let Ok(h) = OpenServiceW(manager, PCWSTR(wide(&name).as_ptr()), SERVICE_QUERY_STATUS)
            {
                let _ = QueryServiceStatus(h, &mut state);
                let _ = CloseServiceHandle(h);
            }
        }
        let status = match state.dwCurrentState {
            SERVICE_RUNNING => "正在运行",
            SERVICE_STOPPED => "已停止",
            SERVICE_PAUSED => "已暂停",
            _ => "状态未知",
        };
        list.push(
            Component {
                category: "service".into(),
                source: name.clone(),
                name: if display.starts_with('@') || display.is_empty() { name } else { display },
                command,
                scope: scope.into(),
                enabled: scope != "禁用",
                status: status.into(),
                blocked: "服务只能检查，系统设置可管理服务".into(),
                ..Default::default()
            }
            .complete(sys, apps),
        );
    }
    if let Some(h) = manager {
        unsafe {
            let _ = CloseServiceHandle(h);
        }
    }
    job.check()?;
    list.sort_by_cached_key(|e| (e.linked.is_empty(), e.name.to_lowercase()));
    Ok(list)
}

fn task_action(c: &Component, action: &str) -> Result<()> {
    let _apt = Apartment::init();
    let service = scheduler()?;
    let (folder, name) = c.source.rsplit_once('\\').context("任务位置无效")?;
    unsafe {
        let dir = service.GetFolder(&BSTR::from(if folder.is_empty() { r"\" } else { folder }))?;
        let entry = dir.GetTask(&BSTR::from(name))?;
        let fresh = describe_task(&entry)?;
        ensure!(
            fresh.command == c.command && fresh.source == c.source && fresh.blocked.is_empty(),
            "任务内容已变，请刷新"
        );
        if action == "remove" {
            ensure!(
                name.starts_with("AppZero - ") && fresh.publisher == "AppZero" && folder.is_empty(),
                "只允许移除净空创建的计划任务，其他任务可禁用"
            );
            dir.DeleteTask(&BSTR::from(name), 0)?;
        } else {
            entry.SetEnabled(VARIANT_BOOL(if action == "enable" { -1 } else { 0 }))?;
            ensure!(entry.Enabled()?.as_bool() == (action == "enable"), "系统未应用此更改");
        }
    }
    Ok(())
}
pub fn change(
    sys: &System,
    db: &Db,
    apps: &[App],
    category: &str,
    ids: &[String],
    action: &str,
    job: &Job,
) -> Result<Vec<Outcome>> {
    ensure!(matches!(action, "enable" | "disable" | "remove"), "不支持的启动操作");
    let rows = if category == "task" { tasks(sys, apps, job)? } else { items(sys, db, apps)? };
    let vault = Vault { sys, db };
    let batch = uid();
    let mut results = vec![];
    for id in ids {
        if job.canceled() {
            break;
        }
        let Some(c) = rows.iter().find(|s| s.id == *id) else {
            results.push(Outcome::new("登记已变化", id, Err(anyhow::anyhow!("找不到此项，请刷新"))));
            continue;
        };
        let result = Outcome::new(
            &c.name,
            id,
            (|| -> Result<String> {
                ensure!(c.blocked.is_empty(), "{}", c.blocked);
                if action == "enable" {
                    ensure!(!c.enabled && !c.missing, "已启用或目标不可用")
                } else if action == "disable" {
                    ensure!(c.enabled, "已经禁用")
                }
                let change = Change {
                    batch: &batch,
                    app: &c.name,
                    kind: "startup",
                    source: &c.source,
                    action: if action == "disable" { "disable" } else { "isolate" },
                };
                if c.category == "task" {
                    task_action(c, action)?
                } else if !c.backup.is_empty() {
                    if action == "enable" {
                        vault.restore(&c.backup, false, job)?;
                    } else {
                        vault.forget_disabled(&c.backup)?
                    }
                } else if c.category == "folder" {
                    let p = Path::new(&c.source);
                    vault.file_with_command(change, &tree::inspect(p, job)?.fingerprint, job, &c.command)?;
                } else {
                    ensure!(SOURCES.contains(&c.source.as_str()), "仅允许更改启动登记");
                    vault.startup(
                        change,
                        &c.name,
                        &c.command,
                        c.raw.clone().context("无法读取原始启动数据")?,
                    )?;
                }
                Ok(match action {
                    "enable" => "已启用",
                    "disable" => "已禁用",
                    _ => "已移除",
                }
                .into())
            })(),
        );
        let _ = db.log(
            "startup",
            &format!("{} · {}", c.name, result.message),
            &c.source,
            id,
            if result.ok { "ok" } else { "warn" },
        );
        results.push(result)
    }
    Ok(results)
}

/// For machine-wide additions insist on an existing, unprotected machine
/// installation under Program Files. Keep the UI and UAC prompts explicit.
pub fn common_target(sys: &System, file: &str, kind: &str) -> Result<(String, String)> {
    ensure!(matches!(kind, "run" | "once" | "folder"), "此启动类型仅支持当前用户");
    let p = Path::new(file);
    plain(p)?;
    ensure!(
        p.is_file()
            && sys.programs.iter().any(|d| within(p, d) && p.parent() != Some(d.as_path()))
            && !sys.guarded(p),
        "公共启动项仅支持 Program Files 下已登记的软件"
    );
    let apps = inventory::desktop(sys)?;
    let mut owners = apps.iter().filter(|a| {
        !a.protected()
            && a.registry.starts_with("HKLM\\")
            && !sys.guarded(Path::new(&a.location))
            && a.owns_path(p)
    });
    let app = owners.next().context("此程序没有机器级安装登记，可改为当前用户")?;
    ensure!(owners.next().is_none(), "存在多个归属，不能添加为公共启动项");
    let spec = inventory::launch_spec(
        sys,
        &App { kind: "desktop".into(), command: format!(r#""{}""#, file), ..Default::default() },
    )?;
    ensure!(key(&spec.program) == key(p) && spec.args.is_empty(), "只允许使用已确认的应用程序路径");
    let (_guard, hash) = inventory::verified_file(&spec, &Job::default())?;
    Ok((app.name.clone(), digest(format!("{}:{}", app.fingerprint(), hash))))
}

pub fn add(sys: &System, db: &Db, name: &str, file: &str, args: &str, kind: &str) -> Result<()> {
    insert(sys, db, name, file, args, kind, None)
}
pub fn add_common(sys: &System, db: &Db, name: &str, file: &str, kind: &str, stamp: &str) -> Result<()> {
    insert(sys, db, name, file, "", kind, Some(stamp))
}
fn insert(
    sys: &System,
    db: &Db,
    name: &str,
    file: &str,
    args: &str,
    kind: &str,
    common: Option<&str>,
) -> Result<()> {
    if let Some(expected) = common {
        ensure!(common_target(sys, file, kind)?.1 == expected, "启动应用或安装登记已改变");
    }
    let name = name.trim();
    let file = Path::new(file);
    ensure!(
        !name.is_empty()
            && name.chars().count() < 100
            && !name.contains(['\\', '/', '*', '?', '"', ':', '|', '<', '>', '\0', '\r', '\n'])
            && !name.ends_with('.'),
        "请输入有效名称"
    );
    plain(file)?;
    ensure!(
        file.is_file() && file.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")),
        "请选择本地 EXE 应用"
    );
    ensure!(
        !within(file, &sys.windows) && !args.contains(['\r', '\n', '\0']) && args.len() < 2048,
        "请选择普通应用，参数请保持为单行"
    );
    let spec = format!(r#""{}" {}"#, file.display(), args.trim()).trim_end().to_owned();
    inventory::launch_spec(
        sys,
        &App { kind: "desktop".into(), command: spec.clone(), ..Default::default() },
    )?;
    let _apt = Apartment::init();
    match kind {
        "run" | "once" => {
            let path = SOURCES[if common.is_some() { 2 } else { 0 } + usize::from(kind == "once")];
            ensure!(spec.encode_utf16().count() <= 260, "启动命令太长，请改用启动文件夹");
            registry::edit_value(sys, path, name, None, Some(&Value::from_raw(spec.to_reg_value())))?;
        }
        "folder" => {
            let dir = sys.menus()[usize::from(common.is_some())].join("Startup");
            plain(&dir)?;
            fs::create_dir_all(&dir)?;
            let target = dir.join(format!("{name}.lnk"));
            plain(&target)?;
            ensure!(!target.try_exists()?, "已存在同名快捷方式");
            let temp = sys.data.join(format!("{}.lnk", uid()));
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(PCWSTR(wide(file).as_ptr()))?;
                link.SetArguments(PCWSTR(wide(args).as_ptr()))?;
                let persist: IPersistFile = link.cast()?;
                persist.Save(PCWSTR(wide(&temp).as_ptr()), true)?;
                windows::Win32::Storage::FileSystem::CopyFileW(
                    PCWSTR(wide(&temp).as_ptr()),
                    PCWSTR(wide(&target).as_ptr()),
                    true,
                )?;
            }
            let _ = fs::remove_file(temp);
        }
        "task" => {
            ensure!(!sys.is_lab(), "沙盒中不可编写真实计划任务");
            let scheduler = scheduler()?;
            unsafe {
                let root = scheduler.GetFolder(&BSTR::from(r"\"))?;
                let def = scheduler.NewTask(0)?;
                def.RegistrationInfo()?.SetAuthor(&BSTR::from("AppZero"))?;
                def.Principal()?.SetRunLevel(TASK_RUNLEVEL_LUA)?;
                def.Triggers()?.Create(TASK_TRIGGER_LOGON)?;
                let exec: IExecAction = def.Actions()?.Create(TASK_ACTION_EXEC)?.cast()?;
                exec.SetPath(&BSTR::from(text(file)))?;
                exec.SetArguments(&BSTR::from(args))?;
                let empty = VARIANT::default();
                root.RegisterTaskDefinition(
                    &BSTR::from(format!("AppZero - {name}")),
                    &def,
                    TASK_CREATE.0,
                    &empty,
                    &empty,
                    TASK_LOGON_INTERACTIVE_TOKEN,
                    &empty,
                )?;
            }
        }
        _ => bail!("未知的启动来源"),
    }
    db.log(
        "startup",
        &format!("添加启动项 · {name}"),
        &format!("{} · {}", if common.is_some() { "所有用户" } else { "当前用户" }, text(file)),
        kind,
        "ok",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn toggle_and_restore() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let j = Job::default();
        let exe = f.root.join("Demo.exe");
        fs::write(&exe, "inert")?;
        for typ in ["run", "once", "folder"] {
            let name = format!("启用测试 {typ}");
            add(sys, &db, &name, &text(&exe), "--tray", typ)?;
            assert!(add(sys, &db, &name, &text(&exe), "--tray", typ).is_err());
            for action in ["disable", "enable", "remove"] {
                let entries = items(sys, &db, &[])?;
                let e = entries.iter().find(|i| i.name.starts_with(&name)).unwrap();
                let r = change(sys, &db, &[], "startup", std::slice::from_ref(&e.id), action, &j)?;
                assert!(r[0].ok, "{} · {}", action, r[0].message);
            }
        }
        assert!(items(sys, &db, &[])?.is_empty());
        Ok(())
    }
    #[test]
    fn all_users_require_unambiguous_fresh_machine_registration() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let dir = sys.programs[0].join("Canvas Pad");
        fs::create_dir(&dir)?;
        let exe = dir.join("Viewer.exe");
        fs::write(&exe, b"inert")?;
        let path = text(&exe);
        assert!(common_target(sys, &path, "run").is_err());
        let k = f.reg(&format!(r"{}\Canvas Pad", inventory::UNINSTALL_ROOTS[0]))?;
        k.set_value("DisplayName", &"Canvas Pad")?;
        k.set_value("InstallLocation", &text(&dir))?;
        let stamp = common_target(sys, &path, "run")?.1;
        assert!(add_common(sys, &db, "Gallery", &path, "task", &stamp).is_err());
        for typ in ["run", "once", "folder"] {
            let name = format!("Gallery {typ}");
            add_common(sys, &db, &name, &path, typ, &stamp)?;
            assert!(add_common(sys, &db, &name, &path, typ, &stamp).is_err());
        }
        let entries = items(sys, &db, &[])?;
        assert_eq!(entries.len(), 3);
        assert!(entries.iter().all(|c| c.scope.starts_with("所有用户") || c.scope.starts_with("公共")));
        assert!(entries.iter().any(|c| c.source == SOURCES[3]));
        fs::write(&exe, b"changed")?;
        assert!(add_common(sys, &db, "Stale", &path, "run", &stamp).is_err());
        Ok(())
    }
    #[test]
    fn real_services_and_tasks_read_only() -> Result<()> {
        let s = System::production()?;
        let job = Job::default();
        let t = tasks(&s, &[], &job)?;
        let svc = services(&s, &[], &job)?;
        println!("Tasks {} / services {}", t.len(), svc.len());
        assert!(!svc.is_empty());
        Ok(())
    }
}
