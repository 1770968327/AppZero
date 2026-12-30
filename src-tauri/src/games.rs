//! Installed games only. Discovery never starts a program, writes in a library,
//! or uses a save, image or MOD as evidence that the game is installed.
mod art;
mod https;
mod libraries;
mod online;
mod saves;

use crate::{db::Db, engine::Request, mods, platform::*, task::Job};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Mutex,
};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct Preferences {
    name: String,
    favorite: bool,
    hidden: bool,
    linked: Vec<String>,
    folders: Vec<String>,
    cover: bool,
    // Only explicitly confirmed portable titles persist as installations.
    manual: Option<(PathBuf, PathBuf)>,
}
type Settings = BTreeMap<String, Preferences>;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Game {
    id: String,
    title: String,
    platform: &'static str,
    location: PathBuf,
    exe: PathBuf,
    bytes: u64,
    last_played: u64,
    #[serde(skip)]
    fingerprint: String,
    #[serde(skip)]
    steam: Option<(u32, PathBuf)>,
    #[serde(skip)]
    artwork_hint: Option<(u32, PathBuf)>,
    art_id: Option<u32>,
    #[serde(skip)]
    epic: Option<String>,
    prefs: Preferences,
}

fn ordinary(sys: &System, path: &Path) -> bool {
    #[cfg(any(test, feature = "lab"))]
    if let Some((base, _)) = &sys.sandbox
        && !within(path, base)
    {
        return false;
    }
    local_path(path) && !within(path, &sys.windows) && !within(path, &sys.data) && plain(path).is_ok()
}

fn dirs(path: &Path, cap: usize) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(path).into_iter().flatten().take(cap).flatten().filter_map(|e| {
        let p = e.path();
        (e.file_type().ok()?.is_dir() && plain(&p).is_ok()).then_some(p)
    })
}

fn extension(path: &Path, suffix: &str) -> bool {
    path.extension().is_some_and(|part| part.eq_ignore_ascii_case(suffix))
}

fn filename(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn executable(sys: &System, p: &Path) -> bool {
    if !extension(p, "exe") || !ordinary(sys, p) || !p.is_file() {
        return false;
    }
    let n = filename(p).to_lowercase();
    if [
        "steam.exe",
        "epicgameslauncher.exe",
        "cmd.exe",
        "powershell.exe",
        "rundll32.exe",
        "msiexec.exe",
        "appzero.exe",
        "me3.exe",
        "unitycrashhandler64.exe",
    ]
    .contains(&n.as_str())
        || [
            "unins",
            "redist",
            "setup",
            "crashhandler",
            "crashreport",
            "crashpad",
            "updater",
            "uninstall",
            "dxweb",
            "installer",
            "easyanticheat_setup",
            "modmanager",
            "reporter",
            "helper",
            "ue4prereq",
            "benchmarktool",
            "dedicatedserver",
            "shipping-server",
        ]
        .iter()
        .any(|v| n.contains(v))
    {
        return false;
    }
    let mut magic = [0u8; 2];
    fs::File::open(p).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && &magic == b"MZ"
}

fn fingerprint(exe: &Path) -> Result<String> {
    let meta = fs::metadata(exe)?;
    Ok(format!("{}:{}:{:?}", identity(exe)?.0, meta.len(), meta.modified()?))
}

impl Game {
    fn new(sys: &System, title: String, location: PathBuf, exe: PathBuf) -> Option<Self> {
        if !within(&exe, &location) || !executable(sys, &exe) || location.parent().is_none() {
            return None;
        }
        Some(Self {
            id: format!("local-{}", digest(key(&exe))),
            platform: "本地",
            fingerprint: fingerprint(&exe).ok()?,
            title,
            location,
            exe,
            bytes: 0,
            last_played: 0,
            steam: None,
            artwork_hint: None,
            art_id: None,
            epic: None,
            prefs: Preferences::default(),
        })
    }
    fn check(&self, sys: &System) -> Result<()> {
        ensure!(
            executable(sys, &self.exe) && fingerprint(&self.exe)? == self.fingerprint,
            "游戏文件已变化或磁盘离线，请重新扫描"
        );
        Ok(())
    }
    fn launch(&self, sys: &System) -> Result<()> {
        ensure!(!sys.is_lab(), "隔离测试不会运行游戏");
        self.check(sys)?;
        // Use platform clients for DRM, updates and configured launch arguments.
        let uri = if let Some((id, _)) = &self.steam {
            format!("steam://rungameid/{id}")
        } else if let Some(slug) = &self.epic {
            ensure!(
                !slug.is_empty() && slug.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
                "无法确定 Epic 启动标识，请从平台启动"
            );
            format!("com.epicgames.launcher://apps/{slug}?action=launch&silent=true")
        } else {
            ensure!(self.prefs.manual.is_some(), "请重新添加游戏");
            let child = std::process::Command::new(&self.exe)
                .current_dir(self.exe.parent().context("缺少启动目录")?)
                .spawn()?;
            std::thread::spawn(move || {
                let mut child = child;
                let _ = child.wait();
            });
            return Ok(());
        };
        let _apt = Apartment::init();
        unsafe {
            use windows::{
                Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
                core::PCWSTR,
            };
            let result = ShellExecuteW(
                None,
                PCWSTR::null(),
                PCWSTR(wide(uri).as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
            ensure!((result.0 as usize) > 32, "请检查游戏平台是否可用");
        }
        Ok(())
    }
}

fn portable(sys: &System, root: PathBuf, exe: PathBuf) -> Option<Game> {
    let stem = exe.file_stem()?.to_string_lossy().into_owned();
    let title = if ["game", "main", "start", "launcher", "play", "win64"]
        .contains(&stem.to_lowercase().as_str())
        || stem.to_lowercase().ends_with("-shipping")
    {
        filename(&root)
    } else {
        stem
    };
    Game::new(sys, title, root, exe)
}

#[derive(Default)]
pub struct Desk {
    games: Mutex<HashMap<String, Game>>,
    pending: Mutex<HashMap<String, Game>>,
    // Keep the catalogue and the user preferences in the same generation.
    update: Mutex<()>,
}

fn read_settings(db: &Db) -> Result<Settings> {
    Ok(db.get("config", "local-games")?.unwrap_or_default())
}

impl Desk {
    fn list(&self, sys: &System, db: &Db, job: &Job) -> Result<Value> {
        let _lock = self.update.lock().unwrap();
        let settings = read_settings(db)?;
        let list = libraries::installed(sys, job, &settings)?;
        let mut profiles = Vec::new();
        let mut profile_keys = HashSet::new();
        let mut include = |p: PathBuf| {
            if profiles.len() < 1600
                && extension(&p, "me3")
                && ordinary(sys, &p)
                && p.is_file()
                && profile_keys.insert(key(&p))
            {
                profiles.push(text(p))
            }
        };
        for row in mods::tracked(db)? {
            if let Some(p) = row["path"].as_str() {
                include(p.into())
            }
        }
        let standard = sys.local.join(r"garyttierney\me3\config\profiles");
        if ordinary(sys, &standard)
            && let Ok(dir) = fs::read_dir(standard)
        {
            for f in dir.flatten().take(1600) {
                include(f.path())
            }
        }
        let mut games = HashMap::new();
        let mut locations = HashSet::new();
        let mut exes = HashSet::new();
        let mut platforms = Vec::new();
        for mut game in list {
            job.check()?;
            if games.contains_key(&game.id) || !exes.insert(key(&game.exe)) {
                continue;
            }
            if game.platform == "本地" {
                if platforms.iter().any(|root: &PathBuf| within(&game.exe, root)) {
                    continue;
                }
            } else {
                if !locations.insert(key(&game.location)) {
                    continue;
                }
                platforms.push(game.location.clone());
            }
            if let Some(p) = settings.get(&game.id) {
                game.prefs = p.clone();
            }
            for p in &game.prefs.linked {
                include(p.into())
            }
            games.insert(game.id.clone(), game);
        }
        let profiles = mods::profiles(sys, &profiles);
        let result = json!({"games":games.values().collect::<Vec<_>>(),"profiles":profiles,"artwork":online::policy(db)?.public()});
        *self.games.lock().unwrap() = games;
        Ok(result)
    }

    fn candidates(&self, sys: &System, r: &Request, job: &Job) -> Result<Value> {
        ensure!(!r.paths.is_empty() && r.paths.len() <= 100, "一次可选择 1 到 100 个游戏文件或目录");
        let mut choices = BTreeMap::new();
        let mut limited = false;
        for raw in &r.paths {
            job.check()?;
            let p = Path::new(raw);
            if !ordinary(sys, p) {
                continue;
            }
            if p.is_dir() && p.parent().is_some() {
                job.report("检查本地游戏目录", filename(p), 0, 0);
                let mut roots = vec![p.to_owned()];
                roots.extend(
                    dirs(p, 512).filter(|d| !libraries::subdir(d) && !libraries::ignore(&filename(d))),
                );
                for root in roots {
                    job.check()?;
                    if choices.len() >= 300 {
                        limited = true;
                        break;
                    }
                    if let Some(exe) = libraries::find_exe(sys, &root, job)?
                        && let Some(g) = portable(sys, root, exe)
                    {
                        choices.entry(g.id.clone()).or_insert(g);
                    }
                }
            } else {
                let target = if extension(p, "lnk") {
                    let Ok((target, args)) = shortcut(p) else { continue };
                    if !args.trim().is_empty() {
                        continue;
                    }
                    PathBuf::from(target)
                } else {
                    p.to_owned()
                };
                if let Some(dir) = target.parent()
                    && let Some(g) = portable(sys, dir.to_owned(), target.clone())
                {
                    choices.insert(g.id.clone(), g);
                }
            }
        }
        let games = self.games.lock().unwrap();
        let mut existing = Vec::new();
        choices.retain(|_, g| {
            if let Some(found) = games
                .values()
                .find(|v| key(&v.exe) == key(&g.exe) || (v.platform != "本地" && within(&g.exe, &v.location)))
            {
                existing.push(found.id.clone());
                false
            } else {
                true
            }
        });
        let result =
            json!({"games":choices.values().collect::<Vec<_>>(),"existing":existing,"limited":limited});
        *self.pending.lock().unwrap() = choices.into_iter().collect();
        Ok(result)
    }

    pub fn handle(&self, sys: &System, db: &Db, r: &Request, job: &Job) -> Result<Value> {
        match r.op.as_str() {
            "gameList" => {
                if r.flag && !cfg!(feature = "acceptance") {
                    db.refresh_art()?
                }
                return self.list(sys, db, job);
            }
            "gameArtPolicy" => return online::settings(db, r),
            "gameCandidates" => return self.candidates(sys, r, job),
            "gameAdd" => {
                let _guard = self.update.lock().unwrap();
                let pending = self.pending.lock().unwrap();
                ensure!(!r.ids.is_empty() && r.ids.len() <= 300, "请先选择游戏");
                let mut settings = read_settings(db)?;
                for id in &r.ids {
                    let game = pending.get(id).context("选择已过期，请重新添加")?;
                    game.check(sys)?;
                    let pref = settings.entry(id.clone()).or_default();
                    pref.manual = Some((game.location.clone(), game.exe.clone()));
                    pref.hidden = false;
                }
                db.save("config", "local-games", &settings)?;
                return Ok(json!(true));
            }
            _ => {}
        }
        let _guard = (r.op == "gameEdit").then(|| self.update.lock().unwrap());
        let mut game =
            self.games.lock().unwrap().get(&r.id).cloned().context("游戏清单已更新，请重新扫描")?;
        match r.op.as_str() {
            "gameArt" => art::load(sys, db, &game, r.mode == "hero", &r.extra),
            "gameArtFill" => online::fill(sys, db, &game, r, job),
            "gameArtSearch" => online::search(sys, db, &game, r, job),
            "gameLaunch" => {
                game.launch(sys)?;
                Ok(json!(true))
            }
            "gameDetails" => {
                game.check(sys)?;
                saves::details(sys, &game, job)
            }
            "gameEdit" => {
                let mut settings = read_settings(db)?;
                let pref = &mut game.prefs;
                match r.mode.as_str() {
                    "favorite" => pref.favorite = r.flag,
                    "chooseArt" => {
                        let key = format!("pick-{}-{}", r.id, r.name);
                        let image =
                            db.get::<art::Picture>("game-cache", &key)?.context("预览已过期，请重新搜索")?;
                        db.save("game-art", &r.id, &image.src)?;
                        pref.cover = true;
                    }
                    "hidden" => pref.hidden = r.flag,
                    "name" => {
                        let label = r.name.trim();
                        ensure!(
                            label.chars().count() <= 100 && !label.chars().any(char::is_control),
                            "名称过长或包含无效字符"
                        );
                        pref.name = label.into()
                    }
                    "cover" => {
                        if r.path.is_empty() {
                            db.erase("game-art", &r.id)?;
                            pref.cover = false;
                        } else {
                            let image = art::data(sys, Path::new(&r.path))?;
                            db.save("game-art", &r.id, &image.src)?;
                            pref.cover = true;
                        }
                    }
                    "folder" | "link" => {
                        let folder = r.mode == "folder";
                        let items = if folder { &mut pref.folders } else { &mut pref.linked };
                        items.retain(|s| key(s) != key(&r.path));
                        if r.flag {
                            let p = Path::new(&r.path);
                            ensure!(
                                ordinary(sys, p)
                                    && if folder {
                                        p.parent().is_some() && p.is_dir()
                                    } else {
                                        extension(p, "me3") && p.is_file()
                                    },
                                "请指定有效的本机存档文件夹或 ME3 配置"
                            );
                            if folder {
                                crate::transfer::personal::valid(sys, p)?;
                            }
                            ensure!(items.len() < 64, "关联位置过多");
                            items.insert(0, r.path.clone());
                        }
                    }
                    _ => bail!("不支持的游戏操作"),
                }
                settings.insert(r.id.clone(), pref.clone());
                db.save("config", "local-games", &settings)?;
                self.games.lock().unwrap().insert(r.id.clone(), game.clone());
                Ok(json!(game))
            }
            _ => bail!("不支持的游戏库请求"),
        }
    }
}

#[cfg(test)]
mod tests;
