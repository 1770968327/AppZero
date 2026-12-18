//! Extra locations explicitly named by application registrations or settings.
//! A registry path is evidence of *use*. It does not on its own give
//! permission to move the referenced folder.
use crate::{
    inventory::{self, App},
    platform::*,
    scan,
    task::Job,
    tree,
};
use anyhow::Result;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};
use winreg::enums::KEY_READ;

#[derive(Clone)]
pub struct Location {
    pub app: String,
    pub name: String,
    pub path: PathBuf,
    pub source: String,
    pub cache: bool,
}
impl Location {
    pub fn evidence(&self) -> String {
        format!("{} 中明确记录此位置{}", self.source, if self.cache { "，父目录与产品名一致" } else { "" })
    }
}
pub fn discover(sys: &System, apps: &[App], job: &Job) -> Result<Vec<Location>> {
    let mut out = vec![];
    let mut seen = HashSet::new();
    for app in apps.iter().filter(|a| a.kind == "desktop") {
        job.check()?;
        let mut roots = vec![app.registry.clone()];
        if scan::useful(&app.name) {
            for branch in [
                r"HKCU\SOFTWARE",
                r"HKLM\SOFTWARE",
                r"HKLM\SOFTWARE\WOW6432Node",
                r"HKCU\SOFTWARE\WOW6432Node",
            ] {
                roots.push(format!(r"{}\{}", branch, app.name));
                if scan::useful(&app.publisher) {
                    roots.push(format!(r"{}\{}\{}", branch, app.publisher, app.name))
                }
            }
        }
        let reg = roots.len();
        for n in 1..reg {
            let path = roots[n].clone();
            if sys.reg(&path, KEY_READ).is_ok() {
                roots.push(format!(r"{path}\Settings"));
                roots.push(format!(r"{path}\Options"));
            }
        }
        for branch in roots {
            if branch.is_empty() {
                continue;
            }
            let Ok(k) = sys.reg(&branch, KEY_READ) else { continue };
            for (value_name, is_cache) in [
                ("CachePath", true),
                ("CacheDir", true),
                ("CacheDirectory", true),
                ("LogPath", true),
                ("LogDir", true),
                ("LogsDirectory", true),
                ("UserDataDir", false),
                ("DataDirectory", false),
                ("DataPath", false),
                ("DataDir", false),
                ("ConfigPath", false),
                ("ConfigDir", false),
            ] {
                let raw = inventory::value(&k, value_name);
                if raw.is_empty() {
                    continue;
                }
                let path = PathBuf::from(expand(raw.trim_matches('"')));
                if !local_path(&path)
                    || path.components().count() < 3
                    || sys.guarded(&path)
                    || plain(&path).is_err()
                {
                    continue;
                }
                if !seen.insert((app.id.clone(), key(&path))) {
                    continue;
                }
                let product = |p: &Path| {
                    p.file_name().and_then(|s| s.to_str()).is_some_and(|s| {
                        scan::useful(s) && scan::normalized(s) == scan::normalized(&app.name)
                    })
                };
                let cache = is_cache
                    && path.parent().is_some_and(product)
                    && path.file_name().and_then(|s| s.to_str()).is_some_and(tree::cache_name);
                out.push(Location {
                    app: app.id.clone(),
                    name: app.name.clone(),
                    path,
                    source: format!(r"{branch}\{value_name}"),
                    cache,
                })
            }
        }
    }
    Ok(out)
}
pub fn shared(app: &App, p: &Path, locations: &[Location]) -> Option<String> {
    let path = key(p);
    locations
        .iter()
        .find(|r| r.app != app.id && (within(&path, &r.path) || within(&r.path, &path)))
        .map(|r| format!("{} 在 {} 中仍引用此位置", r.name, r.source))
}
/// Don't enumerate arbitrary unrelated directories just because a program
/// mentions them. Require product evidence in a recent path component.
pub fn product_path(a: &App, p: &Path) -> bool {
    let aliases = scan::aliases(a);
    p.ancestors().take(3).any(|c| {
        c.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|s| aliases.iter().any(|n| scan::normalized(n) == scan::normalized(s)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Db, execute, fixtures::Fixture, inventory, scan};
    use std::fs;
    #[test]
    fn extra_cache_requires_live_source_and_private_location() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let one = f.register("Lily Print", "missing")?;
        let two = f.register("ShapeMaker", "missing")?;
        let cache = f.root.join(r"External\Lily Print\Cache");
        fs::create_dir_all(&cache)?;
        fs::write(cache.join("temp.bin"), [4; 8192])?;
        f.reg(&one)?.set_value("CachePath", &text(&cache))?;
        let apps = inventory::desktop(sys)?;
        let target = apps.iter().find(|a| a.name == "Lily Print").unwrap();
        let j = Job::default();
        let p = scan::plan(sys, std::slice::from_ref(target), &apps, "cache", &j)?;
        let item = p.items.iter().find(|i| i.path == text(&cache)).unwrap();
        assert!(item.blocked.is_empty() && item.bytes > 0);
        let ids = std::slice::from_ref(&item.id);
        f.reg(&two)?.set_value("DataPath", &text(&cache))?;
        assert!(!execute::apply(sys, &db, &p, ids, "isolate", &apps, &j)?[0].ok);
        let p2 = scan::plan(sys, std::slice::from_ref(target), &apps, "cache", &j)?;
        assert!(p2.items[0].blocked.contains("ShapeMaker"));
        f.reg(&two)?.delete_value("DataPath")?;
        f.reg(&one)?.delete_value("CachePath")?;
        assert!(!execute::apply(sys, &db, &p, ids, "isolate", &apps, &j)?[0].ok);
        f.reg(&one)?.set_value("CachePath", &text(&cache))?;
        let ok = execute::apply(sys, &db, &p, ids, "isolate", &apps, &j)?;
        assert!(ok[0].ok && !cache.exists(), "{}", ok[0].message);
        let vault = crate::vault::Vault { sys, db: &db };
        vault.restore(&ok[0].record, false, &j)?;
        assert_eq!(fs::read(cache.join("temp.bin"))?, [4; 8192]);
        Ok(())
    }
}
