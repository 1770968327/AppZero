//! Real-time, memory-only ETW. No provider payloads are persisted. Only
//! named paths from the attached installer process tree become observations.
use anyhow::{Context, Result, bail, ensure};
use appzero_trace::{Evidence, LIMIT, Signal, wide};
use std::{
    collections::{HashMap, HashSet},
    ptr::null,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
};
use windows_sys::{Win32::System::Diagnostics::Etw::*, core::GUID};

const PROCESS: GUID = GUID::from_u128(0x22fb2cd6_0e7b_422b_a0c7_2fad1fd0e716);
const FILE: GUID = GUID::from_u128(0xedd08927_9cc4_4e65_b970_c2560fb5c289);
const REGISTRY: GUID = GUID::from_u128(0x70eb4f03_c1de_4f73_a051_33d13d5413bd);

fn same(a: &GUID, b: GUID) -> bool {
    a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
}
fn property(event: &EVENT_RECORD, name: &str) -> Option<Vec<u8>> {
    let field = wide(name);
    let descriptor =
        PROPERTY_DATA_DESCRIPTOR { PropertyName: field.as_ptr() as u64, ArrayIndex: u32::MAX, Reserved: 0 };
    let mut n = 0;
    unsafe {
        if TdhGetPropertySize(event, 0, null(), 1, &descriptor, &mut n) != 0 || n == 0 || n > 16384 {
            return None;
        }
        let mut buf = vec![0; n as usize];
        if TdhGetProperty(event, 0, null(), 1, &descriptor, n, buf.as_mut_ptr()) != 0 {
            return None;
        }
        Some(buf)
    }
}
fn number(e: &EVENT_RECORD, name: &str) -> Option<u64> {
    let field = property(e, name)?;
    match field.len() {
        4 => Some(u32::from_le_bytes(field.try_into().ok()?).into()),
        8 => Some(u64::from_le_bytes(field.try_into().ok()?)),
        _ => None,
    }
}
fn label(e: &EVENT_RECORD, name: &str) -> Option<String> {
    let field = property(e, name)?;
    let (pairs, remain) = field.as_chunks::<2>();
    if !remain.is_empty() {
        return None;
    }
    let units = pairs.iter().map(|&p| u16::from_le_bytes(p)).take_while(|u| *u != 0).collect::<Vec<_>>();
    String::from_utf16(&units)
        .ok()
        .filter(|s| !s.is_empty() && s.len() < 8192 && !s.chars().any(char::is_control))
}
struct Scope {
    members: HashMap<u32, (u64, String)>,
    files: HashMap<(u32, u64), String>,
    unique: HashSet<(u32, String, String)>,
    tx: SyncSender<Signal>,
    paused: bool,
    resumed: u64,
    missed: usize,
    used: usize,
}
impl Scope {
    fn new(tx: SyncSender<Signal>) -> Self {
        Self {
            members: HashMap::new(),
            files: HashMap::new(),
            unique: HashSet::new(),
            tx,
            paused: false,
            resumed: 0,
            missed: 0,
            used: 0,
        }
    }
    fn pause_at(&mut self, pause: bool, stamp: u64) {
        self.files.clear();
        if self.paused && !pause {
            self.resumed = stamp
        }
        self.paused = pause;
    }
    fn retire(&mut self, pid: u32) {
        if self.members.remove(&pid).is_some() {
            self.files.retain(|(p, _), _| *p != pid)
        }
    }
    fn start(&mut self, pid: u32, parent: u32, stamp: u64, name: &str) {
        let same = self.members.get(&pid).is_some_and(|x| x.0 == stamp);
        if !same {
            self.retire(pid)
        }
        if self.paused
            || stamp < self.resumed
            || self.members.len() >= 512
            || (!same && !self.members.get(&parent).is_some_and(|p| p.0 <= stamp))
        {
            return;
        }
        let image = name.rsplit('\\').next().unwrap_or("子进程").chars().take(260).collect::<String>();
        self.members.insert(pid, (stamp, image.clone()));
        self.emit(pid, "启动", &image, stamp);
    }
    fn emit(&mut self, pid: u32, kind: &str, path: &str, stamp: u64) {
        let Some((created, image)) = self.members.get(&pid) else { return };
        if self.paused || stamp < self.resumed || stamp < *created || path.is_empty() {
            return;
        }
        if self.unique.len() >= LIMIT || self.used + path.len() + image.len() > 8 * 1024 * 1024 {
            self.missed += 1;
            return;
        }
        if !self.unique.insert((pid, kind.into(), path.to_owned())) {
            return;
        }
        self.used += path.len() + image.len();
        let item = Evidence {
            pid,
            image: image.clone(),
            kind: kind.to_owned(),
            path: path.to_owned(),
            time: (stamp / 10000) as i64 - 11644473600000,
        };
        if self.tx.try_send(Signal::Item(item)).is_err() {
            self.missed += 1
        }
    }
    fn observe(&mut self, e: &EVENT_RECORD) -> Option<()> {
        if self.members.is_empty() {
            return None;
        }
        let h = &e.EventHeader;
        let id = h.EventDescriptor.Id;
        let provider = &h.ProviderId;
        let pid = h.ProcessId;
        let stamp = h.TimeStamp as u64;
        if same(provider, PROCESS) && matches!(id, 1 | 2) {
            let p = number(e, "ProcessID")? as u32;
            let born = number(e, "CreateTime")?;
            if id == 2 {
                if self.members.get(&p).is_some_and(|m| m.0 == born) {
                    self.retire(p)
                }
            } else {
                let parent = number(e, "ParentProcessID")? as u32;
                if self.members.contains_key(&p) || self.members.contains_key(&parent) {
                    self.start(p, parent, born, &label(e, "ImageName").unwrap_or_else(|| "安装子进程".into()))
                }
            }
            return Some(());
        }
        if self.paused || stamp < self.resumed || stamp < self.members.get(&pid)?.0 {
            return None;
        }
        if same(provider, FILE) {
            match id {
                12 | 30 => {
                    let path = label(e, "FileName")?;
                    if id == 30 {
                        self.emit(pid, "新建文件", &path, stamp)
                    }
                    let obj = number(e, "FileObject")?;
                    if self.files.len() < 8000 {
                        self.files.insert((pid, obj), path);
                    } else {
                        self.files.clear();
                        self.missed += 1
                    }
                }
                13 | 14 => {
                    self.files.remove(&(pid, number(e, "FileObject")?));
                }
                16 => {
                    let obj = number(e, "FileObject")?;
                    if let Some(path) = self.files.get(&(pid, obj)).cloned() {
                        self.emit(pid, "写入文件", &path, stamp)
                    } else {
                        self.missed += 1
                    }
                }
                26..=28 => {
                    let path = label(e, "FilePath")?;
                    self.emit(
                        pid,
                        match id {
                            26 => "请求删除",
                            27 => "请求改名",
                            _ => "请求链接",
                        },
                        &path,
                        stamp,
                    )
                }
                _ => {}
            }
        } else if same(provider, REGISTRY) && matches!(id, 1 | 3 | 5 | 6) && number(e, "Status") == Some(0) {
            let path = if id == 1 {
                if number(e, "Disposition") != Some(1) {
                    return None;
                }
                let base = label(e, "BaseName").unwrap_or_default();
                let rel = label(e, "RelativeName")?;
                if base.is_empty() { rel } else { format!("{base}\\{rel}") }
            } else {
                label(e, "KeyName")?
            };
            if path.starts_with('\\') {
                self.emit(
                    pid,
                    match id {
                        1 => "新建登记",
                        3 => "移除登记",
                        5 => "写入偏好",
                        _ => "移除偏好",
                    },
                    &path,
                    stamp,
                )
            }
        }
        Some(())
    }
}
// The callback is only live while ProcessTrace holds the consumer's Arc.
unsafe extern "system" fn record(raw: *mut EVENT_RECORD) {
    if raw.is_null() {
        return;
    }
    let e = unsafe { &*raw };
    let p = e.UserContext.cast::<Mutex<Scope>>();
    if !p.is_null()
        && let Ok(mut scope) = unsafe { &*p }.lock()
    {
        scope.observe(e);
    }
}
#[repr(C)]
struct Properties {
    header: EVENT_TRACE_PROPERTIES,
    name: [u16; 260],
}
fn properties() -> Properties {
    let mut p = Properties { header: EVENT_TRACE_PROPERTIES::default(), name: [0; 260] };
    p.header.Wnode.BufferSize = std::mem::size_of::<Properties>() as u32;
    p.header.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.header.Wnode.ClientContext = 1;
    p.header.LoggerNameOffset = std::mem::offset_of!(Properties, name) as u32;
    p.header.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.header.FlushTimer = 1;
    p.header.BufferSize = 64;
    p.header.MinimumBuffers = 8;
    p.header.MaximumBuffers = 32;
    p
}
pub struct Capture {
    handle: CONTROLTRACE_HANDLE,
    consumer: Option<JoinHandle<()>>,
    read: Option<PROCESSTRACE_HANDLE>,
    scope: Arc<Mutex<Scope>>,
    pub messages: Receiver<Signal>,
}
impl Capture {
    pub fn open() -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel(2048);
        let mut name = wide(&format!("AppZero-{}", uuid::Uuid::new_v4().simple()));
        let mut handle = CONTROLTRACE_HANDLE::default();
        let mut prop = properties();
        let state = Arc::new(Mutex::new(Scope::new(tx.clone())));
        let code = unsafe { StartTraceW(&mut handle, name.as_ptr(), &mut prop.header) };
        ensure!(code == 0, "Windows 实时事件会话不可用 · {code}");
        let mut this = Self { handle, scope: state.clone(), messages: rx, consumer: None, read: None };
        let mut logfile = EVENT_TRACE_LOGFILEW {
            LoggerName: name.as_mut_ptr(),
            Context: Arc::as_ptr(&state).cast_mut().cast(),
            ..Default::default()
        };
        logfile.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_REAL_TIME;
        logfile.Anonymous2.EventRecordCallback = Some(record);
        let process = unsafe { OpenTraceW(&mut logfile) };
        ensure!(process.Value != u64::MAX && process.Value != u32::MAX as u64, "无法读取实时跟踪会话");
        this.read = Some(process);
        this.consumer = Some(thread::spawn(move || {
            let code = unsafe { ProcessTrace(&process, 1, null(), null()) };
            if code != 0 {
                let _ = tx.try_send(Signal::Warning(format!("事件通道结束 · {code}")));
            }
            drop(state)
        }));
        for (provider, mask, kind) in [
            (PROCESS, 16, "进程"),
            (FILE, 128 | 512 | 1024 | 2048 | 4096, "文件"),
            (REGISTRY, 256 | 512 | 4096 | 16384, "登记"),
        ] {
            let code = unsafe {
                EnableTraceEx2(
                    handle,
                    &provider,
                    EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                    TRACE_LEVEL_VERBOSE as u8,
                    mask,
                    0,
                    5000,
                    null(),
                )
            };
            ensure!(code == 0, "{kind}事件不可用 · {code}");
        }
        Ok(this)
    }
    pub fn attach(&self, pid: u32, born: u64) -> Result<()> {
        ensure!(pid > 4 && born > 0, "安装程序标识无效");
        let mut scope = self.scope.lock().ok().context("跟踪已停止")?;
        ensure!(scope.members.is_empty(), "已在跟踪一个安装器");
        scope.members.insert(pid, (born, "安装程序".into()));
        Ok(())
    }
    pub fn pause(&self, paused: bool) -> Result<()> {
        let mut scope = self.scope.lock().ok().context("会话异常")?;
        // ETW may deliver buffered events after the user resumes.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
        let stamp = (now.as_nanos() / 100) as u64 + 116444736000000000;
        scope.pause_at(paused, stamp);
        Ok(())
    }
    pub fn poll(&self) -> Result<()> {
        if self.consumer.as_ref().is_some_and(|h| h.is_finished()) {
            bail!("系统已结束进程事件会话")
        }
        Ok(())
    }
    pub fn finish(&mut self) -> usize {
        if self.handle.Value == 0 {
            return 0;
        }
        let mut prop = properties();
        let code = unsafe { ControlTraceW(self.handle, null(), &mut prop.header, EVENT_TRACE_CONTROL_STOP) };
        self.handle.Value = 0;
        if let Some(h) = self.read.take() {
            unsafe {
                CloseTrace(h);
            }
        }
        if let Some(c) = self.consumer.take() {
            let _ = c.join();
        }
        self.scope.lock().map_or(1, |s| s.missed)
            + prop.header.EventsLost as usize
            + prop.header.RealTimeBuffersLost as usize
            + usize::from(code != 0)
    }
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.finish();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unrelated_writes_pid_reuse_and_pauses_are_excluded() {
        let (tx, rx) = mpsc::sync_channel(20);
        let mut s = Scope::new(tx);
        s.members.insert(30, (100, "installer".into()));
        s.start(42, 30, 120, "child.exe");
        s.start(40, 50, 100, "unrelated.exe");
        s.emit(40, "write", "browser", 180);
        s.emit(42, "write", "before", 115);
        s.emit(42, "write", "wanted", 161);
        s.emit(42, "write", "wanted", 162);
        s.pause_at(true, 165);
        s.emit(42, "write", "pause", 166);
        s.pause_at(false, 175);
        s.emit(42, "write", "delayed during pause", 170);
        s.start(43, 30, 171, "delayed.exe");
        s.emit(43, "write", "delayed process", 200);
        s.emit(42, "write", "resumed", 176);
        s.start(42, 41, 177, "recycled.exe");
        s.emit(42, "write", "reuse", 200);
        let log = rx
            .try_iter()
            .filter_map(|e| if let Signal::Item(x) = e { Some(x.path) } else { None })
            .collect::<Vec<_>>();
        assert_eq!(log, vec!["child.exe", "wanted", "resumed"]);
    }
}
