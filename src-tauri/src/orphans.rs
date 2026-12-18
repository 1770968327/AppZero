//! Residue predating the first AppZero snapshot. Mere absence from the
//! uninstall list is weak evidence. Only a stale, precise installation
//! reference and a recognized cache structure make an item reviewable.
use crate::{
    inventory::{self, App},
    platform::*,
    scan, tree,
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};
use winreg::enums::KEY_READ;

fn stale_location(sys: &System, name: &str) -> Option<(String, String)> {
    let reg = format!(r"HKCU\SOFTWARE\{name}");
    let k = sys.reg(&reg, KEY_READ).ok()?;
    for field in ["InstallLocation", "InstallDir", "InstallPath", "ExePath"] {
        let path = PathBuf::from(expand(inventory::value(&k, field).trim_matches('"')));
        if !local_path(&path)
            || plain(&path).is_err()
            || sys.guarded(&path)
            || !path.try_exists().is_ok_and(|v| !v)
        {
            continue;
        }
        let dir = if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            path.parent()?
        } else {
            &path
        };
        if dir.components().count() < 3 || !dir.parent().is_some_and(|p| p.is_dir() && plain(p).is_ok()) {
            continue;
        }
        if dir.file_name().is_some_and(|n| scan::normalized(&n.to_string_lossy()) == scan::normalized(name)) {
            return Some((format!(r"{reg}\{field}"), text(&path)));
        }
    }
    None
}
pub fn inspect(sys: &System, dir: &Path, all: &[App]) -> Option<(App, bool)> {
    if ![sys.local.as_path(), sys.roaming.as_path()].contains(&dir.parent()?)
        || sys.guarded(dir)
        || plain(dir).is_err()
        || !dir.is_dir()
    {
        return None;
    }
    let name = dir.file_name()?.to_str()?;
    let n = scan::normalized(name);
    if n.len() < 5 || !scan::useful(name) {
        return None;
    }
    if all.iter().any(|a| {
        a.owns_path(dir)
            || !a.location.is_empty() && within(&a.location, dir)
            || scan::aliases(a).iter().any(|alias| scan::normalized(alias) == n)
            || [a.publisher.as_str(), a.family.as_str()]
                .iter()
                .any(|s| !s.is_empty() && scan::normalized(s) == n)
    }) {
        return None;
    }
    let mut caches = 0;
    for ent in fs::read_dir(dir).ok()?.take(800) {
        let ent = ent.ok()?;
        let ty = ent.file_type().ok()?;
        if ty.is_symlink() {
            return None;
        }
        let leaf = ent.file_name().to_string_lossy().to_ascii_lowercase();
        if ty.is_file() && (leaf.ends_with(".exe") || leaf.ends_with(".com"))
            || ty.is_dir() && matches!(leaf.as_str(), "program" | "bin" | "application" | "apps")
        {
            return None;
        }
        if ty.is_dir() && tree::cache_name(&leaf) && plain(&ent.path()).is_ok() {
            caches += 1
        }
    }
    if caches == 0 {
        return None;
    }
    let stale = stale_location(sys, name);
    if stale.is_none() && !scan::has_settings(dir) {
        return None;
    }
    let evidence = stale
        .as_ref()
        .map(|(k, p)| {
            format!(
                "{k} 指向已不存在的位置 {p}，父目录可访问。未发现现有软件登记，找到 {caches} 个缓存目录。"
            )
        })
        .unwrap_or_else(|| {
            format!("发现程序设置与 {caches} 个缓存目录，清单中没有明确对应项。可能仍在使用，仅供核对。")
        });
    let id = format!("orphan:{}", digest(format!("{}\0{:?}", key(dir), stale)));
    Some((
        App {
            id,
            kind: "orphan".into(),
            name: name.into(),
            location: text(dir),
            issue: evidence,
            ..App::default()
        },
        stale.is_some(),
    ))
}
pub fn recheck(sys: &System, app: &App, all: &[App]) -> Result<()> {
    let (fresh, verified) =
        inspect(sys, Path::new(&app.location), all).context("残留线索已变化，可能已重装，请重新扫描")?;
    ensure!(verified && app.kind == "orphan" && fresh.id == app.id, "缺少独立的失效位置证据，请重新扫描");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Db, execute, fixtures::Fixture, task::Job};
    #[test]
    fn requires_separate_proof_and_checks_reinstall() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let j = Job::default();
        let dir = sys.local.join("Tiny Canvas");
        let cache = dir.join("Cache");
        fs::create_dir_all(&cache)?;
        fs::write(cache.join("render"), b"image")?;
        fs::write(dir.join("settings.ini"), b"custom")?;
        fs::write(dir.join("progress.sav"), b"user")?;
        assert!(!inspect(sys, &dir, &[]).unwrap().1);
        let stale = sys.programs[0].join("Tiny Canvas");
        f.reg(r"HKCU\SOFTWARE\Tiny Canvas")?.set_value("InstallLocation", &text(&stale))?;
        let (app, confirmed) = inspect(sys, &dir, &[]).unwrap();
        assert!(confirmed);
        let p = scan::plan(sys, &[app], &[], "orphan", &j)?;
        assert_eq!(p.items.len(), 1);
        let item = &p.items[0];
        assert_eq!(item.path, text(&cache));
        f.register("Tiny Canvas", "missing")?;
        let result = execute::apply(sys, &db, &p, std::slice::from_ref(&item.id), "isolate", &[], &j)?;
        assert!(!result[0].ok);
        assert_eq!(fs::read(cache.join("render"))?, b"image");
        assert_eq!(fs::read(dir.join("progress.sav"))?, b"user");
        Ok(())
    }
}
