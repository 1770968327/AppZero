//! Read-only evidence. Neither a match nor a publisher group authorizes a change.
use crate::{
    db::Db,
    discover::Lookup,
    inventory::{self, App},
    locations, mods,
    platform::*,
    scan::Plan,
    startup,
    task::Job,
};
use anyhow::Result;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
};
use winreg::enums::KEY_READ;

#[derive(Clone, Debug, Serialize, PartialEq, Eq, Hash)]
pub struct Link {
    pub item: String,
    pub path: String,
    pub app: String,
    pub name: String,
    pub relation: String,
    pub source: String,
    pub level: String,
}

impl Link {
    pub fn new(path: &str, app: &str, name: &str, relation: &str, source: &str, level: &str) -> Self {
        Self {
            item: String::new(),
            path: path.into(),
            app: app.into(),
            name: name.into(),
            relation: relation.into(),
            source: source.into(),
            level: level.into(),
        }
    }
}
fn file_name(p: &str) -> String {
    Path::new(p).file_name().unwrap_or_default().to_string_lossy().into_owned()
}

pub struct Index {
    refs: BTreeMap<String, Vec<Link>>,
    pub warnings: Vec<String>,
}
impl Index {
    fn add(&mut self, link: Link) {
        if !link.path.is_empty() {
            self.refs.entry(key(&link.path)).or_default().push(link)
        }
    }
    pub fn build(sys: &System, db: &Db, apps: &[App], job: &Job, components: bool) -> Result<Self> {
        let mut idx = Self { refs: BTreeMap::new(), warnings: vec![] };
        for a in apps {
            job.check()?;
            if !a.location.is_empty() {
                idx.add(Link::new(&a.location, &a.id, &a.name, "安装位置", &a.registry, "candidate"));
            }
            let icon = inventory::icon_spec(&a.icon).0;
            for (path, rel) in [
                (icon, "图标或主程序"),
                (inventory::split_program(&a.command).map(|p| p.0).unwrap_or_default(), "卸载命令"),
            ] {
                if local_path(Path::new(&path)) {
                    idx.add(Link::new(&path, &a.id, &a.name, rel, &a.registry, "direct"));
                }
            }
            if a.kind == "store" && !a.family.is_empty() {
                idx.add(Link::new(
                    &text(sys.local.join("Packages").join(&a.family)),
                    &a.id,
                    &a.name,
                    "应用包目录",
                    &a.family,
                    "candidate",
                ));
            }
        }
        for l in locations::discover(sys, apps, job)? {
            idx.add(Link::new(&text(&l.path), &l.app, &l.name, "配置中指定", &l.source, "direct"));
        }
        let refs = mods::References::build(sys, db)?;
        if refs.uncertain > 0 {
            idx.warnings.push(format!("有 {} 份 ME3 配置无法复核，旧引用只用于保护。", refs.uncertain));
        }
        for (path, source) in refs.paths {
            let rel = if key(&source) == path { "ME3 配置" } else { "ME3 引用" };
            idx.add(Link::new(&path, "", &file_name(&source), rel, &source, "direct"));
        }
        if components {
            for (rel, res) in
                [("启动项", startup::items(sys, db, apps)), ("计划任务", startup::tasks(sys, apps, job))]
            {
                match res {
                    Ok(entries) => {
                        for c in entries {
                            if c.enabled && local_path(Path::new(&c.target)) {
                                idx.add(Link::new(&c.target, "", &c.name, rel, &c.source, "component"));
                            }
                        }
                    }
                    Err(_) => idx.warnings.push(format!("{rel}未完整读取，相关操作前请复核。")),
                }
            }
        }
        job.check()?;
        Ok(idx)
    }
    pub fn paths_for(&self, app: &str) -> Vec<String> {
        self.refs.values().flatten().filter(|link| link.app == app).map(|l| l.path.clone()).collect()
    }
    pub fn links(&self, path: &str, owner: &str) -> Vec<Link> {
        let k = key(path);
        let mut found = vec![];
        let mut distinct = HashSet::new();
        if k.is_empty() {
            return found;
        }
        let mut merge = |values: &[Link]| {
            for l in values {
                if !owner.is_empty() && l.app == owner {
                    continue;
                }
                let mut link = l.clone();
                if link.source.is_empty() {
                    link.source = link.path.clone()
                }
                if distinct.insert(link.clone()) {
                    found.push(link)
                }
            }
        };
        let mut ancestor = k.as_str();
        loop {
            if let Some(list) = self.refs.get(ancestor) {
                merge(list)
            }
            let Some((parent, _)) = ancestor.rsplit_once('\\') else { break };
            ancestor = parent;
        }
        let prefix = format!("{k}\\");
        for (name, list) in self.refs.range(prefix.clone()..) {
            if !name.starts_with(&prefix) {
                break;
            }
            merge(list)
        }
        found
    }
}

fn opener(sys: &System, target: &Path) -> Option<Link> {
    let ext = target.extension()?.to_str()?;
    if ext.len() > 64 || ext.contains(['\\', '/']) {
        return None;
    }
    let user = format!(r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}\UserChoice");
    let read = |location: &str, field: &str| {
        sys.reg(location, KEY_READ).ok().map(|reg| inventory::value(&reg, field)).filter(|v| !v.is_empty())
    };
    let roots = [r"HKCU\SOFTWARE\Classes", r"HKLM\SOFTWARE\Classes"];
    let class =
        read(&user, "ProgId").or_else(|| roots.iter().find_map(|p| read(&format!(r"{p}\.{ext}"), "")))?;
    if class.contains(['\\', '/']) {
        return None;
    }
    let exe = roots
        .iter()
        .find_map(|p| read(&format!(r"{p}\{class}\shell\open\command"), ""))
        .and_then(|cmd| inventory::split_program(&cmd).ok())
        .map(|p| file_name(&p.0))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| class.clone());
    Some(Link::new(
        &text(target),
        "",
        &exe,
        "打开方式",
        &format!(".{ext} → {class} · 打开方式不能证明归属"),
        "opener",
    ))
}

pub fn enrich_lookup(
    sys: &System,
    db: &Db,
    apps: &[App],
    hit: &mut Lookup,
    origin: &str,
    job: &Job,
) -> Result<()> {
    let idx = Index::build(sys, db, apps, job, true)?;
    hit.links = idx.links(&hit.path, "");
    hit.warnings = idx.warnings;
    if key(origin) != key(&hit.path) {
        hit.shortcut = origin.into();
    }
    let file = Path::new(&hit.path);
    if let Some(l) = opener(sys, file) {
        hit.links.push(l)
    }
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or_default().to_ascii_lowercase();
    if (file.is_dir() || matches!(ext.as_str(), "exe" | "dll" | "ocx" | "sys" | "com")) && file.exists() {
        let probe = App {
            kind: "desktop".into(),
            id: "probe".into(),
            name: "当前文件".into(),
            location: if file.is_dir() {
                hit.path.clone()
            } else {
                file.parent().map(text).unwrap_or_default()
            },
            ..Default::default()
        };
        for info in crate::relations::inspect(sys, std::slice::from_ref(&probe), apps, true, job)? {
            if within(&info.target, file) {
                hit.links.push(Link::new(
                    &info.target,
                    "",
                    &file_name(&info.root),
                    info.kind,
                    &info.root,
                    "registration",
                ));
            }
        }
    }
    for a in db.all::<App>("missing", 2000)? {
        if !a.location.is_empty() && a.owns_path(Path::new(&hit.path)) {
            hit.links.push(Link::new(&a.location, "", &a.name, "旧安装位置", &a.registry, "history"));
        }
    }
    for link in &hit.links {
        if link.app.is_empty() || hit.matches.iter().any(|m| m.id == link.app) {
            continue;
        }
        if let Some(a) = apps.iter().find(|a| a.id == link.app) {
            hit.matches.push(crate::discover::Match {
                id: a.id.clone(),
                name: a.name.clone(),
                reason: link.relation.clone(),
                path: link.path.clone(),
                rank: 80,
            });
        }
    }
    if !hit.matches.is_empty() {
        hit.portable = None;
    }
    Ok(())
}

// The runtime manifest is evidence of a declaration only. Never load a target library.
fn dependencies(app: &App, job: &Job) -> Result<Vec<Link>> {
    let mut out = vec![];
    let dir = Path::new(&app.location);
    if app.location.is_empty() || plain(dir).is_err() {
        return Ok(out);
    }
    let Ok(list) = fs::read_dir(dir) else { return Ok(out) };
    let mut seen = HashSet::new();
    for file in list.flatten().take(1500) {
        job.check()?;
        let path = file.path();
        let filename = text(file.file_name());
        if !filename.to_ascii_lowercase().ends_with(".deps.json")
            || plain(&path).is_err()
            || !path.metadata().is_ok_and(|m| m.len() <= 4_194_304)
        {
            continue;
        }
        let Some(v) = fs::read(&path).ok().and_then(|s| serde_json::from_slice::<serde_json::Value>(&s).ok())
        else {
            continue;
        };
        let Some(targets) = v.get("targets").and_then(|v| v.as_object()) else { continue };
        for pkg in targets.values().filter_map(|v| v.as_object()).flat_map(|o| o.values()) {
            for section in ["runtime", "native", "runtimeTargets"] {
                let Some(refs) = pkg.get(section).and_then(|v| v.as_object()) else { continue };
                for name in refs.keys() {
                    let rel = PathBuf::from(name);
                    if !rel.components().all(|p| matches!(p, std::path::Component::Normal(_)))
                        || !name.to_ascii_lowercase().ends_with(".dll")
                    {
                        continue;
                    }
                    let Some(leaf) = rel.file_name() else { continue };
                    if !seen.insert(key(&rel)) {
                        continue;
                    }
                    let local = dir.join(leaf);
                    let state = if plain(&local).is_ok() && local.is_file() {
                        "同目录有同名文件，实际加载位置待核对"
                    } else {
                        "只匹配清单声明，实际加载位置未知"
                    };
                    out.push(Link::new(
                        &text(&local),
                        &app.id,
                        &text(leaf),
                        "运行库声明",
                        &format!("{} · {section} · {name} · {state}", text(&path)),
                        "declaration",
                    ));
                    if out.len() >= 512 {
                        return Ok(out);
                    }
                }
            }
        }
    }
    Ok(out)
}

pub fn annotate(sys: &System, db: &Db, apps: &[App], plan: &mut Plan, job: &Job) -> Result<()> {
    if plan.mode == "entry" {
        return Ok(());
    }
    let full = matches!(plan.mode.as_str(), "normal" | "force" | "analyse" | "remains");
    let index = Index::build(sys, db, apps, job, full)?;
    plan.links.retain(|l| l.level == "registration");
    for w in index.warnings.iter() {
        if !plan.warnings.contains(w) {
            plan.warnings.push(w.clone())
        }
    }
    for item in &mut plan.items {
        job.check()?;
        if item.registry {
            continue;
        }
        for mut link in index.links(&item.path, &item.app_id) {
            if item.blocked.is_empty() && link.level == "component" {
                item.blocked = format!("仍有{}引用 · {}。请先核对启动目标", link.relation, link.name);
            }
            link.item = item.id.clone();
            plan.links.push(link)
        }
    }
    let mut views = HashSet::new();
    if full {
        for a in &plan.apps {
            if !a.location.is_empty() && !a.protected() && views.insert(key(&a.location)) {
                let libs = dependencies(a, job)?;
                if libs.len() == 512 {
                    plan.warnings.push(format!("{} 的运行库清单仅展开前 512 条", a.name))
                }
                plan.links.extend(libs)
            }
        }
    }
    let mut seen = HashSet::new();
    plan.links.retain(|l| seen.insert(l.clone()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{discover, fixtures::Fixture, scan};
    #[test]
    fn same_root_many_consumers_and_default_not_owner() -> Result<()> {
        let f = Fixture::new()?;
        f.register("Studio Alpha", "missing")?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let job = Job::default();
        let mut apps = inventory::desktop(sys)?;
        let mut b = apps[0].clone();
        b.name = "Studio Beta".into();
        b.id = uid();
        let mut c = b.clone();
        c.id = uid();
        c.name = "Studio Gamma".into();
        apps.extend([b, c]);
        let root = Path::new(&apps[0].location);
        let path = root.join("画笔.bin");
        fs::write(&path, b"data")?;
        let svc = f.reg(r"HKLM\SYSTEM\CurrentControlSet\Services\SharedService")?;
        svc.set_value("ImagePath", &text(root.join("helper.exe")))?;
        f.reg(r"HKCU\SOFTWARE\Classes\.bin")?.set_value("", &"Test.Binary")?;
        fs::write(root.join("app.deps.json"), r#"{"targets":{"x":{"pkg":{"runtime":{"Paint.dll":{}}}}}}"#)?;
        let mut plan = scan::plan(sys, &apps, &apps, "analyse", &job)?;
        annotate(sys, &db, &apps, &mut plan, &job)?;
        assert_eq!(
            plan.links.iter().filter(|x| x.level == "registration" && x.path.contains("helper.exe")).count(),
            3
        );
        assert!(plan.links.iter().any(|x| x.level == "declaration" && x.name == "Paint.dll"));
        let item = plan.items.iter().find(|it| it.kind == "install").unwrap();
        assert!(!item.blocked.is_empty());
        assert_eq!(plan.links.iter().filter(|x| x.item == item.id && x.relation == "安装位置").count(), 2);
        let mut hit = discover::lookup(sys, &text(&path), &apps)?;
        enrich_lookup(sys, &db, &apps, &mut hit, &text(&path), &job)?;
        assert_eq!(hit.matches.len(), 3);
        assert!(hit.links.iter().any(|l| l.level == "opener" && l.app.is_empty()));
        Ok(())
    }
}
