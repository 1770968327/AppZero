//! Mod Engine 3 v1 profile reader. A test profile is always written beside
//! its source, so relative paths retain their meaning. No DLL is ever loaded.
use crate::{
    db::Db,
    platform::*,
    task::Job,
    tree,
    vault::{Change, Vault},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use toml_edit::DocumentMut;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub path: String,
    pub version: String,
    pub game: String,
    pub save: String,
    pub saves: Vec<String>,
    pub mods: Vec<Resource>,
    pub error: String,
    pub blocked: String,
    pub warning: String,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Resource {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub index: usize,
    pub path: String,
    pub present: bool,
    pub owners: Vec<String>,
}
fn absolute(base: &Path, raw: &str) -> Result<PathBuf> {
    let p = Path::new(raw);
    ensure!(
        !raw.is_empty()
            && !raw.contains(['\0', '*', '?', '"'])
            && !raw.starts_with(r"\\")
            && !raw.starts_with("//"),
        "外部路径或通配符仅供手动处理"
    );
    let full = if p.is_absolute() { p.to_owned() } else { base.join(p) };
    let mut result = PathBuf::new();
    for c in full.components() {
        match c {
            Component::ParentDir => ensure!(result.pop(), "路径越过磁盘根目录"),
            Component::CurDir => {}
            v => result.push(v),
        }
    }
    plain(&result)?;
    Ok(result)
}
fn read_doc(path: &Path) -> Result<(String, DocumentMut)> {
    plain(path)?;
    ensure!(
        path.extension().is_some_and(|x| x.eq_ignore_ascii_case("me3")) && path.is_file(),
        "需要 .me3 配置文件"
    );
    ensure!(fs::metadata(path)?.len() <= 2 * 1024 * 1024, "配置文件过大");
    let raw = fs::read_to_string(path)?;
    let doc = raw
        .trim_start_matches('\u{feff}')
        .parse::<DocumentMut>()
        .map_err(|e| anyhow::anyhow!("无法解析 TOML · {}", e.message()))?;
    Ok((raw, doc))
}
fn saves(sys: &System, p: &Path, save: &str) -> Vec<String> {
    let mut result = vec![];
    if save.is_empty() {
        return result;
    }
    if let Some(base) = p.parent()
        && let Ok(candidate) = absolute(base, save)
        && candidate.is_file()
    {
        result.push(text(candidate))
    }
    if Path::new(save).components().count() == 1 {
        for folder in [
            "EldenRing",
            "Nightreign",
            "DarkSoulsIII",
            "Sekiro",
            "ArmoredCore6",
            "DarkSoulsII",
            "EldenRingNightreign",
        ] {
            let dir = sys.roaming.join(folder);
            if !dir.is_dir() || plain(&dir).is_err() {
                continue;
            }
            for e in
                walkdir::WalkDir::new(dir).max_depth(3).follow_links(false).into_iter().flatten().take(1500)
            {
                if e.file_type().is_file()
                    && e.file_name().eq_ignore_ascii_case(save)
                    && plain(e.path()).is_ok()
                {
                    result.push(text(e.path()))
                }
            }
        }
    }
    result.sort();
    result.dedup();
    result
}
fn load(sys: &System, path: &Path) -> Result<Profile> {
    let (raw, doc) = read_doc(path)?;
    let base = path.parent().context("无效的配置目录")?;
    let mut p = Profile {
        id: digest(format!("{}:{raw}", key(path))),
        path: text(path),
        name: path.file_name().unwrap().to_string_lossy().to_string(),
        ..Default::default()
    };
    p.version = doc.get("profileVersion").and_then(|t| t.as_str()).unwrap_or("未知").into();
    if p.version != "v1" {
        p.blocked = "该配置版本仅支持浏览".into()
    }
    p.game = doc
        .get("supports")
        .and_then(|t| t.as_array_of_tables())
        .into_iter()
        .flat_map(|t| t.iter())
        .filter_map(|t| t.get("game").and_then(|v| v.as_str()))
        .collect::<Vec<_>>()
        .join(" / ");
    p.save = doc.get("savefile").and_then(|v| v.as_str()).unwrap_or_default().into();
    p.saves = saves(sys, path, &p.save);
    if p.save.is_empty() && p.game == "eldenring" {
        p.saves = saves(sys, path, "ER0000.sl2")
    }
    if p.save.is_empty() {
        p.warning = if p.saves.is_empty() {
            "使用游戏默认存档。测试副本不会自动启动游戏，请先核实和备份存档。"
        } else {
            "检测到与游戏默认存档名称匹配的文件，请逐一核对位置。"
        }
        .into()
    } else if p.saves.is_empty() {
        p.warning = "配置指定了独立存档，但未在已知位置找到。生成副本不会改动存档。".into()
    }
    for group in ["packages", "natives"] {
        let Some(item) = doc.get(group) else { continue };
        let table = item.as_array_of_tables().context("MOD 列表不是标准的 TOML 表数组")?;
        for (index, entry) in table.iter().enumerate() {
            if entry.iter().any(|(k, _)| {
                [
                    "depends",
                    "dependencies",
                    "load_after",
                    "load_before",
                    "requires",
                    "after",
                    "before",
                    "loadAfter",
                    "loadBefore",
                ]
                .contains(&k)
            }) {
                p.blocked = "配置含依赖或加载顺序约束，已禁止自动改写".into();
            }
            let val = entry.get("path").and_then(|v| v.as_str()).context("MOD 项缺少路径")?;
            let target = absolute(base, val)?;
            let name = entry
                .get("id")
                .and_then(|v| v.as_str())
                .map(str::to_owned)
                .unwrap_or_else(|| target.file_name().unwrap_or_default().to_string_lossy().to_string());
            p.mods.push(Resource {
                id: digest(format!("{}-{group}-{index}", p.id)),
                name,
                kind: group.to_string(),
                index,
                path: text(&target),
                present: target.exists(),
                owners: vec![],
            });
        }
    }
    Ok(p)
}
pub fn profiles(sys: &System, files: &[String]) -> Vec<Profile> {
    let mut profiles = Vec::new();
    let mut owners = HashMap::<String, Vec<String>>::new();
    let mut seen = HashSet::new();
    for path in files {
        let path = Path::new(path);
        if !seen.insert(key(path)) {
            continue;
        }
        let mut profile = load(sys, path).unwrap_or_else(|e| Profile {
            path: text(path),
            id: digest(key(path)),
            name: path.file_name().unwrap_or_default().to_string_lossy().to_string(),
            error: e.to_string(),
            blocked: "请手动检查原始文件".into(),
            ..Default::default()
        });
        for r in &profile.mods {
            let id = identity(Path::new(&r.path)).map(|s| s.0).unwrap_or_else(|_| key(&r.path));
            let list = owners.entry(id).or_default();
            if !list.contains(&profile.path) {
                list.push(profile.path.clone())
            }
        }
        if !profile.error.is_empty() {
            profile.warning = "未解析完整，未对其他配置推断独占关系".into()
        }
        profiles.push(profile);
    }
    for p in &mut profiles {
        for r in &mut p.mods {
            let id = identity(Path::new(&r.path)).map(|s| s.0).unwrap_or_else(|_| key(&r.path));
            r.owners =
                owners.get(&id).into_iter().flatten().filter(|s| s.as_str() != p.path).cloned().collect()
        }
    }
    profiles
}
pub fn clone_without(sys: &System, db: &Db, profile: &Profile, omit: &[String]) -> Result<String> {
    let path = Path::new(&profile.path);
    let fresh = load(sys, path)?;
    ensure!(profile.id == fresh.id, "配置已变化，请重新打开");
    ensure!(fresh.blocked.is_empty(), "{}", fresh.blocked);
    ensure!(
        !omit.is_empty() && omit.iter().all(|id| fresh.mods.iter().any(|m| m.id == *id)),
        "请选择要停用的现有 MOD"
    );
    let (source, mut doc) = read_doc(path)?;
    ensure!(fresh.id == digest(format!("{}:{source}", key(path))), "配置在预演后发生改变");
    for group in ["packages", "natives"] {
        if let Some(arr) = doc.get_mut(group).and_then(|t| t.as_array_of_tables_mut()) {
            for item in fresh.mods.iter().rev().filter(|r| r.kind == group && omit.contains(&r.id)) {
                arr.remove(item.index);
            }
            if arr.is_empty() {
                doc.remove(group);
            }
        }
    }
    let content = doc.to_string();
    let check = content.parse::<DocumentMut>()?;
    let kept = fresh.mods.iter().filter(|m| !omit.contains(&m.id)).collect::<Vec<_>>();
    let base = path.parent().unwrap();
    let mut found = vec![];
    for group in ["packages", "natives"] {
        if let Some(table) = check.get(group).and_then(|v| v.as_array_of_tables()) {
            for e in table.iter() {
                let s = e.get("path").and_then(|v| v.as_str()).context("校验配置失败")?;
                found.push((group, text(absolute(base, s)?)));
            }
        }
    }
    ensure!(kept.iter().map(|e| (e.kind.as_str(), e.path.clone())).eq(found), "校验未通过，没有生成副本");
    ensure!(!within(base, &sys.windows) && !within(base, &sys.data), "该位置不能创建测试配置");
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let out = base.join(format!("{}-AppZero-{}.me3", stem, &uid()[..6]));
    plain(&out)?;
    ensure!(fs::read_to_string(path)? == source, "源配置在生成过程中发生变化");
    let mut file = fs::File::create_new(&out)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    drop(file);
    let output = load(sys, &out)?;
    ensure!(output.save == fresh.save && output.mods.len() == kept.len(), "副本未通过复核，请不要使用");
    db.log(
        "mods",
        "已生成测试配置",
        &format!("{} · 仅在副本停用 {} 项", text(&out), omit.len()),
        &text(&out),
        "ok",
    )?;
    Ok(text(out))
}

pub fn protect_saves(sys: &System, db: &Db, profile: &Profile, job: &Job) -> Result<usize> {
    let fresh = load(sys, Path::new(&profile.path))?;
    ensure!(
        fresh.id == profile.id && !fresh.saves.is_empty() && fresh.saves == profile.saves,
        "存档位置已改变或无法确认，请重新检查引用"
    );
    let v = Vault { sys, db };
    let batch = uid();
    for path in &fresh.saves {
        let p = Path::new(path);
        if !["sl2", "co2", "sav", "save", "bak"]
            .iter()
            .any(|e| p.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(e)))
        {
            bail!("未识别的存档格式，已跳过")
        }
        let st = tree::inspect(p, job)?;
        v.file(
            Change { batch: &batch, app: &fresh.name, kind: "save", source: path, action: "copy" },
            &st.fingerprint,
            job,
        )?;
    }
    Ok(fresh.saves.len())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{discover, fixtures::Fixture};
    #[test]
    fn clone_protects_sources_and_shared_resources() -> Result<()> {
        let f = Fixture::new()?;
        f.seed()?;
        let s = &f.sys;
        let db = Db::open(s)?;
        let result = discover::discover(s, &[], "mods", &[], "", &Job::default())?;
        let profiles = profiles(s, &result.profiles);
        assert_eq!(profiles.len(), 2);
        let profile = &profiles[0];
        assert_eq!(profile.mods.len(), 2);
        assert_eq!(profile.mods[0].owners.len(), 1);
        assert_eq!(protect_saves(s, &db, profile, &Job::default())?, 1);
        let other = fs::read(&profiles[1].path)?;
        let original = fs::read(&profile.path)?;
        let out = clone_without(s, &db, profile, std::slice::from_ref(&profile.mods[0].id))?;
        let changed = load(s, Path::new(&out))?;
        assert_eq!(changed.mods.len(), 1);
        assert_eq!(changed.mods[0].path, profile.mods[1].path);
        assert_eq!(fs::read(&profiles[1].path)?, other);
        assert_eq!(fs::read(&profile.path)?, original);
        assert_eq!(fs::read(&changed.saves[0])?, b"saved-progress");
        Ok(())
    }
}

#[cfg(test)]
mod cross_volume {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn linked_profiles_preserve_resource_on_second_volume() -> Result<()> {
        let f = Fixture::new()?;
        let db = Db::open(&f.sys)?;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join(".checks");
        if one_drive(&dir, &f.root) {
            println!("SKIP second volume unavailable");
            return Ok(());
        }
        plain(&dir)?;
        fs::create_dir_all(&dir)?;
        let resource = dir.join(format!("ME3-{}", uid()));
        fs::create_dir(&resource)?;
        let asset = resource.join("texture.bin");
        fs::write(&asset, b"shared test asset")?;
        let result = (|| -> Result<()> {
            let paths = ["Alpha", "Beta"].map(|n| text(f.root.join(format!("{n}.me3"))));
            for path in &paths {
                fs::write(
                    path,
                    format!(
                        "profileVersion='v1'\nsavefile='slot.sl2'\n[[supports]]\ngame='eldenring'\n[[packages]]\npath='{}'\n",
                        resource.display()
                    ),
                )?;
            }
            fs::write(f.root.join("slot.sl2"), b"progress")?;
            let before = paths.iter().map(fs::read).collect::<std::io::Result<Vec<_>>>()?;
            let loaded = profiles(&f.sys, &paths);
            ensure!(
                loaded.len() == 2
                    && loaded
                        .iter()
                        .all(|p| p.mods.len() == 1 && p.mods[0].owners.len() == 1 && p.mods[0].present),
                "cross-drive reference missing"
            );
            let p = &loaded[0];
            let copy = clone_without(&f.sys, &db, p, &[p.mods[0].id.clone()])?;
            let cloned = load(&f.sys, Path::new(&copy))?;
            ensure!(cloned.mods.is_empty() && cloned.saves == p.saves, "incorrect references");
            ensure!(
                before == paths.iter().map(fs::read).collect::<std::io::Result<Vec<_>>>()?,
                "source changed"
            );
            ensure!(
                fs::read(&asset)? == b"shared test asset"
                    && fs::read(f.root.join("slot.sl2"))? == b"progress",
                "resource or save changed"
            );
            println!(
                "ME3 profiles drive {} and resource drive {} verified",
                &paths[0][..2],
                &text(&asset)[..2]
            );
            Ok(())
        })();
        if plain(&asset).is_ok()
            && asset.parent() == Some(resource.as_path())
            && fs::read(&asset)? == b"shared test asset"
        {
            fs::remove_file(&asset)?;
        }
        fs::remove_dir(&resource)?;
        result
    }
}

/// Store only the reference paths for profiles the user explicitly inspected.
/// If a volume becomes unavailable, its last known references still protect
/// the data on other volumes. A successfully re-read profile supersedes them.
#[derive(Serialize, Deserialize, Default)]
pub struct References {
    pub paths: Vec<(String, String)>,
    pub uncertain: usize,
}
const ROOT_KEY: &str = "known_profile_references";
fn bundle(profile: &Profile) -> Vec<String> {
    let mut paths = vec![profile.path.clone()];
    paths.extend(profile.saves.iter().cloned());
    paths.extend(profile.mods.iter().map(|m| m.path.clone()));
    paths
}
fn known(db: &Db) -> Result<HashMap<String, Vec<String>>> {
    Ok(db.get("config", ROOT_KEY)?.unwrap_or_default())
}
pub fn remember(db: &Db, profiles: &[Profile]) -> Result<()> {
    let mut index = known(db)?;
    for p in profiles.iter().filter(|p| p.error.is_empty()) {
        let k = key(&p.path);
        if index.len() < 1600 || index.contains_key(&k) {
            index.insert(k, bundle(p));
        }
    }
    db.save("config", ROOT_KEY, &index)
}
impl References {
    pub fn build(sys: &System, db: &Db) -> Result<Self> {
        let mut index = known(db)?;
        let dir = sys.local.join(r"garyttierney\me3\config\profiles");
        if plain(&dir).is_ok()
            && let Ok(list) = fs::read_dir(&dir)
        {
            for e in list.flatten().take(1600) {
                if e.path().extension().is_some_and(|s| s.eq_ignore_ascii_case("me3")) {
                    index.entry(key(e.path())).or_insert_with(|| vec![text(e.path())]);
                }
            }
        }
        let mut out = Self::default();
        for paths in index.values() {
            let Some(source) = paths.first() else { continue };
            let current = match load(sys, Path::new(source)) {
                Ok(p) => bundle(&p),
                Err(_) => {
                    out.uncertain += 1;
                    paths.clone()
                }
            };
            for location in current {
                out.paths.push((key(location), source.clone()));
            }
        }
        Ok(out)
    }
    pub fn conflict(&self, location: &str) -> Option<String> {
        if self.paths.is_empty() {
            return None;
        }
        let target = key(location);
        self.paths
            .iter()
            .find(|(p, _)| {
                target == *p
                    || p.strip_prefix(&target).is_some_and(|s| s.starts_with('\\'))
                    || target.strip_prefix(p).is_some_and(|s| s.starts_with('\\'))
            })
            .map(|(_, profile)| format!("ME3 配置、资源或存档仍有关联 · {profile}"))
    }
    pub fn protect(&self, plan: &mut crate::scan::Plan) {
        let mut affected = 0;
        for i in plan.items.iter_mut().filter(|i| !i.registry) {
            if let Some(why) = self.conflict(&i.path) {
                if !i.blocked.is_empty() {
                    i.reason.push_str(&format!(" · {}", i.blocked))
                }
                i.blocked = why;
                i.browsable = false;
                affected += 1;
            }
        }
        if affected > 0 {
            plan.warnings.push(format!(
                "有 {affected} 项与已知 ME3 配置关联。净空将保留这些项目，原厂卸载前请先备份。"
            ))
        }
        if self.uncertain > 0 {
            plan.warnings
                .push(format!("有 {} 份已知 ME3 配置无法复核，已保留上次记录的引用。", self.uncertain))
        }
    }
}

#[cfg(test)]
mod guards {
    use super::*;
    use crate::{execute, fixtures::Fixture, inventory, scan};
    #[test]
    fn new_or_offline_profile_prevents_unrelated_removal() -> Result<()> {
        let f = Fixture::new()?;
        f.seed()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let job = Job::default();
        let apps = inventory::desktop(sys)?;
        let app = apps.iter().find(|a| a.name == "Prism Studio").unwrap();
        let mut p = scan::plan(sys, std::slice::from_ref(app), &apps, "force", &job)?;
        let id = p.items.iter().find(|i| i.kind == "install" && i.blocked.is_empty()).unwrap().id.clone();
        let profile = f.root.join("Custom.me3");
        fs::write(&profile, format!("profileVersion='v1'\n[[packages]]\npath='{}'\n", app.location))?;
        remember(&db, &profiles(sys, &[text(&profile)]))?;
        let result = execute::apply(sys, &db, &p, std::slice::from_ref(&id), "isolate", &apps, &job)?;
        assert!(!result[0].ok && result[0].message.contains("ME3"));
        assert!(Path::new(&app.location).exists());
        fs::remove_file(&profile)?;
        let refs = References::build(sys, &db)?;
        assert_eq!(refs.uncertain, 1);
        refs.protect(&mut p);
        assert!(p.find(&[id], false).is_err());
        Ok(())
    }
}

/// Dragging one profile should still show neighboring configurations which
/// share the same mod. Keep the selected file first, inspect ordinary local
/// siblings only, and honor the same size and entry limits as manual scans.
pub fn neighbors(files: &[String]) -> Vec<String> {
    let mut ordered = files.to_vec();
    let mut known = ordered.iter().map(key).collect::<HashSet<_>>();
    let mut directories = HashSet::new();
    for file in files {
        if ordered.len() >= 1600 {
            break;
        }
        let p = Path::new(file);
        if !p.extension().is_some_and(|s| s.eq_ignore_ascii_case("me3")) || plain(p).is_err() || !p.is_file()
        {
            continue;
        }
        let Some(folder) = p.parent() else { continue };
        if !directories.insert(key(folder)) {
            continue;
        }
        let Ok(dir) = fs::read_dir(folder) else { continue };
        for e in dir.flatten().take(3000) {
            if ordered.len() >= 1600 {
                break;
            }
            let other = e.path();
            if other.extension().is_some_and(|s| s.eq_ignore_ascii_case("me3"))
                && e.file_type().is_ok_and(|t| t.is_file())
                && plain(&other).is_ok()
                && known.insert(key(&other))
            {
                ordered.push(text(other))
            }
        }
    }
    ordered
}
pub fn tracked(db: &Db) -> Result<Vec<serde_json::Value>> {
    let mut rows = vec![];
    for (k, paths) in known(db)? {
        let Some(path) = paths.first() else { continue };
        rows.push(serde_json::json!({"id":digest(k),"path":path,"count":paths.len()-1,"present":plain(Path::new(path)).is_ok()&&Path::new(path).is_file()}));
    }
    rows.sort_by_cached_key(|v| v["path"].as_str().unwrap_or("").to_lowercase());
    Ok(rows)
}
pub fn forget(db: &Db, id: &str) -> Result<String> {
    let mut map = known(db)?;
    let k = map.keys().find(|k| digest(k.as_bytes()) == id).context("引用记录已更新")?.clone();
    let v = map.remove(&k).context("记录已移除")?;
    db.save("config", ROOT_KEY, &map)?;
    let path = v.first().context("位置记录无效")?.clone();
    db.log("mods", "已忘记 ME3 引用记录", &path, id, "info")?;
    Ok(path)
}
#[cfg(test)]
mod nearby_tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn neighboring_profiles_detect_and_forget() -> Result<()> {
        let f = Fixture::new()?;
        f.seed()?;
        let db = Db::open(&f.sys)?;
        let dir = f.sys.local.join(r"garyttierney\me3\config\profiles");
        let paths = neighbors(&[text(dir.join("B.me3"))]);
        assert_eq!(paths.len(), 2);
        assert!(paths[0].ends_with("B.me3"));
        let ps = profiles(&f.sys, &paths);
        assert_eq!(ps[0].mods[0].owners.len(), 1);
        remember(&db, &ps)?;
        let rows = tracked(&db)?;
        assert_eq!(rows.len(), 2);
        forget(&db, rows[0]["id"].as_str().unwrap())?;
        assert_eq!(tracked(&db)?.len(), 1);
        assert!(dir.join("A.me3").is_file());
        Ok(())
    }
}
