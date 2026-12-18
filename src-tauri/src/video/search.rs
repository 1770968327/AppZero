//! One independent manual search per window. The global writer is held only while
//! starting the worker. Video mutations are excluded until its last durable flush.
use super::*;
use ntfs::{Stamp, Volume};
use std::{
    sync::{Arc, Condvar},
    thread,
    time::{Duration, Instant},
};

#[derive(Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Status {
    id: String,
    state: String,
    mode: String,
    method: String,
    folder: String,
    examined: usize,
    found: usize,
    bytes: u64,
    updated: usize,
    revision: usize,
    error: String,
    fallback: bool,
}
impl Status {
    fn active(&self) -> bool {
        matches!(self.state.as_str(), "running" | "pausing" | "paused" | "stopping")
    }
}
#[derive(Default)]
struct Shared {
    status: Mutex<Status>,
    wake: Condvar,
}
#[derive(Clone, Default)]
pub(super) struct Task(Arc<Shared>);
impl Task {
    pub fn active(&self) -> bool {
        self.0.status.try_lock().map(|s| s.active()).unwrap_or(true)
    }
    pub fn status(&self) -> Result<Value> {
        Ok(serde_json::to_value(&*self.0.status.lock().unwrap())?)
    }
    pub fn control(&self, r: &Request) -> Result<Value> {
        let mut s = self.0.status.lock().unwrap();
        ensure!(r.id == s.id, "查找任务已变化");
        if s.active() && s.state != "stopping" {
            match r.mode.as_str() {
                "pause" if s.state == "running" => s.state = "pausing".into(),
                "resume" if matches!(s.state.as_str(), "paused" | "pausing") => s.state = "running".into(),
                "stop" => s.state = "stopping".into(),
                "pause" | "resume" => {}
                _ => bail!("未知的扫描操作"),
            }
        }
        self.0.wake.notify_one();
        Ok(serde_json::to_value(&*s)?)
    }
    fn begin(&self, mode: &str) -> Result<()> {
        ensure!(matches!(mode, "quick" | "custom" | "deep" | "incremental" | "resume"), "未知的扫描方式");
        let mut s = self.0.status.lock().unwrap();
        ensure!(!s.active(), "已有视频查找任务");
        *s = Status { id: uid(), state: "running".into(), mode: mode.into(), ..Default::default() };
        Ok(())
    }
    pub fn start(&self, sys: &System, db: &Db, mode: &str) -> Result<Value> {
        self.begin(mode)?;
        let (task, sys, db, mode) = (self.clone(), sys.clone(), db.clone(), mode.to_owned());
        if let Err(e) = thread::Builder::new().name("video-search".into()).spawn(move || {
            let res = Worker::run(&sys, &db, &task, &mode);
            if let Err(err) = res {
                task.failed(&err.to_string())
            }
        }) {
            self.failed(&e.to_string());
            return Err(e.into());
        }
        self.status()
    }
    fn failed(&self, e: &str) {
        let mut status = self.0.status.lock().unwrap();
        status.state = "failed".into();
        status.error = e.into();
    }
    #[cfg(test)]
    pub fn run_sync(&self, sys: &System, db: &Db, mode: &str) -> Result<()> {
        self.begin(mode)?;
        Worker::run(sys, db, self, mode).inspect_err(|e| self.failed(&e.to_string()))
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Baseline {
    scope: String,
    roots: Vec<PathBuf>,
    identities: Vec<String>,
    journals: HashMap<PathBuf, Stamp>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Work {
    path: PathBuf,
    after: String,
    counted: bool,
    children: Vec<PathBuf>,
    position: Option<u64>,
    changes: bool,
}
impl Work {
    fn dir(path: PathBuf) -> Self {
        Self { path, ..Default::default() }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Checkpoint {
    mode: String,
    base: Baseline,
    remaining: Vec<Work>,
    found: HashSet<String>,
    bytes: u64,
    examined: usize,
    fallback: bool,
}
impl Checkpoint {
    pub fn summary(&self) -> Value {
        json!({"mode":self.mode,"found":self.found.len(),"examined":self.examined})
    }
    fn plan(sys: &System, rt: &Runtime, c: &mut Catalog, mode: &str) -> Result<Self> {
        if mode == "resume" {
            let cp = c.pending.take().context("没有可继续的扫描")?;
            for (i, path) in cp.base.roots.iter().enumerate() {
                let current = identity(path).ok().map(|v| v.0).unwrap_or_default();
                ensure!(
                    !current.is_empty()
                        && cp.base.identities.get(i) == Some(&current)
                        && scan::allowed(sys, path).is_ok()
                        && !scan::excluded(path, rt),
                    "上次扫描的磁盘或目录已变化，请重新扫描"
                );
            }
            return Ok(cp);
        }
        let prior = c.baseline.take();
        let incremental = mode == "incremental";
        let scope = if incremental {
            ensure!(c.pending.is_none(), "请先继续上次扫描或重新扫描");
            prior.as_ref().context("请先完成一次扫描")?.scope.as_str()
        } else {
            mode
        };
        let mut roots = scan::roots(sys, rt, scope)?;
        if scope == "quick" {
            // Revisit local folders that actually contained videos, never a whole drive.
            let mut candidates = c
                .items
                .iter()
                .filter_map(|v| Path::new(&v.path).parent())
                .filter(|p| p.parent().is_some())
                .map(Path::to_owned)
                .collect::<HashSet<_>>();
            candidates.extend(roots.drain(..));
            let mut candidates = candidates.into_iter().collect::<Vec<_>>();
            candidates.sort_by_cached_key(|p| p.as_os_str().len());
            let mut known = HashSet::new();
            for p in candidates {
                let k = key(&p);
                if !covered(&known, k.clone())
                    && !scan::excluded(&p, rt)
                    && scan::allowed(sys, &p).is_ok()
                    && p.is_dir()
                {
                    known.insert(k);
                    roots.push(p);
                }
            }
            roots.sort_by_cached_key(|p| {
                if rt.config.sources.iter().any(|s| within(&s.path, p)) {
                    0
                } else if key(p).contains("video") || key(p).contains("download") {
                    1
                } else {
                    2
                }
            });
        }
        ensure!(!roots.is_empty(), "没有可访问的扫描目录，请检查磁盘和隐藏设置");
        let identities =
            roots.iter().map(|p| identity(p).map(|i| i.0).unwrap_or_default()).collect::<Vec<_>>();
        let mut volumes = Vec::new();
        for dir in &roots {
            let drive = dir.ancestors().last().unwrap().to_owned();
            if !volumes.contains(&drive) {
                volumes.push(drive)
            }
        }
        let mut cp = Self {
            mode: mode.into(),
            base: Baseline { scope: scope.into(), roots, identities, ..Default::default() },
            ..Default::default()
        };
        for drive in volumes.into_iter().rev() {
            let mut volume = Volume::open(sys, &drive).ok();
            let stamp = volume.as_mut().and_then(|vol| vol.stamp().ok());
            let same_scope = |b: &Baseline| {
                b.roots
                    .iter()
                    .zip(&b.identities)
                    .filter(|(p, _)| one_drive(p, &drive))
                    .map(|(p, id)| (p.clone(), id.clone()))
                    .collect::<HashSet<_>>()
            };
            let prior_stamp = prior
                .as_ref()
                .filter(|old| {
                    incremental
                        && same_scope(old) == same_scope(&cp.base)
                        && same_scope(old).iter().all(|(_, id)| !id.is_empty())
                })
                .and_then(|old| old.journals.get(&drive));
            if let Some(mark) = &stamp {
                cp.base.journals.insert(drive.clone(), mark.clone());
            }
            if let Some(old) = prior_stamp
                && stamp.as_ref().is_some_and(|v| v.covers(old))
            {
                cp.remaining.push(Work {
                    position: Some(old.next as u64),
                    changes: true,
                    ..Work::dir(drive)
                });
            } else {
                if incremental {
                    cp.fallback = true
                }
                for root in cp.base.roots.iter().rev().filter(|p| one_drive(p, &drive)) {
                    let indexed = root == &drive && volume.is_some();
                    if root == &drive && !indexed {
                        cp.fallback = true
                    }
                    cp.remaining.push(Work { position: indexed.then_some(0), ..Work::dir(root.clone()) });
                }
            }
        }
        c.time = now();
        c.scope = scope.into();
        c.roots = cp.base.roots.len();
        c.examined = 0;
        c.skipped = 0;
        c.updated = 0;
        c.opaque = 0;
        c.pending = None;
        Ok(cp)
    }
}

struct Worker<'a> {
    sys: &'a System,
    db: &'a Db,
    task: &'a Task,
    rt: Runtime,
    c: Catalog,
    cp: Checkpoint,
    by_path: HashMap<String, usize>,
    learned: HashSet<String>,
    last_save: Instant,
    last_publish: Instant,
    last_revision: usize,
    method: &'static str,
    folder: PathBuf,
    // Store only hashes of unchanged NTFS leaf directories without any media
    // candidates. Never use directory timestamps to skip existing video files.
    empty_dirs: HashSet<String>,
    new_empty_dirs: HashSet<String>,
    cache_drives: HashSet<PathBuf>,
    scope_keys: HashSet<String>,
    saved_count: usize,
}

impl<'a> Worker<'a> {
    fn run(sys: &'a System, db: &'a Db, task: &'a Task, mode: &str) -> Result<()> {
        let _apt = Apartment::init();
        let rt = runtime(db)?;
        let mut c = catalog(db)?;
        let mut cp = Checkpoint::plan(sys, &rt, &mut c, mode)?;
        let by_path = c.items.iter().enumerate().map(|(i, v)| (key(&v.path), i)).collect();
        let learned = rt.learned.iter().cloned().collect();
        let scope_keys = cp.base.roots.iter().map(key).collect();
        let cache_drives = cp
            .base
            .roots
            .iter()
            .filter_map(|p| p.ancestors().last().map(Path::to_owned))
            .collect::<HashSet<_>>()
            .into_iter()
            .filter(|drive| crate::volume::query(drive).is_ok_and(|v| v.fs == "NTFS"))
            .collect();
        let empty_dirs = if cp.mode == "incremental" {
            db.get(BUCKET, "empty-folders-v1").ok().flatten().unwrap_or_default()
        } else {
            HashSet::new()
        };
        if mode == "resume" {
            let current = c.items.iter().map(|v| v.id.as_str()).collect::<HashSet<_>>();
            cp.found.retain(|id| current.contains(id.as_str()));
            cp.bytes = c.items.iter().filter(|v| cp.found.contains(&v.id)).map(|v| v.size).sum();
        }
        let mut w = Self {
            sys,
            db,
            task,
            rt,
            c,
            cp,
            by_path,
            learned,
            last_save: Instant::now(),
            last_publish: Instant::now(),
            last_revision: 0,
            method: "准备查找",
            folder: PathBuf::new(),
            empty_dirs,
            new_empty_dirs: HashSet::new(),
            cache_drives,
            scope_keys,
            saved_count: 0,
        };
        w.publish(None);
        while !w.cp.remaining.is_empty() {
            if !w.pulse()? {
                return w.finish(false);
            }
            let active = w.cp.remaining.last().unwrap();
            let path = active.path.clone();
            w.folder = path.clone();
            if active.position.is_some() {
                w.method = if active.changes { "读取磁盘变更" } else { "读取 NTFS 索引" };
                if !w.index(&path)? {
                    return w.finish(false);
                }
            } else {
                w.method = if w.cp.fallback { "目录补扫" } else { "扫描目录" };
                if !w.walk(&path)? {
                    return w.finish(false);
                }
            }
        }
        if !w.pulse()? {
            return w.finish(false);
        }
        w.finish(true)
    }
    fn publish(&mut self, state: Option<&str>) {
        let mut s = self.task.0.status.lock().unwrap();
        s.revision = self.last_revision;
        s.examined = self.cp.examined;
        s.found = self.cp.found.len();
        s.bytes = self.cp.bytes;
        s.updated = self.c.updated;
        s.mode.clone_from(&self.cp.mode);
        s.fallback = self.cp.fallback;
        s.method = self.method.into();
        s.folder = if self.rt.config.privacy { String::new() } else { text(&self.folder) };
        if let Some(state) = state {
            s.state = state.into()
        }
        self.last_publish = Instant::now();
    }
    fn save(&mut self, complete: bool) -> Result<()> {
        self.c.examined = self.cp.examined;
        if self.learned.len() != self.rt.learned.len() {
            self.rt.learned = self.learned.iter().cloned().collect();
            self.db.save(BUCKET, "settings", &self.rt)?;
        }
        self.c.pending = (!complete).then(|| self.cp.clone());
        scan::group(&mut self.c);
        write_catalog(self.db, &self.c)?;
        self.c.pending = None;
        if complete || self.saved_count != self.cp.found.len() || self.last_revision == 0 {
            self.last_revision += 1;
        }
        self.saved_count = self.cp.found.len();
        self.last_save = Instant::now();
        Ok(())
    }
    fn pulse(&mut self) -> Result<bool> {
        let pausing = match self.task.0.status.lock().unwrap().state.as_str() {
            "stopping" => return Ok(false),
            "pausing" => true,
            _ => false,
        };
        // A million irrelevant filenames should not force one full library
        // rewrite and a UI reload every second. Always flush on pause or stop.
        let interval = if self.saved_count != self.cp.found.len() { 950 } else { 8000 };
        if pausing || self.last_save.elapsed() >= Duration::from_millis(interval) {
            self.save(false)?;
            if pausing {
                self.publish(None);
                let mut s = self.task.0.status.lock().unwrap();
                if s.state == "pausing" {
                    s.state = "paused".into()
                }
                let s = self.task.0.wake.wait_while(s, |s| s.state == "paused").unwrap();
                if s.state == "stopping" {
                    return Ok(false);
                }
            }
        }
        if self.last_publish.elapsed() >= Duration::from_millis(160) {
            self.publish(None)
        }
        Ok(true)
    }
    fn accept(&mut self, path: &Path) {
        let k = key(path);
        let at = self.by_path.get(&k).copied();
        let prev = at.map(|i| self.c.items[i].clone());
        if let Some(v) =
            scan::read_video(self.sys, &self.rt, &mut self.c, path, prev.as_ref(), &mut self.learned)
        {
            if self.cp.found.insert(v.id.clone()) {
                self.cp.bytes += v.size
            }
            if let Some(i) = at {
                let old = std::mem::replace(&mut self.c.items[i], v);
                if old.id != self.c.items[i].id {
                    if self.cp.found.remove(&old.id) {
                        self.cp.bytes = self.cp.bytes.saturating_sub(old.size)
                    }
                    self.c.remember(old)
                }
            } else {
                self.by_path.insert(k, self.c.items.len());
                self.c.items.push(v)
            }
        }
    }
    fn in_scope(&self, path: &Path) -> bool {
        covered(&self.scope_keys, key(path)) && !scan::excluded(path, &self.rt)
    }
    fn expand(&mut self) {
        let work = self.cp.remaining.pop().unwrap();
        for child in work.children.into_iter().rev() {
            self.cp.remaining.push(Work::dir(child));
        }
    }
    fn walk(&mut self, dir: &Path) -> Result<bool> {
        let meta = fs::symlink_metadata(dir);
        if !self.in_scope(dir)
            || scan::allowed(self.sys, dir).is_err()
            || !meta
                .as_ref()
                .is_ok_and(|m| m.is_dir() && m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) == 0)
        {
            self.cp.remaining.pop();
            return Ok(true);
        }
        let meta = meta?;
        let cache_key = if dir.ancestors().last().is_some_and(|drive| self.cache_drives.contains(drive)) {
            let input = format!("{}\0{}\0{}", key(dir), meta.creation_time(), meta.last_write_time());
            Some(blake3::hash(input.as_bytes()).to_hex()[..32].to_string())
        } else {
            None
        };
        if let Some(id) = &cache_key
            && self.empty_dirs.contains(id)
        {
            self.new_empty_dirs.insert(id.clone());
            self.cp.remaining.pop();
            return Ok(true);
        }
        let Ok(entries) = fs::read_dir(dir) else {
            self.c.skipped += 1;
            self.cp.remaining.pop();
            return Ok(true);
        };
        // Only the current directory is sorted. A saved filename is stable when
        // revisiting a partially enumerated directory, even after app restart.
        let after = self.cp.remaining.last().unwrap().after.clone();
        let mut batch = Vec::new();
        let mut ordinary = 0;
        let mut cacheable = after.is_empty();
        for (n, entry) in entries.enumerate() {
            if n % 512 == 0 && !self.pulse()? {
                return Ok(false);
            }
            let Ok(entry) = entry else {
                cacheable = false;
                self.c.skipped += 1;
                continue;
            };
            let Ok(name) = entry.file_name().into_string() else {
                cacheable = false;
                self.c.skipped += 1;
                continue;
            };
            if name <= after {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                cacheable = false;
                self.c.skipped += 1;
                continue;
            };
            if kind.is_file() && !scan::candidate(Path::new(&name)) {
                ordinary += 1;
            } else if kind.is_file() || kind.is_dir() && !scan::skip_name(&name.to_lowercase()) {
                batch.push((name, kind.is_dir()));
            }
        }
        let work = self.cp.remaining.last_mut().unwrap();
        if !work.counted {
            self.cp.examined += ordinary;
            work.counted = true;
        }
        if cacheable
            && batch.is_empty()
            && ordinary >= 8
            && self.new_empty_dirs.len() < 65536
            && let Some(id) = cache_key
        {
            self.new_empty_dirs.insert(id);
        }
        batch.sort_unstable();
        for (n, (name, folder)) in batch.into_iter().enumerate() {
            if n % 128 == 0 && !self.pulse()? {
                return Ok(false);
            }
            if folder {
                self.cp.remaining.last_mut().unwrap().children.push(dir.join(&name));
            } else {
                if !self.pulse()? {
                    return Ok(false);
                }
                self.accept(&dir.join(&name));
                self.cp.examined += 1;
            }
            self.cp.remaining.last_mut().unwrap().after = name;
        }
        self.expand();
        Ok(true)
    }
    fn fallback(&mut self, root: &Path) {
        self.cp.fallback = true;
        self.cp.remaining.pop();
        for path in self.cp.base.roots.iter().rev().filter(|p| one_drive(p, root)) {
            self.cp.remaining.push(Work::dir(path.clone()))
        }
    }
    fn index(&mut self, drive: &Path) -> Result<bool> {
        let Ok(mut volume) = Volume::open(self.sys, drive) else {
            self.fallback(drive);
            return Ok(true);
        };
        let changes = self.cp.remaining.last().unwrap().changes;
        let stamp = self.cp.base.journals.get(drive).cloned().filter(|_| changes);
        if changes && !stamp.as_ref().is_some_and(|s| volume.stamp().is_ok_and(|v| v.covers(s))) {
            self.fallback(drive);
            return Ok(true);
        }
        loop {
            if !self.pulse()? {
                return Ok(false);
            }
            let position = self.cp.remaining.last().unwrap().position.unwrap();
            let block = match volume.read(position, stamp.as_ref()) {
                Ok(Some(v)) => v,
                Ok(None) => break,
                Err(_) => {
                    self.fallback(drive);
                    return Ok(true);
                }
            };
            let work = self.cp.remaining.last_mut().unwrap();
            if !work.counted {
                self.cp.examined += block.examined;
                work.counted = true;
            }
            for (path, folder) in block.paths {
                if !self.pulse()? {
                    return Ok(false);
                }
                if !self.in_scope(&path) {
                    continue;
                }
                if folder {
                    let list = &mut self.cp.remaining.last_mut().unwrap().children;
                    if !list.contains(&path) {
                        list.push(path)
                    }
                } else {
                    self.accept(&path);
                }
            }
            let work = self.cp.remaining.last_mut().unwrap();
            work.position = Some(block.next);
            work.counted = false;
        }
        self.expand();
        Ok(true)
    }
    fn finish(&mut self, complete: bool) -> Result<()> {
        if complete {
            self.method = "核对视频列表";
            self.publish(None);
            // A stop never prunes an unchecked entry. On completion reconcile
            // deletions and replacements, retaining marks by exact file identity.
            let mut obsolete = HashSet::new();
            for i in 0..self.c.items.len() {
                if i % 32 == 0 && !self.pulse()? {
                    return self.finish(false);
                }
                let v = &self.c.items[i];
                if self.cp.found.contains(&v.id) {
                    continue;
                }
                let p = PathBuf::from(&v.path);
                if !self.in_scope(&p) {
                    if self.cp.base.scope == "custom" {
                        obsolete.insert(v.id.clone());
                    }
                    continue;
                }
                if scan::allowed(self.sys, &p).is_err() {
                    continue;
                }
                if let Ok(false) = p.try_exists() {
                    obsolete.insert(v.id.clone());
                } else if scan::version(&p).is_ok_and(|(id, ..)| id != v.id) {
                    self.accept(&p);
                }
            }
            for v in std::mem::take(&mut self.c.items) {
                if obsolete.contains(&v.id) { self.c.remember(v) } else { self.c.items.push(v) }
            }
            self.c.baseline = Some(self.cp.base.clone());
        }
        self.save(complete)?;
        if complete {
            // Cache loss only costs a future recheck. It must never invalidate
            // an already committed catalogue.
            let _ = self.db.save(BUCKET, "empty-folders-v1", &self.new_empty_dirs);
        }
        self.publish(Some(if complete { "complete" } else { "stopped" }));
        Ok(())
    }
}

fn covered(roots: &HashSet<String>, mut k: String) -> bool {
    loop {
        if roots.contains(&k) {
            return true;
        }
        let Some(i) = k.rfind('\\') else { return false };
        k.truncate(i);
    }
}
