//! Declarative, version-bound rules over app-owned cache and log directories.
//! Neither the editor nor a rule contains a writable path or executable command.
use crate::{
    db::Db,
    engine::Request,
    evidence::Index,
    execute,
    inventory::{self, App},
    locations,
    platform::*,
    scan::{self, Item, Plan},
    task::Job,
    tree,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use walkdir::WalkDir;
const MAX_FILES: usize = 20000;

#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Spec {
    name: String,
    folder: String,
    extensions: Vec<String>,
    days: u32,
    min_kb: u32,
    exclude: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Revision {
    spec: Spec,
    app_id: String,
    app_name: String,
    version: String,
    fingerprint: String,
    root: Folder,
    time: i64,
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Entry {
    id: String,
    enabled: bool,
    revisions: Vec<Revision>,
}
impl Entry {
    fn latest(&self) -> Result<&Revision> {
        self.revisions.last().context("规则没有版本")
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Folder {
    id: String,
    path: String,
    label: String,
    identity: String,
}
fn valid_spec(s: &Spec) -> Result<()> {
    ensure!(
        !s.name.trim().is_empty() && s.name.chars().count() <= 60 && !s.name.chars().any(char::is_control),
        "请输入简短的规则名称"
    );
    ensure!(
        !s.extensions.is_empty()
            && s.extensions.len() <= 6
            && s.extensions
                .iter()
                .all(|e| matches!(e.as_str(), "log" | "tmp" | "cache" | "temp" | "etl" | "trace")),
        "仅支持日志、跟踪与临时缓存扩展名"
    );
    ensure!(s.days <= 36500 && s.min_kb <= 1024 * 1024 * 64, "日期或大小超过范围");
    ensure!(
        s.exclude.len() <= 50
            && s.exclude.iter().all(|w| !w.trim().is_empty()
                && w.chars().count() <= 80
                && !w.chars().any(char::is_control)
                && !w.contains([':', '*', '?', '|', '<', '>'])
                && !w.contains("..")),
        "排除词只能使用普通名称或相对目录片段"
    );
    Ok(())
}
fn private(p: &Path) -> bool {
    let name = text(p.file_name().unwrap_or_default()).to_lowercase();
    tree::private_name(p)
        || [
            "save",
            "profile",
            "crash",
            "backup",
            "password",
            "wallet",
            "credential",
            "token",
            "plugin",
            "存档",
            "备份",
            "用户数据",
            "崩溃",
        ]
        .iter()
        .any(|v| name.contains(v))
}
fn roots(sys: &System, app: &App, apps: &[App], job: &Job) -> Result<Vec<Folder>> {
    ensure!(
        !app.protected() && matches!(app.kind.as_str(), "desktop" | "portable" | "store"),
        "此软件受保护"
    );
    if app.kind == "portable" {
        crate::discover::validate_portable(app)?
    } else {
        ensure!(
            inventory::refresh_one(sys, app)?.is_some_and(|a| a.fingerprint() == app.fingerprint()),
            "登记已变更，请刷新软件清单"
        )
    }
    if let Some(reason) = scan::family_dependency(app, apps) {
        bail!("{reason}")
    }
    let mut bases: Vec<(&str, PathBuf)> = vec![];
    if app.kind == "store" && !app.family.is_empty() && !app.family.contains(['/', '\\', ':']) {
        bases.push(("应用包", sys.local.join("Packages").join(&app.family)))
    } else {
        if !app.location.is_empty() {
            bases.push(("程序内", PathBuf::from(&app.location)))
        }
        if scan::useful(&app.name) && !app.name.contains(['/', '\\', ':']) {
            for (label, parent) in [("本地数据", &sys.local), ("漫游数据", &sys.roaming)] {
                let root = parent.join(&app.name);
                if root.is_dir() && plain(&root).is_ok() && scan::has_settings(&root) {
                    bases.push((label, root))
                }
            }
        }
    }
    let assigned = locations::discover(sys, apps, job)?;
    let mut found = BTreeMap::new();
    let mut insert = |p: &Path, label: &str| {
        if !p.is_dir()
            || plain(p).is_err()
            || sys.guarded(p)
            || private(p)
            || scan::path_dependency(app, p, apps).is_some()
            || locations::shared(app, p, &assigned).is_some()
        {
            return;
        }
        if let Ok((ident, _, _)) = identity(p) {
            let id = digest(format!("{}\0{}", app.id, key(p)));
            found.insert(id.clone(), Folder { id, path: text(p), label: label.into(), identity: ident });
        }
    };
    for (label, root) in bases {
        if plain(&root).is_err() || sys.guarded(&root) || root.components().count() < 3 || !root.is_dir() {
            continue;
        }
        let mut it = WalkDir::new(&root).min_depth(1).max_depth(3).follow_links(false).into_iter();
        let mut examined = 0;
        while let Some(next) = it.next() {
            examined += 1;
            if examined > 5000 {
                break;
            }
            if examined % 100 == 1 {
                job.check()?
            }
            let Ok(entry) = next else { continue };
            let p = entry.path();
            if !entry.file_type().is_dir() {
                continue;
            }
            if private(p) || plain(p).is_err() {
                it.skip_current_dir();
                continue;
            }
            let leaf = text(entry.file_name());
            if tree::cache_name(&leaf) {
                insert(p, label);
                it.skip_current_dir();
            } else if ![
                "data",
                "user data",
                "localstate",
                "local",
                "appdata",
                "runtime",
                "userdata",
                "logs",
                "cache",
            ]
            .contains(&leaf.to_lowercase().as_str())
            {
                it.skip_current_dir()
            }
        }
    }
    for loc in &assigned {
        if loc.app == app.id && loc.cache && tree::cache_name(&text(loc.path.file_name().unwrap_or_default()))
        {
            insert(&loc.path, "配置指定")
        }
    }
    Ok(found.into_values().collect())
}
fn app_for<'a>(apps: &'a [App], id: &str) -> Result<&'a App> {
    apps.iter().find(|a| a.id == id).context("找不到适用软件，请刷新清单或重新识别绿色程序")
}
fn read(db: &Db, id: &str) -> Result<Entry> {
    db.get("clean_rules", id)?.context("规则已变更或不存在")
}
fn revision(sys: &System, apps: &[App], app: &App, spec: Spec, job: &Job) -> Result<Revision> {
    valid_spec(&spec)?;
    let root = roots(sys, app, apps, job)?
        .into_iter()
        .find(|v| v.id == spec.folder)
        .context("该位置不可用或不再专属，请重新选择")?;
    Ok(Revision {
        spec,
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        version: app.version.clone(),
        fingerprint: app.fingerprint(),
        root,
        time: now(),
    })
}
struct Preview {
    plan: Plan,
    rules: Vec<Entry>,
    draft: Option<Revision>,
    ignored: Vec<String>,
    visited: usize,
}
impl Preview {
    fn report(&self) -> Value {
        json!({"id":self.plan.id,"items":self.plan.items,"ignored":self.ignored,"skipped":self.plan.skipped,"checked":self.visited,"draft":self.draft.is_some()})
    }
    fn skip(&mut self, p: &Path, reason: &str) {
        self.plan.skipped += 1;
        if self.ignored.len() < 200 {
            self.ignored.push(format!("{} · {}", reason, text(p)))
        }
    }
}

fn matches_file(s: &Spec, p: &Path, meta: &fs::Metadata) -> bool {
    let ext = p.extension().and_then(|v| v.to_str()).unwrap_or("").to_ascii_lowercase();
    s.extensions.contains(&ext)
        && meta.len() >= u64::from(s.min_kb) * 1024
        && meta
            .modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() >= u64::from(s.days) * 86400)
}
fn inspect(
    sys: &System,
    db: &Db,
    apps: &[App],
    entries: Vec<Entry>,
    draft: Option<Revision>,
    job: &Job,
) -> Result<Preview> {
    let mut preview = Preview {
        plan: Plan { id: uid(), created: now(), mode: "rules".into(), ..Default::default() },
        rules: entries.clone(),
        draft: draft.clone(),
        ignored: vec![],
        visited: 0,
    };
    let mut revisions = vec![];
    for entry in &entries {
        ensure!(entry.enabled, "规则已停用");
        revisions.push(entry.latest()?)
    }
    if let Some(rev) = draft.as_ref() {
        revisions.push(rev)
    }
    ensure!(!revisions.is_empty() && revisions.len() <= 50, "请选 1 至 50 条规则");
    let refs = Index::build(sys, db, apps, job, true)?;
    let mut seen = HashSet::new();
    let mut folders = BTreeMap::<String, Vec<&Revision>>::new();
    for v in &revisions {
        valid_spec(&v.spec)?;
        let a = app_for(apps, &v.app_id)?;
        ensure!(a.fingerprint() == v.fingerprint, "{} 版本或位置发生变化，请编辑规则重新试算", v.app_name);
        if !preview.plan.apps.iter().any(|b| b.id == a.id) {
            preview.plan.apps.push(a.clone())
        }
        folders.entry(v.root.id.clone()).or_default().push(v);
    }
    for group in folders.values() {
        let revision = group[0];
        let a = app_for(apps, &revision.app_id)?;
        let available = roots(sys, a, apps, job)?;
        ensure!(
            group.iter().all(|r| available.contains(&r.root) && r.spec.folder == r.root.id),
            "目录身份变化或不再专属，请重新试算"
        );
        let root = Path::new(&revision.root.path);
        job.report("试算清理规则", text(root), preview.visited as u64, 0);
        let mut dir = WalkDir::new(root).min_depth(1).follow_links(false).into_iter();
        while let Some(next) = dir.next() {
            job.check()?;
            preview.visited += 1;
            ensure!(preview.visited <= MAX_FILES, "本次检查超过 2 万个项目，请分批缩小范围");
            let Ok(e) = next else {
                preview.skip(root, "部分位置不可读");
                continue;
            };
            let p = e.path();
            let folder = e.file_type().is_dir();
            let protected = private(p) || plain(p).is_err() || sys.guarded(p);
            if protected || folder {
                if protected {
                    if folder {
                        dir.skip_current_dir()
                    }
                    preview.skip(p, "个人资料、链接或保护目录")
                }
                continue;
            }
            if !seen.insert(key(p)) {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(p) else {
                preview.skip(p, "无法读取属性");
                continue;
            };
            let rel = key(p.strip_prefix(root)?);
            if !meta.is_file()
                || group.iter().any(|r| r.spec.exclude.iter().any(|word| rel.contains(&word.to_lowercase())))
            {
                preview.skip(p, "排除条件");
                continue;
            }
            let matches = group
                .iter()
                .filter(|r| matches_file(&r.spec, p, &meta))
                .map(|r| r.spec.name.as_str())
                .collect::<Vec<_>>();
            if matches.is_empty() {
                continue;
            }
            if !refs.links(&text(p), &a.id).is_empty() || scan::path_dependency(a, p, apps).is_some() {
                preview.skip(p, "存在其他引用");
                continue;
            }
            use std::os::windows::fs::OpenOptionsExt;
            if fs::OpenOptions::new().read(true).share_mode(0).open(p).is_err() {
                preview.skip(p, "文件正在使用或不可读");
                continue;
            }
            let Ok(st) = tree::inspect(p, job) else {
                job.check()?;
                preview.skip(p, "无法核对内容");
                continue;
            };
            if st.incomplete
                || st.uncopyable
                || !st.protected.is_empty()
                || st.private > 0
                || !st.hard_links.is_empty()
            {
                preview.skip(p, "文件受保护或有硬链接");
                continue;
            }
            let mut item = Item::new(a, "cache", &text(p), &matches.join(" · "));
            item.files = 1;
            item.bytes = st.used;
            item.logical = st.logical;
            item.cache_bytes = st.used;
            item.fingerprint = st.fingerprint;
            preview.plan.items.push(item)
        }
    }
    Ok(preview)
}

#[derive(Default)]
pub struct Desk(Mutex<Option<Preview>>);
impl Desk {
    pub fn handle(&self, sys: &System, db: &Db, apps: &[App], r: &Request, job: &Job) -> Result<Value> {
        let list = || -> Result<Value> { Ok(json!(db.all::<Entry>("clean_rules", 2000)?)) };
        match r.op.as_str() {
            "ruleList" => list(),
            "ruleFolders" => Ok(json!(roots(sys, app_for(apps, &r.id)?, apps, job)?)),
            "ruleTest" | "rulePreview" => {
                let draft = if r.op == "ruleTest" {
                    let spec: Spec = serde_json::from_str(&r.query).context("规则结构不支持")?;
                    Some(revision(sys, apps, app_for(apps, &r.id)?, spec, job)?)
                } else {
                    None
                };
                let mut entries = vec![];
                if draft.is_none() {
                    ensure!(r.ids.len() <= 50, "请分批试算");
                    for id in &r.ids {
                        entries.push(read(db, id)?)
                    }
                }
                let result = inspect(sys, db, apps, entries, draft, job)?;
                let value = result.report();
                *self.0.lock().unwrap() = Some(result);
                Ok(value)
            }
            "ruleSave" | "ruleApply" => {
                let mut state = self.0.lock().unwrap();
                let old = state
                    .as_ref()
                    .filter(|p| p.plan.id == r.id && !p.plan.expired())
                    .context("试算已失效，请重新核对")?;
                if r.op == "ruleSave" {
                    let rev = old.draft.clone().context("请先试算编辑中的规则")?;
                    let mut entry = if r.extra.is_empty() {
                        ensure!(db.all::<Entry>("clean_rules", 2000)?.len() < 2000, "保存的规则已达上限");
                        Entry { id: uid(), enabled: true, revisions: vec![] }
                    } else {
                        let e = read(db, &r.extra)?;
                        ensure!(e.latest()?.app_id == rev.app_id, "规则不能改绑到其他软件");
                        e
                    };
                    ensure!(entry.revisions.len() < 200, "已达 200 个版本，请另存副本");
                    entry.revisions.push(rev);
                    db.save("clean_rules", &entry.id, &entry)?;
                    *state = None;
                    return list();
                }
                ensure!(old.draft.is_none(), "试算不能执行，请先保存规则");
                let chosen = old.plan.find(&r.ids, false)?;
                for entry in &old.rules {
                    ensure!(entry == &read(db, &entry.id)?, "规则已更改，请重新预演")
                }
                let mut current = inventory::desktop(sys)?;
                current.extend(inventory::store(sys)?);
                current.extend(apps.iter().filter(|a| a.kind == "portable").cloned());
                let new = inspect(sys, db, &current, old.rules.clone(), None, job)?;
                let paths =
                    new.plan.items.iter().map(|i| (&i.path, &i.fingerprint)).collect::<BTreeMap<_, _>>();
                ensure!(
                    chosen.iter().all(|i| paths.get(&i.path) == Some(&&i.fingerprint)),
                    "文件、权限或引用已变化，整批保留，请重新试算"
                );
                job.check()?;
                let old = state.take().unwrap();
                drop(state);
                Ok(json!(execute::apply(sys, db, &old.plan, &r.ids, "isolate", &current, job)?))
            }
            "ruleToggle" | "ruleRollback" => {
                let mut entry = read(db, &r.id)?;
                if r.op == "ruleToggle" {
                    entry.enabled = r.flag
                } else {
                    let index = r.extra.parse::<usize>()?;
                    ensure!(entry.revisions.len() < 200, "已达版本上限，请另存");
                    let mut old = entry.revisions.get(index).context("版本不存在")?.clone();
                    old.time = now();
                    entry.revisions.push(old);
                }
                db.save("clean_rules", &entry.id, &entry)?;
                *self.0.lock().unwrap() = None;
                list()
            }
            _ => bail!("不支持的规则操作"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn versioned_rules_guard_saves_and_late_changes() -> Result<()> {
        let f = Fixture::new()?;
        f.seed()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let apps = inventory::desktop(sys)?;
        let app = apps.iter().find(|a| a.name == "Prism Studio").unwrap();
        let cache = sys.local.join(&app.name).join("Cache");
        let keep = cache.join("keep.sav");
        let file = cache.join("render.log");
        fs::write(&keep, b"save")?;
        fs::write(&file, b"trace")?;
        fs::write(cache.join("important.log"), b"personal")?;
        let desk = Desk::default();
        let call = |r: Request| desk.handle(sys, &db, &apps, &r, &Job::default());
        let folder =
            roots(sys, app, &apps, &Job::default())?.into_iter().find(|p| p.path == text(&cache)).unwrap();
        let mut spec = Spec {
            name: "日志".into(),
            folder: folder.id,
            extensions: vec!["log".into()],
            days: 0,
            min_kb: 0,
            exclude: vec!["important".into()],
        };
        let test = |s: &Spec| {
            call(Request {
                op: "ruleTest".into(),
                id: app.id.clone(),
                query: serde_json::to_string(s).unwrap(),
                ..Default::default()
            })
        };
        let mut seen = vec![];
        for n in 0..2 {
            spec.name = format!("应用日志 {n}");
            let p = test(&spec)?;
            assert_eq!(p["items"].as_array().unwrap().len(), 1);
            let save = call(Request {
                op: "ruleSave".into(),
                id: p["id"].as_str().unwrap().into(),
                ..Default::default()
            })?;
            seen =
                save.as_array().unwrap().iter().map(|row| row["id"].as_str().unwrap().to_owned()).collect();
        }
        let scan = || call(Request { op: "rulePreview".into(), ids: seen.clone(), ..Default::default() });
        let apply = |p: &Value| {
            call(Request {
                op: "ruleApply".into(),
                id: p["id"].as_str().unwrap().into(),
                ids: vec![p["items"][0]["id"].as_str().unwrap().into()],
                ..Default::default()
            })
        };
        let p = scan()?;
        assert_eq!(p["items"].as_array().unwrap().len(), 1);
        assert!(file.exists() && keep.exists());
        fs::write(&file, b"new data")?;
        assert!(apply(&p).is_err());
        let p = scan()?;
        call(Request { op: "ruleToggle".into(), id: seen[0].clone(), flag: false, ..Default::default() })?;
        assert!(apply(&p).is_err() && scan().is_err());
        spec.folder = r"..\Windows".into();
        assert!(test(&spec).is_err());
        spec.extensions = vec!["sav".into()];
        assert!(valid_spec(&spec).is_err());
        call(Request { op: "ruleToggle".into(), id: seen[0].clone(), flag: true, ..Default::default() })?;
        let result = apply(&scan()?)?;
        assert_eq!(result[0]["ok"], true, "{result}");
        assert!(!file.exists() && keep.exists() && cache.join("important.log").exists());
        Ok(())
    }
}
