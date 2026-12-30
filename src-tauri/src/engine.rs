use crate::{
    admin::{Operation, Ticket},
    desktop,
};
use crate::{
    assist,
    db::{Db, Event},
    discover,
    execute::{self, Outcome},
    export, icons,
    inventory::{self, App},
    mods::{self, Profile},
    monitor::{Monitor, Trace},
    platform::*,
    scan::{self, Plan},
    startup,
    task::{Job, Progress},
    vault::Vault,
};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::Path,
    process::Command,
    sync::{
        Arc, Mutex, MutexGuard, Weak,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_dialog::DialogExt;

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub op: String,
    pub id: String,
    pub ids: Vec<String>,
    pub mode: String,
    pub name: String,
    pub extra: String,
    pub path: String,
    pub paths: Vec<String>,
    pub query: String,
    pub flag: bool,
}

pub struct Engine {
    pub sys: System,
    pub db: Db,
    pub intent: Mutex<Option<desktop::Intent>>,
    video: crate::video::Desk,
    recycle: crate::recycle::Desk,
    games: crate::games::Desk,
    rules: crate::rules::Desk,
    transfer: crate::transfer::Desk,
    moves: crate::relocate::Desk,
    deferred: Mutex<VecDeque<crate::deferred::Deferred>>,
    orphans: Mutex<Vec<App>>,
    catalog: Mutex<Vec<App>>,
    images: Mutex<HashMap<String, String>>,
    plans: Mutex<VecDeque<Plan>>,
    profiles: Mutex<Vec<Profile>>,
    monitor: Mutex<Option<Monitor>>,
    jobs: Mutex<HashMap<String, Arc<AtomicBool>>>,
    // The same lock serializes writes and commits an idle exit. After exit
    // is accepted, an already queued IPC operation may not start a new write.
    writer: Mutex<Writer>,
    ui_guard: AtomicBool,
    tickets: Mutex<VecDeque<(String, Ticket)>>,
    #[cfg(feature = "lab")]
    pub fixture: Option<crate::fixtures::Fixture>,
}
#[derive(Default)]
struct Writer {
    exiting: bool,
}

impl Engine {
    pub fn new(sys: System) -> Result<Self> {
        let db = Db::open(&sys)?;
        let intent = Mutex::new(if sys.is_lab() {
            None
        } else {
            desktop::parse(std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect())
        });
        Ok(Self {
            sys,
            db,
            intent,
            video: Default::default(),
            recycle: Default::default(),
            games: Default::default(),
            rules: Default::default(),
            transfer: Default::default(),
            moves: Default::default(),
            deferred: Default::default(),
            orphans: Default::default(),
            catalog: Default::default(),
            images: Default::default(),
            plans: Default::default(),
            profiles: Default::default(),
            monitor: Default::default(),
            jobs: Default::default(),
            writer: Default::default(),
            ui_guard: Default::default(),
            tickets: Default::default(),
            #[cfg(feature = "lab")]
            fixture: None,
        })
    }
    fn all(&self) -> Vec<App> {
        self.catalog.lock().unwrap().clone()
    }
    fn apps(&self, ids: &[String]) -> Result<Vec<App>> {
        let c = self.catalog.lock().unwrap();
        ids.iter()
            .map(|id| c.iter().find(|a| a.id == *id).cloned().context("软件清单已变化，请刷新"))
            .collect()
    }
    fn upsert(&self, apps: &[App]) {
        let ids: HashSet<_> = apps.iter().map(|a| a.id.as_str()).collect();
        let mut c = self.catalog.lock().unwrap();
        c.retain(|a| !ids.contains(a.id.as_str()));
        c.extend_from_slice(apps)
    }
    fn plan_by_id(&self, id: &str) -> Result<Plan> {
        let mut plan = self
            .plans
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.id == id && !p.expired())
            .cloned()
            .context("预演已过期，请重新分析")?;
        // Source mappings can change while an earlier cleanup plan is still open.
        crate::video::protect_plan(&self.db, &mut plan)?;
        Ok(plan)
    }
    fn profile(&self, id: &str) -> Result<Profile> {
        self.profiles
            .lock()
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .context("配置清单已更新，请重新分析")
    }
    fn trace(&self, id: &str) -> Result<Trace> {
        let mut t = self.db.get::<Trace>("traces", id)?.context("跟踪记录不存在")?;
        let current = self.all();
        for app in &t.apps {
            let active = self.db.get::<String>("traced", &digest(app.stable()))?;
            if ((!t.trial || app.id == t.primary) && active.as_deref() != Some(id))
                || current
                    .iter()
                    .any(|other| other.stable() == app.stable() && app.fingerprint() != other.fingerprint())
            {
                t.stale.push(app.id.clone());
            }
        }
        Ok(t)
    }
    fn remember(&self, mut plan: Plan) -> Result<Value> {
        crate::video::protect_plan(&self.db, &mut plan)?;
        let data = serde_json::to_value(&plan)?;
        let mut plans = self.plans.lock().unwrap();
        plans.push_front(plan);
        plans.truncate(12);
        Ok(data)
    }
    fn plans(&self, r: &Request, job: &Job) -> Result<Value> {
        let mut all = self.all();
        let apps = if r.mode == "remains" {
            let missing = self.db.all::<App>("missing", 2000)?;
            let selected = r
                .ids
                .iter()
                .map(|id| missing.iter().find(|a| a.id == *id).cloned().context("未找到对应的历史登记"))
                .collect::<Result<Vec<_>>>()?;
            let current = inventory::desktop(&self.sys)?;
            all.retain(|a| a.kind != "desktop");
            all.extend(current);
            for a in &selected {
                crate::trail::recheck(&self.db, a, &all)?
            }
            selected
        } else if r.mode == "orphan" {
            all.retain(|a| a.kind != "desktop");
            all.extend(inventory::desktop(&self.sys)?);
            let orphans = self.orphans.lock().unwrap();
            r.ids
                .iter()
                .map(|id| orphans.iter().find(|a| a.id == *id).cloned().context("缺少本轮扫描的残留线索"))
                .collect::<Result<Vec<_>>>()?
        } else {
            self.apps(&r.ids)?
        };
        if r.mode != "analyse" {
            crate::relocate::unlocked(&self.db, &apps, &[])?
        }
        let mut plan = scan::plan(&self.sys, &apps, &all, &r.mode, job)?;
        for a in &apps {
            let scope = if r.mode == "remains" { "removed_trace" } else { "traced" };
            if let Some(trace_id) = self.db.get::<String>(scope, &digest(a.stable()))?
                && let Ok(t) = self.trace(&trace_id)
            {
                if r.mode != "remains" && t.stale.contains(&a.id) {
                    plan.warnings.push(format!("{} 的登记已变化，之前的跟踪记录仅供查看", a.name));
                    continue;
                }
                let mut linked = HashSet::new();
                for other in &t.apps {
                    if !t.trial
                        && !t.stale.contains(&other.id)
                        && !t.updates.contains(&other.stable())
                        && let Some(b) = all.iter().find(|b| b.id == other.id && !b.protected())
                        && !apps.iter().chain(plan.related.iter()).any(|p| p.id == b.id)
                    {
                        plan.related.push(b.clone())
                    }
                }
                for i in &mut plan.items {
                    if i.app_id == a.id {
                        let count = t
                            .changes
                            .iter()
                            .enumerate()
                            .filter(|(_, e)| e.app == a.id && within(&e.path, &i.path))
                            .map(|(idx, _)| {
                                linked.insert(idx);
                                idx
                            })
                            .count();
                        if count > 0 {
                            i.reason.push_str(&format!(" · 跟踪记录 {} 条", count))
                        }
                    }
                }
                plan.warnings.push(format!(
                    "{} 的安装跟踪有 {} 条变化，{} 条与候选位置相符。其余保留供检查。",
                    a.name,
                    t.total,
                    linked.len()
                ));
            }
        }
        if r.mode != "entry" {
            mods::References::build(&self.sys, &self.db)?.protect(&mut plan)
        }
        crate::evidence::annotate(&self.sys, &self.db, &all, &mut plan, job)?;
        self.remember(plan)
    }
    fn inventory(&self, kind: &str) -> Result<Value> {
        let mut apps = match kind {
            "desktop" => inventory::desktop(&self.sys)?,
            "store" => inventory::store(&self.sys)?,
            "portable" => {
                let mut c = self.catalog.lock().unwrap();
                c.retain(|a| a.kind != "portable" || discover::validate_portable(a).is_ok());
                return Ok(serde_json::to_value(
                    c.iter().filter(|a| a.kind == "portable").collect::<Vec<_>>(),
                )?);
            }
            _ => bail!("未知软件类别"),
        };
        self.db.sync(kind, &mut apps)?;
        let mut list = self.catalog.lock().unwrap();
        let response = serde_json::to_value(&apps)?;
        list.retain(|a| a.kind != kind);
        list.extend(apps);
        Ok(response)
    }
    fn show_profiles(&self, files: Vec<String>) -> Result<Value> {
        ensure!(files.len() <= 1600, "配置数量过多，请缩小范围");
        let profiles = mods::profiles(&self.sys, &mods::neighbors(&files));
        mods::remember(&self.db, &profiles)?;
        let result = serde_json::to_value(&profiles)?;
        *self.profiles.lock().unwrap() = profiles;
        Ok(result)
    }
    fn offer(&self, ticket: Option<(String, Ticket)>) {
        if let Some(t) = ticket {
            let mut list = self.tickets.lock().unwrap();
            list.push_front(t);
            list.truncate(6);
        }
    }
    fn begin_write(&self) -> Result<MutexGuard<'_, Writer>> {
        let guard = self.writer.try_lock().map_err(|_| anyhow::anyhow!("正在处理其他操作，请稍后再试"))?;
        ensure!(!guard.exiting, "轻卸正在退出");
        Ok(guard)
    }
    pub fn set_ui_guard(&self, busy: bool) {
        self.ui_guard.store(busy, Ordering::Release);
    }
    // Called on the window event loop. Never wait here for a worker which
    // might itself need the window thread (native dialogs, tray operations).
    pub fn prepare_exit(&self) -> Result<(), &'static str> {
        let mut guard = self.writer.try_lock().map_err(|_| "working")?;
        if self.video.scanning() {
            return Err("working");
        }
        if self.ui_guard.load(Ordering::Acquire) {
            return Err("ui");
        }
        if self.monitor.try_lock().map_err(|_| "working")?.is_some() {
            return Err("tracking");
        }
        guard.exiting = true;
        Ok(())
    }
    fn report(&self, r: &Request, handle: Option<&AppHandle>) -> Result<Value> {
        let rows = match r.mode.as_str() {
            "apps" => export::apps(&if r.ids.is_empty() { self.all() } else { self.apps(&r.ids)? }),
            "trace" => export::trace(&self.trace(&r.id)?),
            "plan" => export::plan(&self.plan_by_id(&r.id)?),
            "history" => export::history(&self.db.all::<Event>("events", 10000)?),
            _ => bail!("未知报告类型"),
        };
        ensure!(matches!(r.extra.as_str(), "csv" | "xml" | "html"), "未知报告格式");
        #[cfg(feature = "lab")]
        if let Some(f) = &self.fixture {
            let dir = f.root.join("Exports");
            plain(&dir)?;
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(format!("AppZero-{}.{}", r.mode, r.extra));
            export::save(&path, &rows, &r.extra)?;
            return Ok(json!(text(path)));
        }
        let name = format!("AppZero-{}-{}.{}", r.mode, chrono::Local::now().format("%Y%m%d-%H%M%S"), r.extra);
        let Some(path) = handle
            .context("需要桌面窗口")?
            .dialog()
            .file()
            .add_filter(r.extra.to_uppercase(), &[r.extra.as_str()])
            .set_file_name(&name)
            .blocking_save_file()
        else {
            return Ok(Value::Null);
        };
        let path = path.into_path()?;
        export::save(&path, &rows, &r.extra)?;
        Ok(json!(text(path)))
    }
    pub fn handle(&self, r: Request, job: &Job, handle: Option<&AppHandle>) -> Result<Value> {
        let limit = if r.op.starts_with("transfer") || r.op.starts_with("video") { 100_000 } else { 20_000 };
        ensure!(
            r.ids.len() <= limit && r.paths.len() <= 1600 && r.path.len() <= 65535 && r.query.len() <= 8192,
            "请求超出处理范围"
        );
        let sys = &self.sys;
        let db = &self.db;
        #[cfg(feature = "acceptance")]
        ensure!(
            matches!(
                r.op.as_str(),
                "info"
                    | "icons"
                    | "fonts"
                    | "inventory"
                    | "recycleList"
                    | "videoList"
                    | "videoScanStatus"
                    | "missing"
                    | "trailList"
                    | "history"
                    | "background"
                    | "vault"
                    | "traces"
                    | "launchIntent"
                    | "status"
                    | "pending"
                    | "addonInfo"
                    | "transferHistory"
                    // Leaving the migration page drops only its in-memory previews.
                    | "transferClear"
                    | "knownProfiles"
                    | "gameList"
                    | "gameArt"
                    | "gameDetails"
            ) || r.op == "integration" && r.mode.is_empty()
                || crate::acceptance::sample_request(&r, job)?,
            "仅用于读取测试"
        );
        let vault = Vault { sys, db };
        let _writer = if matches!(
            r.op.as_str(),
            "apply"
                | "uninstall"
                | "rebuild"
                | "vaultAction"
                | "recycleApply"
                | "gameEdit"
                | "gameArtPolicy"
                | "gameAdd"
                | "gameLaunch"
                | "startupChange"
                | "startupAdd"
                | "addonStage"
                | "addonDownload"
                | "addonManage"
                | "pauseProof"
                | "eraseTrace"
                | "startMonitor"
                | "stopMonitor"
                | "setPrimary"
                | "trialDecision"
                | "trailToggle"
                | "familyChange"
                | "profiles"
                | "forgetProfile"
                | "modCopy"
                | "modBackup"
                | "elevated"
                | "restorePoint"
                | "export"
                | "defer"
                | "forget"
                | "ruleSave"
                | "ruleToggle"
                | "rulePreview"
                | "ruleTest"
                | "ruleApply"
                | "ruleRollback"
                | "movePlan"
                | "moveRun"
                | "moveTested"
                | "moveCheck"
                | "moveRepair"
                | "moveReturn"
                | "moveRelease"
                | "moveFinish"
                | "moveOfficial"
                | "transferReport"
                | "transferUndo"
                | "transferGameCopy"
                | "transferOpen"
                | "transferWrite"
                | "transferRestore"
                | "transferList"
                | "transferMap"
                | "requestClose"
        ) || (r.op.starts_with("video")
            && !matches!(
                r.op.as_str(),
                "videoList" | "videoThumb" | "videoPlay" | "videoScanStatus" | "videoScanControl"
            ))
            || (r.op == "integration" && !r.mode.is_empty())
        {
            Some(self.begin_write()?)
        } else {
            None
        };
        match r.op.as_str() {
            "addonInfo" | "addonStage" | "addonDownload" | "addonManage" => {
                if r.op != "addonInfo" {
                    ensure!(self.monitor.lock().unwrap().is_none(), "请先保存并结束跟踪，再管理可选组件")
                }
                crate::companion::handle(sys, db, &r, job)
            }
            "pauseProof" => {
                Ok(json!(self.monitor.lock().unwrap().as_ref().context("跟踪已结束")?.pause_proof(r.flag)?))
            }
            op if op.starts_with("move") => self.moves.handle(sys, db, &self.all(), &r, job),
            op if op.starts_with("rule") => self.rules.handle(sys, db, &self.all(), &r, job),
            op if op.starts_with("transfer") => self.transfer.handle(sys, db, &self.all(), r, job),
            "info" => {
                Ok(json!({"version":env!("CARGO_PKG_VERSION"),"lab":sys.is_lab(),"data":text(&sys.data),
     "admin":unsafe{windows::Win32::UI::Shell::IsUserAnAdmin().as_bool()},"disks":if sys.is_lab(){vec![]}else{disks()},
     "profileRoot":text(sys.local.join(r"garyttierney\me3\config\profiles"))}))
            }
            "fonts" => Ok(serde_json::to_value(crate::typefaces::list()?)?),
            "launchIntent" => Ok(serde_json::to_value(self.intent.lock().unwrap().take())?),
            "integration" => {
                let change = match r.mode.as_str() {
                    "" => None,
                    "set" | "repair" => Some(r.flag),
                    _ => bail!("未知菜单设置"),
                };
                let state = if r.mode == "repair" {
                    desktop::manage(sys, db, change, r.extra == "files", true)?
                } else if r.extra == "files" {
                    desktop::menus(sys, db, change, true)?
                } else {
                    desktop::integration(sys, db, change)?
                };
                Ok(serde_json::to_value(state)?)
            }
            "tray" => {
                ensure!(self.monitor.lock().unwrap().is_some(), "请先开始跟踪");
                desktop::tray(handle.context("需要桌面窗口")?, true)?;
                Ok(Value::Null)
            }
            "inventory" => self.inventory(&r.mode),
            op if op.starts_with("game") => self.games.handle(sys, db, &r, job),
            op if op.starts_with("video") => self.video.handle(sys, db, &r, job),
            "recycleList" | "recycleApply" => self.recycle.handle(sys, db, &r, job),
            "icons" => {
                let mut icons = HashMap::new();
                let list = self.all();
                for id in r.ids.iter().take(36) {
                    let Some(a) = list.iter().find(|a| &a.id == id) else { continue };
                    let key = a.fingerprint();
                    let cached = self.images.lock().unwrap().get(&key).cloned();
                    let content = if let Some(v) = cached {
                        v
                    } else {
                        let bytes = icons::app_icon(a).unwrap_or_default();
                        let mut cache = self.images.lock().unwrap();
                        if cache.len() > 1200 {
                            cache.clear()
                        }
                        cache.insert(key, bytes.clone());
                        bytes
                    };
                    icons.insert(id, content);
                }
                Ok(serde_json::to_value(icons)?)
            }
            "lookup" => {
                let apps = self.all();
                let mut hit = discover::lookup(sys, &r.path, &apps)?;
                crate::evidence::enrich_lookup(sys, db, &apps, &mut hit, &r.path, job)?;
                if let Some(a) = &hit.portable {
                    self.upsert(std::slice::from_ref(a))
                }
                Ok(serde_json::to_value(hit)?)
            }
            "registryDetails" => {
                let (path, stamp) = if r.extra.is_empty() {
                    let a = self.apps(&[r.id])?.remove(0);
                    ensure!(a.kind == "desktop" && !a.registry.is_empty(), "没有桌面软件登记");
                    let fresh = inventory::refresh_one(sys, &a)?.context("登记已移除")?;
                    ensure!(fresh.fingerprint() == a.fingerprint(), "软件登记已变化，请刷新清单");
                    (fresh.registry, None)
                } else {
                    let p = self.plan_by_id(&r.id)?;
                    let item = p
                        .items
                        .iter()
                        .find(|i| {
                            i.id == r.extra
                                && i.registry
                                && !i.fingerprint.is_empty()
                                && matches!(i.kind.as_str(), "entry" | "appPath" | "setting" | "registry")
                        })
                        .context("预演中没有对应的登记")?;
                    (item.path.clone(), Some(item.fingerprint.clone()))
                };
                let record = crate::registry::snapshot(sys, &path)?;
                if let Some(stamp) = stamp {
                    ensure!(digest(serde_json::to_vec(&record)?) == stamp, "注册表内容已变动，请重新预演")
                }
                Ok(json!({"path":path,"fields":crate::registry::fields(&record)?}))
            }
            "windows" => Ok(serde_json::to_value(inventory::windows()?)?),
            "cursorWindow" => Ok(serde_json::to_value(inventory::at_cursor()?)?),
            "discover" => {
                let result = discover::discover(sys, &self.all(), &r.mode, &r.paths, &r.query, job)?;
                if matches!(r.mode.as_str(), "quick" | "deep" | "clues") {
                    crate::trail::report_scan(db, &result.orphans)?;
                    *self.orphans.lock().unwrap() = result.orphans.clone()
                }
                self.upsert(&result.programs);
                Ok(serde_json::to_value(result)?)
            }
            "trailList" | "trailToggle" | "trail" => {
                let mut current = self.orphans.lock().unwrap().clone();
                current.extend(db.all::<App>("missing", 2000)?);
                if r.op == "trailList" {
                    return crate::trail::list(db, &current);
                }
                if r.op == "trailToggle" {
                    crate::trail::toggle(db, &current, &r.id, r.flag)?
                }
                crate::trail::inspect(sys, db, &r.id, &current, &self.all())
            }
            "missing" => {
                let all = self.all();
                let missing = db
                    .all::<App>("missing", 2000)?
                    .into_iter()
                    .filter(|a| !all.iter().any(|v| v.stable() == a.stable()))
                    .collect::<Vec<_>>();
                Ok(serde_json::to_value(missing)?)
            }
            "plan" => self.plans(&r, job),
            "children" => {
                let mut p = self.plan_by_id(&r.id)?;
                let mut all = inventory::desktop(sys)?;
                all.extend(inventory::store(sys)?);
                all.extend(self.all().into_iter().filter(|a| a.kind == "portable"));
                scan::expand_folder(sys, &mut p, &all, &r.extra, job)?;
                mods::References::build(sys, db)?.protect(&mut p);
                if p.origin.is_empty() {
                    p.origin = p.id.clone()
                }
                p.id = uid();
                crate::evidence::annotate(sys, db, &all, &mut p, job)?;
                self.remember(p)
            }
            "running" => {
                let plan = self.plan_by_id(&r.id)?;
                Ok(serde_json::to_value(crate::running::inspect(sys, &plan, &self.all(), r.flag, job)?)?)
            }
            "requestClose" => {
                let plan = self.plan_by_id(&r.id)?;
                Ok(serde_json::to_value(crate::running::request_close(sys, db, &plan, &r.extra, job)?)?)
            }
            "apply" => {
                let plan = self.plan_by_id(&r.id)?;
                let mut results = execute::apply(sys, db, &plan, &r.ids, &r.mode, &self.all(), job)?;
                if r.mode == "isolate" {
                    self.offer(Ticket::isolate(sys, &plan, &mut results));
                    if let Some(d) = crate::deferred::offer(&plan, &mut results) {
                        let mut list = self.deferred.lock().unwrap();
                        list.push_front(d);
                        list.truncate(5)
                    }
                }
                Ok(serde_json::to_value(results)?)
            }
            "uninstall" => {
                let plan = self.plan_by_id(&r.id)?;
                Ok(serde_json::to_value(execute::uninstall_one(sys, db, &plan, &r.extra, job)?)?)
            }
            "pending" => Ok(serde_json::to_value(db.all::<crate::deferred::Deferred>("deferred", 1000)?)?),
            "defer" => {
                let mut list = self.deferred.lock().unwrap();
                let idx = list.iter().position(|d| d.id == r.id).context("复查请求已过期")?;
                crate::deferred::save(sys, db, &list[idx], r.flag)?;
                list.remove(idx);
                Ok(Value::Null)
            }
            "forget" => {
                crate::deferred::forget(sys, db, &r.id)?;
                Ok(Value::Null)
            }
            "review" => {
                let mut p = crate::deferred::review(sys, db, &r.id, job)?;
                mods::References::build(sys, db)?.protect(&mut p);
                self.remember(p)
            }
            "vault" => {
                Ok(serde_json::to_value(vault.records()?.into_iter().map(|r| r.info).collect::<Vec<_>>())?)
            }
            "rebuild" => Ok(json!(vault.rebuild(&r.path, job)?)),
            "vaultAction" => {
                let mut outcomes = vec![];
                for (i, id) in r.ids.iter().enumerate() {
                    if job.canceled() {
                        break;
                    }
                    let mut name = id.clone();
                    let mut bytes = 0;
                    let res = (|| -> Result<String> {
                        let record = vault.get(id)?;
                        name = record.info.source.clone();
                        job.report("处理恢复记录", &name, i as u64, r.ids.len() as u64);
                        match r.mode.as_str() {
                            "restore" => vault.restore(id, r.flag, job),
                            "swapSetting" => crate::reset::swap(sys, db, id, job),
                            "verify" => {
                                vault.verify(&record, job)?;
                                Ok("备份校验通过".into())
                            }
                            "purge" => {
                                bytes = vault.purge(id, job)?;
                                Ok("已永久清除备份".into())
                            }
                            _ => bail!("未知恢复操作"),
                        }
                    })();
                    let mut out = Outcome::new(&name, id, res);
                    out.bytes = bytes;
                    outcomes.push(out)
                }
                if r.mode == "restore" && !r.flag {
                    let ids = outcomes.iter().filter(|o| o.denied).map(|o| o.target.clone()).collect();
                    self.offer(Ticket::issue(Operation::Restore { ids }, &mut outcomes))
                }
                Ok(serde_json::to_value(outcomes)?)
            }
            "background" => {
                let apps = self.all();
                let result = match r.mode.as_str() {
                    "run" => startup::items(sys, db, &apps)?,
                    "task" => startup::tasks(sys, &apps, job)?,
                    "service" => startup::services(sys, &apps, job)?,
                    _ => bail!("不支持的组件类型"),
                };
                Ok(serde_json::to_value(result)?)
            }
            "startupChange" => {
                ensure!(matches!(r.extra.as_str(), "run" | "task"), "操作必须指定启动项或计划任务");
                let mut items = startup::change(sys, db, &self.all(), &r.extra, &r.ids, &r.mode, job)?;
                let ids = items.iter().filter(|o| o.denied).map(|o| o.target.clone()).collect();
                self.offer(Ticket::issue(
                    Operation::Startup { category: r.extra, ids, action: r.mode },
                    &mut items,
                ));
                Ok(serde_json::to_value(items)?)
            }
            "restorePoint" => {
                let result = Ticket::new(Operation::RestorePoint).submit(sys, db)?;
                Ok(json!(result.first().context("未收到系统保护响应")?.message))
            }
            "elevated" => {
                let ticket = {
                    let mut list = self.tickets.lock().unwrap();
                    let n = list.iter().position(|v| v.0 == r.id).context("授权已使用，请刷新并重新预演")?;
                    list.remove(n).unwrap().1
                };
                Ok(serde_json::to_value(ticket.submit(sys, db)?)?)
            }
            "startupAdd" => {
                if r.flag {
                    ensure!(r.extra.is_empty(), "公共启动项不接受附加参数");
                    let (_, stamp) = startup::common_target(sys, &r.path, &r.mode)?;
                    Ticket::new(Operation::CommonStartup { kind: r.mode, name: r.name, path: r.path, stamp })
                        .submit(sys, db)?;
                } else {
                    startup::add(sys, db, &r.name, &r.path, &r.extra, &r.mode)?
                }
                Ok(Value::Null)
            }
            "startMonitor" => {
                ensure!(self.monitor.lock().unwrap().is_none(), "已有一次跟踪正在进行");
                let prior = if r.id.is_empty() {
                    None
                } else {
                    let trace = self.trace(&r.id)?;
                    ensure!(
                        !trace.interrupted
                            && trace.decision.is_empty()
                            && (if trace.trial {
                                !trace.stale.contains(&trace.primary)
                            } else {
                                trace.stale.is_empty()
                            }),
                        "跟踪中断或原登记已变化，请重新开始跟踪"
                    );
                    ensure!(
                        trace.total < 30_000 && trace.segments.len() < 32,
                        "本次跟踪已达到记录上限，请开始新跟踪"
                    );
                    Some(trace)
                };
                let trial = if let Some(t) = &prior {
                    if t.trial {
                        ensure!(
                            matches!(r.mode.as_str(), "install" | "first" | "upgrade" | "usage"),
                            "请选择试用阶段"
                        );
                        Some(t.trial_name.clone())
                    } else {
                        ensure!(r.mode.is_empty(), "不能将普通记录改为试用");
                        None
                    }
                } else if r.mode == "install" {
                    let name = r.name.trim();
                    ensure!(
                        !name.is_empty() && name.chars().count() <= 80 && !name.chars().any(char::is_control),
                        "请填写试用软件名称"
                    );
                    Some(name.to_owned())
                } else {
                    ensure!(r.mode.is_empty(), "需要先从安装阶段开始");
                    None
                };
                let mut paths = r.paths;
                if let Some(trace) = &prior {
                    paths.extend(trace.roots.iter().filter(|p| Path::new(p).is_dir()).cloned())
                }
                let mut mon = Monitor::begin(sys, db, &r.path, &paths, r.flag, r.extra == "enhanced")?;
                if let Some(name) = trial {
                    mon.trial(db, &r.mode, &name)
                }
                if let Some(trace) = prior {
                    mon = mon.appending(trace)
                }
                let status = mon.status();
                *self.monitor.lock().unwrap() = Some(mon);
                Ok(serde_json::to_value(status)?)
            }
            "status" => Ok(serde_json::to_value(self.monitor.lock().unwrap().as_ref().map(Monitor::status))?),
            "stopMonitor" => {
                let mon = self.monitor.lock().unwrap().take().context("安装跟踪已结束")?;
                if let Some(app) = handle {
                    let _ = desktop::tray(app, false);
                }
                Ok(serde_json::to_value(mon.end(sys, db)?)?)
            }
            "eraseTrace" => {
                ensure!(r.flag && self.monitor.lock().unwrap().is_none(), "请先结束跟踪并单独确认清除记录");
                db.erase_trace(&r.id)?;
                Ok(json!(true))
            }
            "traces" => {
                // Wait until single-instance arbitration has completed and never consume an active draft.
                if let Ok(_idle) = self.begin_write()
                    && self.monitor.lock().unwrap().is_none()
                {
                    crate::monitor::recover_interrupted(db)?;
                }
                Ok(serde_json::to_value(db.all::<Trace>("trace_headers", 200)?)?)
            }
            "traceFor" => {
                let app = self.apps(&[r.id])?.remove(0);
                let id = db.get::<String>("traced", &digest(app.stable()))?.context("没有跟踪记录")?;
                Ok(serde_json::to_value(self.trace(&id)?)?)
            }
            "trace" => Ok(serde_json::to_value(self.trace(&r.id)?)?),
            "setPrimary" => {
                let mut trace = self.trace(&r.id)?;
                let app = trace.apps.iter().find(|a| a.id == r.extra).context("目标不属于本次跟踪")?;
                ensure!(self.monitor.lock().unwrap().is_none(), "请先结束正在进行的跟踪");
                if trace.trial {
                    let app = app.clone();
                    trace.choose_trial_app(sys, &app, &self.all())?;
                    db.save_trace(&trace, true, None)?;
                } else {
                    trace.primary = app.id.clone();
                    trace.title = app.name.clone();
                    db.save_trace(&trace, false, None)?;
                }
                Ok(serde_json::to_value(trace)?)
            }
            "trialDecision" => {
                ensure!(self.monitor.lock().unwrap().is_none(), "请先保存正在记录的阶段");
                let mut trace = self.trace(&r.id)?;
                ensure!(trace.trial && !trace.interrupted && trace.decision.is_empty(), "试用未开始或已结束");
                let action = match r.mode.as_str() {
                    "keep" => "保留软件并结束记录",
                    "review" => "仅查看变化",
                    "uninstall" => {
                        ensure!(
                            !trace.primary.is_empty()
                                && !trace.stale.contains(&trace.primary)
                                && self.all().iter().any(|a| a.id == trace.primary
                                    && !a.protected()
                                    && !trace.updates.contains(&a.stable())),
                            "请先确认仍在清单中的试用软件"
                        );
                        "结束试用并进入卸载预演"
                    }
                    _ => bail!("无效的试用决定"),
                };
                trace.decision = r.mode;
                trace.decided_at = now();
                db.save_trace(&trace, false, None)?;
                let _ = db.log("monitor", action, &trace.title, &trace.id, "ok");
                Ok(json!(trace))
            }
            "familyList" => crate::family::catalog(db, &self.all()),
            "familyChange" => {
                crate::family::change(db, &self.apps(&r.ids)?, &r.name)?;
                crate::family::catalog(db, &self.all())
            }
            "familyInspect" => crate::family::inspect(sys, db, &self.apps(&r.ids)?, &self.all(), job),
            "profiles" => self.show_profiles(r.paths),
            "knownProfiles" => Ok(json!(mods::tracked(db)?)),
            "forgetProfile" => {
                let path = mods::forget(db, &r.id)?;
                self.profiles.lock().unwrap().retain(|p| key(&p.path) != key(&path));
                Ok(json!(path))
            }
            "modCopy" => Ok(json!(mods::clone_without(sys, db, &self.profile(&r.id)?, &r.ids)?)),
            "modBackup" => Ok(json!(mods::protect_saves(sys, db, &self.profile(&r.id)?, job)?)),
            "history" => Ok(serde_json::to_value(db.all::<Event>("events", 5000)?)?),
            "recycleOpen" => {
                ensure!(!sys.is_lab(), "测试环境不会打开系统回收站");
                Command::new(sys.windows.join("explorer.exe")).arg("shell:RecycleBinFolder").spawn()?;
                Ok(Value::Null)
            }
            "reveal" => {
                let path = Path::new(&r.path);
                ensure!(local_path(path) && path.exists(), "找不到本地位置");
                let mut cmd = Command::new(System::production()?.windows.join("explorer.exe"));
                if path.is_file() || r.flag {
                    cmd.arg("/select,");
                }
                cmd.arg(path).spawn()?;
                Ok(Value::Null)
            }
            "settings" => {
                let file = match r.mode.as_str() {
                    "startup" => "ms-settings:startupapps",
                    "apps" => "ms-settings:appsfeatures",
                    "services" => "services.msc",
                    "tasks" => "taskschd.msc",
                    "recovery" => "rstrui.exe",
                    _ => bail!("未知设置项"),
                };
                let path = if file.starts_with("ms-settings") {
                    file.into()
                } else {
                    System::production()?.windows.join("System32").join(file)
                };
                let _apt = Apartment::init();
                unsafe {
                    use windows::{
                        Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
                        core::PCWSTR,
                    };
                    let h = ShellExecuteW(
                        None,
                        PCWSTR::null(),
                        PCWSTR(wide(path).as_ptr()),
                        PCWSTR::null(),
                        PCWSTR::null(),
                        SW_SHOWNORMAL,
                    );
                    ensure!((h.0 as usize) > 32, "系统未打开设置")
                }
                Ok(Value::Null)
            }
            "export" => self.report(&r, handle),
            "models" => {
                ensure!(!sys.is_lab(), "测试环境不连接本机模型");
                Ok(json!(assist::models()?))
            }
            "explain" => {
                ensure!(!sys.is_lab(), "测试环境不连接本机模型");
                let plan = self.plan_by_id(&r.id)?;
                Ok(json!(assist::explain(&plan, &r.name, &r.extra)?))
            }
            _ => bail!("不支持的操作"),
        }
    }
}

#[tauri::command]
pub fn set_exit_guard(state: State<'_, Weak<Engine>>, busy: bool) {
    if let Some(engine) = state.upgrade() {
        engine.set_ui_guard(busy);
    }
}

#[tauri::command]
pub async fn request(
    state: State<'_, Weak<Engine>>,
    app: AppHandle,
    token: String,
    input: Request,
    progress: Channel<Progress>,
) -> Result<Value, String> {
    let engine = state.upgrade().ok_or("轻卸正在退出")?;
    let job = Job { stop: Arc::new(AtomicBool::new(false)), channel: Some(progress) };
    {
        let mut map = engine.jobs.lock().unwrap();
        if map.len() > 64 || token.len() > 100 || map.contains_key(&token) {
            return Err("任务繁忙，请稍后重试".into());
        }
        map.insert(token.clone(), job.stop.clone());
    }
    let result = tauri::async_runtime::spawn_blocking(move || engine.handle(input, &job, Some(&app))).await;
    if let Some(engine) = state.upgrade() {
        engine.jobs.lock().unwrap().remove(&token);
    }
    result.map_err(|e| e.to_string())?.map_err(|e| format!("{e:#}"))
}
#[tauri::command]
pub fn cancel_task(state: State<'_, Weak<Engine>>, token: String) {
    if let Some(engine) = state.upgrade()
        && let Some(stop) = engine.jobs.lock().unwrap().get(&token)
    {
        stop.store(true, Ordering::Relaxed)
    }
}

#[cfg(test)]
mod exit_tests {
    use super::*;
    use crate::fixtures::Fixture;

    #[test]
    fn menu_status_is_read_only_while_changes_are_serialized() -> Result<()> {
        let f = Fixture::new()?;
        let app = Engine::new(f.sys.clone())?;
        let job = Job::default();
        let read = |group: &str, mode: &str| {
            app.handle(
                Request {
                    op: "integration".into(),
                    extra: group.into(),
                    mode: mode.into(),
                    flag: true,
                    ..Default::default()
                },
                &job,
                None,
            )
        };
        let lease = app.begin_write()?;
        for group in ["", "files"] {
            assert_eq!(read(group, "")?["enabled"], false);
            assert!(read(group, "set").is_err());
            assert!(read(group, "repair").is_err());
        }
        drop(lease);
        assert_eq!(read("files", "set")?["enabled"], true);
        assert_eq!(read("", "")?["enabled"], false);
        Ok(())
    }
    #[test]
    fn idle_exit_is_idempotent_and_stops_late_writes() -> Result<()> {
        let fixture = Fixture::new()?;
        let app = Engine::new(fixture.sys.clone())?;
        assert_eq!(app.prepare_exit(), Ok(()));
        assert_eq!(app.prepare_exit(), Ok(()));
        let request = Request { op: "startMonitor".into(), ..Default::default() };
        let failure = app.handle(request, &Job::default(), None).unwrap_err();
        assert!(failure.to_string().contains("正在退出"));
        assert!(app.monitor.lock().unwrap().is_none());
        Ok(())
    }

    #[test]
    fn a_dialog_or_write_blocks_exit_until_released() -> Result<()> {
        let fixture = Fixture::new()?;
        let app = Engine::new(fixture.sys.clone())?;
        app.set_ui_guard(true);
        assert_eq!(app.prepare_exit(), Err("ui"));
        let lease = app.begin_write()?;
        app.set_ui_guard(false); // WebView reload may drop the renderer guard.
        assert_eq!(app.prepare_exit(), Err("working"));
        drop(lease);
        assert_eq!(app.prepare_exit(), Ok(()));
        Ok(())
    }

    #[test]
    fn closing_cannot_discard_a_running_monitor() -> Result<()> {
        let fixture = Fixture::new()?;
        let app = Engine::new(fixture.sys.clone())?;
        let request =
            |op: &str| app.handle(Request { op: op.into(), ..Default::default() }, &Job::default(), None);
        let id = request("startMonitor")?["id"].clone();
        assert!(id.is_string());
        assert_eq!(app.prepare_exit(), Err("tracking"));
        assert_eq!(app.prepare_exit(), Err("tracking"));
        assert_eq!(request("status")?["id"], id);
        assert_eq!(request("stopMonitor")?["id"], id);
        assert_eq!(request("traces")?[0]["id"], id);
        assert_eq!(app.prepare_exit(), Ok(()));
        Ok(())
    }
}
