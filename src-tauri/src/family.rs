//! Display-only group corrections. Never used by the scanner to infer ownership.
use crate::{
    db::Db,
    evidence::Index,
    inventory::{self, App},
    monitor::Trace,
    platform::*,
    task::Job,
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use winreg::enums::KEY_READ;
type Overrides = BTreeMap<String, String>;
fn identity_key(a: &App) -> String {
    digest(format!("{}\0{}\0{}", a.stable(), key(&a.name), key(&a.publisher)))
}
pub fn group(a: &App) -> String {
    if a.publisher.trim().is_empty() {
        format!("one:{}", a.id)
    } else {
        format!("vendor:{}", a.publisher.trim().to_lowercase())
    }
}
pub fn catalog(db: &Db, apps: &[App]) -> Result<Value> {
    let overrides = db.get::<Overrides>("families", "groups")?.unwrap_or_default();
    let mut groups = BTreeMap::<String, Vec<&App>>::new();
    for a in apps.iter().filter(|a| a.kind != "orphan") {
        let custom = overrides.get(&identity_key(a));
        let id = custom.map(|v| format!("manual:{v}")).unwrap_or_else(|| group(a));
        groups.entry(id).or_default().push(a);
    }
    Ok(Value::Array(groups.into_iter().map(|(id,mut list)|{
        list.sort_by_cached_key(|a|a.name.to_lowercase());
        let manual=id.starts_with("manual:");
        let name=if manual{id[7..].to_owned()}else if id.starts_with("one:"){list[0].name.clone()}else{list[0].publisher.clone()};
        json!({"id":id,"name":name,"manual":manual,"members":list.iter().map(|a|&a.id).collect::<Vec<_>>()})
    }).collect()))
}
pub fn change(db: &Db, apps: &[App], label: &str) -> Result<()> {
    let name = label.trim();
    ensure!(
        !apps.is_empty()
            && apps.len() <= 500
            && name.chars().count() <= 64
            && !name.chars().any(char::is_control),
        "请选择软件并检查分组名称"
    );
    let mut map = db.get::<Overrides>("families", "groups")?.unwrap_or_default();
    for a in apps {
        if name.is_empty() {
            map.remove(&identity_key(a));
        } else {
            map.insert(identity_key(a), name.into());
        }
    }
    ensure!(map.len() <= 10000, "分组修正数量过多");
    db.save("families", "groups", &map)
}

pub fn inspect(sys: &System, db: &Db, apps: &[App], all: &[App], job: &Job) -> Result<Value> {
    let index = Index::build(sys, db, all, job, false)?;
    let traces = db.all::<Trace>("trace_headers", 200)?;
    let mut evidence = BTreeMap::<String, BTreeSet<String>>::new();
    let mut shared = BTreeMap::<String, BTreeSet<String>>::new();
    for a in apps {
        job.check()?;
        let lines = evidence.entry(a.id.clone()).or_default();
        if a.kind == "store" && !a.family.is_empty() {
            lines.insert(format!("商店包标识 · {}", a.family));
        }
        if a.kind == "desktop"
            && let Ok(k) = sys.reg(&a.registry, KEY_READ)
        {
            let parent = inventory::value(&k, "ParentKeyName");
            if !parent.is_empty() {
                let other = all.iter().find(|b| {
                    !b.registry.is_empty()
                        && b.registry.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case(&parent))
                });
                if let Some(b) = other {
                    lines.insert(format!("组件登记指向 {} · {}", b.name, parent));
                } else {
                    lines.insert(format!("父项登记 · {parent}"));
                }
            } else if a.msi
                && let Some(code) = a.registry.rsplit('\\').next()
            {
                lines.insert(format!("MSI 产品登记 · {code}"));
            }
        }
        if apps.iter().any(|b| {
            a.id != b.id
                && a.name.trim().eq_ignore_ascii_case(b.name.trim())
                && a.publisher == b.publisher
                && a.version != b.version
        }) {
            lines.insert("有同名的其他版本，分别核对".into());
        }
        for t in &traces {
            if t.apps.iter().any(|b| a.stable() == b.stable()) && (!t.trial || t.primary == a.id) {
                lines.insert(format!("跟踪过 · {} · 仅说明发生时间", t.title));
            }
        }
        let mut paths = index.paths_for(&a.id);
        if paths.is_empty() && !a.location.is_empty() {
            paths.push(a.location.clone())
        }
        for path in paths {
            if Path::new(&path).components().count() < 3 {
                continue;
            }
            for link in index.links(&path, &a.id) {
                let id = if link.path.len() >= path.len() { link.path.clone() } else { path.clone() };
                let consumers = shared.entry(id).or_default();
                consumers.insert(a.name.clone());
                consumers.insert(format!("{} · {}", link.name, link.relation));
                lines.insert(format!("与 {} 的{}范围重叠", link.name, link.relation));
            }
        }
        if lines.is_empty() {
            lines.insert("暂无明确的组件或共用证据".into());
        }
    }
    Ok(json!({"evidence":evidence,"shared":shared,"warnings":index.warnings}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn display_is_separate_from_dependencies() -> Result<()> {
        let f = Fixture::new()?;
        let db = Db::open(&f.sys)?;
        let a = App { id: uid(), name: "Visual Kit".into(), kind: "desktop".into(), ..Default::default() };
        let mut b = a.clone();
        b.id = uid();
        assert_ne!(group(&a), group(&b));
        let mut a = a;
        a.publisher = "Indigo".into();
        b.publisher = "Others".into();
        assert_ne!(group(&a), group(&b));
        let apps = [a.clone(), b.clone()];
        change(&db, &apps, "同组")?;
        assert_eq!(catalog(&db, &apps)?.as_array().unwrap().len(), 1);
        assert_eq!(inspect(&f.sys, &db, &apps, &apps, &Job::default())?["shared"], json!({}));
        change(&db, &apps[..1], "")?;
        assert_eq!(catalog(&db, &apps)?.as_array().unwrap().len(), 2);
        assert!(catalog(&db, &apps)?.as_array().unwrap().iter().any(|g| g["manual"] == true));
        change(&db, &apps[1..], "")?;
        let mut c = b.clone();
        c.id = uid();
        c.version = "2".into();
        let location = text(f.sys.local.join("SharedUpdate"));
        b.location = location.clone();
        c.location = location;
        let vendor = [b, c];
        assert_eq!(catalog(&db, &vendor)?.as_array().unwrap().len(), 1);
        let proof = inspect(&f.sys, &db, &vendor, &vendor, &Job::default())?;
        assert!(!proof["shared"].as_object().unwrap().is_empty());
        Ok(())
    }
}
