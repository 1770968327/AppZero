use super::*;
use crate::fixtures::Fixture;
use std::io::{Seek, SeekFrom};
const PASS: &str = "仅供隔离验证-42-demo";
fn prepare() -> Result<(Fixture, Db, Bundle)> {
    let f = Fixture::new()?;
    let s = &f.sys;
    let db = Db::open(s)?;
    for name in ["Canvas Editor", "Cloud Player"] {
        f.register(name, "missing")?;
        let dir = s.local.join(name);
        fs::create_dir_all(dir.join("Cache"))?;
        fs::write(dir.join("settings.ini"), "mode=portable\n")?;
        fs::write(dir.join("Cache/discard.bin"), "not intended for export")?;
        fs::write(dir.join("credentials.txt"), "not intended for export")?;
        fs::write(dir.join("auth.json"), r#"{"access_token":"sensitive"}"#)?;
        fs::write(dir.join("install.exe"), "inert")?;
        fs::write(dir.join("记录.sav"), b"old game")?;
        fs::write(dir.join("empty.txt"), b"")?;
    }
    f.reg(r"HKCU\SOFTWARE\Canvas Editor\Settings")?.set_value("Zoom", &120u32)?;
    let draft = catalog::draft(s, &inventory::desktop(s)?, &[], &Job::default())?;
    assert_eq!(draft.files.len(), 7, "{:?}", draft.notes);
    assert!(draft.skipped >= 8);
    Ok((f, db, draft))
}
fn pack(f: &Fixture, b: &mut Bundle) -> Result<PathBuf> {
    let (file, failed) = format::write(&f.sys, b, &f.root, PASS, false, &Job::default())?;
    assert!(failed.is_empty());
    Ok(file)
}
#[test]
fn fresh_profile_selective_restore_and_version_conflict() -> Result<()> {
    let (old, db, mut b) = prepare()?;
    let location = pack(&old, &mut b)?;
    let next = Fixture::on_project_disk()?;
    println!(
        "迁移测试 · {} → {} · 不同卷 {}",
        crate::volume::query(&old.root)?.root,
        crate::volume::query(&next.root)?.root,
        !one_drive(&old.root, &next.root)
    );
    let newfile = next.root.join("transfer.azpack");
    fs::copy(&location, &newfile)?;
    drop(db);
    drop(old);
    assert!(!location.exists());
    let sys = &next.sys;
    let db = Db::open(sys)?;
    next.register("Canvas Editor", "missing")?;
    let dir = sys.local.join("Canvas Editor");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("记录.sav"), "new progress")?;
    let job = Job::default();
    let desk = Desk::default();
    let act = |request| desk.handle(sys, &db, &[], request, &job);
    let view = act(Request {
        op: "transferOpen".into(),
        path: text(&newfile),
        query: PASS.into(),
        ..Default::default()
    })?;
    let id = view["id"].as_str().unwrap().to_string();
    let rows = view["targets"].as_array().unwrap();
    assert_eq!(rows.iter().filter(|r| r["state"] == "pending").count(), 3);
    let ids = rows
        .iter()
        .filter(|r| r["state"] == "new")
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 3);
    let command = |ids, mode: &str| Request {
        op: "transferRestore".into(),
        flag: true,
        id: id.clone(),
        ids,
        mode: mode.into(),
        query: PASS.into(),
        ..Default::default()
    };
    let results = act(command(ids.clone(), "keep"))?;
    assert!(results.as_array().unwrap().iter().all(|x| x["ok"] == true), "{results}");
    assert_eq!(fs::read(dir.join("settings.ini"))?, b"mode=portable\n");
    assert_eq!(next.reg(r"HKCU\SOFTWARE\Canvas Editor\Settings")?.get_value::<u32, _>("Zoom")?, 120);
    assert_eq!(fs::read(dir.join("记录.sav"))?, b"new progress");
    assert!(!sys.local.join("Cloud Player").exists());
    assert!(
        act(command(ids.clone(), "keep"))?
            .as_array()
            .unwrap()
            .iter()
            .all(|x| x["ok"] == true && x["bytes"] == 0)
    );
    let save = rows.iter().find(|r| r["state"] == "conflict").unwrap()["id"].as_str().unwrap().to_owned();
    assert_eq!(act(command(vec![save.clone()], "copy"))?[0]["ok"], true);
    assert_eq!(fs::read(dir.join("记录.sav"))?, b"new progress");
    fs::write(dir.join("记录.sav"), "changed after preview")?;
    assert_eq!(act(command(vec![save], "replace"))?[0]["ok"], false);
    assert_eq!(fs::read(dir.join("记录.sav"))?, b"changed after preview");
    let key = next.register("Cloud Player", "missing")?;
    next.reg(&key)?.set_value("DisplayVersion", &"10.1")?;
    let mapped = act(Request { op: "transferMap".into(), id, ..Default::default() })?;
    assert!(mapped["matches"].as_array().unwrap().iter().any(|a| a["status"] == "版本不同"));
    Ok(())
}
#[test]
fn damaged_files_wrong_password_and_unsafe_paths() -> Result<()> {
    let (f, _db, mut b) = prepare()?;
    let target = pack(&f, &mut b)?;
    let job = Job::default();
    let bytes = fs::read(&target)?;
    for plain in ["Canvas Editor", "mode=portable", "settings.ini"] {
        assert!(!bytes.windows(plain.len()).any(|w| w == plain.as_bytes()))
    }
    assert!(format::verify(&mut format::locked(&target)?, "this is wrong", &job).is_err());
    let mut stream = fs::OpenOptions::new().write(true).open(&target)?;
    stream.seek(SeekFrom::End(-1))?;
    stream.write_all(&[bytes[bytes.len() - 1] ^ 1])?;
    drop(stream);
    assert!(format::verify(&mut format::locked(&target)?, PASS, &job).is_err());
    let mut bad = b.clone();
    bad.files.push(b.files[0].clone());
    bad.files.last_mut().unwrap().id = uid();
    assert!(format::validate(&bad).is_err());
    let row = b.files.iter_mut().find(|r| !r.registry()).unwrap();
    row.relative = "..\\..\\hijack.ini".into();
    assert!(format::validate(&b).is_err());
    for name in [
        "C:\\bad",
        "..\\bad",
        "trick.ini:ads",
        "d/escape",
        "Startup\\config.ini",
        "test.cmd",
        "a\\b. ",
        "a\\b.lnk",
    ] {
        assert!(catalog::classify(name).is_none(), "{name}");
    }
    Ok(())
}
#[test]
fn local_key_and_source_change_are_visible() -> Result<()> {
    let (f, db, mut b) = prepare()?;
    let job = Job::default();
    let src = PathBuf::from(&b.files.iter().find(|r| !r.registry() && r.size > 0).unwrap().source);
    fs::write(src, b"changed")?;
    let (file, fail) = format::write(&f.sys, &mut b, &f.sys.data.join("Protection"), "", true, &job)?;
    assert_eq!(fail.len(), 1);
    let (actual, local) = format::verify(&mut format::locked(&file)?, "", &job)?;
    assert!(local);
    assert_eq!(actual.files.len(), 6);
    assert!(actual.notes.iter().any(|s| s.contains("未备份")));
    assert!(db.all::<Receipt>("migrations", 50)?.is_empty());
    Ok(())
}

#[test]
fn templates_keep_credentials_and_browser_profiles_separate() -> Result<()> {
    let f = Fixture::new()?;
    let sys = &f.sys;
    let vscode = f.register("Microsoft Visual Studio Code (User)", "missing")?;
    f.reg(&vscode)?.set_value("Publisher", &"Microsoft Corporation")?;
    let chrome = f.register("Google Chrome", "missing")?;
    f.reg(&chrome)?.set_value("Publisher", &"Google LLC")?;
    let steam = f.register("Steam", "missing")?;
    f.reg(&steam)?.set_value("Publisher", &"Valve Corporation")?;
    let obs = f.register("OBS Studio", "missing")?;
    f.reg(&obs)?.set_value("Publisher", &"OBS Project")?;
    let app_data = sys.roaming.join(r"Code\User");
    let profile = sys.local.join(r"Google\Chrome\User Data\Default");
    let save = sys.programs[0].join(r"Steam\userdata\54321\1234\remote");
    let scenes = sys.roaming.join(r"obs-studio\basic\scenes");
    for dir in [&app_data, &profile, &save, &scenes] {
        fs::create_dir_all(dir)?;
    }
    for file in ["settings.json", "keybindings.json", "tasks.json", "another.json"] {
        fs::write(app_data.join(file), "{}")?
    }
    for file in ["Bookmarks", "Login Data", "Cookies", "Preferences"] {
        fs::write(profile.join(file), "{}")?
    }
    fs::write(save.join("map.sav"), b"progress")?;
    fs::write(scenes.join("stream.json"), "{}")?;
    let apps = inventory::desktop(sys)?;
    let mut b = catalog::draft(sys, &apps, &[], &Job::default())?;
    let names = b.files.iter().map(|f| f.relative.as_str()).collect::<HashSet<_>>();
    assert_eq!(
        names,
        HashSet::from(["settings.json", "keybindings.json", "Bookmarks", "map.sav", "stream.json"])
    );
    let path = pack(&f, &mut b)?;
    let (b, _) = format::verify(&mut format::locked(&path)?, PASS, &Job::default())?;
    let view = restore::inspect(sys, b, text(path), false, &apps, BTreeMap::new(), &Job::default())?;
    for (file, target) in view.pack.files.iter().zip(&view.targets) {
        if matches!(file.relative.as_str(), "Bookmarks" | "map.sav") {
            assert_eq!(target.state, "pending")
        } else {
            assert_eq!(target.state, "same", "{} · {}", file.relative, target.note)
        }
    }
    for s in [
        "CON.txt",
        "nul.ini",
        "foo\\LPT1.log",
        "aux",
        "COM¹.log",
        "z\u{202e}txt",
        "credentials.dat",
        "backup.azprev",
        "start.mjs",
    ] {
        assert!(catalog::classify(s).is_none(), "{s}")
    }
    Ok(())
}

#[test]
fn cancellation_reopen_and_undo_keep_user_edits() -> Result<()> {
    use std::sync::atomic::Ordering;
    use tauri::ipc::{Channel, InvokeResponseBody};
    let (old, _db, mut b) = prepare()?;
    b.files.retain(|f| f.relative == "settings.ini" || f.relative == "记录.sav");
    b.files.sort_by_cached_key(|f| f.relative.clone());
    let path = pack(&old, &mut b)?;
    let next = Fixture::on_project_disk()?;
    let file = next.root.join("switch.azpack");
    fs::copy(&path, &file)?;
    let sys = &next.sys;
    let db = Db::open(sys)?;
    for name in ["Canvas Editor", "Cloud Player"] {
        next.register(name, "missing")?;
        fs::create_dir_all(sys.local.join(name))?
    }
    let desk = Desk::default();
    let job = Job::default();
    let open = |d: &Desk| {
        d.handle(
            sys,
            &db,
            &[],
            Request {
                op: "transferOpen".into(),
                path: text(&file),
                query: PASS.into(),
                ..Default::default()
            },
            &job,
        )
    };
    let request = |id: &str, ids: Vec<String>, mode: &str| Request {
        op: "transferRestore".into(),
        flag: true,
        id: id.into(),
        ids,
        mode: mode.into(),
        query: PASS.into(),
        ..Default::default()
    };
    let oldview = open(&desk)?;
    let mut stop = Job::default();
    let cancel = stop.stop.clone();
    stop.channel = Some(Channel::new(move |body| {
        if let InvokeResponseBody::Json(data) = body
            && let Ok(v) = serde_json::from_str::<Value>(&data)
            && v["done"] == 1
            && v["stage"] == "还原已选资料"
        {
            cancel.store(true, Ordering::Relaxed)
        }
        Ok(())
    }));
    let first = desk.handle(
        sys,
        &db,
        &[],
        request(oldview["id"].as_str().unwrap(), b.files.iter().map(|f| f.id.clone()).collect(), "keep"),
        &stop,
    )?;
    assert_eq!(first.as_array().unwrap().iter().filter(|v| v["ok"] == true).count(), 1, "{first}");
    drop(desk);
    let first_path = PathBuf::from(oldview["targets"][0]["path"].as_str().unwrap());
    assert_eq!(fs::read(&first_path)?, b"mode=portable\n");
    fs::write(&first_path, b"NEW user edit")?;
    let changed = PathBuf::from(oldview["targets"][1]["path"].as_str().unwrap());
    fs::write(&changed, b"other new")?;
    let desk = Desk::default();
    let next_view = open(&desk)?;
    let id = next_view["id"].as_str().unwrap();
    assert_eq!(next_view["targets"][0]["state"], "conflict");
    let restored = desk.handle(
        sys,
        &db,
        &[],
        request(id, b.files[1..].iter().map(|f| f.id.clone()).collect(), "replace"),
        &job,
    )?;
    assert!(restored.as_array().unwrap().iter().all(|v| v["ok"] == true), "{restored}");
    assert_eq!(fs::read(&first_path)?, b"NEW user edit");
    let progress = desk.handle(
        sys,
        &db,
        &[],
        Request { op: "transferProgress".into(), id: id.into(), ..Default::default() },
        &job,
    )?;
    let records = progress
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["state"] == "ok")
        .map(|v| v["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(records.len(), 4);
    let undone = desk.handle(
        sys,
        &db,
        &[],
        Request { op: "transferUndo".into(), id: id.into(), ids: records, ..Default::default() },
        &job,
    )?;
    assert_eq!(undone.as_array().unwrap().iter().filter(|v| v["ok"] == true).count(), 3, "{undone}");
    assert_eq!(fs::read(&first_path)?, b"NEW user edit");
    assert_eq!(fs::read(&changed)?, b"other new");
    assert_eq!(fs::read(path)?, fs::read(file)?);
    Ok(())
}
#[test]
fn after_review_tampering_and_disk_substitution_block_writes() -> Result<()> {
    let (f, db, mut b) = prepare()?;
    let desk = Desk::default();
    let job = Job::default();
    let run = |r| desk.handle(&f.sys, &db, &[], r, &job);
    let file = pack(&f, &mut b)?;
    let view = run(Request {
        op: "transferOpen".into(),
        path: text(&file),
        query: PASS.into(),
        ..Default::default()
    })?;
    let maps = run(Request {
        op: "transferMap".into(),
        id: view["id"].as_str().unwrap().into(),
        name: "*".into(),
        path: text(&f.root),
        ..Default::default()
    })?;
    let path = PathBuf::from(maps["targets"][0]["path"].as_str().unwrap());
    let length = file.metadata()?.len();
    fs::OpenOptions::new().write(true).open(&file)?.set_len(length - 6)?;
    let run_result = run(Request {
        op: "transferRestore".into(),
        flag: true,
        id: maps["id"].as_str().unwrap().into(),
        mode: "keep".into(),
        query: PASS.into(),
        ids: vec![b.files[0].id.clone()],
        ..Default::default()
    });
    assert!(run_result.is_err() && !path.exists());
    let ids = b.files.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
    *desk.outgoing.lock().unwrap() = Some(b.clone());
    let dir = f.root.join("external");
    fs::create_dir(&dir)?;
    let action = |op: &str, extra: String| Request {
        op: op.into(),
        id: b.id.clone(),
        mode: "portable".into(),
        path: text(&dir),
        ids: ids.clone(),
        query: PASS.into(),
        extra,
        ..Default::default()
    };
    let v = run(action("transferSpace", String::new()))?;
    fs::rename(&dir, f.root.join("removed"))?;
    fs::create_dir(&dir)?;
    assert!(run(action("transferWrite", v["binding"].as_str().unwrap().into())).is_err());
    assert!(fs::read_dir(&dir)?.next().is_none());
    Ok(())
}

#[test]
fn game_two_profiles_one_resource_and_inert_copy() -> Result<()> {
    let f = Fixture::new()?;
    f.seed()?;
    let folder = f.sys.local.join(r"garyttierney\me3\config\profiles");
    let mut b = catalog::draft(&f.sys, &[], &[text(&folder)], &Job::default())?;
    assert_eq!(b.bindings.len(), 6);
    assert_eq!(b.files.iter().filter(|r| r.source.ends_with("glow.dll")).count(), 1);
    let profile = b.files.iter().find(|f| f.source.ends_with("A.me3")).unwrap().id.clone();
    let mut partial = b.clone();
    partial.files.retain(|r| r.relative.ends_with(".me3"));
    game::retain(&mut partial);
    assert!(partial.bindings.iter().all(|b| b.members.is_empty() && b.expected > 0));
    let path = pack(&f, &mut b)?;
    let after = Fixture::on_project_disk()?;
    let new = after.root.join("game.azpack");
    fs::copy(path, &new)?;
    drop(f);
    let sys = &after.sys;
    let db = Db::open(sys)?;
    let desk = Desk::default();
    let run = |r| desk.handle(sys, &db, &[], r, &Job::default());
    let opened = run(Request {
        op: "transferOpen".into(),
        path: text(&new),
        query: PASS.into(),
        ..Default::default()
    })?;
    let mapped = run(Request {
        op: "transferMap".into(),
        id: opened["id"].as_str().unwrap().into(),
        path: text(&after.root),
        name: "*".into(),
        ..Default::default()
    })?;
    let id = mapped["id"].as_str().unwrap().to_string();
    let copy = || {
        run(Request {
            op: "transferGameCopy".into(),
            id: id.clone(),
            extra: profile.clone(),
            ..Default::default()
        })
    };
    assert!(copy().is_err());
    let restore = run(Request {
        op: "transferRestore".into(),
        id: id.clone(),
        ids: b.files.iter().map(|r| r.id.clone()).collect(),
        flag: true,
        query: PASS.into(),
        mode: "keep".into(),
        ..Default::default()
    })?;
    assert!(restore.as_array().unwrap().iter().all(|r| r["ok"] == true), "{restore}");
    let report = run(Request { op: "transferGame".into(), id: id.clone(), ..Default::default() })?;
    assert!(report.as_array().unwrap().iter().all(|r| r["reason"].is_null()), "{report}");
    let saved = copy()?;
    let preview = fs::read_to_string(saved.as_str().unwrap())?;
    assert!(
        preview.contains("glow.dll.disabled")
            && preview.contains("AppZero-资料-")
            && !preview.contains(&text(&folder))
    );
    let original = mapped["targets"].as_array().unwrap().iter().find(|t| t["id"] == profile).unwrap()["path"]
        .as_str()
        .unwrap();
    assert!(fs::read_to_string(original)?.contains("path='Sky'"));
    Ok(())
}

#[test]
fn selective_save_destination_trial_and_ambiguous_install() -> Result<()> {
    let (f, db, mut b) = prepare()?;
    let sys = &f.sys;
    let job = Job::default();
    let file = pack(&f, &mut b)?;
    let engine = Desk::default();
    let api = |req| engine.handle(sys, &db, &[], req, &job);
    let open = || {
        api(Request {
            op: "transferOpen".into(),
            path: text(&file),
            query: PASS.into(),
            ..Default::default()
        })
    };
    let view = open()?;
    let id = view["id"].as_str().unwrap().to_owned();
    let save = b.files.iter().find(|x| x.kind == "游戏存档").unwrap();
    let special = f.root.join("other");
    fs::create_dir(&special)?;
    let map = |id: String, key: String| {
        api(Request { op: "transferMap".into(), id, name: key, path: text(&special), ..Default::default() })
    };
    let cfg = b.files.iter().find(|f| f.kind == "应用配置").unwrap();
    assert!(map(id.clone(), format!("file:{}", cfg.id)).is_err());
    let remap = map(id, format!("file:{}", save.id))?;
    let dest = special.join("记录.sav");
    let restore = |v: &Value, ids: Vec<String>, flag: bool| {
        api(Request {
            op: "transferRestore".into(),
            id: v["id"].as_str().unwrap().into(),
            ids,
            flag,
            query: PASS.into(),
            mode: "keep".into(),
            ..Default::default()
        })
    };
    assert!(!dest.exists());
    assert_eq!(restore(&remap, vec![save.id.clone()], false)?[0]["ok"], false);
    assert!(!dest.exists());
    assert_eq!(restore(&remap, vec![save.id.clone()], true)?[0]["ok"], true);
    assert_eq!(fs::read(dest)?, b"old game");
    let dry = map(remap["id"].as_str().unwrap().into(), "trial".into())?;
    let folder = special.join(format!("AppZero-试还原-{}", dry["maps"]["trial"].as_str().unwrap()));
    assert!(!folder.exists());
    let rows = restore(&dry, b.files.iter().map(|r| r.id.clone()).collect(), true)?;
    assert_eq!(rows.as_array().unwrap().len(), b.files.len());
    for (t, s) in dry["targets"].as_array().unwrap().iter().zip(&b.files) {
        let p = Path::new(t["path"].as_str().unwrap());
        assert!(within(p, &folder));
        assert_eq!(format::hash(p, &job)?, s.hash)
    }
    let key = f.register("Other Example", "missing")?;
    f.reg(&key)?.set_value("DisplayName", &"Canvas Editor")?;
    f.reg(&key)?.set_value("Publisher", &"Other Company")?;
    let check = open()?;
    assert!(
        check["targets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["state"] == "protected" && t["note"].as_str().unwrap().contains("Other"))
    );
    let a = inventory::desktop(sys)?
        .into_iter()
        .find(|a| a.name == "Canvas Editor" && a.publisher == "AppZero Lab")
        .unwrap();
    let list = api(Request { op: "transferList".into(), ids: vec![a.id], ..Default::default() })?;
    assert!(list["files"].as_array().unwrap().iter().all(|f| !f["users"].as_array().unwrap().is_empty()));
    Ok(())
}

#[test]
fn interrupted_replacement_requires_review_before_retry() -> Result<()> {
    let (old, _db, mut b) = prepare()?;
    b.files.retain(|f| f.relative == "settings.ini" && f.source.contains("Canvas Editor"));
    let location = pack(&old, &mut b)?;
    let next = Fixture::new()?;
    let path = next.root.join("offline.azpack");
    fs::copy(location, &path)?;
    next.register("Canvas Editor", "missing")?;
    let sys = &next.sys;
    let dir = sys.local.join("Canvas Editor");
    fs::create_dir_all(&dir)?;
    let orig = dir.join("settings.ini");
    let saved = dir.join("before.azprev");
    let job = Job::default();
    let bucket = journal::bucket(&b)?;
    for stage in 0..4 {
        let db = Db::open(sys)?;
        let log = journal::Log { db: &db, bucket: &bucket, row: &b.files[0] };
        let (tmp, mut stream) = format::Temp::create(&dir)?;
        stream.write_all(b"mode=portable\n")?;
        drop(stream);
        if stage == 0 {
            log.begin(&text(&orig), None, "", Some(tmp.path()))?;
        } else {
            fs::write(&orig, "local-original")?;
            let (id, _, stamp) = catalog::stamp(&orig)?;
            let prior = format!("{id}-{stamp}-{}", format::hash(&orig, &job)?);
            log.begin(&text(&orig), Some(&saved), &prior, Some(tmp.path()))?;
            if stage >= 2 {
                move_new(&orig, &saved)?
            }
            if stage == 3 {
                tmp.publish(&orig)?
            }
        }
        drop(db);
        let desk = Desk::default();
        let db = Db::open(sys)?;
        let act = |r| desk.handle(sys, &db, &[], r, &job);
        let view = act(Request {
            op: "transferOpen".into(),
            query: PASS.into(),
            path: text(&path),
            ..Default::default()
        })?;
        assert_eq!(view["targets"][0]["state"], "protected", "stage {stage} · {view}");
        assert!(view["targets"][0]["note"].as_str().unwrap().contains("中断"));
        let id = view["id"].as_str().unwrap().to_owned();
        let denied = act(Request {
            op: "transferRestore".into(),
            query: PASS.into(),
            mode: "replace".into(),
            id: id.clone(),
            ids: vec![b.files[0].id.clone()],
            ..Default::default()
        })?;
        assert_eq!(denied[0]["ok"], false);
        let rows = act(Request { op: "transferProgress".into(), id: id.clone(), ..Default::default() })?;
        let pending = rows.as_array().unwrap().iter().filter(|r| r["state"] == "pending").collect::<Vec<_>>();
        assert_eq!(pending.len(), 1);
        let result = act(Request {
            op: "transferUndo".into(),
            id: id.clone(),
            ids: vec![pending[0]["id"].as_str().unwrap().into()],
            ..Default::default()
        })?;
        assert_eq!(result[0]["ok"], true, "{result}");
        let refreshed = act(Request { op: "transferMap".into(), id, ..Default::default() })?;
        if stage == 0 {
            assert!(!orig.exists());
            assert_eq!(refreshed["targets"][0]["state"], "new")
        } else {
            assert_eq!(fs::read_to_string(&orig)?, "local-original");
            assert_eq!(refreshed["targets"][0]["state"], "conflict")
        }
        assert!(!saved.exists())
    }
    Ok(())
}

#[test]
fn full_disk_during_second_file_preserves_success_and_old_file() -> Result<()> {
    let (old, _db, mut b) = prepare()?;
    b.files.retain(|f| f.relative == "settings.ini");
    let path = pack(&old, &mut b)?;
    let next = Fixture::new()?;
    let sys = &next.sys;
    let copied = next.root.join("outside.azpack");
    fs::copy(&path, &copied)?;
    let db = Db::open(sys)?;
    let job = Job::default();
    let desk = Desk::default();
    for a in &b.apps {
        next.register(&a.name, "missing")?;
        fs::create_dir_all(sys.local.join(&a.name))?;
    }
    let filename = |row: &Row| sys.local.join(&b.app(&row.owner).unwrap().name).join(&row.relative);
    let first = filename(&b.files[0]);
    let second = filename(&b.files[1]);
    fs::write(&second, b"local")?;
    let act = |r| desk.handle(sys, &db, &[], r, &job);
    let view = act(Request {
        op: "transferOpen".into(),
        query: PASS.into(),
        path: text(&copied),
        ..Default::default()
    })?;
    let req = |v: &Value, ids| Request {
        op: "transferRestore".into(),
        id: v["id"].as_str().unwrap().to_string(),
        mode: "replace".into(),
        ids,
        query: PASS.into(),
        ..Default::default()
    };
    restore::FULL_ROW.set(b.files[1].id.clone());
    let result = act(req(&view, b.files.iter().map(|f| f.id.clone()).collect()));
    restore::FULL_ROW.set(String::new());
    let result = result?;
    assert_eq!(result[0]["ok"], true, "{result}");
    assert_eq!(result[1]["ok"], false);
    assert!(result[1]["message"].as_str().unwrap().contains("磁盘已满"));
    assert_eq!(fs::read(&first)?, b"mode=portable\n");
    assert_eq!(fs::read(&second)?, b"local");
    assert_eq!(fs::read_dir(second.parent().unwrap())?.count(), 1);
    fs::write(&first, b"new edit")?;
    let updated = act(Request {
        op: "transferMap".into(),
        id: view["id"].as_str().unwrap().into(),
        ..Default::default()
    })?;
    let result = act(req(&updated, vec![b.files[1].id.clone()]))?;
    assert_eq!(result[0]["ok"], true, "{result}");
    assert_eq!(fs::read(&second)?, b"mode=portable\n");
    assert_eq!(fs::read(&first)?, b"new edit");
    assert_eq!(fs::read(path)?, fs::read(copied)?);
    Ok(())
}

#[test]
fn common_folders_with_a_new_user_root_and_no_duplicates() -> Result<()> {
    let mut f = Fixture::new()?;
    let new_home = f.root.join("用户新位置");
    f.sys.home = new_home.clone();
    let sys = &f.sys;
    let games = new_home.join("Saved Games");
    let desktop = new_home.join("Desktop");
    fs::create_dir_all(&games)?;
    fs::create_dir_all(&desktop)?;
    fs::write(games.join("一周目.sav"), b"slot-17")?;
    fs::write(desktop.join("预算.txt"), "第 2 月")?;
    fs::write(desktop.join("启动.lnk"), "not a link")?;
    fs::create_dir(desktop.join(".ssh"))?;
    fs::write(desktop.join(".ssh").join("keys"), b"must not include")?;
    let dirs = personal::list(sys);
    let list = dirs.as_array().unwrap();
    assert_eq!(list.len(), 7);
    let enabled =
        list.iter().filter(|v| v["reason"] == "").map(|v| v["path"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(enabled, vec![text(&desktop), text(&games)]);
    let b = catalog::draft(
        sys,
        &[],
        &[text(&games), text(&desktop), text(desktop.join("预算.txt"))],
        &Job::default(),
    )?;
    assert_eq!(b.files.len(), 2);
    assert!(b.files.iter().any(|f| f.kind == "游戏存档"));
    assert!(b.files.iter().any(|f| f.relative.ends_with("预算.txt")));
    assert!(personal::valid(sys, &sys.home).is_err());
    assert!(personal::valid(sys, &desktop.join(".ssh").join("keys")).is_err());
    Ok(())
}

#[test]
fn product_templates_pick_preferences_and_never_include_auth_or_macros() -> Result<()> {
    let f = Fixture::new()?;
    let sys = &f.sys;
    for (name, publisher) in [
        ("Microsoft 365 - zh-cn", "Microsoft Corporation"),
        ("IntelliJ IDEA 2026.3", "JetBrains s.r.o."),
        ("Krita (x64)", "KDE e.V."),
    ] {
        let id = f.register(name, "missing")?;
        f.reg(&id)?.set_value("Publisher", &publisher)?;
    }
    let paths = [
        sys.roaming.join(r"JetBrains\IntelliJIdea2026.3\keymaps\自定义.xml"),
        sys.roaming.join(r"JetBrains\IntelliJIdea2026.3\options\defaults.xml"),
        sys.roaming.join(r"JetBrains\IntelliJIdea2026.3\colors\自用.icls"),
        sys.roaming.join(r"JetBrains\WebStorm2026.3\keymaps\another.xml"),
        sys.roaming.join(r"krita\paintoppresets\圆笔.kpp"),
        sys.home.join(r"Documents\Custom Office Templates\报表.xltx"),
        sys.home.join(r"Documents\Custom Office Templates\宏.dotm"),
        sys.home.join(r"Documents\Custom Office Templates\非模板.docx"),
        sys.local.join(r"Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\settings.json"),
        sys.local.join(r"Packages\Microsoft.WindowsTerminal_8wekyb3d8bbwe\LocalState\history.txt"),
    ];
    for p in &paths {
        fs::create_dir_all(p.parent().unwrap())?;
        fs::write(p, b"{}")?;
    }
    let mut apps = inventory::desktop(sys)?;
    apps.push(App {
        id: uid(),
        name: "Terminal".into(),
        version: "1".into(),
        kind: "store".into(),
        family: "Microsoft.WindowsTerminal_8wekyb3d8bbwe".into(),
        ..Default::default()
    });
    let mut b = catalog::draft(sys, &apps, &[], &Job::default())?;
    assert_eq!(b.files.len(), 5, "{:?} · {:?}", b.files, b.notes);
    for row in &b.files {
        assert!([0, 2, 4, 5, 8].iter().any(|i| row.source == text(&paths[*i])))
    }
    let path = pack(&f, &mut b)?;
    let view = restore::inspect(sys, b, text(path), false, &apps, BTreeMap::new(), &Job::default())?;
    assert_eq!(view.targets.iter().filter(|t| t.state == "pending").count(), 4);
    let config = sys.home.join("中文设置.ini");
    let utf16 = |s: &str| {
        [0xff, 0xfe].into_iter().chain(s.encode_utf16().flat_map(u16::to_le_bytes)).collect::<Vec<_>>()
    };
    fs::write(&config, utf16("颜色=深色"))?;
    assert!(catalog::file_scan(&config, "中文设置.ini", "本地").is_ok());
    fs::write(&config, utf16("accessToken=hidden"))?;
    assert!(catalog::file_scan(&config, "中文设置.ini", "本地").is_err());
    for name in [r"Local Storage\leveldb\a.ldb", r"IndexedDB\object.dat", "key3.db", "profile.db-wal"] {
        assert!(catalog::classify(name).is_none(), "{name}")
    }
    assert!(catalog::category("settings.dat", "包数据-Settings").is_none());
    Ok(())
}

#[test]
fn embedded_old_paths_and_start_commands_require_an_independent_destination() -> Result<()> {
    let (old, _db, _) = prepare()?;
    let source = old.sys.local.join("Canvas Editor");
    fs::write(source.join("absolute.ini"), r"Documents=F:\资料\旧项目")?;
    fs::write(source.join("command.json"), r#"{"commandLine":"custom launcher"}"#)?;
    fs::write(source.join("cloud.ini"), "Docs=https://example.invalid/manual")?;
    fs::write(source.join("relative.ini"), r"Docs=.\MyDocuments")?;
    let job = Job::default();
    let mut b = catalog::draft(&old.sys, &inventory::desktop(&old.sys)?, &[], &job)?;
    b.files.retain(|f| {
        ["absolute.ini", "command.json", "cloud.ini", "relative.ini"].contains(&f.relative.as_str())
    });
    assert_eq!(b.files.len(), 4);
    assert_eq!(b.files.iter().filter(|r| !r.caution.is_empty()).count(), 2);
    let target = pack(&old, &mut b)?;
    let new = Fixture::new()?;
    let sys = &new.sys;
    let db = Db::open(sys)?;
    let path = new.root.join("safe.azpack");
    fs::copy(target, &path)?;
    new.register("Canvas Editor", "missing")?;
    let desk = Desk::default();
    let run = |r| desk.handle(sys, &db, &[], r, &job);
    let v = run(Request {
        op: "transferOpen".into(),
        path: text(path),
        query: PASS.into(),
        ..Default::default()
    })?;
    let rows = v["targets"].as_array().unwrap();
    let ids: Vec<_> = b.files.iter().filter(|r| !r.caution.is_empty()).map(|f| f.id.clone()).collect();
    for t in rows {
        if ids.contains(&t["id"].as_str().unwrap().to_owned()) {
            assert_eq!(t["state"], "pending");
            assert_eq!(t["path"], "");
        } else {
            assert_eq!(t["state"], "new")
        }
    }
    let command = |id: &str| Request {
        op: "transferRestore".into(),
        id: id.into(),
        query: PASS.into(),
        ids: ids.clone(),
        mode: "replace".into(),
        ..Default::default()
    };
    let first = run(command(v["id"].as_str().unwrap()))?;
    assert!(first.as_array().unwrap().iter().all(|e| e["ok"] == false));
    let mapped = run(Request {
        op: "transferMap".into(),
        id: v["id"].as_str().unwrap().into(),
        name: "*".into(),
        path: text(&new.root),
        ..Default::default()
    })?;
    let copied = run(command(mapped["id"].as_str().unwrap()))?;
    assert!(copied.as_array().unwrap().iter().all(|e| e["ok"] == true));
    assert!(!sys.local.join("Canvas Editor").exists());
    Ok(())
}

#[test]
fn unavailable_store_inventory_still_allows_verified_offline_recovery() -> Result<()> {
    let (old, _db, mut b) = prepare()?;
    b.files.retain(|r| r.relative == "settings.ini");
    let location = pack(&old, &mut b)?;
    let new = Fixture::new()?;
    let sys = &new.sys;
    let db = Db::open(sys)?;
    let path = new.root.join("portable.azpack");
    fs::copy(location, &path)?;
    for app in &b.apps {
        new.register(&app.name, "missing")?;
    }
    let live = Live { apps: inventory::desktop(sys)?, missing: vec!["商店应用"] };
    let j = Job::default();
    let read = |maps| live.compare(sys, b.clone(), text(&path), false, maps, &j);
    let first = read(BTreeMap::new())?;
    assert!(first.warning.contains("商店应用"));
    assert!(first.matches.iter().all(|m| m.status == "清单待核对"));
    assert!(first.targets.iter().all(|t| t.state == "protected"));
    let run = |v: &restore::Review| {
        restore::run(
            sys,
            &db,
            v,
            &live,
            &Request {
                mode: "keep".into(),
                ids: v.pack.files.iter().map(|r| r.id.clone()).collect(),
                ..Default::default()
            },
            PASS,
            &j,
        )
    };
    assert!(run(&first)?.iter().all(|o| !o.ok));
    let mapped = read(BTreeMap::from([("*".into(), text(&new.root))]))?;
    assert!(mapped.targets.iter().all(|t| t.state == "new"));
    assert!(run(&mapped)?.iter().all(|o| o.ok));
    for t in &mapped.targets {
        assert_eq!(fs::read(&t.path)?, b"mode=portable\n")
    }
    assert!(!sys.local.join("Canvas Editor").exists());
    let full = Live { apps: live.apps.clone(), missing: vec![] };
    let fresh = full.compare(sys, b.clone(), text(&path), false, BTreeMap::new(), &j)?;
    assert!(fresh.warning.is_empty() && fresh.targets.iter().all(|t| t.state == "new"));
    let mut incomplete = b;
    incomplete.incomplete = true;
    let limited = full.compare(sys, incomplete, text(&path), false, BTreeMap::new(), &j)?;
    assert!(limited.warning.contains("原机") && limited.targets.iter().all(|t| t.state == "protected"));
    Ok(())
}

#[test]
fn steam_includes_large_libraries_and_reports_unreadable_profile_links() -> Result<()> {
    let user = Fixture::new()?;
    let sys = &user.sys;
    let id = user.register("Steam", "missing")?;
    user.reg(&id)?.set_value("Publisher", &"Valve Corporation")?;
    let library = sys.programs[0].join(r"Steam\userdata\111234567");
    for game in 1100..1460 {
        let dir = library.join(game.to_string()).join("remote");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("slot.sav"), game.to_string())?;
    }
    let outside = user.root.join("not-a-profile");
    fs::create_dir_all(outside.join("remote"))?;
    fs::write(outside.join("remote/slot.sav"), "leave out")?;
    let link = library.join("1777");
    junction::create(&outside, &link)?;
    let b = catalog::draft(sys, &inventory::desktop(sys)?, &[], &Job::default())?;
    assert_eq!(b.files.len(), 360);
    assert!(b.files.iter().all(|f| f.kind == "游戏存档" && f.anchor.starts_with("云存档副本·111234567·")));
    assert!(!b.files.iter().any(|f| f.source.contains("1777\\")));
    assert!(b.notes.iter().any(|s| s.contains("链接或不可读")));
    assert_eq!(fs::read(outside.join("remote/slot.sav"))?, b"leave out");
    fs::remove_dir(&link)?;
    Ok(())
}
