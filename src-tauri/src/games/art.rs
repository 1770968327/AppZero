//! Resolve artwork by game ID. Never expose a general-purpose filesystem URL
//! or hand SVG, HTML, or an arbitrary file to the webview.
use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};

const MAX_BYTES: u64 = 12 * 1024 * 1024;

// Inspect just the image header. Newer librarycache folders can contain only
// hash-named files; aspect ratio distinguishes box art, heroes, icons and logos.
fn format(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    let be = |i| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u32);
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16)? == b"IHDR" {
        return Some((
            "png",
            u32::from_be_bytes(b.get(16..20)?.try_into().ok()?),
            u32::from_be_bytes(b.get(20..24)?.try_into().ok()?),
        ));
    }
    if b.starts_with(b"RIFF") && b.get(8..12)? == b"WEBP" {
        let le = |i| Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?));
        return match b.get(12..16)? {
            b"VP8 " => Some(("webp", le(26)? & 0x3fff, (le(26)? >> 16) & 0x3fff)),
            b"VP8L" => Some(("webp", (le(21)? & 0x3fff) + 1, ((le(21)? >> 14) & 0x3fff) + 1)),
            b"VP8X" => Some(("webp", (le(24)? & 0xffffff) + 1, (le(27)? & 0xffffff) + 1)),
            _ => None,
        };
    }
    if b.starts_with(&[0xff, 0xd8]) {
        let mut i = 2;
        while b.get(i) == Some(&0xff) {
            i += 1;
            while b.get(i) == Some(&0xff) {
                i += 1;
            }
            let marker = *b.get(i)?;
            i += 1;
            if matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
                return Some(("jpeg", be(i + 5)?, be(i + 3)?));
            }
            let n = be(i)?;
            if n < 2 || marker == 0xda {
                break;
            }
            i += n as usize;
        }
    }
    None
}

fn open(sys: &System, p: &Path) -> Result<fs::File> {
    ensure!(ordinary(sys, p) && p.is_file(), "图片不可用");
    let f = fs::File::open(p)?;
    ensure!((1..=MAX_BYTES).contains(&f.metadata()?.len()), "请使用 12 MB 以内的图片");
    Ok(f)
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Picture {
    pub src: String,
    pub width: u32,
    pub height: u32,
    pub icon: bool,
    pub layout: String,
    pub source: String,
}
impl Picture {
    fn new(src: String, width: u32, height: u32, source: &str) -> Self {
        let ratio = width as f32 / height as f32;
        let icon =
            width < 160 || height < 112 || !(0.4..4.5).contains(&ratio) || (0.91..1.21).contains(&ratio);
        let layout = if icon {
            "icon"
        } else if ratio >= 1.21 {
            "wide"
        } else {
            "poster"
        };
        Self { src, width, height, icon, layout: layout.into(), source: source.into() }
    }
    pub fn poster(&self) -> bool {
        self.layout == "poster"
    }
    pub fn full_cover(&self) -> bool {
        self.poster() && self.width >= 240 && self.height >= 300
    }
    fn custom(src: String) -> Option<Self> {
        let raw = src.split_once(',')?.1;
        let head = STANDARD.decode(raw.get(..raw.len().min(87380))?).ok()?;
        let (_, w, h) = format(&head)?;
        let mut pic = Self::new(src, w, h, "自选封面");
        if pic.icon && w.min(h) >= 240 {
            pic.icon = false;
            pic.layout = "poster".into();
        }
        Some(pic)
    }
}

pub(super) fn picture(body: &[u8], source: &str) -> Result<Picture> {
    let (kind, w, h) = format(body).context("请选择 JPG、PNG 或 WebP 格式的封面")?;
    ensure!(
        body.len() <= MAX_BYTES as usize && w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 36_000_000,
        "图片尺寸异常或过大，请选择其他图片"
    );
    Ok(Picture::new(format!("data:image/{kind};base64,{}", STANDARD.encode(body)), w, h, source))
}

pub(super) fn data(sys: &System, p: &Path) -> Result<Picture> {
    let mut body = vec![];
    open(sys, p)?.take(MAX_BYTES + 1).read_to_end(&mut body)?;
    picture(&body, "本机图片")
}

fn candidates(sys: &System, game: &Game, hero: bool) -> Vec<PathBuf> {
    let mut paths = vec![];
    let add = |out: &mut Vec<PathBuf>, folder: &Path, stem: &str| {
        for suffix in ["jpg", "png", "webp", "jpeg"] {
            let p = folder.join(format!("{stem}.{suffix}"));
            if p.is_file() {
                out.push(p);
            }
        }
    };
    if let Some((app, client)) = game.steam.as_ref().or(game.artwork_hint.as_ref()) {
        let user = client.join("userdata");
        if ordinary(sys, &user) {
            for user in dirs(&user, 50).filter(|p| filename(p).parse::<u64>().is_ok()) {
                let grid = user.join(r"config\grid");
                if ordinary(sys, &grid) && grid.is_dir() {
                    add(&mut paths, &grid, &format!("{app}{}", if hero { "_hero" } else { "p" }));
                }
            }
        }
        let cache = client.join(r"appcache\librarycache");
        if ordinary(sys, &cache) && cache.is_dir() {
            let stem = if hero { "library_hero" } else { "library_600x900" };
            let folder = cache.join(app.to_string());
            if ordinary(sys, &folder) && folder.is_dir() {
                let mut matches = Vec::new();
                // Current clients also put one asset per content-hash subdirectory.
                let subdirs = std::iter::once(folder.clone()).chain(dirs(&folder, 100).take(24));
                for sub in subdirs {
                    let Ok(iter) = fs::read_dir(&sub) else { continue };
                    for e in iter.flatten().take(120) {
                        let p = e.path();
                        let n = filename(&p).to_lowercase();
                        if n.contains("logo")
                            || n.contains("icon")
                            || n.contains("_blur")
                            || paths.contains(&p)
                            || !["jpg", "jpeg", "png", "webp"].iter().any(|ext| extension(&p, ext))
                        {
                            continue;
                        }
                        let Ok(f) = open(sys, &p) else { continue };
                        let mut head = vec![];
                        if f.take(65536).read_to_end(&mut head).is_err() {
                            continue;
                        }
                        if let Some((_, w, h)) = format(&head)
                            && w >= 120
                            && h >= 120
                        {
                            let ratio = w as f32 / h as f32;
                            if (hero && ratio > 1.5) || (!hero && (0.45..0.91).contains(&ratio)) {
                                let ideal = if hero { 3.1 } else { 0.667 };
                                let kind =
                                    if n.starts_with(stem) || (!hero && n.starts_with("library_capsule")) {
                                        0
                                    } else {
                                        1
                                    };
                                matches.push((
                                    kind,
                                    !n.contains("_schinese"),
                                    ((ratio - ideal).abs() * 100.0) as u32,
                                    std::cmp::Reverse(w),
                                    p,
                                ));
                            }
                        }
                    }
                }
                matches.sort();
                paths.extend(matches.into_iter().map(|(_, _, _, _, p)| p));
            }
            add(&mut paths, &cache, &format!("{app}_{stem}_schinese"));
            add(&mut paths, &cache, &format!("{app}_{stem}"));
        }
    }
    // Only consider a game's exact platform ID. Never take another title's
    // artwork from a shared launcher cache or walk a whole game directory.
    if let Some(id) = &game.epic
        && !id.is_empty()
        && id.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
        && !id.starts_with('.')
    {
        for dir in [
            sys.local.join(r"EpicGamesLauncher\Saved\Catalog"),
            sys.shared.join(r"Epic\EpicGamesLauncher\Data\Catalog"),
            sys.local.join(r"EpicGamesLauncher\Saved\Images"),
        ] {
            if !ordinary(sys, &dir) || !dir.is_dir() {
                continue;
            }
            add(&mut paths, &dir, id);
            let folder = dir.join(id);
            if ordinary(sys, &folder) && folder.is_dir() {
                for n in [
                    "DieselGameBoxTall",
                    "OfferImageTall",
                    "cover",
                    "DieselGameBox",
                    "OfferImageWide",
                    "hero",
                    "thumbnail",
                ] {
                    add(&mut paths, &folder, n);
                }
            }
        }
    }
    for root in folders(game) {
        if !ordinary(sys, &root) || !root.is_dir() {
            continue;
        }
        for n in [
            "library_600x900",
            "cover",
            "poster",
            "folder",
            "boxart",
            "library_hero",
            "hero",
            "banner",
            "background",
            "splash",
            "game",
            "icon",
            "logo",
        ] {
            add(&mut paths, &root, n)
        }
        if let Some(stem) = game.exe.file_stem() {
            add(&mut paths, &root, &stem.to_string_lossy());
        }
    }
    paths
}

fn folders(game: &Game) -> Vec<PathBuf> {
    let mut v = vec![game.location.clone()];
    for sub in [r"WeGameLauncher\game", r"TCLS\ui", r"Content\Splash", "images", "Artwork", r".egstore"] {
        v.push(game.location.join(sub))
    }
    if let Some(parent) = game.exe.parent()
        && parent != game.location
    {
        v.push(parent.into())
    }
    v
}
fn choose(sys: &System, game: &Game, hero: bool) -> Option<(Picture, PathBuf)> {
    let mut best: Option<(Picture, PathBuf)> = None;
    let mut seen = HashSet::new();
    for path in candidates(sys, game, hero) {
        if !seen.insert(path.clone()) {
            continue;
        }
        let Ok(pic) = data(sys, &path) else { continue };
        if hero && pic.layout != "wide" {
            continue;
        }
        if pic.full_cover() || hero {
            return Some((pic, path));
        }
        if best.as_ref().is_none_or(|(prev, _)| {
            (pic.poster(), !pic.icon, pic.width.min(pic.height))
                > (prev.poster(), !prev.icon, prev.width.min(prev.height))
        }) {
            best = Some((pic, path));
        }
    }
    if !hero
        && (game.steam.is_some() || game.artwork_hint.is_some())
        && best.as_ref().is_none_or(|(pic, _)| pic.icon)
        && let Some(wide) = choose(sys, game, true)
    {
        return Some(wide);
    }
    if hero || best.as_ref().is_some_and(|(pic, _)| !pic.icon || pic.width >= 256) {
        return best;
    }
    let mut icons = vec![game.exe.clone()];
    for folder in folders(game) {
        if !ordinary(sys, &folder) || !folder.is_dir() {
            continue;
        }
        for n in ["game.ico", "icon.ico", "app.ico", "logo.ico"] {
            icons.push(folder.join(n));
        }
        if let Some(stem) = game.exe.file_stem() {
            icons.push(folder.join(stem).with_extension("ico"));
        }
    }
    for path in icons {
        if !ordinary(sys, &path) || !path.is_file() {
            continue;
        }
        if let Some((src, size)) = crate::icons::game_icon(&path)
            && best.as_ref().is_none_or(|(prev, _)| size > prev.width.min(prev.height))
        {
            best = Some((Picture::new(src, size, size, "本机图标"), path));
            if size >= 256 {
                break;
            }
        }
    }
    if best.is_none()
        && ordinary(sys, &game.exe)
        && let Ok(src) = crate::icons::extract(&game.exe, 0)
    {
        best = Some((Picture::new(src, 32, 32, "本机图标"), game.exe.clone()))
    }
    best
}

#[derive(Serialize, Deserialize)]
struct Local {
    stamp: String,
    file: Option<PathBuf>,
    image: Option<Picture>,
    time: i64,
}
fn stamp(sys: &System, g: &Game, file: Option<&Path>) -> String {
    let mut dirs = vec![g.location.clone(), g.location.join(r"WeGameLauncher\game")];
    if let Some((id, client)) = g.steam.as_ref().or(g.artwork_hint.as_ref()) {
        dirs.push(client.join(r"appcache\librarycache").join(id.to_string()))
    }
    if let Some(p) = file {
        dirs.push(p.into())
    }
    let mut signature = g.fingerprint.clone();
    for p in dirs {
        if ordinary(sys, &p)
            && let Ok(m) = p.metadata()
        {
            signature.push_str(&format!("{}:{}:{:?}", key(p), m.len(), m.modified().ok()));
        }
    }
    digest(signature)
}

pub(super) fn local(sys: &System, db: &Db, g: &Game, hero: bool) -> Option<Picture> {
    let id = format!("local-{hero}-{}", g.id);
    if let Ok(Some(saved)) = db.get::<Local>("game-cache", &id)
        && now() - saved.time < 86400000
        && saved.stamp == stamp(sys, g, saved.file.as_deref())
    {
        return saved.image;
    }
    let (image, file) = choose(sys, g, hero).unzip();
    if !cfg!(feature = "acceptance") {
        let saved = Local { stamp: stamp(sys, g, file.as_deref()), file, image, time: now() };
        let _ = db.cache_art(&id, &saved);
        saved.image
    } else {
        image
    }
}

pub(super) fn invalidate(db: &Db, id: &str) {
    for hero in [false, true] {
        let _ = db.erase("game-cache", &format!("local-{hero}-{id}"));
    }
}

// Always resolve the current source first. A cached poster may be replaced
// outside the app, or a custom cover can supersede it between visits.
fn response(pic: Picture, known: &str) -> Value {
    let tag = format!(
        "{}:{}:{}:{}:{}:{}",
        digest(pic.src.as_bytes()),
        pic.width,
        pic.height,
        pic.icon,
        pic.layout,
        pic.source
    );
    if known == tag {
        return json!("unchanged");
    }
    let mut result = json!(pic);
    result["cacheTag"] = Value::String(tag);
    result
}

pub(super) fn load(sys: &System, db: &Db, game: &Game, hero: bool, known: &str) -> Result<Value> {
    if !hero
        && game.prefs.cover
        && let Some(src) = db.get::<String>("game-art", &game.id)?
        && let Some(pic) = Picture::custom(src)
    {
        return Ok(response(pic, known));
    }
    let local = local(sys, db, game, hero);
    if local.as_ref().is_none_or(|p| !p.full_cover() && !hero)
        && let Ok(Some(pic)) = db.get::<Picture>("game-cache", &format!("online-{hero}-{}", game.id))
    {
        return Ok(response(pic, known));
    }
    Ok(local.map_or(Value::Null, |pic| response(pic, known)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_pictures_match_both_content_and_display_metadata() {
        let mut pic = Picture::new("cover-a".into(), 300, 450, "Steam");
        let first = response(pic.clone(), "");
        let tag = first["cacheTag"].as_str().unwrap();
        assert_eq!(response(pic.clone(), tag), "unchanged");
        pic.source = "自选封面".into();
        assert_eq!(response(pic.clone(), tag)["source"], "自选封面");
        pic.source = "Steam".into();
        pic.src = "cover-b".into();
        assert_eq!(response(pic, tag)["src"], "cover-b");
    }

    #[test]
    fn read_sizes_and_reject_invalid_headers() {
        assert_eq!(
            format(b"\xff\xd8\xff\xe0\x00\x04AA\xff\xc2\x00\x0b\x08\x03\x84\x02\x58"),
            Some(("jpeg", 600, 900))
        );
        assert_eq!(format(b"\xff\xd8\xff\xc0\x00"), None);
        assert_eq!(format(b"\xff\xd8\xff\xd8\x00\x00"), None);
        assert_eq!(format(b"<svg></svg>"), None);
    }
}
