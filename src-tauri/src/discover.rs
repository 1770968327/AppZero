//! Reverse lookup and disk discovery. A match is evidence, never deletion authority.
use crate::{
    icons::file_details,
    inventory::{App, icon_spec, split_program},
    platform::*,
    task::Job,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::Instant,
};
use walkdir::WalkDir;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub id: String,
    pub name: String,
    pub reason: String,
    pub path: String,
    pub rank: u8,
}
#[derive(Clone, Serialize)]
pub struct Lookup {
    pub path: String,
    pub directory: String,
    pub matches: Vec<Match>,
    pub links: Vec<crate::evidence::Link>,
    pub warnings: Vec<String>,
    pub shortcut: String,
    pub portable: Option<App>,
}

pub fn lookup(sys: &System, path: &str, apps: &[App]) -> Result<Lookup> {
    let mut target = PathBuf::from(path.trim().trim_matches('"'));
    plain(&target)?;
    ensure!(target.exists(), "目标不存在或不可访问");
    if target.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
        target = PathBuf::from(shortcut(&target)?.0);
        plain(&target)?;
    }
    let mut matches = vec![];
    for a in apps {
        let same_file = |s: &str| !s.is_empty() && key(&target) == key(s);
        let score = if same_file(&icon_spec(&a.icon).0) {
            Some((100, "软件登记的图标或主程序"))
        } else if split_program(&a.command).is_ok_and(|(p, _)| same_file(&p)) {
            Some((100, "命中登记的卸载器"))
        } else if same_file(&a.location) {
            Some((98, "与安装位置完全一致"))
        } else if a.owns_path(&target) {
            Some((94, "位于软件安装目录内"))
        } else if !a.location.is_empty() && within(&a.location, &target) && target.parent().is_some() {
            Some((65, "该目录包含一个安装位置"))
        } else if !a.family.is_empty() && within(&target, sys.local.join("Packages").join(&a.family)) {
            Some((94, "商店应用专属包目录"))
        } else {
            None
        };
        if let Some((rank, msg)) = score {
            matches.push(Match {
                id: a.id.clone(),
                name: a.name.clone(),
                path: a.location.clone(),
                rank,
                reason: msg.into(),
            })
        }
    }
    matches.sort_by_key(|m| std::cmp::Reverse(m.rank));
    let portable = if matches.is_empty() && target.exists() {
        if target.is_dir() {
            portable_dir(sys, &target, apps, false)
        } else if target.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) {
            portable_exe(sys, &target, false)
        } else {
            None
        }
    } else {
        None
    };
    let directory = if target.is_dir() { text(&target) } else { text(target.parent().unwrap_or(&target)) };
    Ok(Lookup {
        path: text(target),
        directory,
        matches,
        portable,
        links: vec![],
        warnings: vec![],
        shortcut: String::new(),
    })
}
fn skip_exe(p: &Path) -> bool {
    let n = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    [
        "unins",
        "uninst",
        "installer",
        "setup",
        "update",
        "reporter",
        "crash",
        "service",
        "helper",
        "redist",
        "squirrel",
        "maintenancetool",
        "vcredist",
        "repair",
        "install",
        "bootstrapper",
        "elevate",
    ]
    .iter()
    .any(|s| n.contains(s))
}
fn portable_exe(sys: &System, exe: &Path, strict: bool) -> Option<App> {
    let dir = exe.parent()?;
    if !local_path(exe)
        || within(exe, &sys.windows)
        || within(exe, &sys.data)
        || plain(exe).is_err()
        || !exe.is_file()
    {
        return None;
    }
    if strict && (skip_exe(exe) || sys.guarded(dir)) {
        return None;
    }
    let (mut name, publisher, version) = file_details(exe);
    if name.is_empty() {
        name = exe.file_stem()?.to_str()?.to_string()
    }
    if name.trim().is_empty() {
        return None;
    }
    let blocked = if sys.guarded(dir) || skip_exe(exe) {
        "独立文件或受保护目录，仅供定位".into()
    } else {
        String::new()
    };
    Some(App {
        kind: "portable".into(),
        id: format!("file:{}", digest(key(exe))),
        name,
        publisher,
        version,
        icon: text(exe),
        location: text(dir),
        blocked,
        issue: "未发现系统卸载记录".into(),
        ..App::default()
    })
}
fn portable_dir(sys: &System, dir: &Path, apps: &[App], strict: bool) -> Option<App> {
    if apps.iter().any(|a| a.kind != "portable" && a.owns_path(dir)) {
        return None;
    }
    let name = dir.file_name()?.to_string_lossy().to_lowercase();
    let mut exes = fs::read_dir(dir)
        .ok()?
        .flatten()
        .take(1024)
        .filter_map(|e| {
            let p = e.path();
            if !p.extension()?.eq_ignore_ascii_case("exe") || skip_exe(&p) {
                return None;
            }
            let stem = p.file_stem()?.to_string_lossy().to_lowercase();
            let rank = if stem == name {
                3
            } else if name.contains(&stem) || stem.contains(&name) {
                2
            } else {
                1
            };
            Some((rank, e.metadata().ok()?.len(), p))
        })
        .collect::<Vec<_>>();
    exes.sort_by(|a, b| b.cmp(a));
    portable_exe(sys, &exes.first()?.2, strict)
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Findings {
    pub programs: Vec<App>,
    pub orphans: Vec<App>,
    pub profiles: Vec<String>,
    pub clues: Vec<Clue>,
    pub scanned: u64,
    pub skipped: u64,
    pub roots: Vec<String>,
    pub limited: bool,
}
#[derive(Serialize, Clone)]
pub struct Clue {
    pub path: String,
    pub reason: String,
    pub group: String,
}
fn skip(sys: &System, p: &Path) -> bool {
    if within(p, &sys.windows) || within(p, &sys.data) {
        return true;
    }
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    [
        "system volume information",
        "$recycle.bin",
        "node_modules",
        ".git",
        ".tools",
        "windowsapps",
        "recovery",
        "windows.old",
        "winsxs",
        "boot",
        ".appzero-vault",
        "wusystem",
        "$windows.~bt",
        "$winreagent",
        "driverstore",
        "onedrive",
    ]
    .contains(&name.as_str())
        || name.starts_with("onedrive - ")
}
pub fn roots(sys: &System, explicit: &[String], mode: &str) -> Vec<PathBuf> {
    if !explicit.is_empty() {
        return explicit.iter().map(PathBuf::from).collect();
    }
    if mode == "deep" && !sys.is_lab() {
        return disks().into_iter().filter(|d| !d.external).map(|d| PathBuf::from(d.root)).collect();
    }
    let mut paths =
        vec![sys.local.join("Programs"), sys.local.join(r"garyttierney\me3"), sys.home.join("Games")];
    if mode != "mods" {
        paths.extend(sys.programs.iter().cloned());
        paths.extend(sys.desktops());
        paths.extend(sys.menus());
        paths.extend([sys.local.clone(), sys.roaming.clone(), sys.shared.clone()]);
    }
    if !sys.is_lab() {
        for d in disks().into_iter().filter(|d| !d.external) {
            for sub in [
                "Games",
                "SteamLibrary",
                "Steam",
                "MOD",
                "Mods",
                "ME3",
                "游戏",
                "模组",
                "Portable",
                "工具",
                "软件",
                "Apps",
                "Tools",
                "Program Files",
                "Program Files (x86)",
            ] {
                paths.push(PathBuf::from(&d.root).join(sub))
            }
        }
    } else if let Some(base) = sys.home.parent() {
        paths.push(base.to_owned())
    }
    paths.into_iter().filter(|p| p.is_dir()).collect()
}

fn looks_like_mod(p: &Path) -> bool {
    let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    let par = p.parent().and_then(|s| s.file_name()).unwrap_or_default().to_string_lossy().to_lowercase();
    (matches!(
        p.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase().as_str(),
        "asi" | "mod" | "me2"
    ) || (name.ends_with(".dll")
        && matches!(par.as_str(), "mods" | "plugins" | "natives" | "bepinex" | "mod"))
        || (name.ends_with(".exe")
            && ["trainer", "修改器", "modengine", "modmanager", "me3.exe"].iter().any(|k| name.contains(k)))
        || matches!(
            name.as_str(),
            "modengine.toml" | "modengine2_launcher.exe" | "doorstop_config.ini" | "regulation.bin"
        ))
        && !name.is_empty()
}

pub fn discover(
    sys: &System,
    apps: &[App],
    mode: &str,
    requested: &[String],
    needle: &str,
    job: &Job,
) -> Result<Findings> {
    ensure!(matches!(mode, "quick" | "deep" | "portable" | "mods" | "clues"), "不支持的扫描模式");
    let mut result = Findings::default();
    let mut visited = HashSet::new();
    let mut found = HashSet::new();
    let locations = apps
        .iter()
        .filter(|a| !a.location.is_empty() && a.kind != "portable")
        .map(|a| key(&a.location))
        .collect::<HashSet<_>>();
    let mut last = Instant::now();
    let contains = needle.trim().to_lowercase();
    let mut names = HashMap::new();
    for a in apps {
        if a.name.chars().count() >= 4 {
            names.insert(a.name.to_lowercase(), a.name.clone());
        }
    }
    let roots = roots(sys, requested, mode);
    ensure!(!roots.is_empty(), "请选择要扫描的文件夹或磁盘");
    for base in roots {
        if plain(&base).is_err() || !base.is_dir() || skip(sys, &base) {
            result.skipped += 1;
            continue;
        }
        result.roots.push(text(&base));
        let depth = if mode == "deep" || !requested.is_empty() {
            usize::MAX
        } else if key(&base) == key(&sys.local)
            || key(&base) == key(&sys.roaming)
            || key(&base) == key(&sys.shared)
        {
            3
        } else if mode == "mods" {
            12
        } else {
            5
        };
        let mut it =
            WalkDir::new(&base).follow_links(false).follow_root_links(false).max_depth(depth).into_iter();
        while let Some(entry) = it.next() {
            job.check()?;
            let e = match entry {
                Ok(e) => e,
                Err(_) => {
                    result.skipped += 1;
                    continue;
                }
            };
            let path = e.path();
            result.scanned += 1;
            if last.elapsed().as_millis() >= 160 {
                job.report("正在扫描", text(path.parent().unwrap_or(path)), result.scanned, 0);
                last = Instant::now()
            }
            if result.scanned >= 8_000_000
                || result.clues.len() >= 3000
                || result.programs.len() >= 2000
                || result.profiles.len() > 1500
            {
                result.limited = true;
                return Ok(result);
            }
            if e.file_type().is_symlink()
                || e.file_type().is_dir() && e.metadata().map_or(true, |m| m.file_attributes() & 0x400 != 0)
            {
                result.skipped += 1;
                if e.file_type().is_dir() {
                    it.skip_current_dir()
                }
                continue;
            }
            let name = e.file_name().to_string_lossy().to_lowercase();
            if e.file_type().is_dir() {
                if skip(sys, path) {
                    it.skip_current_dir();
                    continue;
                }
                let k = key(path);
                if !visited.insert(k.clone()) {
                    continue;
                }
                if matches!(mode, "quick" | "deep" | "clues")
                    && (contains.is_empty() || name.contains(&contains))
                    && let Some((app, confirmed)) = crate::orphans::inspect(sys, path, apps)
                {
                    if confirmed {
                        result.orphans.push(app)
                    } else {
                        result.clues.push(Clue {
                            path: text(path),
                            group: "orphan".into(),
                            reason: app.issue,
                        })
                    }
                    continue;
                }
                if e.depth() > 0
                    && !locations.contains(&k)
                    && !contains.is_empty()
                    && name.contains(&contains)
                {
                    result.clues.push(Clue {
                        path: text(path),
                        group: "name".into(),
                        reason: "目录名包含搜索词，不能据此认定残留".into(),
                    });
                } else if mode == "deep" && names.contains_key(&name) && !locations.contains(&k) {
                    result.clues.push(Clue {
                        path: text(path),
                        group: "name".into(),
                        reason: "与已安装软件同名，需核对用途".into(),
                    });
                }
                continue;
            }
            if !e.file_type().is_file() {
                continue;
            }
            if name.ends_with(".me3") {
                if found.insert(key(path)) {
                    result.profiles.push(text(path))
                }
                continue;
            }
            if matches!(mode, "mods" | "deep" | "quick") && looks_like_mod(path) && found.insert(key(path)) {
                result.clues.push(Clue {
                    path: text(path),
                    reason: "插件、修改器或资源特征，仅供手动核对".into(),
                    group: "mod".into(),
                });
            }
            if name.ends_with(".lnk")
                && mode != "mods"
                && (sys.desktops().iter().chain(sys.menus().iter()).any(|p| within(path, p))
                    || !requested.is_empty())
                && let Ok((target, _)) = shortcut(path)
                && Path::new(&target).try_exists().is_ok_and(|ok| !ok)
                && found.insert(key(path))
            {
                result.clues.push(Clue {
                    path: text(path),
                    group: "link".into(),
                    reason: format!("快捷方式找不到目标 · {}", target),
                });
            }
            if name.ends_with(".exe")
                && mode != "mods"
                && mode != "clues"
                && !skip_exe(path)
                && let Some(dir) = path.parent()
            {
                let k = key(dir);
                if !found.insert(format!("exe:{k}")) {
                    continue;
                }
                if dir.ancestors().any(|a| locations.contains(&key(a))) || skip(sys, dir) {
                    continue;
                }
                if let Some(app) = portable_dir(sys, dir, apps, true) {
                    if !contains.is_empty()
                        && !app.name.to_lowercase().contains(&contains)
                        && !k.contains(&contains)
                    {
                        continue;
                    }
                    result.programs.push(app)
                }
            }
        }
    }
    Ok(result)
}

pub fn validate_portable(app: &App) -> Result<()> {
    let path = Path::new(&app.icon);
    ensure!(
        app.kind == "portable"
            && path.is_file()
            && app.id == format!("file:{}", digest(key(path)))
            && key(path.parent().context("目录无效")?) == key(&app.location),
        "绿色软件位置已改变"
    );
    plain(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Db, execute, fixtures::Fixture, inventory, scan, startup, vault::Vault};
    #[test]
    fn resolve_exe_directory_and_windows_shortcut_and_restore() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let job = Job::default();
        let db = Db::open(sys)?;
        f.register("Book House", "missing")?;
        let apps = inventory::desktop(sys)?;
        let app = &apps[0];
        let file = Path::new(&app.location).join("Book House.exe");
        fs::write(&file, "never run")?;
        startup::add(sys, &db, "Book Link", &text(&file), "--read", "folder")?;
        let lnk = sys.menus()[0].join(r"Startup\Book Link.lnk");
        let desktop = sys.desktops()[0].join("Book House.lnk");
        fs::copy(&lnk, &desktop)?;
        for loc in [&lnk, &desktop, &file, Path::new(&app.location)] {
            let hit = lookup(sys, &text(loc), &apps)?;
            assert!(!hit.matches.is_empty(), "{} => {} vs {}", text(loc), hit.path, app.location);
            assert_eq!(hit.matches[0].id, app.id);
            assert!(hit.portable.is_none());
        }
        let p = scan::plan(sys, &apps, &apps, "force", &job)?;
        let hit = p.items.iter().find(|v| v.path == text(&desktop)).context("link missing")?;
        assert!(hit.blocked.is_empty(), "{}", hit.blocked);
        let out = execute::apply(sys, &db, &p, std::slice::from_ref(&hit.id), "isolate", &apps, &job)?;
        assert!(out[0].ok, "{}", out[0].message);
        assert!(!desktop.exists());
        assert!(file.is_file());
        Vault { sys, db: &db }.restore(&out[0].record, false, &job)?;
        assert_eq!(key(shortcut(&desktop)?.0), key(&file));
        assert_eq!(fs::read(&file)?, b"never run");
        Ok(())
    }
}
