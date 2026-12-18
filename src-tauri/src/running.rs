//! Process and file-use review scoped to an existing preview. Never close
//! a service, background process or another application's window based solely
//! on a Restart Manager match.
use crate::{
    db::Db,
    execute::Outcome,
    inventory::{self, App},
    platform::*,
    scan::{self, Plan},
    task::Job,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
#[cfg(test)]
use std::fs;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_MORE_DATA, ERROR_SUCCESS, FILETIME, HWND, LPARAM, WPARAM},
        System::{Diagnostics::ToolHelp::*, RestartManager::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
    core::{BOOL, PCWSTR, PWSTR},
};

#[derive(Serialize, Default)]
pub struct Usage {
    pub processes: Vec<Running>,
    pub sampled: usize,
    pub limited: bool,
    pub notice: String,
}
#[derive(Serialize, Clone)]
pub struct Running {
    pub id: String,
    pub name: String,
    pub pid: u32,
    pub path: String,
    pub app: String,
    pub reason: String,
    pub blocked: String,
    pub window: String,
}
fn time(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}
fn probe(pid: u32) -> Option<(String, u64)> {
    if pid <= 4 || pid == std::process::id() {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = vec![0u16; 32768];
        let mut len = path.len() as u32;
        let mut created = FILETIME::default();
        let result = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len)
            .and_then(|_| {
                GetProcessTimes(
                    h,
                    &mut created,
                    &mut FILETIME::default(),
                    &mut FILETIME::default(),
                    &mut FILETIME::default(),
                )
            });
        let _ = CloseHandle(h);
        result.ok()?;
        Some((unwide(&path), time(created)))
    }
}
fn process_list() -> Result<Vec<u32>> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut out = vec![];
        let mut item =
            PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut item).is_ok() {
            loop {
                out.push(item.th32ProcessID);
                if Process32NextW(snap, &mut item).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        Ok(out)
    }
}
pub fn busy_under(dir: &Path) -> Result<Option<String>> {
    let folder = dir.is_dir();
    for pid in process_list()? {
        if let Some((file, _)) = probe(pid)
            && (folder && within(&file, dir) || !folder && key(&file) == key(dir))
        {
            return Ok(Some(format!(
                "{} · PID {pid}",
                Path::new(&file).file_name().unwrap_or_default().to_string_lossy()
            )));
        }
    }
    Ok(None)
}
struct Rm(u32);
impl Drop for Rm {
    fn drop(&mut self) {
        unsafe {
            let _ = RmEndSession(self.0);
        }
    }
}
fn locks(resources: &[String]) -> Result<HashMap<u32, (u64, String)>> {
    if resources.is_empty() {
        return Ok(HashMap::new());
    }
    unsafe {
        let mut session = 0;
        let mut token = [0u16; 64];
        let status = RmStartSession(&mut session, None, PWSTR(token.as_mut_ptr()));
        ensure!(status == ERROR_SUCCESS, "Windows 资源检查不可用（{}）", status.0);
        let _session = Rm(session);
        let names = resources.iter().map(wide).collect::<Vec<_>>();
        let files = names.iter().map(|v| PCWSTR(v.as_ptr())).collect::<Vec<_>>();
        let status = RmRegisterResources(session, Some(&files), None, None);
        ensure!(status == ERROR_SUCCESS, "文件占用抽查未完成（{}）", status.0);
        let mut need = 0;
        let mut n = 16;
        let mut reboot = 0;
        for _ in 0..3 {
            let mut buf = vec![RM_PROCESS_INFO::default(); n as usize];
            let status = RmGetList(session, &mut need, &mut n, Some(buf.as_mut_ptr()), &mut reboot);
            if status == ERROR_MORE_DATA && need <= 4096 {
                n = need;
                continue;
            }
            ensure!(status == ERROR_SUCCESS, "占用列表读取失败（{}）", status.0);
            return Ok(buf
                .into_iter()
                .take(n as usize)
                .map(|i| (i.Process.dwProcessId, (time(i.Process.ProcessStartTime), unwide(&i.strAppName))))
                .collect());
        }
        anyhow::bail!("占用列表变动频繁，请稍后复查")
    }
}

fn resources(sys: &System, plan: &Plan, job: &Job) -> Result<(Vec<String>, bool)> {
    let mut list = Vec::<(u8, String)>::new();
    let mut seen = HashSet::new();
    let mut count = 0;
    for i in plan.items.iter().filter(|i| !i.nested && !i.registry) {
        let p = Path::new(&i.path);
        if sys.guarded(p) || plain(p).is_err() {
            continue;
        }
        for e in walkdir::WalkDir::new(p)
            .follow_links(false)
            .max_depth(5)
            .into_iter()
            .filter_entry(|f| {
                use std::os::windows::fs::MetadataExt;
                !f.file_type().is_symlink() && f.metadata().is_ok_and(|m| m.file_attributes() & 0x400 == 0)
            })
            .flatten()
        {
            job.check()?;
            count += 1;
            if count > 5000 {
                break;
            }
            let path = e.path();
            if !e.file_type().is_file() || !seen.insert(key(path)) || text(path).encode_utf16().count() >= 255
            {
                continue;
            }
            let rank =
                match path.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase().as_str() {
                    "exe" => 0,
                    "dll" | "db" | "sqlite" | "log" | "dat" => 1,
                    _ => 2,
                };
            list.push((rank, text(path)))
        }
        if count > 5000 {
            break;
        }
    }
    list.sort();
    let limited = list.len() > 320 || count > 5000;
    list.truncate(320);
    Ok((list.into_iter().map(|(_, p)| p).collect(), limited))
}
pub fn inspect(sys: &System, p: &Plan, all: &[App], deep: bool, job: &Job) -> Result<Usage> {
    let mut usage = Usage::default();
    if sys.is_lab() {
        return Ok(usage);
    }
    let windows = inventory::windows()?;
    let mut held = HashMap::new();
    if deep {
        let (files, limited) = resources(sys, p, job)?;
        usage.limited = limited;
        usage.sampled = files.len();
        match locks(&files) {
            Ok(items) => held = items,
            Err(e) => usage.notice = e.to_string(),
        }
    }
    for pid in process_list()? {
        job.check()?;
        let Some((file, stamp)) = probe(pid) else { continue };
        let exe = Path::new(&file);
        let owner = p.apps.iter().find(|a| {
            if a.kind == "portable" {
                key(&a.icon) == key(exe)
            } else {
                a.owns_path(exe) && !sys.guarded(Path::new(&a.location))
                    || key(inventory::icon_spec(&a.icon).0) == key(exe)
            }
        });
        let lock = held.get(&pid).is_some_and(|(t, _)| *t == stamp);
        if !lock && owner.is_none() {
            continue;
        }
        let windows =
            windows.iter().filter(|w| w.pid == pid && key(&w.path) == key(&file)).collect::<Vec<_>>();
        let name = exe.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let blocked = if let Some(a) = owner {
            if a.protected()
                || p.mode == "remains"
                || a.kind == "store"
                || sys.guarded(exe)
                || plain(exe).is_err()
                || scan::path_dependency(a, exe, all).is_some()
            {
                "共享、系统或未确认的进程仅供查看"
            } else if windows.is_empty() {
                "没有可关闭的窗口，请从软件自身退出"
            } else {
                ""
            }
        } else {
            "由其他应用占用，不会向该进程发送指令"
        };
        usage.processes.push(Running {
            id: digest(format!("{}\0{pid}\0{stamp}\0{file}", p.id)),
            name,
            pid,
            path: file,
            app: owner.map(|a| a.name.clone()).unwrap_or_default(),
            reason: if lock {
                "Windows 报告正在使用候选文件"
            } else {
                "程序路径与所选软件一致"
            }
            .into(),
            blocked: blocked.into(),
            window: windows.first().map(|w| w.name.clone()).unwrap_or_default(),
        });
    }
    usage.processes.sort_by_key(|r| (!r.blocked.is_empty(), r.name.to_lowercase(), r.pid));
    Ok(usage)
}
struct Target<'a> {
    row: &'a Running,
    sent: usize,
}
unsafe extern "system" fn close_one(hwnd: HWND, data: LPARAM) -> BOOL {
    unsafe {
        let target = &mut *(data.0 as *mut Target);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == target.row.pid
            && IsWindowVisible(hwnd).as_bool()
            && GetWindowTextLengthW(hwnd) > 0
            && GetWindow(hwnd, GW_OWNER).is_err()
            && PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok()
        {
            target.sent += 1
        }
        BOOL(1)
    }
}
pub fn request_close(sys: &System, db: &Db, p: &Plan, id: &str, job: &Job) -> Result<Outcome> {
    ensure!(!sys.is_lab(), "测试环境不关闭任何真实窗口");
    let mut all = inventory::desktop(sys)?;
    all.extend(inventory::store(sys)?);
    let rows = inspect(sys, p, &all, false, job)?;
    let r = rows.processes.iter().find(|x| x.id == id).context("进程已经退出或状态已改变")?;
    ensure!(r.blocked.is_empty(), "{}", r.blocked);
    let mut target = Target { row: r, sent: 0 };
    unsafe {
        EnumWindows(Some(close_one), LPARAM((&mut target as *mut Target) as isize))?;
    }
    ensure!(target.sent > 0, "没有可关闭的窗口，进程可能已经退出或权限不足");
    let _ = db.log("process", &format!("已请求退出 · {}", r.name), &r.path, &r.id, "info");
    Ok(Outcome::new(&r.name, id, Ok("已发送关闭请求。请处理软件的保存提示，再重新检查。".into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_manager_is_read_only() -> Result<()> {
        let temp = tempfile_path();
        fs::write(&temp, b"sample")?;
        let list = locks(&[text(&temp)]);
        fs::remove_file(temp)?;
        assert!(list.is_ok(), "{list:?}");
        Ok(())
    }
    fn tempfile_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("appzero-read-{}.txt", uid()))
    }
    #[test]
    fn only_explicit_plans() {
        assert!(probe(std::process::id()).is_none());
        assert!(probe(0).is_none());
    }
}
