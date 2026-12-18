//! Local video catalogue. The renderer can only apply a native, single-use plan.
use crate::{db::Db, engine::Request, platform::*, task::Job};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
};
mod media;
mod ntfs;
mod organize;
pub(crate) mod scan;
mod search;
#[cfg(test)]
mod tests;
use organize::{Plan, Receipt};

const BUCKET: &str = "video-v1";
const ORIGINS: &[&str] = &["wechat", "qq", "wecom", "telegram", "discord", "dingtalk", "other"];

#[derive(Clone, Default, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Source {
    path: String,
    kind: String,
    account: String,
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Rules {
    kinds: Vec<String>,
    min_mb: u32,
    max_mb: u32,
    min_seconds: u32,
    min_height: u32,
    names: String,
    rename: bool,
    no_month: bool,
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Config {
    sources: Vec<Source>,
    hidden: Vec<String>,
    destination: String,
    privacy: bool,
    auto: bool,
    rules: Rules,
}
#[derive(Default, Clone, Serialize, Deserialize, Debug)]
struct Runtime {
    config: Config,
    anchor: String,
    directories: Vec<String>,
    learned: Vec<String>,
    ffmpeg: String,
    pin: String,
    ffprobe: String,
    probe_pin: String,
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase")]
struct Video {
    id: String,
    path: String,
    name: String,
    kind: String,
    account: String,
    evidence: String,
    size: u64,
    modified: i64,
    duration: u64,
    width: u32,
    height: u32,
    format: String,
    warning: String,
    hash: String,
    archived: String,
    tags: String,
    favorite: bool,
    duplicate: bool,
    similar: String,
    signature: Option<u64>,
    fresh: bool,
    hold: bool,
    eligible: bool,
}
// Off-scope marks are kept by file identity only, never sent to the webview.
#[derive(Serialize, Deserialize)]
struct Mark {
    favorite: bool,
    tags: String,
    archived: String,
    hold: bool,
    hash: String,
}
#[derive(Default, Serialize, Deserialize)]
struct Catalog {
    // Same encrypted SQLite row as the videos: a cursor cannot get ahead of its batch.
    #[serde(default)]
    pending: Option<search::Checkpoint>,
    #[serde(default)]
    baseline: Option<search::Baseline>,
    #[serde(default)]
    inactive: HashMap<String, Mark>,
    items: Vec<Video>,
    time: i64,
    examined: usize,
    skipped: usize,
    opaque: usize,
    updated: usize,
    scope: String,
    roots: usize,
}
impl Catalog {
    fn remember(&mut self, v: Video) {
        if v.hold || v.favorite || !v.tags.is_empty() || !v.archived.is_empty() {
            self.inactive.insert(
                v.id,
                Mark { favorite: v.favorite, tags: v.tags, archived: v.archived, hold: v.hold, hash: v.hash },
            );
        }
    }
    fn recall(&mut self, v: &mut Video) {
        if let Some(m) = self.inactive.remove(&v.id) {
            v.favorite = m.favorite;
            v.tags = m.tags;
            v.archived = m.archived;
            v.hold = m.hold;
            v.hash = m.hash;
        }
    }
}

pub(crate) fn protect_plan(db: &Db, plan: &mut crate::scan::Plan) -> Result<()> {
    let rt = runtime(db)?;
    let guarded = rt
        .config
        .sources
        .iter()
        .filter(|s| ORIGINS.contains(&s.kind.as_str()))
        .map(|s| &s.path)
        .chain(&rt.learned)
        .chain(&rt.directories)
        .map(|p| format!("{}\\", key(p)))
        .collect::<Vec<_>>();
    if guarded.is_empty() {
        return Ok(());
    }
    for item in plan.items.iter_mut().filter(|i| !i.registry && i.blocked.is_empty() && !i.path.is_empty()) {
        let path = format!("{}\\", key(&item.path));
        if guarded.iter().any(|p| path.starts_with(p) || p.starts_with(&path)) {
            item.blocked = "视频管理已保护聊天来源或收纳目录，请前往视频管理核对".into();
        }
    }
    Ok(())
}
#[derive(Default)]
pub struct Desk {
    search: search::Task,
    plan: Mutex<Option<Plan>>,
    preview: Mutex<HashMap<String, Video>>,
}
fn runtime(db: &Db) -> Result<Runtime> {
    Ok(db.get(BUCKET, "settings")?.unwrap_or_else(|| {
        let mut rt = Runtime::default();
        rt.config.rules.kinds = vec!["wechat".into(), "qq".into()];
        rt
    }))
}
fn catalog(db: &Db) -> Result<Catalog> {
    Ok(db.get(BUCKET, "catalog")?.unwrap_or_default())
}
fn write_catalog(db: &Db, c: &Catalog) -> Result<()> {
    db.save(BUCKET, "catalog", c)
}
fn snapshot(db: &Db, rt: &Runtime, c: &Catalog) -> Result<Value> {
    let last = db.all::<Receipt>("video-ticket", 100)?;
    Ok(
        json!({"config":rt.config,"catalog":{"items":c.items,"time":c.time,"examined":c.examined,"skipped":c.skipped,"opaque":c.opaque,"updated":c.updated,"scope":c.scope,"roots":c.roots,
            "resume":c.pending.as_ref().map(search::Checkpoint::summary),
            "incremental":c.baseline.is_some() && c.pending.is_none()
        },"receipts":last,"encoder":rt.ffmpeg,"probe":!rt.ffprobe.is_empty(),"bundled":media::bundled().is_some()}),
    )
}
fn subset(ids: &[String]) -> Result<HashSet<&str>> {
    let ids_set: HashSet<_> = ids.iter().map(String::as_str).collect();
    ensure!(!ids.is_empty() && ids.len() == ids_set.len(), "请重新选择视频");
    Ok(ids_set)
}
fn validate_rules(r: &Rules) -> Result<()> {
    ensure!(
        r.kinds.len() <= ORIGINS.len()
            && r.kinds.iter().all(|v| ORIGINS.contains(&v.as_str()))
            && r.names.chars().count() <= 200
            && (r.max_mb == 0 || r.max_mb >= r.min_mb),
        "请检查来源、大小范围和文件名规则"
    );
    Ok(())
}
fn configure(sys: &System, db: &Db, rt: &mut Runtime, c: &mut Catalog, r: &Request) -> Result<()> {
    ensure!(r.extra.len() < 128 * 1024, "配置过长");
    let cfg: Config = serde_json::from_str(&r.extra)?;
    validate_rules(&cfg.rules)?;
    ensure!(cfg.sources.len() <= 64 && cfg.hidden.len() <= 64, "最多支持 64 个目录");
    let mut paths = HashSet::new();
    for s in &cfg.sources {
        let p = Path::new(&s.path);
        scan::allowed(sys, p)?;
        ensure!(p.is_dir() && paths.insert(key(p)), "请选取存在且不同的本地目录");
        ensure!(
            (s.kind == "detect" || s.kind == "local" || ORIGINS.contains(&s.kind.as_str()))
                && s.account.chars().count() <= 48,
            "无效的来源或账号别名"
        );
        if s.kind != "detect" {
            ensure!(p.parent().is_some(), "不能把整个磁盘指定为单个应用")
        }
        ensure!(!rt.directories.iter().any(|d| within(p, d)), "历史收纳目录不能作为扫描来源，避免重复归档");
    }
    for h in &cfg.hidden {
        scan::allowed(sys, Path::new(h))?;
    }
    if !cfg.destination.is_empty() {
        let dest = Path::new(&cfg.destination);
        organize::destination(sys, dest)?;
        ensure!(!cfg.sources.iter().any(|s| within(&s.path, dest)), "收纳目标不能包含来源目录");
        ensure!(!cfg.hidden.iter().any(|h| within(dest, h)), "收纳目标不能位于隐藏目录中");
        rt.anchor = identity(dest)?.0;
        if !rt.directories.iter().any(|s| key(s) == key(dest)) {
            rt.directories.push(cfg.destination.clone())
        }
    } else {
        rt.anchor.clear()
    }
    if cfg.auto {
        ensure!(
            r.flag && !cfg.destination.is_empty() && !cfg.rules.kinds.is_empty(),
            "自动收纳需要指定目标、来源并确认"
        )
    }
    if rt.config.sources != cfg.sources {
        rt.learned.clear();
    }
    if rt.config.hidden != cfg.hidden
        || rt.config.destination != cfg.destination
        || rt.config.sources != cfg.sources
    {
        c.pending = None;
        c.baseline = None;
    }
    rt.config = cfg;
    for mut v in std::mem::take(&mut c.items) {
        if scan::excluded(Path::new(&v.path), rt) {
            c.remember(v)
        } else {
            scan::label(&mut v, rt);
            c.items.push(v)
        }
    }
    scan::group(c);
    write_catalog(db, c)?;
    db.save(BUCKET, "settings", rt)
}

impl Desk {
    pub fn scanning(&self) -> bool {
        self.search.active()
    }
    pub fn handle(&self, sys: &System, db: &Db, r: &Request, job: &Job) -> Result<Value> {
        match r.op.as_str() {
            "videoScanStatus" => return self.search.status(),
            "videoScanControl" => return self.search.control(r),
            "videoScanStart" => {
                ensure!(
                    !self.plan.lock().unwrap().as_ref().is_some_and(|p| p.valid()),
                    "请先关闭视频操作预览"
                );
                return self.search.start(sys, db, &r.mode);
            }
            "videoList" | "videoPlay" | "videoThumb" | "videoDismiss" => {}
            "videoTick" if self.scanning() => return Ok(Value::Null),
            _ => ensure!(!self.scanning(), "查找视频期间暂缓整理和更改设置，请先停止并保留"),
        }
        let mut rt = runtime(db)?;
        let tick = r.op == "videoTick";
        if tick && !rt.config.auto {
            return Ok(Value::Null);
        }
        if r.op == "videoThumb" {
            let v = self.preview.lock().unwrap().get(&r.id).cloned().context("请刷新视频列表")?;
            return media::thumbnail(sys, &rt, &v, r);
        }
        let mut c = catalog(db)?;
        match r.op.as_str() {
            "videoList" => {}
            "videoConfig" => {
                configure(sys, db, &mut rt, &mut c, r)?;
                *self.plan.lock().unwrap() = None;
            }
            #[cfg(test)]
            "videoScan" => {
                self.search.run_sync(sys, db, &r.mode)?;
                c = catalog(db)?;
                rt = runtime(db)?;
            }
            "videoTick" => {
                if self.plan.lock().unwrap().as_ref().is_some_and(|p| p.valid()) {
                    return Ok(Value::Null);
                }
                scan::collect_auto(sys, &mut rt, &mut c, job)?;
                db.save(BUCKET, "settings", &rt)?;
                write_catalog(db, &c)?;
                {
                    let ids = c
                        .items
                        .iter()
                        .filter(|v| {
                            !v.hold
                                && !v.fresh
                                && v.warning.is_empty()
                                && v.archived.is_empty()
                                && organize::matches(v, &rt.config.rules)
                                && now() - v.modified >= 30000
                        })
                        .map(|v| v.id.clone())
                        .collect::<Vec<_>>();
                    if ids.is_empty() {
                        return Ok(json!({"updated":c.updated,"success":0}));
                    }
                    let request = Request { mode: "archive".into(), ids, ..Default::default() };
                    let p = organize::prepare(sys, &rt, &mut c, &request, job)?;
                    if p.entries.is_empty() {
                        write_catalog(db, &c)?;
                        return Ok(json!({"updated":c.updated,"success":0}));
                    }
                    return organize::commit(sys, db, &rt, &mut c, p, job, true);
                }
            }
            "videoHash" | "videoSimilar" | "videoCheck" => {
                scan::analyse(sys, &rt, &mut c, r, job)?;
                write_catalog(db, &c)?;
            }
            "videoEdit" => {
                let ids = subset(&r.ids)?;
                ensure!(r.name.chars().count() <= 160, "标签最多 160 字");
                for v in c.items.iter_mut().filter(|v| ids.contains(v.id.as_str())) {
                    match r.mode.as_str() {
                        "favorite" => v.favorite = r.flag,
                        "tags" => v.tags = r.name.trim().into(),
                        _ => bail!("未知视频编辑"),
                    }
                }
                write_catalog(db, &c)?;
            }
            "videoPlan" => {
                let plan = organize::prepare(sys, &rt, &mut c, r, job)?;
                write_catalog(db, &c)?;
                let data = json!(plan);
                *self.plan.lock().unwrap() = Some(plan);
                return Ok(data);
            }
            "videoCommit" => {
                ensure!(r.flag, "请先核对清单");
                let p = self.plan.lock().unwrap().take().context("请重新预览")?;
                ensure!(p.id == r.id && p.valid(), "预览已失效，请重新核对");
                return organize::commit(sys, db, &rt, &mut c, p, job, false);
            }
            "videoDismiss" => {
                self.plan.lock().unwrap().take();
                return Ok(Value::Null);
            }
            "videoUndo" => {
                ensure!(r.flag, "请先确认");
                return organize::undo(sys, db, &mut c, &r.id, job);
            }
            "videoPlay" => {
                let v = c.items.iter().find(|v| v.id == r.id).context("请刷新")?;
                scan::current(sys, v)?;
                return media::play(sys, v);
            }
            "videoTools" => return media::tools(sys, db, &mut rt, r),
            "videoExport" | "videoImport" => {
                if r.op == "videoImport" {
                    self.plan.lock().unwrap().take();
                }
                return organize::transfer(sys, db, &mut rt, &mut c, r, job);
            }
            _ => bail!("未知视频操作"),
        }
        for v in &mut c.items {
            v.eligible = organize::matches(v, &rt.config.rules)
        }
        *self.preview.lock().unwrap() = c.items.iter().map(|v| (v.id.clone(), v.clone())).collect();
        snapshot(db, &rt, &c)
    }
}
