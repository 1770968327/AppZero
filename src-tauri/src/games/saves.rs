//! A save folder is a separate, inspectable location, never an install root.
use super::*;
use crate::transfer::personal;
use std::os::windows::fs::MetadataExt;

fn size(sys: &System, g: &Game, job: &Job) -> Result<u64> {
    if g.bytes > 0 {
        return Ok(g.bytes);
    }
    if sys.guarded(&g.location) {
        return Ok(0);
    }
    let mut bytes = 0u64;
    let mut count = 0usize;
    let mut pending = vec![g.location.clone()];
    while let Some(p) = pending.pop() {
        job.check()?;
        let Ok(dir) = fs::read_dir(p) else { return Ok(0) };
        for e in dir.flatten() {
            count += 1;
            if count > 60000 {
                return Ok(0);
            }
            let Ok(meta) = e.metadata() else { continue };
            if meta.file_attributes() & 0x400 != 0 {
                continue;
            }
            if meta.is_dir() {
                pending.push(e.path())
            } else if meta.is_file() {
                bytes = bytes.saturating_add(meta.len())
            }
        }
    }
    Ok(bytes)
}

pub(super) fn details(sys: &System, g: &Game, job: &Job) -> Result<Value> {
    let mut locations = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |path: PathBuf, source: &str, manual: bool| {
        let available = ordinary(sys, &path) && path.is_dir();
        if (manual || available) && seen.insert(key(&path)) {
            locations.push(json!({"path":path,"source":source,"manual":manual,"available":available}))
        }
    };
    for dir in &g.prefs.folders {
        add(dir.into(), "手动指定", true)
    }
    let short =
        g.title.chars().filter(|s| s.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let docs = personal::documents(sys);
    let saved = personal::saves(sys);
    let app = g.steam.as_ref().map(|v| v.0);
    let roaming = match (app, short.as_str()) {
        (Some(1245620), _) | (_, "eldenring" | "艾尔登法环") => Some("EldenRing"),
        (Some(374320), _) | (_, "darksoulsiii" | "黑暗之魂3") => Some("DarkSoulsIII"),
        (Some(814380), _) | (_, "sekiroshadowsdietwice" | "只狼影逝二度") => Some("Sekiro"),
        (_, "eldenringnightreign" | "艾尔登法环黑夜君临") => Some("EldenRingNightreign"),
        (Some(1888160), _) => Some("ArmoredCore6"),
        _ => None,
    };
    if let Some(folder) = roaming {
        let dir = sys.roaming.join(folder);
        if ordinary(sys, &dir) && dir.is_dir() {
            let mut found = false;
            for sub in dirs(&dir, 128).filter(|p| filename(p).parse::<u64>().is_ok()) {
                found = true;
                add(sub, "本机账号", false);
            }
            if !found {
                add(dir, "游戏数据", false)
            }
        }
    }
    match (app, short.as_str()) {
        (Some(413150), _) | (_, "stardewvalley" | "星露谷物语") => {
            add(sys.roaming.join(r"StardewValley\Saves"), "本地存档", false)
        }
        (Some(1091500), _) | (_, "cyberpunk2077" | "赛博朋克2077") => {
            add(saved.join(r"CD Projekt Red\Cyberpunk 2077"), "保存的游戏", false)
        }
        (Some(367520), _) | (_, "hollowknight" | "空洞骑士") => {
            add(sys.local.with_file_name("LocalLow").join(r"Team Cherry\Hollow Knight"), "本地存档", false)
        }
        (Some(2358720), _) | (_, "黑神话悟空" | "blackmythwukong") => {
            add(g.location.join(r"b1\Saved\SaveGames"), "游戏目录", false)
        }
        (Some(1145360), _) | (_, "hades" | "哈迪斯") => {
            add(docs.join(r"Saved Games\Hades"), "文档", false)
        }
        _ => {}
    }
    for name in [filename(&g.location), g.title.clone(), filename(&g.exe.with_extension(""))] {
        if name.chars().count() < 3
            || name.contains(['\\', '/', ':'])
            || name.ends_with('.')
            || matches!(
                name.to_ascii_lowercase().as_str(),
                "bin"
                    | "win64"
                    | "game"
                    | "main"
                    | "launcher"
                    | "start"
                    | "games"
                    | "common"
                    | "desktop"
                    | "documents"
            )
        {
            continue;
        }
        for dir in [sys.local.join(&name), sys.roaming.join(&name), docs.join(&name)] {
            for sub in [r"Saved\SaveGames", "Saves", "SaveGames", "SaveData"] {
                add(dir.join(sub), "本机目录", false);
            }
        }
        add(saved.join(&name), "保存的游戏", false);
        add(docs.join("My Games").join(&name), "文档 · My Games", false);
    }
    for name in [r"Saved\SaveGames", "Save", "Saves", "SaveData", "SaveGames", r"UserData\Save"] {
        add(g.location.join(name), "游戏目录", false);
    }
    if let Some((app, client)) = &g.steam {
        let dir = client.join("userdata");
        if ordinary(sys, &dir) {
            for user in dirs(&dir, 100).filter(|p| filename(p).parse::<u64>().is_ok()) {
                add(user.join(app.to_string()).join("remote"), "Steam 本地副本", false)
            }
        }
    }
    Ok(json!({"locations":locations,"bytes":size(sys,g,job)?}))
}
