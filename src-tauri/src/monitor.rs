//! A portable installation journal. The watched roots and coverage limits
//! travel with each trace. Concurrent events are observations, not ownership.
use crate::{
    db::Db,
    inventory::{self, App, Launch, UNINSTALL_ROOTS},
    platform::*,
};
use anyhow::{Result, ensure};
use notify::{
    EventKind, RecommendedWatcher, RecursiveMode, Watcher,
    event::{ModifyKind, RenameMode},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Diagnostics::ToolHelp::*,
        Registry::{
            HKEY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME, REG_NOTIFY_THREAD_AGNOSTIC,
            RegNotifyChangeKeyValue,
        },
        Threading::{CreateEventW, GetProcessId, WaitForSingleObject},
    },
};
use winreg::{
    RegKey,
    enums::{KEY_NOTIFY, KEY_READ},
};

const LIMIT: usize = 30000;
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Change {
    pub path: String,
    pub kind: String,
    pub op: String,
    pub time: i64,
    pub app: String,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Segment {
    pub phase: String,
    pub start: i64,
    pub end: i64,
    pub total: usize,
    pub installer: String,
    pub pid: u32,
    pub exit: Option<u32>,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Trace {
    pub proof: Vec<appzero_trace::Evidence>,
    pub proof_total: usize,
    pub proof_active: bool,
    pub proof_paused: bool,
    pub trial: bool,
    pub phase: String,
    pub trial_name: String,
    pub decision: String,
    pub decided_at: i64,
    pub id: String,
    pub title: String,
    pub start: i64,
    pub end: i64,
    pub roots: Vec<String>,
    pub warnings: Vec<String>,
    pub changes: Vec<Change>,
    pub total: usize,
    pub apps: Vec<App>,
    pub installer: String,
    pub pid: u32,
    pub processes: Vec<String>,
    pub finished: bool,
    pub auto_stop: bool,
    pub exit: Option<u32>,
    pub dropped: usize,
    pub primary: String,
    pub segments: Vec<Segment>,
    pub append: bool,
    pub updates: Vec<String>,
    pub interrupted: bool,
    #[serde(skip_deserializing)]
    pub stale: Vec<String>,
}
impl Trace {
    pub fn choose_trial_app(&mut self, sys: &System, app: &App, after: &[App]) -> Result<()> {
        ensure!(
            self.trial && !self.interrupted && self.decision.is_empty() && self.primary.is_empty(),
            "此试用的目标已确定或记录已结束"
        );
        ensure!(
            !self.updates.contains(&app.stable())
                && !self.stale.contains(&app.id)
                && !app.protected()
                && after.iter().any(|a| a.stable() == app.stable() && a.fingerprint() == app.fingerprint()),
            "仅可确认本次新增且仍匹配的软件"
        );
        self.primary = app.id.clone();
        self.title = format!("试用 · {}", app.name);
        associate(sys, self, after);
        for e in &mut self.changes {
            if e.app != self.primary {
                e.app.clear()
            }
        }
        Ok(())
    }
    pub fn brief(&self, limit: usize) -> Self {
        Self {
            proof: self.proof[self.proof.len().saturating_sub(limit)..].to_vec(),
            proof_total: self.proof_total,
            proof_active: self.proof_active,
            proof_paused: self.proof_paused,
            trial: self.trial,
            phase: self.phase.clone(),
            trial_name: self.trial_name.clone(),
            decision: self.decision.clone(),
            decided_at: self.decided_at,
            id: self.id.clone(),
            title: self.title.clone(),
            start: self.start,
            end: self.end,
            roots: self.roots.clone(),
            warnings: self.warnings.clone(),
            changes: self.changes[self.changes.len().saturating_sub(limit)..].to_vec(),
            total: self.total,
            apps: self.apps.clone(),
            installer: self.installer.clone(),
            pid: self.pid,
            processes: self.processes.clone(),
            finished: self.finished,
            auto_stop: self.auto_stop,
            exit: self.exit,
            dropped: self.dropped,
            primary: self.primary.clone(),
            segments: self.segments.clone(),
            append: self.append,
            updates: self.updates.clone(),
            interrupted: self.interrupted,
            stale: self.stale.clone(),
        }
    }
    fn segment(&self) -> Segment {
        Segment {
            phase: self.phase.clone(),
            start: self.start,
            end: self.end,
            installer: self.installer.clone(),
            total: self.total,
            pid: self.pid,
            exit: self.exit,
        }
    }
    fn join_trace(&mut self, mut prior: Trace, after: &[App]) {
        if prior.segments.is_empty() {
            prior.segments.push(prior.segment())
        }
        prior.segments.append(&mut self.segments);
        self.segments = prior.segments;
        self.id = prior.id;
        self.title = prior.title;
        self.primary = prior.primary;
        if prior.trial {
            self.trial = true;
            self.trial_name = prior.trial_name;
        }
        self.start = prior.start;
        self.updates.retain(|stable| !prior.apps.iter().any(|a| a.stable() == *stable));
        self.updates.extend(prior.updates);
        for a in prior.apps {
            let latest =
                after.iter().find(|x| x.stable() == a.stable()).cloned().unwrap_or_else(|| a.clone());
            if a.id == self.primary {
                self.primary = latest.id.clone()
            }
            if !self.apps.iter().any(|x| x.stable() == a.stable()) {
                self.apps.push(latest)
            }
        }
        for root in prior.roots {
            if !self.roots.contains(&root) {
                self.roots.push(root)
            }
        }
        for warning in prior.warnings {
            self.warn(warning)
        }
        prior.proof.append(&mut self.proof);
        if prior.proof.len() > appzero_trace::LIMIT {
            self.warn("追加后的增强记录已达到 12000 条上限，超出的部分未保存。".into())
        }
        prior.proof.truncate(appzero_trace::LIMIT);
        self.proof = prior.proof;
        self.proof_total = self.proof.len();
        prior.processes.append(&mut self.processes);
        prior.processes.truncate(1024);
        self.processes = prior.processes;
        prior.changes.append(&mut self.changes);
        self.dropped += prior.dropped + prior.changes.len().saturating_sub(LIMIT);
        prior.changes.truncate(LIMIT);
        self.total = prior.changes.len();
        self.changes = prior.changes;
    }
    fn add(&mut self, kind: &str, op: &str, path: String) {
        if self.changes.len() >= LIMIT {
            self.dropped += 1;
            return;
        }
        let t = now();
        if let Some(last) = self.changes.last_mut()
            && last.path == path
            && last.kind == kind
            && t - last.time < 750
            && (op == last.op || (kind == "file" && op == "modify" && last.op == "create"))
        {
            last.time = t;
            return;
        }
        self.total += 1;
        self.changes.push(Change { kind: kind.into(), op: op.into(), path, time: t, app: String::new() });
    }
    pub(crate) fn warn(&mut self, text: String) {
        if self.warnings.len() < 20 && !self.warnings.contains(&text) {
            self.warnings.push(text)
        }
    }
}

// Keep notifications limited to the integration branches. Software-wide
// subscriptions also fire on unrelated system traffic. Those branches retain
// the lower frequency comparison. Each registration owns a fresh key handle
// and exactly one outstanding asynchronous notification at a time.
struct KeySignal {
    key: RegKey,
    event: OwnedHandle,
}
impl KeySignal {
    fn new(sys: &System, path: &str) -> Result<Self> {
        let key = sys.reg(path, KEY_NOTIFY)?;
        // The unnamed auto-reset event is owned here until after the key closes.
        let event = unsafe { OwnedHandle::from_raw_handle(CreateEventW(None, false, false, None)?.0) };
        let signal = Self { key, event };
        signal.arm()?;
        Ok(signal)
    }
    fn arm(&self) -> Result<()> {
        let filter = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_THREAD_AGNOSTIC;
        unsafe {
            RegNotifyChangeKeyValue(
                HKEY(self.key.raw_handle()),
                true,
                filter,
                Some(HANDLE(self.event.as_raw_handle())),
                true,
            )
            .ok()?
        };
        Ok(())
    }
    fn consume(&self) -> Result<bool> {
        match unsafe { WaitForSingleObject(HANDLE(self.event.as_raw_handle()), 0) } {
            WAIT_TIMEOUT => Ok(false),
            WAIT_OBJECT_0 => {
                self.arm()?;
                Ok(true)
            }
            _ => anyhow::bail!("注册表通知不可用"),
        }
    }
}
fn integration_branches() -> Vec<(String, u8)> {
    let mut dirs = vec![];
    for base in UNINSTALL_ROOTS {
        dirs.push((base.to_owned(), 2));
        let root = base.trim_end_matches("Uninstall");
        for branch in ["Run", "RunOnce", "App Paths"] {
            dirs.push((format!("{root}{branch}"), 1))
        }
    }
    dirs
}
struct RegJournal {
    signals: Vec<(String, Option<KeySignal>)>,
    integrations: RegState,
    general: RegState,
}
impl RegJournal {
    fn new(sys: &System) -> Self {
        let signals = integration_branches()
            .into_iter()
            .map(|(path, _)| {
                let event = KeySignal::new(sys, &path).ok();
                (path, event)
            })
            .collect();
        Self { signals, integrations: registry_state(sys, true), general: registry_state(sys, false) }
    }
    fn poll(&mut self, sys: &System, trace: &Mutex<Trace>, periodic: bool) {
        let mut changed = false;
        for (path, signal) in &mut self.signals {
            if let Some(watch) = signal {
                match watch.consume() {
                    Ok(notified) => changed |= notified,
                    Err(_) => {
                        *signal = None;
                        changed = true
                    }
                }
            }
            if periodic && signal.is_none() {
                *signal = KeySignal::new(sys, path).ok()
            }
        }
        if changed || periodic {
            let next = registry_state(sys, true);
            delta(&self.integrations, &next, &mut trace.lock().unwrap());
            self.integrations = next;
        }
        if periodic {
            let next = registry_state(sys, false);
            delta(&self.general, &next, &mut trace.lock().unwrap());
            self.general = next;
        }
    }
}
#[derive(Default)]
struct RegState {
    keys: HashMap<String, u64>,
    values: HashMap<(String, String), String>,
    partial: HashSet<String>,
    unreadable: HashSet<String>,
    truncated: bool,
}
impl RegState {
    // A lost read permission or a coverage limit cannot prove removal.
    fn covers(&self, path: &str) -> bool {
        if self.truncated {
            return false;
        }
        let mut current = path;
        loop {
            if self.unreadable.contains(current) {
                return false;
            }
            let Some((parent, _)) = current.rsplit_once('\\') else { return true };
            current = parent;
        }
    }
}
fn registry_state(sys: &System, integrations: bool) -> RegState {
    let mut state = RegState::default();
    let map = &mut state.keys;
    let mut dirs = if integrations {
        integration_branches()
    } else {
        vec![
            (r"HKCU\SOFTWARE".to_string(), 3u8),
            (r"HKLM\SOFTWARE".to_string(), 3u8),
            (r"HKLM\SOFTWARE\WOW6432Node".to_string(), 3u8),
            (r"HKLM\SYSTEM\CurrentControlSet\Services".to_string(), 1u8),
        ]
    };
    while let Some((path, depth)) = dirs.pop() {
        if map.len() >= 25000 {
            state.truncated = true;
            break;
        }
        let k = match sys.reg(&path, KEY_READ) {
            Ok(k) => k,
            Err(e) => {
                if !e
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|io| io.kind() == std::io::ErrorKind::NotFound)
                {
                    state.unreadable.insert(path);
                }
                continue;
            }
        };
        if let Ok(info) = k.query_info() {
            let t = info.last_write_time;
            let stamp = ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
            map.insert(path.clone(), stamp);
            // Observe individual value changes on documented integration branches.
            // Retain no command lines or value data in the trace.
            let parent = path.rsplit_once('\\').map(|v| v.0).unwrap_or("");
            if UNINSTALL_ROOTS.contains(&parent)
                || parent.ends_with(r"\App Paths")
                || path.ends_with(r"\CurrentVersion\Run")
                || path.ends_with(r"\CurrentVersion\RunOnce")
            {
                if info.max_value_len <= 65536 && info.values <= 256 && state.values.len() < 45000 {
                    for entry in k.enum_values() {
                        let Ok((name, v)) = entry else {
                            state.partial.insert(path.clone());
                            continue;
                        };
                        state
                            .values
                            .insert((path.clone(), name), format!("{}:{}", v.vtype as u32, digest(&v.bytes)));
                    }
                } else {
                    state.partial.insert(path.clone());
                }
            }
        } else {
            state.unreadable.insert(path.clone());
        }
        if depth > 0 {
            for (n, entry) in k.enum_keys().enumerate() {
                if n >= 4000 {
                    state.unreadable.insert(path.clone());
                    break;
                }
                let Ok(child) = entry else {
                    state.unreadable.insert(path.clone());
                    continue;
                };
                if !integrations
                    && [
                        "microsoft",
                        "wow6432node",
                        "classes",
                        "policies",
                        "clients",
                        "mozilla plugins",
                        "registeredapplications",
                    ]
                    .contains(&child.to_lowercase().as_str())
                {
                    continue;
                }
                dirs.push((format!(r"{path}\{child}"), depth - 1))
            }
        }
    }
    state
}
fn delta(before: &RegState, after: &RegState, trace: &mut Trace) {
    let old = &before.keys;
    let new = &after.keys;
    if !before.partial.is_empty() || !after.partial.is_empty() {
        trace.warn("部分注册表值过大或不可读，值变化可能不完整".into())
    }
    let location = |(k, n): &(String, String)| format!(r"{k}\@{}", if n.is_empty() { "（默认）" } else { n });
    for (key, hash) in &after.values {
        let op = match before.values.get(key) {
            None if before.covers(&key.0) && !before.partial.contains(&key.0) => "create",
            Some(h) if h != hash => "modify",
            _ => continue,
        };
        trace.add("value", op, location(key));
    }
    for key in before.values.keys() {
        if !after.values.contains_key(key) && !after.partial.contains(&key.0) && after.covers(&key.0) {
            trace.add("value", "remove", location(key))
        }
    }
    for (path, stamp) in new {
        match old.get(path) {
            None if before.covers(path) => trace.add("registry", "create", path.clone()),
            Some(was) if was != stamp => trace.add("registry", "modify", path.clone()),
            _ => {}
        }
    }
    for path in old.keys() {
        if !new.contains_key(path) && after.covers(path) {
            trace.add("registry", "remove", path.clone())
        }
    }
    if !after.unreadable.is_empty() {
        trace.warn("部分注册表分支不可读或数量过多，已跳过未核实的删除记录".into())
    }
    if after.truncated {
        trace.warn("注册表快照达到上限，部分分支未包含".into())
    }
}
pub(crate) fn descendants(known: &mut HashSet<u32>, trace: &mut Trace) -> usize {
    unsafe {
        let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return 1 };
        let mut entry =
            PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut catalog = Vec::new();
        if Process32FirstW(h, &mut entry).is_ok() {
            loop {
                catalog.push((entry.th32ProcessID, entry.th32ParentProcessID, unwide(&entry.szExeFile)));
                if Process32NextW(h, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(h);
        for _ in 0..8 {
            let mut changed = false;
            for (pid, parent, name) in &catalog {
                if known.contains(parent) && known.insert(*pid) {
                    changed = true;
                    if trace.processes.len() < 512 {
                        trace.processes.push(format!("{name} · {pid}"));
                        trace.add("process", "create", name.clone())
                    }
                }
            }
            if !changed {
                break;
            }
        }
        catalog.iter().filter(|(pid, _, _)| known.contains(pid)).count()
    }
}

/// Attribute by registered roots and unambiguous settings evidence, never
/// by time proximity. Indexing once also bounds the work on a large trace.
fn associate(sys: &System, trace: &mut Trace, after: &[App]) {
    let mut map: HashMap<String, Option<String>> = HashMap::new();
    let mut record = |root: &str, a: &App| {
        if root.is_empty() {
            return;
        }
        map.entry(key(root))
            .and_modify(|old| {
                if old.as_deref() != Some(&a.id) {
                    *old = None
                }
            })
            .or_insert(Some(a.id.clone()));
    };
    let tracked = trace.apps.iter().map(|a| a.id.clone()).collect::<HashSet<_>>();
    for a in after.iter().chain(trace.apps.iter()) {
        if !a.location.is_empty() && Path::new(&a.location).components().count() >= 3 {
            record(&a.location, a)
        }
        record(&a.registry, a);
        if a.kind == "store" && !a.family.is_empty() {
            record(&text(sys.local.join("Packages").join(&a.family)), a)
        }
    }
    for a in &trace.apps {
        if a.kind != "desktop"
            || !crate::scan::useful(&a.name)
            || crate::scan::family_dependency(a, after).is_some()
        {
            continue;
        }
        let dirs = [sys.local.join(&a.name), sys.roaming.join(&a.name), sys.shared.join(&a.name)];
        if dirs.iter().any(|p| crate::scan::has_settings(p)) {
            for p in dirs.iter().filter(|p| crate::scan::has_settings(p)) {
                if crate::scan::path_dependency(a, p, after).is_none() {
                    record(&text(p), a)
                }
            }
            for prefix in [
                r"HKCU\SOFTWARE",
                r"HKLM\SOFTWARE",
                r"HKLM\SOFTWARE\WOW6432Node",
                r"HKCU\SOFTWARE\WOW6432Node",
            ] {
                record(&format!(r"{}\{}", prefix, a.name), a)
            }
        }
    }
    for entry in &mut trace.changes {
        entry.app.clear();
        if !matches!(entry.kind.as_str(), "file" | "registry" | "value") {
            continue;
        }
        let path = key(&entry.path);
        let mut p = &path[..];
        loop {
            if let Some(owner) = map.get(p) {
                if let Some(id) = owner
                    && tracked.contains(id)
                {
                    entry.app = id.clone()
                }
                break;
            }
            let Some(i) = p.rfind('\\') else { break };
            p = &p[..i];
        }
    }
}

// Only observations are checkpointed. Without a completed post-install inventory
// we never infer which application owns files, offer rollback or resume the installer.
fn checkpoint(db: &Db, shared: &Mutex<Trace>) {
    let mut trace = shared.lock().unwrap().clone();
    trace.end = now();
    if db.save("trace_draft", &trace.id, &trace).is_err() {
        shared.lock().unwrap().warn("跟踪草稿暂时无法保存，请在退出前手动结束跟踪".into())
    }
}
pub fn recover_interrupted(db: &Db) -> Result<usize> {
    let drafts = db.all::<Trace>("trace_draft", 16)?;
    let count = drafts.len();
    for mut draft in drafts {
        draft.interrupted = true;
        draft.proof_active = false;
        draft.proof_paused = false;
        draft.finished = false;
        draft.auto_stop = false;
        draft.apps.clear();
        draft.updates.clear();
        draft.primary.clear();
        for e in &mut draft.changes {
            e.app.clear()
        }
        draft.title = format!("中断记录 · {}", draft.title);
        draft.segments = vec![draft.segment()];
        draft.warnings.insert(
            0,
            "跟踪意外中断。仅保留最近一次自动保存的事件，未执行安装后比对，不能据此撤销操作。".into(),
        );
        db.save_trace(&draft, false, Some(&draft.id))?;
        let _ = db.log(
            "monitor",
            "找回中断的安装跟踪",
            &format!("{} 条事件，未关联到软件", draft.total),
            &draft.id,
            "warn",
        );
    }
    Ok(count)
}

pub struct Monitor {
    state: Arc<Mutex<Trace>>,
    before: Vec<App>,
    store_available: bool,
    worker: Option<JoinHandle<()>>,
    stop: mpsc::Sender<()>,
    previous: Option<Trace>,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}
impl Monitor {
    #[cfg(any(test, feature = "lab"))]
    pub fn start(sys: &System, db: &Db, installer: &str, extra: &[String], auto_stop: bool) -> Result<Self> {
        Self::begin(sys, db, installer, extra, auto_stop, false)
    }
    pub fn begin(
        sys: &System,
        db: &Db,
        installer: &str,
        extra: &[String],
        auto_stop: bool,
        enhanced: bool,
    ) -> Result<Self> {
        ensure!(!enhanced || !installer.is_empty(), "进程归属需要选择安装包");
        let mut before = inventory::desktop(sys)?;
        let store_available = if let Ok(store) = inventory::store(sys) {
            before.extend(store);
            true
        } else {
            false
        };
        let mut registry = RegJournal::new(sys);
        let mut session = Trace {
            id: uid(),
            start: now(),
            title: "安装跟踪".into(),
            installer: installer.into(),
            auto_stop,
            ..Default::default()
        };
        if !store_available {
            session.warn("未能取得商店应用的安装前清单，已跳过对比".into())
        }
        let mut roots = vec![sys.local.clone(), sys.roaming.clone(), sys.shared.clone()];
        roots.extend(sys.desktops());
        roots.extend(sys.programs.clone());
        roots.extend(extra.iter().map(PathBuf::from));
        roots.sort_by_key(|r| r.components().count());
        let initial = Arc::new(Mutex::new(Trace::default()));
        let writes = initial.clone();
        let data = sys.data.clone();
        let mut watcher: RecommendedWatcher =
            notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
                let Ok(mut trace) = writes.lock() else { return };
                let Ok(e) = event else {
                    trace.warn("文件系统报告事件丢失或目录不可读".into());
                    return;
                };
                if e.need_rescan() {
                    trace.warn("目录变化过快，可能缺失部分事件".into())
                }
                let action = match e.kind {
                    EventKind::Create(_) => "create",
                    EventKind::Remove(_) => "remove",
                    EventKind::Modify(ModifyKind::Name(RenameMode::To)) => "rename",
                    EventKind::Modify(ModifyKind::Name(RenameMode::From)) => "remove",
                    EventKind::Modify(_) => "modify",
                    _ => return,
                };
                for p in e.paths {
                    if within(&p, &data)
                        || key(&p).contains(r"\cn.appzero.desktop\")
                        || key(&p).contains(r"\.appzero-vault\")
                    {
                        continue;
                    }
                    trace.add("file", action, text(p));
                }
            })?;
        for p in roots {
            if session.roots.iter().any(|a| within(&p, a)) {
                continue;
            }
            if !p.is_dir() || plain(&p).is_err() {
                session.warn(format!("目录不可访问 · {}", text(p)));
                continue;
            }
            if watcher.watch(&p, RecursiveMode::Recursive).is_ok() {
                session.roots.push(text(p))
            } else {
                session.warn(format!("未能监听 · {}", text(p)))
            }
        }
        ensure!(!session.roots.is_empty(), "没有可监控的目录");
        let (exit_tx, exit_rx) = mpsc::channel::<u32>();
        let mut pids = HashSet::new();
        let spec = if installer.is_empty() {
            None
        } else {
            #[cfg(not(feature = "lab"))]
            ensure!(!sys.is_lab(), "测试模式不运行真实安装包");
            let target = Path::new(installer);
            plain(target)?;
            ensure!(target.is_file() && !within(target, &sys.windows), "需要可访问的本地安装包");
            let ext = target.extension().unwrap_or_default().to_string_lossy().to_lowercase();
            ensure!(matches!(ext.as_str(), "exe" | "msi"), "仅支持 EXE 或 MSI 安装包");
            session.title = target.file_name().unwrap().to_string_lossy().into_owned();
            Some(if ext == "msi" {
                Launch {
                    program: sys.windows.join("System32\\msiexec.exe"),
                    args: format!(r#"/i "{installer}""#),
                }
            } else {
                inventory::launch_spec(
                    sys,
                    &App {
                        kind: "desktop".into(),
                        command: format!(r#""{installer}""#),
                        ..Default::default()
                    },
                )?
            })
        };
        let mut observer = if enhanced { Some(crate::companion::Observer::connect(sys, db)?) } else { None };
        session.proof_active = enhanced;
        *initial.lock().unwrap() = session;
        if let Some(s) = spec {
            #[cfg(feature = "lab")]
            let (s, _guard) = crate::fixtures::setup_spec(sys, &s)?;
            let handle = inventory::start(&s, None)?;
            let pid = unsafe { GetProcessId(handle) };
            let raw = handle.0 as usize;
            {
                let mut tr = initial.lock().unwrap();
                tr.pid = pid;
                if let Some(device) = observer.as_mut()
                    && let Err(e) = device.attach(pid, handle)
                {
                    tr.proof_active = false;
                    tr.warn(format!("安装器已启动，但增强跟踪未能关联 · {e}。普通跟踪继续"));
                    observer = None;
                }
                tr.processes.push(format!("{} · {pid}", s.program.file_name().unwrap().to_string_lossy()));
            }
            pids.insert(pid);
            thread::spawn(move || {
                let h = windows::Win32::Foundation::HANDLE(raw as _);
                if let Ok(code) = inventory::wait(h) {
                    let _ = exit_tx.send(code);
                }
            });
        }
        let (stop, stop_rx) = mpsc::channel();
        let shared = initial.clone();
        let system = sys.clone();
        let journal = db.clone();
        let worker = thread::spawn(move || {
            let mut last = Instant::now();
            let mut checked_processes: Option<Instant> = None;
            let mut quiet = None;
            let mut saved = None;
            loop {
                let finished = !matches!(
                    stop_rx.recv_timeout(Duration::from_millis(150)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                );
                if !pids.is_empty()
                    && (finished
                        || checked_processes.is_none_or(|t| t.elapsed() >= Duration::from_millis(400)))
                {
                    checked_processes = Some(Instant::now());
                    let mut trace = shared.lock().unwrap();
                    if let Ok(exit) = exit_rx.try_recv() {
                        trace.exit = Some(exit)
                    }
                    if trace.exit.is_some() && descendants(&mut pids, &mut trace) == 0 {
                        let began = quiet.get_or_insert_with(Instant::now);
                        trace.finished = began.elapsed().as_secs() >= 3;
                    } else {
                        if trace.exit.is_none() {
                            descendants(&mut pids, &mut trace);
                        }
                        quiet = None;
                    }
                }
                if let Some(device) = observer.as_mut() {
                    let result = device.drive(&shared, finished);
                    let mut current = shared.lock().unwrap();
                    if let Err(e) = result {
                        current.warn(format!("增强记录不完整 · {e}。普通跟踪仍然独立记录"));
                        current.proof_active = false
                    }
                    if !current.proof_active {
                        observer = None
                    }
                }
                let periodic = last.elapsed().as_secs() >= 2 || finished;
                registry.poll(&system, &shared, periodic);
                if periodic {
                    last = Instant::now()
                }
                if finished || saved.is_none_or(|t: Instant| t.elapsed().as_secs() >= 5) {
                    checkpoint(&journal, &shared);
                    saved = Some(Instant::now())
                }
                if finished {
                    break;
                }
            }
            drop(watcher);
        });
        Ok(Self { state: initial, before, store_available, worker: Some(worker), stop, previous: None })
    }
    pub fn trial(&self, db: &Db, phase: &str, name: &str) {
        {
            let mut state = self.state.lock().unwrap();
            state.trial = true;
            state.phase = phase.to_owned();
            state.trial_name = name.to_owned();
            state.title = format!("试用 · {name}");
        }
        checkpoint(db, &self.state);
    }
    pub fn appending(mut self, trace: Trace) -> Self {
        {
            let mut state = self.state.lock().unwrap();
            state.append = true;
            state.title = trace.title.clone()
        }
        self.previous = Some(trace);
        self
    }
    pub fn pause_proof(&self, paused: bool) -> Result<Trace> {
        let mut t = self.state.lock().unwrap();
        ensure!(t.proof_active, "增强跟踪当前不可用");
        if t.proof_paused != paused {
            t.proof_paused = paused;
            let detail = if paused {
                "已暂停增强采集，后续进程归属有缺口，普通跟踪继续"
            } else {
                "已继续增强采集，暂停期间不补录"
            };
            t.warn(format!("{} · {detail}", chrono::Local::now().format("%m-%d %H:%M:%S")));
        }
        Ok(t.brief(180))
    }
    pub fn status(&self) -> Trace {
        self.state.lock().unwrap().brief(180)
    }
    pub fn end(mut self, sys: &System, db: &Db) -> Result<Trace> {
        let _ = self.stop.send(());
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| anyhow::anyhow!("跟踪线程异常"))?
        }
        let mut trace = self.state.lock().unwrap().clone();
        let draft_id = trace.id.clone();
        trace.end = now();
        trace.proof_active = false;
        trace.proof_paused = false;
        trace.segments.push(trace.segment());
        let mut after = inventory::desktop(sys)?;
        let store = if self.store_available {
            match inventory::store(sys) {
                Ok(v) => Some(v),
                Err(_) => {
                    trace.warn("未能取得安装后的商店清单".into());
                    None
                }
            }
        } else {
            None
        };
        if let Some(v) = &store {
            after.extend_from_slice(v)
        }
        trace.apps = after
            .iter()
            .filter(|app| {
                !app.protected()
                    && !self.before.iter().any(|a| a.id == app.id && a.fingerprint() == app.fingerprint())
            })
            .cloned()
            .collect();
        trace.updates = trace
            .apps
            .iter()
            .filter(|a| self.before.iter().any(|b| b.stable() == a.stable()))
            .map(App::stable)
            .collect();
        if !trace.trial && trace.apps.len() == 1 {
            trace.primary = trace.apps[0].id.clone();
            if trace.installer.is_empty() {
                trace.title = trace.apps[0].name.clone()
            }
        }
        if let Some(prior) = self.previous.take() {
            trace.join_trace(prior, &after)
        }
        associate(sys, &mut trace, &after);
        if trace.trial {
            // A simultaneous update is evidence of a change, never authority to roll that app back.
            for e in &mut trace.changes {
                if e.app != trace.primary {
                    e.app.clear()
                }
            }
        }
        if trace.dropped > 0 {
            trace.warn(format!("达到记录上限，{} 条未保留", trace.dropped))
        }
        after.retain(|a| a.kind == "desktop");
        if db.sync("desktop", &mut after).is_err() {
            trace.warn("桌面软件清单同步失败，请刷新".into())
        }
        if let Some(mut entries) = store
            && db.sync("store", &mut entries).is_err()
        {
            trace.warn("商店软件清单同步失败，请刷新".into())
        }
        db.save_trace(&trace, true, Some(&draft_id))?;
        db.log(
            "monitor",
            &format!("{} · {}", if trace.append { "已追加跟踪" } else { "跟踪完成" }, trace.title),
            &format!(
                "{} 条变化 · {} 款关联软件 · {} 次跟踪",
                trace.total,
                trace.apps.len(),
                trace.segments.len()
            ),
            &trace.id,
            "ok",
        )?;
        Ok(trace)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn notifications_capture_short_lived_value_and_rearm() -> Result<()> {
        let f = Fixture::new()?;
        let path = f.register("Brief Note", "missing")?;
        let key = f.reg(&path)?;
        let mut journal = RegJournal::new(&f.sys);
        let trace = Mutex::new(Trace::default());
        let start = Instant::now();
        for op in ["create", "modify", "remove"] {
            if op == "remove" {
                key.delete_value("ShortLived")?
            } else {
                key.set_value("ShortLived", &format!("unrecorded-{op}"))?
            }
            for _ in 0..50 {
                // No periodic snapshot. Each change must trigger an OS event.
                journal.poll(&f.sys, &trace, false);
                if trace
                    .lock()
                    .unwrap()
                    .changes
                    .iter()
                    .any(|v| v.kind == "value" && v.path.ends_with(r"\@ShortLived") && v.op == op)
                {
                    break;
                }
                thread::sleep(Duration::from_millis(10));
            }
            let output = trace.lock().unwrap();
            assert!(
                output
                    .changes
                    .iter()
                    .any(|v| v.kind == "value" && v.path.ends_with(r"\@ShortLived") && v.op == op),
                "missing {op}"
            );
            assert!(!serde_json::to_string(&*output)?.contains("unrecorded-"));
        }
        eprintln!("three native registry notifications in {} ms", start.elapsed().as_millis());
        Ok(())
    }
    #[test]
    fn short_lived_registry_change_is_visible_before_regular_poll() -> Result<()> {
        let f = Fixture::new()?;
        let path = f.register("Momentary Editor", "missing")?;
        let db = Db::open(&f.sys)?;
        let m = Monitor::start(&f.sys, &db, "", &[], false)?;
        let reg = f.reg(&path)?;
        let start = Instant::now();
        for op in ["create", "modify", "remove"] {
            if op == "remove" {
                reg.delete_value("ExampleFlag")?
            } else {
                reg.set_value("ExampleFlag", &format!("private-payload-{op}"))?
            }
            let delivered = || {
                m.status()
                    .changes
                    .iter()
                    .any(|v| v.kind == "value" && v.path.ends_with(r"\@ExampleFlag") && v.op == op)
            };
            while start.elapsed() < Duration::from_millis(1800) && !delivered() {
                thread::sleep(Duration::from_millis(15))
            }
            assert!(delivered(), "monitor thread missed {op}");
        }
        eprintln!("three registry events in live journal in {} ms", start.elapsed().as_millis());
        let full = m.end(&f.sys, &db)?;
        let events = full
            .changes
            .iter()
            .filter(|v| v.path.ends_with(r"\@ExampleFlag"))
            .map(|v| v.op.as_str())
            .collect::<Vec<_>>();
        assert_eq!(events, vec!["create", "modify", "remove"]);
        assert!(!serde_json::to_string(&full)?.contains("private-payload"));
        Ok(())
    }
    #[test]
    fn unavailable_subtree_does_not_become_a_removal() {
        let mut before = RegState::default();
        let mut after = RegState::default();
        let branch = r"HKCU\SOFTWARE\Example";
        let child = format!(r"{branch}\Settings");
        before.keys.insert(child.clone(), 1);
        before.values.insert((child.clone(), "Flag".into()), "sample".into());
        before.keys.insert(format!("{branch}2"), 1);
        after.unreadable.insert(branch.into());
        let mut trace = Trace::default();
        delta(&before, &after, &mut trace);
        assert_eq!(trace.total, 1);
        assert_eq!(trace.changes[0].path, format!("{branch}2"));
        assert!(!trace.warnings.is_empty());
        after.truncated = true;
        delta(&before, &after, &mut trace);
        assert_eq!(trace.total, 1);
    }
    #[test]
    fn large_value_does_not_hide_other_keys_in_the_same_snapshot() -> Result<()> {
        let f = Fixture::new()?;
        let first = f.register("One Note", "missing")?;
        let other = f.register("Two Notes", "missing")?;
        f.reg(&first)?.set_value("LargeValue", &"A".repeat(40_000))?;
        let before = registry_state(&f.sys, true);
        assert!(before.partial.contains(&first));
        f.reg(&other)?.set_value("NewFlag", &1u32)?;
        let after = registry_state(&f.sys, true);
        let mut trace = Trace::default();
        delta(&before, &after, &mut trace);
        delta(&after, &before, &mut trace);
        let ops = trace
            .changes
            .iter()
            .filter(|v| v.path.ends_with(r"\@NewFlag"))
            .map(|v| v.op.as_str())
            .collect::<Vec<_>>();
        assert_eq!(ops, vec!["create", "remove"]);
        assert!(!trace.warnings.is_empty());
        Ok(())
    }
    #[test]
    fn interruption_is_saved_once_without_rollback_rights() -> Result<()> {
        let f = Fixture::new()?;
        let db = Db::open(&f.sys)?;
        let mut m = Monitor::start(&f.sys, &db, "", &[], false)?;
        f.register("Draft Editor", "missing")?;
        // Exercise the real watcher and journal. Skip final inventory as a crashed process would.
        m.stop.send(())?;
        m.worker.take().unwrap().join().unwrap();
        let draft_id = m.status().id;
        drop(m);
        drop(db);
        let db = Db::open(&f.sys)?;
        assert_eq!(recover_interrupted(&db)?, 1);
        assert_eq!(recover_interrupted(&db)?, 0);
        let report = db.get::<Trace>("traces", &draft_id)?.unwrap();
        assert!(report.interrupted && report.total > 0 && report.apps.is_empty());
        assert!(report.changes.iter().all(|row| row.app.is_empty()));
        assert!(db.all::<String>("traced", 10)?.is_empty());
        Ok(())
    }
    #[test]
    fn update_only_is_not_a_new_install() -> Result<()> {
        let f = Fixture::new()?;
        let db = Db::open(&f.sys)?;
        let reg = f.register("Tiny Office", "missing")?;
        let m = Monitor::start(&f.sys, &db, "", &[], false)?;
        f.reg(&reg)?.set_value("DisplayVersion", &"9.9.1")?;
        let trace = m.end(&f.sys, &db)?;
        assert_eq!(trace.updates, vec![trace.apps[0].stable()]);
        assert!(trace.changes.iter().any(|e| e.path.ends_with(r"\@DisplayVersion")
            && e.op == "modify"
            && e.kind == "value"
            && e.app == trace.primary));
        assert!(!trace.changes.iter().any(|e| e.path.contains("9.9.1")));
        Ok(())
    }
    #[test]
    fn monitor_catches_file_and_registry_changes() -> Result<()> {
        let f = Fixture::new()?;
        let db = Db::open(&f.sys)?;
        let m = Monitor::start(&f.sys, &db, "", &[], false)?;
        let reg = f.register("Tiny Planet", "missing")?;
        f.reg(r"HKCU\SOFTWARE\Tiny Planet\Settings")?.set_value("Display", &"测试")?;
        std::fs::write(f.sys.local.join("noise.tmp"), "other app")?;
        for _ in 0..20 {
            if m.status().changes.iter().any(|c| c.path.ends_with("main.bin")) {
                break;
            }
            thread::sleep(Duration::from_millis(50))
        }
        let trace = m.end(&f.sys, &db)?;
        assert!(trace.changes.iter().any(|e| e.kind == "registry" && e.path.eq_ignore_ascii_case(&reg)));
        assert!(trace.changes.iter().any(|e| e.path.ends_with("main.bin") && e.app == trace.primary));
        assert!(trace.changes.iter().filter(|e| e.path.ends_with("noise.tmp")).all(|e| e.app.is_empty()));
        assert_eq!(trace.apps.len(), 1);
        assert!(!trace.primary.is_empty());
        let m = Monitor::start(&f.sys, &db, "", &[], false)?.appending(trace.clone());
        f.reg(&reg)?.set_value("DisplayVersion", &"2.0")?;
        let config = f.sys.local.join("Tiny Planet");
        std::fs::create_dir(&config)?;
        std::fs::write(config.join("settings.ini"), "test")?;
        for _ in 0..20 {
            if m.status().changes.iter().any(|c| c.path.ends_with("settings.ini")) {
                break;
            }
            thread::sleep(Duration::from_millis(25))
        }
        f.register("Tiny Addon", "missing")?;
        let update = m.end(&f.sys, &db)?;
        assert_eq!(recover_interrupted(&db)?, 0);
        assert_eq!(update.segments.len(), 2);
        assert!(update.updates.is_empty());
        assert!(update.changes.iter().any(|c| c.path.ends_with("settings.ini") && c.app == update.primary));
        assert_eq!(update.apps.len(), 2);
        assert_eq!(update.id, trace.id);
        assert_eq!(update.primary, trace.primary);
        assert_eq!(update.apps.iter().find(|a| a.id == update.primary).unwrap().version, "2.0");
        assert!(update.total > trace.total);
        assert!(update.brief(0).changes.is_empty());
        Ok(())
    }
}
