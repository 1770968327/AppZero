//! Windows Recycle Bin. Keep shell interfaces on a single STA for the duration of a request.
use crate::{
    db::Db,
    engine::Request,
    platform::{System, digest, identity, one_drive, plain, wide},
    task::Job,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    os::windows::fs::MetadataExt,
    path::PathBuf,
};
use std::{path::Path, thread};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
            CoUninitialize,
        },
        UI::Shell::*,
    },
    core::{GUID, Interface, PCWSTR, PWSTR},
};

const FROM: PROPERTYKEY = PROPERTYKEY { fmtid: PSGUID_DISPLACED, pid: PID_DISPLACED_FROM };
const DELETED: PROPERTYKEY = PROPERTYKEY { fmtid: PSGUID_DISPLACED, pid: PID_DISPLACED_DATE };
const SIZE: PROPERTYKEY = PROPERTYKEY { fmtid: FMTID_Storage, pid: 12 };
const FILENAME: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x41cf5ae0_f75a_4806_bd87_59c7d9248eb9), pid: 100 };

fn sta<T: Send>(work: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    thread::scope(|scope| {
        thread::Builder::new()
            .name("recycle".into())
            .spawn_scoped(scope, || {
                unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                }
                let result = work();
                unsafe {
                    CoUninitialize();
                }
                result
            })?
            .join()
            .map_err(|_| anyhow::anyhow!("Windows 回收站任务中断"))?
    })
}

fn take_string(value: PWSTR) -> Result<String> {
    ensure!(!value.is_null(), "Windows 未返回名称");
    let result = unsafe { value.to_string() };
    unsafe { CoTaskMemFree(Some(value.0.cast())) }
    Ok(result?)
}

fn visit(mut f: impl FnMut(IShellItem2) -> Result<()>) -> Result<()> {
    let root: IShellItem =
        unsafe { SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)? };
    let items: IEnumShellItems = unsafe { root.BindToHandler(None, &BHID_EnumItems)? };
    loop {
        let mut slot = [None];
        unsafe { items.Next(&mut slot, None)? }
        let [Some(item)] = slot else { break };
        f(item.cast()?)?;
    }
    Ok(())
}

fn shell_path(path: &Path) -> Result<IShellItem> {
    plain(path)?;
    Ok(unsafe { SHCreateItemFromParsingName(PCWSTR(wide(path).as_ptr()), None)? })
}

fn operation(flags: FILEOPERATION_FLAGS) -> Result<IFileOperation> {
    unsafe {
        let action: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        action.SetOperationFlags(
            FOF_NO_UI | FOFX_EARLYFAILURE | FOF_NO_CONNECTED_ELEMENTS | FOF_NORECURSEREPARSE | flags,
        )?;
        Ok(action)
    }
}

fn finish(action: IFileOperation) -> Result<()> {
    unsafe {
        action.PerformOperations().context("Windows 未能完成操作")?;
        ensure!(!action.GetAnyOperationsAborted()?.as_bool(), "Windows 取消了操作");
    }
    Ok(())
}

// Called only after the video catalogue revalidated the selected file and its contents.
pub(crate) fn send_video(path: &Path) -> Result<()> {
    sta(|| {
        let op = operation(FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO)?;
        unsafe {
            op.DeleteItem(&shell_path(path)?, None)?;
        }
        finish(op)?;
        ensure!(!path.try_exists()?, "未能移入回收站");
        Ok(())
    })
}

#[derive(Clone, Debug, Serialize)]
struct Row {
    id: String,
    name: String,
    from: String,
    deleted: i64,
    bytes: Option<u64>,
    folder: bool,
    blocked: bool,
}

#[derive(Serialize, Default)]
struct Listing {
    items: Vec<Row>,
    skipped: usize,
}

struct Entry {
    row: Row,
    source: PathBuf,
    file_id: Option<String>,
    shell: IShellItem2,
}

fn recycle_path(p: &Path) -> bool {
    let Some(path) = p.to_str() else { return false };
    let mut parts = path.split('\\');
    let (Some(volume), Some(bin), Some(user), Some(name), None) =
        (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    volume.len() == 2
        && volume.as_bytes()[0].is_ascii_alphabetic()
        && volume.ends_with(':')
        && bin.eq_ignore_ascii_case("$Recycle.Bin")
        && user.starts_with("S-1-")
        && user[2..].bytes().all(|c| c == b'-' || c.is_ascii_digit())
        && name.starts_with("$R")
        && !name.contains(['/', ':'])
}

fn read_entry(shell: IShellItem2) -> Result<Entry> {
    // The filesystem name is the internal $R... object, never the displayed file name.
    let source = PathBuf::from(take_string(unsafe { shell.GetDisplayName(SIGDN_FILESYSPATH)? })?);
    ensure!(recycle_path(&source), "非回收站对象");
    let from = take_string(unsafe { shell.GetString(&FROM)? })?;
    let name = take_string(unsafe { shell.GetString(&FILENAME)? })?;
    ensure!(
        !name.is_empty() && name != "." && name != ".." && !name.contains(['\\', '/', ':']),
        "文件名无效"
    );
    let stamp = unsafe { shell.GetFileTime(&DELETED)? };
    let ticks = ((stamp.dwHighDateTime as u64) << 32) | stamp.dwLowDateTime as u64;
    let deleted = (ticks / 10000) as i64 - 11_644_473_600_000;
    let metadata = fs::symlink_metadata(&source)?;
    let folder = metadata.is_dir();
    let bytes = unsafe { shell.GetUInt64(&SIZE).ok() }.or_else(|| (!folder).then_some(metadata.len()));
    let file_id = identity(&source).ok().map(|v| v.0);
    // Bind the opaque ID to this deletion, not merely the name or original location.
    let id = digest(&serde_json::to_vec(&(
        &source,
        &file_id,
        &from,
        &name,
        ticks,
        bytes,
        metadata.creation_time(),
        metadata.last_write_time(),
    ))?);
    let blocked = file_id.is_none();
    Ok(Entry { row: Row { id, name, from, deleted, bytes, folder, blocked }, source, file_id, shell })
}

fn enumerate(job: &Job, mut consume: impl FnMut(Entry)) -> Result<usize> {
    let mut skipped = 0;
    visit(|shell| {
        job.check()?;
        match read_entry(shell) {
            Ok(entry) => consume(entry),
            Err(_) => skipped += 1,
        }
        Ok(())
    })
    .context("无法读取 Windows 回收站，请检查磁盘连接后刷新")?;
    Ok(skipped)
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Restore,
    Delete,
}

impl Action {
    fn parse(r: &Request) -> Result<Self> {
        ensure!((1..=500).contains(&r.ids.len()), "请一次选择 1 至 500 项");
        let unique: HashSet<_> = r.ids.iter().collect();
        ensure!(
            unique.len() == r.ids.len()
                && r.ids.iter().all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
            "回收站选择无效，请刷新"
        );
        ensure!(r.path.is_empty() && r.paths.is_empty(), "不接受外部文件路径");
        match r.mode.as_str() {
            "restore" => Ok(Self::Restore),
            "delete" if r.flag => Ok(Self::Delete),
            _ => anyhow::bail!("请先确认回收站操作"),
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Restore => "从回收站恢复",
            Self::Delete => "从回收站永久删除",
        }
    }
}

fn apply_one(entry: Entry, mode: Action) -> Result<()> {
    let file_id = entry.file_id.as_ref().context("无法确认文件身份，请在系统回收站中处理")?;
    plain(&entry.source)?;
    ensure!(identity(&entry.source)?.0 == *file_id, "项目已变化，请刷新");
    let mut destination = None;
    let action = if mode == Action::Restore {
        let parent = Path::new(&entry.row.from);
        let target = parent.join(&entry.row.name);
        ensure!(
            one_drive(&target, &entry.source)
                && !target.components().any(|part| part.as_os_str().eq_ignore_ascii_case("$Recycle.Bin")),
            "原位置不属于当前本地磁盘，请在系统回收站中处理"
        );
        plain(&target)?;
        ensure!(!target.try_exists()?, "原位置已有同名项目，已跳过，未覆盖");
        if !parent.try_exists()? {
            fs::create_dir_all(parent).context("无法重建原目录")?;
        }
        let folder = shell_path(parent)?;
        // Should a new file appear after the check, never authorize overwriting it.
        let action = operation(FOF_RENAMEONCOLLISION)?;
        unsafe {
            action.MoveItem(&entry.shell, &folder, PCWSTR(wide(&entry.row.name).as_ptr()), None)?;
        }
        destination = Some(target);
        action
    } else {
        let action = operation(FILEOPERATION_FLAGS(0))?;
        unsafe {
            action.DeleteItem(&entry.shell, None)?;
        }
        action
    };
    finish(action)?;
    ensure!(!entry.source.try_exists()?, "项目仍在回收站，可能正在使用");
    if let Some(target) = destination {
        ensure!(identity(&target).is_ok_and(|v| v.0 == *file_id), "已移出回收站，请在原目录核对文件名和内容");
    }
    Ok(())
}

#[derive(Serialize, Default)]
struct Report {
    succeeded: Vec<String>,
    issues: Vec<Issue>,
    stopped: bool,
}

#[derive(Serialize)]
struct Issue {
    id: String,
    message: String,
}

fn process(ids: &[String], mode: Action, job: &Job, mut apply: impl FnMut(&str) -> Result<()>) -> Report {
    let mut report = Report::default();
    for (i, id) in ids.iter().enumerate() {
        if job.canceled() {
            report.stopped = true;
            break;
        }
        job.report(mode.title(), format!("正在处理第 {} 项", i + 1), i as u64, ids.len() as u64);
        match apply(id) {
            Ok(()) => report.succeeded.push(id.clone()),
            Err(e) => report.issues.push(Issue { id: id.clone(), message: e.to_string() }),
        }
    }
    report
}

fn apply_native(ids: &[String], mode: Action, job: &Job) -> Result<Report> {
    sta(|| {
        let wanted: HashSet<&str> = ids.iter().map(String::as_str).collect();
        let mut entries = HashMap::new();
        // Resolve only against freshly enumerated Shell objects. Never accept a path,
        // recycle-bin filename or COM handle supplied by the webview as a target.
        enumerate(job, |entry| {
            if wanted.contains(entry.row.id.as_str()) {
                entries.insert(entry.row.id.clone(), entry);
            }
        })?;
        Ok(process(ids, mode, job, |id| {
            let entry = entries.remove(id).context("项目已变化或已在其他窗口处理，请刷新")?;
            apply_one(entry, mode)
        }))
    })
}

#[derive(Default)]
pub struct Desk {
    #[cfg(any(test, feature = "lab"))]
    fixtures: std::sync::Mutex<Option<Vec<Row>>>,
}

impl Desk {
    pub fn handle(&self, sys: &System, db: &Db, r: &Request, job: &Job) -> Result<Value> {
        if r.op == "recycleList" {
            #[cfg(any(test, feature = "lab"))]
            if sys.is_lab() {
                let mut fixtures = self.fixtures.lock().unwrap();
                #[cfg(all(feature = "lab", debug_assertions))]
                if r.mode == "samples" {
                    let count: usize = r.extra.parse()?;
                    ensure!(count <= 5000, "too many test items");
                    let now = crate::platform::now();
                    *fixtures = Some(
                        (1..=count)
                            .map(|i| Row {
                                id: digest(format!("bin-sample-{i}").as_bytes()),
                                name: format!("测试文件 {i}.txt"),
                                from: format!(r"D:\{}", "长路径".repeat(64)),
                                bytes: Some(27340),
                                folder: false,
                                blocked: false,
                                deleted: now - i as i64 * 1000,
                            })
                            .collect(),
                    );
                }
                return Ok(json!(Listing {
                    items: fixtures.get_or_insert_with(samples).clone(),
                    skipped: 0
                }));
            }
            ensure!(!sys.is_lab(), "测试环境不读取系统回收站");
            return sta(|| {
                let mut list = Listing::default();
                list.skipped = enumerate(job, |e| list.items.push(e.row))?;
                Ok(json!(list))
            });
        }
        ensure!(r.op == "recycleApply", "未知回收站操作");
        let mode = Action::parse(r)?;
        let report = if sys.is_lab() {
            #[cfg(any(test, feature = "lab"))]
            {
                let mut guard = self.fixtures.lock().unwrap();
                let list = guard.get_or_insert_with(samples);
                process(&r.ids, mode, job, |id| {
                    let i =
                        list.iter().position(|row| row.id == id).context("项目已在其他窗口处理，请刷新")?;
                    ensure!(
                        !(mode == Action::Restore && list[i].name == "同名文档.txt"),
                        "原位置已有同名项目，已跳过，未覆盖"
                    );
                    list.remove(i);
                    Ok(())
                })
            }
            #[cfg(not(any(test, feature = "lab")))]
            anyhow::bail!("隔离环境禁止操作系统回收站")
        } else {
            apply_native(&r.ids, mode, job)?
        };
        let done = report.succeeded.len();
        let _ = db.log(
            "recycle",
            mode.title(),
            &format!("已完成 {done} 项，未完成 {} 项", r.ids.len() - done),
            "",
            if done == r.ids.len() { "info" } else { "warn" },
        );
        Ok(json!(report))
    }
}

#[cfg(any(test, feature = "lab"))]
fn samples() -> Vec<Row> {
    [
        ("项目草稿.docx", r"C:\Users\示例\Documents", 27340, false),
        ("旧素材", r"F:\工作区\设计", 35712690, true),
        ("同名文档.txt", r"D:\资料", 2048, false),
        ("封面.png", r"D:\作品集\冬季", 825221, false),
        ("封面.png", r"F:\工作区\设计", 39258, false),
        ("空白记录.txt", r"C:\Users\示例\Desktop", 0, false),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, from, bytes, folder))| Row {
        id: digest(format!("{name}/{from}").as_bytes()),
        name: name.into(),
        from: from.into(),
        bytes: Some(bytes),
        folder,
        blocked: false,
        deleted: crate::platform::now() - ((i + 1) * 3795000) as i64,
    })
    .collect()
}

#[cfg(test)]
mod tests;
