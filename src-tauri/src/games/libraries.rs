//! Bounded, local reads of Steam and Epic installation records.
use super::*;
use std::collections::VecDeque;

fn small_text(sys: &System, p: &Path) -> Option<String> {
    if !ordinary(sys, p) || !p.is_file() || fs::metadata(p).ok()?.len() > 4 * 1024 * 1024 {
        return None;
    }
    fs::read_to_string(p).ok()
}

// Steam's text KeyValues: quoted strings, escaped backslashes and nested objects.
// Keep duplicate keys (multiple libraries) and depth (ignore nested app metadata).
fn fields(s: &str) -> Vec<(usize, String, String)> {
    let mut input = s.chars().peekable();
    let mut depth = 0usize;
    let mut name = None;
    let mut result = vec![];
    while let Some(ch) = input.next() {
        match ch {
            '{' => {
                depth += 1;
                name = None
            }
            '}' => {
                depth = depth.saturating_sub(1);
                name = None
            }
            '/' => {
                if input.peek() == Some(&'/') {
                    for c in input.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
            }
            '"' => {
                let mut v = String::new();
                loop {
                    match input.next() {
                        Some('"') => break,
                        Some('\\') if matches!(input.peek(), Some('"' | '\\')) => {
                            v.push(input.next().unwrap())
                        }
                        Some(c) => v.push(c),
                        None => return Vec::new(),
                    }
                }
                if let Some(k) = name.take() {
                    result.push((depth, k, v))
                } else {
                    name = Some(v.to_lowercase())
                }
            }
            _ => {}
        }
    }
    if depth == 0 { result } else { Vec::new() }
}

pub(super) fn subdir(p: &Path) -> bool {
    matches!(
        filename(p).to_ascii_lowercase().as_str(),
        "bin"
            | "bin64"
            | "binaries"
            | "win32"
            | "win64"
            | "x64"
            | "x86"
            | "game"
            | "shipping"
            | "retail"
            | "release"
            | "exe"
            | "pc"
            | "windows"
            | "windowsnoeditor"
            | "gamedata"
            | "client"
    )
}

pub(super) fn ignore(name: &str) -> bool {
    [
        "_commonredist",
        "support",
        "redist",
        "prereq",
        "engine",
        "tools",
        "content",
        "data",
        "plugins",
        "mods",
        "__installer",
        "uninstall",
        "backup",
        "saves",
        "installer",
        "steamworks",
        "windowsapps",
        "directx",
        "easyanticheat",
        "battleye",
    ]
    .iter()
    .any(|v| name.eq_ignore_ascii_case(v))
        || name.starts_with('.')
        || name.to_ascii_lowercase().ends_with("_data")
}

/// Prefer a root executable, then common Unity/Unreal layout paths. Do not
/// traverse arbitrary data archives, links or user directories recursively.
pub(super) fn find_exe(sys: &System, root: &Path, job: &Job) -> Result<Option<PathBuf>> {
    if !ordinary(sys, root) || !root.is_dir() {
        return Ok(None);
    }
    let mut pending = VecDeque::from([(root.to_path_buf(), 0u8)]);
    let mut count = 0;
    while let Some((path, depth)) = pending.pop_front() {
        job.check()?;
        if count > 4000 {
            break;
        }
        let Ok(entries) = fs::read_dir(&path) else { continue };
        let mut found = Vec::new();
        for f in entries.flatten().take(1500) {
            count += 1;
            let p = f.path();
            if extension(&p, "exe") && executable(sys, &p) {
                let stem = p.file_stem().unwrap_or_default().to_string_lossy();
                let rank = if stem.eq_ignore_ascii_case(&filename(root)) {
                    0
                } else if stem.to_ascii_lowercase().contains("launcher") {
                    2
                } else {
                    1
                };
                found.push((rank, p));
            } else if depth < 4
                && pending.len() < 50
                && f.file_type().is_ok_and(|t| t.is_dir())
                && !ignore(&filename(&p))
            {
                if subdir(&p) && plain(&p).is_ok() {
                    pending.push_back((p, depth + 1))
                } else if depth == 0 && plain(&p).is_ok() {
                    let dir = p.join("Binaries");
                    if dir.is_dir() && plain(&dir).is_ok() {
                        pending.push_back((dir, 2))
                    }
                }
            }
        }
        if let Some((_, exe)) = found.into_iter().min() {
            return Ok(Some(exe));
        }
    }
    Ok(None)
}

fn steam_roots(sys: &System) -> Vec<(PathBuf, PathBuf)> {
    let mut roots = Vec::new();
    let mut seen = HashSet::new();
    let mut clients = Vec::new();
    for (reg, name) in [
        (r"HKCU\Software\Valve\Steam", "SteamPath"),
        (r"HKLM\SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (r"HKLM\SOFTWARE\Valve\Steam", "InstallPath"),
    ] {
        if let Ok(k) = sys.reg(reg, winreg::enums::KEY_READ)
            && let Ok(v) = k.get_value::<String, _>(name)
        {
            clients.push(PathBuf::from(v.replace('/', "\\")));
        }
    }
    clients.extend(sys.programs.iter().map(|d| d.join("Steam")));
    let mut standalone = vec![];
    if !sys.is_lab() {
        for d in disks() {
            let drive = Path::new(&d.root);
            clients.extend([drive.join("Steam"), drive.join(r"Games\Steam")]);
            standalone.push(drive.join("SteamLibrary"));
        }
    }
    let mut main = None;
    for client in clients {
        if !ordinary(sys, &client) || !client.is_dir() {
            continue;
        }
        if main.is_none() {
            main = Some(client.clone());
        }
        let mut libraries = vec![client.clone()];
        for file in [r"steamapps\libraryfolders.vdf", r"config\libraryfolders.vdf"] {
            if let Some(v) = small_text(sys, &client.join(file)) {
                for (depth, k, v) in fields(&v) {
                    if (k == "path" && depth == 2) || (depth == 1 && k.parse::<u32>().is_ok()) {
                        libraries.push(PathBuf::from(v.replace('/', "\\")))
                    }
                }
            }
        }
        for lib in libraries.into_iter().take(100) {
            let dir = lib.join("steamapps");
            if ordinary(sys, &dir) && dir.is_dir() && seen.insert(key(&dir)) {
                roots.push((client.clone(), dir))
            }
        }
    }
    for lib in standalone {
        let dir = lib.join("steamapps");
        if ordinary(sys, &dir) && dir.is_dir() && seen.insert(key(&dir)) {
            roots.push((main.clone().unwrap_or(lib), dir))
        }
    }
    roots
}

fn steam(sys: &System, client: &Path, dir: &Path, p: &Path, job: &Job) -> Result<Option<Game>> {
    let Some(body) = small_text(sys, p) else { return Ok(None) };
    let map: HashMap<_, _> = fields(&body).into_iter().filter(|f| f.0 == 1).map(|(_, k, v)| (k, v)).collect();
    let field = |k: &str| map.get(k).map(|s| s.trim()).unwrap_or("");
    let Ok(app) = field("appid").parse::<u32>() else { return Ok(None) };
    let title = field("name");
    let folder = field("installdir");
    let state = field("stateflags").parse::<u32>().unwrap_or(0);
    let lower = title.to_ascii_lowercase();
    if app == 0
        || app == 228980
        || !filename(p).eq_ignore_ascii_case(&format!("appmanifest_{app}.acf"))
        || state & 4 == 0
        || state & 1 != 0
        || title.is_empty()
        || folder.is_empty()
        || folder.contains(['\\', '/', ':'])
        || matches!(folder, "." | "..")
        || lower.contains("dedicated server")
        || lower.contains("redistributables")
        || matches!(lower.as_str(), "steamvr" | "wallpaper engine" | "steamworks sdk" | "steam linux runtime")
    {
        return Ok(None);
    }
    let location = dir.join("common").join(folder);
    let Some(exe) = find_exe(sys, &location, job)? else { return Ok(None) };
    let Some(mut g) = Game::new(sys, title.into(), location, exe) else { return Ok(None) };
    g.id = format!("steam-{app}");
    g.platform = "Steam";
    g.bytes = field("sizeondisk").parse().unwrap_or(0);
    g.last_played = field("lastplayed").parse().unwrap_or(0);
    g.steam = Some((app, client.into()));
    Ok(Some(g))
}

fn epic(sys: &System, path: &Path) -> Option<Game> {
    let body = small_text(sys, path)?;
    let v: Value = serde_json::from_str(body.trim_start_matches('\u{feff}')).ok()?;
    if v["bIsIncompleteInstall"] == true
        || v["bIsApplication"] == false
        || v["bIsDLC"] == true
        || v["bIsExecutable"] == false
        || v["AppCategories"]
            .as_array()
            .is_some_and(|list| list.iter().any(|s| s == "engines" || s == "plugins" || s == "dlc"))
    {
        return None;
    }
    let name = v["DisplayName"].as_str()?.trim();
    let slug = v["AppName"].as_str()?.trim();
    if name.is_empty() || slug.is_empty() || slug.starts_with("UE_") || name.starts_with("Unreal Engine") {
        return None;
    }
    let dir = PathBuf::from(v["InstallLocation"].as_str()?.replace('/', "\\"));
    let relative = PathBuf::from(v["LaunchExecutable"].as_str()?.replace('/', "\\"));
    if !relative.is_relative() || relative.components().any(|p| !matches!(p, std::path::Component::Normal(_)))
    {
        return None;
    }
    let exe = dir.join(relative);
    let mut g = Game::new(sys, name.to_owned(), dir, exe)?;
    g.id = format!("epic-{}", digest(slug));
    g.platform = "Epic";
    g.epic = Some(slug.into());
    g.bytes = v["InstallSize"].as_u64().unwrap_or(0);
    Some(g)
}

// A portable game may publish its Steam ID even when the client has no install
// record. This is an artwork hint only, never a launch or ownership decision.
fn artwork_id(sys: &System, game: &Game) -> Option<u32> {
    let parent = game.exe.parent()?;
    for dir in [parent, game.location.as_path()] {
        let file = dir.join("steam_appid.txt");
        if ordinary(sys, &file)
            && fs::metadata(&file).is_ok_and(|m| m.len() <= 64)
            && let Some(id) = small_text(sys, &file)
                .and_then(|s| s.trim_start_matches('\u{feff}').trim().parse::<u32>().ok())
            && !matches!(id, 0 | 480 | 228980)
        {
            return Some(id);
        }
    }
    None
}

pub(super) fn installed(sys: &System, job: &Job, settings: &Settings) -> Result<Vec<Game>> {
    let mut out = vec![];
    let roots = steam_roots(sys);
    for (client, dir) in &roots {
        let Ok(iter) = fs::read_dir(dir) else { continue };
        for item in iter.flatten().take(16000) {
            let p = item.path();
            if !extension(&p, "acf") {
                continue;
            }
            job.check()?;
            if let Some(g) = steam(sys, client, dir, &p, job)? {
                out.push(g);
            }
        }
    }
    let dir = sys.shared.join(r"Epic\EpicGamesLauncher\Data\Manifests");
    if ordinary(sys, &dir)
        && let Ok(iter) = fs::read_dir(&dir)
    {
        for item in iter.flatten().take(10000) {
            job.check()?;
            if extension(&item.path(), "item")
                && let Some(g) = epic(sys, &item.path())
            {
                out.push(g);
            }
        }
    }
    for pref in settings.values() {
        job.check()?;
        if let Some((dir, exe)) = &pref.manual
            && let Some(mut game) = portable(sys, dir.clone(), exe.clone())
        {
            game.art_id = artwork_id(sys, &game);
            if let Some((client, _)) = roots.first()
                && let Some(id) = game.art_id
            {
                game.artwork_hint = Some((id, client.clone()));
            }
            out.push(game);
        }
    }
    Ok(out)
}
