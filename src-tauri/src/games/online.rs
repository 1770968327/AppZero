//! Only verified installed games enter here. A provider never creates an installation,
//! starts a game, receives a path, or supplies a URL directly to the renderer.
use super::*;
use art::Picture;
use https::fetch;

#[derive(Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Policy {
    mode: String,
    grid: String,
    client: String,
    token: String,
}
impl Policy {
    pub fn public(&self) -> Value {
        json!({"mode":self.mode,"grid":!self.grid.is_empty(),"igdb":!self.client.is_empty() && !self.token.is_empty()})
    }
}
pub(super) fn policy(db: &Db) -> Result<Policy> {
    Ok(db.get("config", "game-art-policy")?.unwrap_or_else(|| Policy {
        mode: "steam".into(),
        grid: String::new(),
        client: String::new(),
        token: String::new(),
    }))
}
pub(super) fn settings(db: &Db, r: &Request) -> Result<Value> {
    let mut p = policy(db)?;
    ensure!(matches!(r.mode.as_str(), "steam" | "local" | "auto"), "请选择有效的封面来源");
    p.mode.clone_from(&r.mode);
    let update = |field: &mut String, input: &str, clear: bool| -> Result<()> {
        let v = input.trim();
        if clear {
            field.clear()
        } else if !v.is_empty() {
            ensure!(
                (6..=512).contains(&v.len())
                    && v.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
                "请检查图库访问凭据"
            );
            *field = v.into();
        }
        Ok(())
    };
    let clearing = |key: &str| r.ids.iter().any(|v| v == key);
    update(&mut p.grid, &r.extra, clearing("grid"))?;
    update(&mut p.client, &r.name, clearing("igdb"))?;
    update(&mut p.token, &r.query, clearing("igdb"))?;
    ensure!(p.client.is_empty() == p.token.is_empty(), "请同时填写 IGDB 客户端 ID 和访问令牌");
    db.save("config", "game-art-policy", &p)?;
    Ok(p.public())
}
fn encode(s: &str) -> String {
    use std::fmt::Write;
    let mut encoded = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            encoded.push(b as char)
        } else {
            let _ = write!(encoded, "%{b:02X}");
        }
    }
    encoded
}
fn valid_title(s: &str) -> bool {
    (1..=100).contains(&s.chars().count())
        && !s.contains(['\\', '/', '"', ';', '<', '>', '|', '@'])
        && !s.chars().any(char::is_control)
        && !s.to_lowercase().ends_with(".exe")
        && !s.starts_with('.')
}
fn simplify(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}
fn segment(s: &str) -> bool {
    (1..=150).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}

struct Hit {
    title: String,
    id: String,
}
fn matches(mut hits: Vec<Hit>, query: &str, automatic: bool) -> Vec<Hit> {
    if automatic {
        let key = simplify(query);
        hits.retain(|h| simplify(&h.title) == key);
        if hits.len() != 1 {
            hits.clear()
        }
    }
    hits.truncate(4);
    hits
}
fn parse_hits(provider: &str, raw: &Value) -> Vec<Hit> {
    let entries = match provider {
        "steam" => &raw["items"],
        "grid" => &raw["data"],
        _ => raw,
    };
    entries
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            if provider == "steam" && v["type"] != "app" {
                return None;
            }
            let title = v["name"].as_str()?.trim();
            if title.is_empty() || title.chars().count() > 180 {
                return None;
            }
            let id = if provider == "igdb" {
                let image = v["cover"]["image_id"].as_str()?;
                if !segment(image) {
                    return None;
                }
                image.into()
            } else {
                let id = u32::try_from(v["id"].as_u64()?).ok()?;
                if id == 0 {
                    return None;
                }
                id.to_string()
            };
            Some(Hit { title: title.into(), id })
        })
        .collect()
}

fn request(host: &str, path: &str, headers: &str, body: Option<&str>, job: &Job) -> Result<Value> {
    let raw = fetch(host, path, headers, body, 1024 * 1024, job)?;
    serde_json::from_slice(&raw).context("图库返回了无法识别的内容")
}
fn lookup(p: &Policy, provider: &str, query: &str, automatic: bool, job: &Job) -> Result<Vec<Hit>> {
    ensure!(valid_title(query), "请填写游戏名称，不要输入路径或网址");
    let data = match provider {
        "steam" => request(
            "store.steampowered.com",
            &format!("/api/storesearch/?term={}&l=schinese&cc=CN", encode(query)),
            "",
            None,
            job,
        )?,
        "grid" if !p.grid.is_empty() => request(
            "www.steamgriddb.com",
            &format!("/api/v2/search/autocomplete/{}", encode(query)),
            &format!("Authorization: Bearer {}\r\n", p.grid),
            None,
            job,
        )?,
        "igdb" if !p.token.is_empty() => request(
            "api.igdb.com",
            "/v4/games",
            &format!(
                "Client-ID: {}\r\nAuthorization: Bearer {}\r\nContent-Type: text/plain\r\n",
                p.client, p.token
            ),
            Some(&format!("search \"{query}\"; fields name,cover.image_id; limit 8;")),
            job,
        )?,
        _ => bail!("请先在封面设置中配置该图库"),
    };
    Ok(matches(parse_hits(provider, &data), query, automatic))
}

fn download(host: &str, path: &str, source: &str, job: &Job) -> Result<Picture> {
    let body = fetch(host, path, "", None, 5 * 1024 * 1024, job)?;
    let pic = art::picture(&body, source)?;
    ensure!(pic.width >= 240 && pic.height >= 200 && !pic.icon, "图片分辨率不足");
    Ok(pic)
}
fn steam_asset(name: &str) -> bool {
    name.len() < 240
        && name.split('/').all(|s| {
            !s.is_empty()
                && !s.starts_with('.')
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        })
        && [".jpg", ".jpeg", ".png", ".webp"].iter().any(|suffix| name.ends_with(suffix))
}
fn steam(id: &str, hero: bool, job: &Job) -> Result<(Picture, Option<Picture>)> {
    let app = id.parse::<u32>()?;
    let input = json!({"ids":[{"appid":app}],"context":{"language":"schinese","country_code":"CN","steam_realm":1},"data_request":{"include_assets":true}});
    let response = request(
        "api.steampowered.com",
        &format!("/IStoreBrowseService/GetItems/v1/?input_json={}", encode(&input.to_string())),
        "",
        None,
        job,
    )
    .unwrap_or_default();
    let assets = &response["response"]["store_items"][0]["assets"];
    let load = |field: &str, default: &str| -> Result<Picture> {
        let name = assets[field].as_str().filter(|s| steam_asset(s)).unwrap_or(default);
        let path = format!("/store_item_assets/steam/apps/{app}/{name}");
        download("shared.steamstatic.com", &path, "Steam", job)
            .or_else(|_| download("shared.akamai.steamstatic.com", &path, "Steam", job))
    };
    let standard = || load("library_capsule", "library_600x900.jpg");
    let cover = if assets["library_capsule_2x"].as_str().is_some_and(steam_asset) {
        load("library_capsule_2x", "library_600x900_2x.jpg").or_else(|_| standard())?
    } else {
        standard()?
    };
    ensure!(cover.poster(), "没有合适的竖版海报");
    let wide = if hero && assets["library_hero"].is_string() {
        load("library_hero", "library_hero.jpg").ok().filter(|pic| pic.layout == "wide")
    } else {
        None
    };
    Ok((cover, wide))
}

fn grid_link(row: &Value) -> Option<(&str, &str)> {
    if row["nsfw"] == true || row["humor"] == true || row["epilepsy"] == true {
        return None;
    }
    let url = row["url"].as_str()?.strip_prefix("https://")?;
    let (host, path) = url.split_at(url.find('/')?);
    if !matches!(host, "cdn2.steamgriddb.com" | "cdn.steamgriddb.com")
        || !path.starts_with("/grid/")
        || !steam_asset(&path[1..])
    {
        return None;
    }
    Some((host, path))
}
fn grids(p: &Policy, kind: &str, id: &str, limit: usize, job: &Job) -> Result<Vec<Picture>> {
    let id = id.parse::<u32>()?;
    let data = request(
        "www.steamgriddb.com",
        &format!("/api/v2/grids/{kind}/{id}?dimensions=600x900&types=static&nsfw=false&humor=false"),
        &format!("Authorization: Bearer {}\r\n", p.grid),
        None,
        job,
    )?;
    Ok(data["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(grid_link)
        .take(limit + 1)
        .filter_map(|(host, path)| download(host, path, "SteamGridDB", job).ok())
        .filter(Picture::poster)
        .take(limit)
        .collect())
}
fn posters(
    p: &Policy,
    source: &str,
    id: &str,
    limit: usize,
    hero: bool,
    job: &Job,
) -> Result<(Vec<Picture>, Option<Picture>)> {
    match source {
        "steam" => steam(id, hero, job).map(|(pic, wide)| (vec![pic], wide)),
        "grid" if !p.grid.is_empty() => Ok((grids(p, "game", id, limit, job)?, None)),
        "igdb" if !p.token.is_empty() && segment(id) => {
            let pic = download(
                "images.igdb.com",
                &format!("/igdb/image/upload/t_cover_big_2x/{id}.jpg"),
                "IGDB",
                job,
            )?;
            ensure!(pic.poster(), "没有合适的竖版海报");
            Ok((vec![pic], None))
        }
        _ => bail!("该图库尚未配置"),
    }
}

pub(super) fn search(sys: &System, db: &Db, g: &Game, r: &Request, job: &Job) -> Result<Value> {
    let p = policy(db)?;
    ensure!(p.mode != "local", "仅本地模式已关闭在线搜索");
    ensure!(!sys.is_lab() && !cfg!(feature = "acceptance"), "隔离测试不连接在线图库");
    g.check(sys)?;
    let query = r.query.trim();
    let hits = lookup(&p, &r.mode, query, false, job)?;
    let mut choices = Vec::new();
    let mut bytes = 0;
    let mut failure = None;
    for hit in hits {
        job.check()?;
        if choices.len() >= 4 || bytes >= 10 * 1024 * 1024 || policy(db)? != p {
            break;
        }
        match posters(&p, &r.mode, &hit.id, 4 - choices.len(), false, job) {
            Ok((pics, _)) => {
                for pic in pics {
                    if bytes + pic.src.len() > 12 * 1024 * 1024 {
                        break;
                    }
                    bytes += pic.src.len();
                    let key = uid();
                    db.cache_art(&format!("pick-{}-{key}", g.id), &pic)?;
                    choices.push(json!({"key":key,"title":hit.title,"src":pic.src,"width":pic.width,"height":pic.height,"source":pic.source}));
                }
            }
            Err(e) => failure = Some(e),
        }
    }
    if choices.is_empty()
        && let Some(err) = failure
    {
        return Err(err);
    }
    Ok(json!(choices))
}

fn automatic(
    p: &Policy,
    app: Option<u32>,
    query: &str,
    hero: bool,
    job: &Job,
) -> Result<Option<(Picture, Option<Picture>)>> {
    if let Some(id) = app {
        let cover = steam(&id.to_string(), hero, job);
        if cover.is_err()
            && !p.grid.is_empty()
            && let Some(pic) = grids(p, "steam", &id.to_string(), 1, job)?.pop()
        {
            return Ok(Some((pic, None)));
        }
        return cover.map(Some);
    }
    let mut failure = None;
    for source in ["steam", "grid", "igdb"] {
        job.check()?;
        if (source == "grid" && p.grid.is_empty()) || (source == "igdb" && p.token.is_empty()) {
            continue;
        }
        let hit = match lookup(p, source, query, true, job) {
            Ok(mut list) => list.pop(),
            Err(e) => {
                failure = Some(e);
                continue;
            }
        };
        if let Some(hit) = hit {
            match posters(p, source, &hit.id, 1, hero, job) {
                Ok((mut pics, wide)) => {
                    if let Some(pic) = pics.pop() {
                        return Ok(Some((pic, wide)));
                    }
                }
                Err(e) => failure = Some(e),
            }
        }
    }
    if let Some(e) = failure {
        return Err(e);
    }
    Ok(None)
}
pub(super) fn fill(sys: &System, db: &Db, g: &Game, r: &Request, job: &Job) -> Result<Value> {
    if g.prefs.cover || g.prefs.hidden || cfg!(feature = "acceptance") {
        return Ok(json!("skipped"));
    }
    let p = policy(db)?;
    let app = g.steam.as_ref().map(|v| v.0).or(g.art_id);
    let query = if g.prefs.name.is_empty() { g.title.trim() } else { g.prefs.name.trim() };
    let name = simplify(query);
    let by_name = p.mode == "auto"
        && valid_title(query)
        && name.chars().count() >= 2
        && !matches!(
            name.as_str(),
            "play" | "game" | "main" | "games" | "launcher" | "start" | "win64" | "bin" | "client"
        );
    if r.flag || r.mode == "missing" {
        art::invalidate(db, &g.id)
    }
    let local = art::local(sys, db, g, false);
    if local.as_ref().is_some_and(Picture::full_cover) {
        return Ok(json!("local"));
    }
    if p.mode == "local" || (app.is_none() && !by_name) || sys.is_lab() {
        return Ok(json!("skipped"));
    }
    let key = format!("online-false-{}", g.id);
    let miss = format!("miss-{}", g.id);
    let fingerprint = digest(format!("{app:?}-{}-{}-{}", name, p.public(), g.fingerprint));
    if !r.flag {
        if db.get::<Picture>("game-cache", &key)?.is_some() {
            return Ok(json!("cached"));
        }
        if r.mode != "missing"
            && let Some((last, until)) = db.get::<(String, i64)>("game-cache", &miss)?
            && fingerprint == last
            && until > now()
        {
            return Ok(json!("missing"));
        }
    }
    let wide = app.is_some() && local.as_ref().is_none_or(|v| v.layout != "wide");
    job.check()?;
    g.check(sys)?;
    let result = automatic(&p, app, query, wide, job);
    job.check()?;
    let preferences = read_settings(db)?;
    let current = preferences.get(&g.id);
    if policy(db)? != p
        || current.is_some_and(|v| v.hidden || v.cover)
        || (app.is_none() && current.map_or("", |v| &v.name) != g.prefs.name)
    {
        return Ok(json!("skipped"));
    }
    if let Ok(Some((pic, hero))) = result {
        let hero_key = format!("online-true-{}", g.id);
        if let Some(hero) = hero {
            db.cache_art(&hero_key, &hero)?
        } else if r.flag {
            let _ = db.erase("game-cache", &hero_key);
        }
        db.cache_art(&key, &pic)?;
        let _ = db.erase("game-cache", &miss);
        return Ok(json!("updated"));
    }
    let ttl = if result.is_err() { 15 * 60 * 1000 } else { 24 * 60 * 60 * 1000 };
    db.cache_art(&miss, &(fingerprint, now() + ttl))?;
    result?;
    Ok(json!("missing"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strict_match_and_provider_boundaries() {
        assert!(!valid_title(r"G:\Games\MyTitle"));
        assert!(!valid_title("game\nother"));
        assert!(!steam_asset("../app/cover.jpg"));
        assert!(steam_asset("01abc/library_600x900_schinese.jpg"));
        let bad = json!({"url":"https://cdn2.steamgriddb.com.example.com/grid/image.png"});
        assert!(grid_link(&bad).is_none());
        let blocked = json!({"url":"https://cdn2.steamgriddb.com/grid/image.png","nsfw":true});
        assert!(grid_link(&blocked).is_none());
        let grid = json!({"data":[{"name":"Game 2","id":42},{"name":"Game 2","id":45}]});
        assert!(matches(parse_hits("grid", &grid), "Game 2", true).is_empty());
        let igdb = json!([{"name":"Game","cover":{"image_id":"abc123"}},{"name":"Game 2","cover":{"image_id":"../secret"}}]);
        assert_eq!(matches(parse_hits("igdb", &igdb), "Game", true)[0].id, "abc123");
        assert!(matches(parse_hits("igdb", &igdb), "Game 2", true).is_empty());
    }
    #[test]
    #[ignore = "explicit public Steam connectivity check"]
    fn public_artwork_sample() -> Result<()> {
        let job = Job::default();
        let p =
            Policy { mode: "auto".into(), grid: String::new(), client: String::new(), token: String::new() };
        let hits = lookup(&p, "steam", "Portal 2", true, &job)?;
        ensure!(hits.len() == 1 && hits[0].id == "620", "没有找到示例");
        let (cover, wide) = steam("620", true, &job)?;
        println!(
            "Poster {}x{}, hero {:?}",
            cover.width,
            cover.height,
            wide.map(|pic| (pic.width, pic.height))
        );
        assert!(cover.poster() && cover.width >= 600);
        Ok(())
    }
}
