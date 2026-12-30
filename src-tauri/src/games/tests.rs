use super::*;
use crate::{engine::Engine, fixtures::Fixture};

fn issue(engine: &Engine, input: Value) -> Result<Value> {
    engine.handle(serde_json::from_value(input)?, &Job::default(), None)
}

#[test]
fn artwork_precedence_and_preferences() -> Result<()> {
    let f = Fixture::new()?;
    let dir = f.root.join("ArtSample");
    let launcher = dir.join(r"WeGameLauncher\game");
    fs::create_dir_all(&launcher)?;
    let exe = dir.join("ArtSample.exe");
    fs::write(&exe, "MZ inert sample")?;
    fs::write(dir.join("steam_appid.txt"), "620")?;
    let png = |width: u32, height: u32| -> Result<Vec<u8>> {
        let mut raw = Vec::new();
        {
            let encoder = png::Encoder::new(&mut raw, width, height);
            encoder.write_header()?.write_image_data(&vec![0; (width * height) as usize])?;
        }
        Ok(raw)
    };
    fs::write(dir.join("game.png"), png(32, 32)?)?;
    fs::write(launcher.join("game.png"), png(256, 256)?)?;
    let e = Engine::new(f.sys.clone())?;
    let entries = issue(&e, json!({"op":"gameCandidates","paths":[exe]}))?;
    let id = entries["games"][0]["id"].as_str().unwrap();
    issue(&e, json!({"op":"gameAdd","ids":[id]}))?;
    let list = issue(&e, json!({"op":"gameList"}))?;
    assert_eq!(list["games"][0]["artId"], 620);
    assert_eq!(list["artwork"], json!({"mode":"steam","grid":false,"igdb":false}));
    let get = || issue(&e, json!({"op":"gameArt","id":id}));
    let first = get()?;
    assert_eq!(first["width"], 256);
    assert_eq!(first["icon"], true);
    let again = || issue(&e, json!({"op":"gameArt","id":id,"extra":first["cacheTag"]}));
    assert_eq!(again()?, "unchanged");
    fs::write(dir.join("banner.png"), png(900, 450)?)?;
    issue(&e, json!({"op":"gameList","flag":true}))?;
    assert_eq!(again()?["layout"], "wide");
    let remote = art::picture(&png(600, 900)?, "Steam")?;
    e.db.cache_art(&format!("online-false-{id}"), &remote)?;
    assert_eq!(get()?["source"], "Steam");
    fs::write(dir.join("poster.png"), png(300, 450)?)?;
    issue(&e, json!({"op":"gameList","flag":true}))?;
    assert_eq!(get()?["width"], 300);
    let preview = uid();
    let pick = json!({"op":"gameEdit","mode":"chooseArt","name":preview,"id":id});
    e.db.cache_art(&format!("pick-other-{preview}"), &remote)?;
    assert!(issue(&e, pick.clone()).is_err());
    e.db.cache_art(&format!("pick-{id}-{preview}"), &remote)?;
    issue(&e, pick)?;
    assert_eq!(get()?["width"], 600);
    assert_eq!(issue(&e, json!({"op":"gameArtFill","id":id,"flag":true}))?, "skipped");
    e.db.erase("game-cache", &format!("pick-{id}-{preview}"))?;
    assert_eq!(get()?["source"], "自选封面");
    issue(&e, json!({"op":"gameEdit","mode":"cover","id":id}))?;
    assert_eq!(get()?["width"], 300);
    let pref = issue(
        &e,
        json!({"op":"gameArtPolicy","mode":"auto","extra":"test-grid","name":"test-client","query":"test-token"}),
    )?;
    assert_eq!(pref, json!({"mode":"auto","grid":true,"igdb":true}));
    assert!(!issue(&e, json!({"op":"gameList"}))?.to_string().contains("test-token"));
    assert!(issue(&e, json!({"op":"gameArtPolicy","mode":"auto","extra":"bad\r\nheader"})).is_err());
    let local = issue(&e, json!({"op":"gameArtPolicy","mode":"local","ids":["grid","igdb"]}))?;
    assert_eq!(local, json!({"mode":"local","grid":false,"igdb":false}));
    assert!(
        issue(&e, json!({"op":"gameArtSearch","id":id,"mode":"steam","query":"sample"}))
            .unwrap_err()
            .to_string()
            .contains("仅本地")
    );
    Ok(())
}

#[test]
fn platform_installations_require_real_files_and_local_roots() -> Result<()> {
    let f = Fixture::new()?;
    let e = Engine::new(f.sys.clone())?;
    let client = f.sys.programs[0].join("Steam");
    let other = f.root.join("Extra Library");
    let library = other.join("steamapps");
    let dir = library.join(r"common\ELDEN RING\Game");
    fs::create_dir_all(&dir)?;
    fs::create_dir_all(client.join("steamapps"))?;
    let folders = format!(
        r#""libraryfolders" {{ "1" {{ "path" "{}" "apps" {{ "1245620" "0" }} }} }}"#,
        text(&other).replace('\\', r"\\")
    );
    fs::write(client.join(r"steamapps\libraryfolders.vdf"), folders)?;
    let manifest = |id: &str, name: &str, flag: usize| {
        fs::write(
            library.join(format!("appmanifest_{id}.acf")),
            format!(
                r#""AppState" {{ "appid" "{id}" "StateFlags" "{flag}" "name" "ELDEN RING" "installdir" "{name}" "SizeOnDisk" "420" "LastPlayed" "123" }}"#
            ),
        )
    };
    manifest("1245620", "ELDEN RING", 4)?;
    manifest("3", "ELDEN RING", 1)?;
    manifest("4", "removed", 4)?;
    manifest("5", "..", 4)?;
    manifest("6", "ELDEN RING", 4)?;
    manifest("228980", "ELDEN RING", 4)?;
    let exe = dir.join("eldenring.exe");
    fs::write(&exe, "MZ harmless placeholder")?;
    let remote = client.join(r"userdata\123\1245620\remote");
    let account = f.sys.roaming.join(r"EldenRing\7600");
    for p in [&remote, &account] {
        fs::create_dir_all(p)?;
        fs::write(p.join("A.sl2"), "save")?;
    }

    let epic = f.sys.shared.join(r"Epic\EpicGamesLauncher\Data\Manifests");
    let game = f.root.join("Epic Sample");
    fs::create_dir_all(&epic)?;
    fs::create_dir_all(game.join("bin"))?;
    fs::write(game.join(r"bin\sample.exe"), "MZ not executable")?;
    for (i, target, partial) in
        [(1, "bin/sample.exe", false), (2, "bin/sample.exe", true), (3, "../escape.exe", false)]
    {
        let entry = json!({"AppName":format!("Epic{i}"),"InstallLocation":game,"LaunchExecutable":target,"DisplayName":"Sample","bIsIncompleteInstall":partial});
        fs::write(epic.join(format!("{i}.item")), entry.to_string())?;
    }
    fs::write(f.root.join("escape.exe"), "MZ not executable")?;
    let list = issue(&e, json!({"op":"gameList"}))?;
    let games = list["games"].as_array().unwrap();
    assert_eq!(games.len(), 2);
    assert_eq!(games.iter().filter(|g| g["platform"] == "Epic").count(), 1);
    let steam = games.iter().find(|g| g["platform"] == "Steam").unwrap();
    assert_eq!(steam["bytes"], 420);
    assert_eq!(steam["lastPlayed"], 123);
    // A duplicate manifest cannot cause a second import.
    let id = &steam["id"];
    let extra = issue(&e, json!({"op":"gameCandidates","paths":[exe]}))?;
    assert_eq!(extra["existing"], json!([id]));
    assert_eq!(extra["games"], json!([]));
    assert!(issue(&e, json!({"op":"gameLaunch","id":id})).is_err());
    fs::write(&exe, "MZ updated")?;
    assert!(issue(&e, json!({"op":"gameDetails","id":id})).is_err());
    fs::remove_file(library.join("appmanifest_6.acf"))?;
    issue(&e, json!({"op":"gameList"}))?;
    let details = issue(&e, json!({"op":"gameDetails","id":"steam-1245620"}))?;
    assert_eq!(details["locations"][0]["path"], text(&account));
    assert_eq!(details["locations"][1]["path"], text(&remote));
    fs::remove_file(exe)?;
    let remaining = issue(&e, json!({"op":"gameList"}))?;
    assert_eq!(remaining["games"].as_array().unwrap().len(), 1);
    assert!(issue(&e, json!({"op":"gameDetails","id":"steam-1245620"})).is_err());
    Ok(())
}

#[test]
fn portable_confirmation_preferences_and_offline_disks() -> Result<()> {
    let f = Fixture::new()?;
    let dir = f.root.join("Games").join("Star");
    fs::create_dir_all(&dir)?;
    let exe = dir.join("Star.exe");
    fs::write(&exe, "MZ inert data")?;
    let saves = dir.join("Saves");
    let custom = f.root.join("My Saves");
    fs::create_dir(&saves)?;
    fs::create_dir(&custom)?;
    fs::write(saves.join("slot.sav"), "do not change")?;
    fs::write(dir.join("unins000.exe"), "MZ excluded")?;
    fs::write(dir.join("setup.exe"), "MZ excluded")?;
    fs::write(dir.join("nonbinary.exe"), "text only")?;
    let e = Engine::new(f.sys.clone())?;
    let candidates = issue(
        &e,
        json!({"op":"gameCandidates","paths":[dir,exe,dir.join("setup.exe"),dir.join("nonbinary.exe")]}),
    )?;
    assert_eq!(candidates["games"].as_array().unwrap().len(), 1);
    let id = &candidates["games"][0]["id"];
    assert_eq!(issue(&e, json!({"op":"gameList"}))?["games"], json!([]));
    assert!(issue(&e, json!({"op":"gameAdd","ids":["not-a-candidate"]})).is_err());
    fs::write(&exe, "MZ changed!")?;
    assert!(issue(&e, json!({"op":"gameAdd","ids":[id]})).is_err());
    issue(&e, json!({"op":"gameCandidates","paths":[dir]}))?;
    issue(&e, json!({"op":"gameAdd","ids":[id]}))?;
    issue(&e, json!({"op":"gameList"}))?;
    for flag in ["hidden", "favorite"] {
        issue(&e, json!({"op":"gameEdit","mode":flag,"flag":true,"id":id}))?;
    }
    issue(&e, json!({"op":"gameEdit","mode":"name","name":"繁星","id":id}))?;
    let add =
        |path: &Path| issue(&e, json!({"op":"gameEdit","mode":"folder","path":path,"flag":true,"id":id}));
    assert!(add(&f.sys.home).is_err());
    assert!(add(&exe).is_err());
    add(&custom)?;
    add(&custom)?;
    let invalid = dir.join("cover.png");
    fs::write(&invalid, "not a picture")?;
    assert!(issue(&e, json!({"op":"gameEdit","mode":"cover","path":invalid,"id":id})).is_err());
    assert_eq!(issue(&e, json!({"op":"gameArt","id":id}))?, Value::Null);
    fs::write(&invalid, include_bytes!("../../icons/32x32.png"))?;
    issue(&e, json!({"op":"gameEdit","mode":"cover","path":invalid,"id":id}))?;
    fs::remove_file(&invalid)?;
    drop(e);
    let reopened = Engine::new(f.sys.clone())?;
    let list = issue(&reopened, json!({"op":"gameList"}))?;
    let pref = &list["games"][0]["prefs"];
    assert_eq!(pref["name"], "繁星");
    assert_eq!(pref["favorite"], true);
    assert_eq!(pref["hidden"], true);
    assert!(
        issue(&reopened, json!({"op":"gameArt","id":id}))?["src"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    let info = issue(&reopened, json!({"op":"gameDetails","id":id}))?;
    assert_eq!(info["locations"].as_array().unwrap().len(), 2);
    assert_eq!(info["locations"][0]["path"], text(&custom));
    assert_eq!(info["locations"][1]["path"], text(&saves));
    assert_eq!(fs::read_to_string(saves.join("slot.sav"))?, "do not change");
    fs::remove_file(&exe)?;
    assert_eq!(issue(&reopened, json!({"op":"gameList"}))?["games"], json!([]));
    Ok(())
}
