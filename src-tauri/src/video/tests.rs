use super::*;
use crate::fixtures::Fixture;
fn request(op: &str) -> Request {
    Request { op: op.into(), ..Default::default() }
}
fn sample() -> Vec<u8> {
    let mut data = vec![];
    let mut push = |kind: &[u8], bytes: &[u8]| {
        data.extend(((bytes.len() + 8) as u32).to_be_bytes());
        data.extend(kind);
        data.extend(bytes);
    };
    push(b"ftyp", b"isom0000isom");
    let mut meta = vec![0; 168];
    meta[0..4].copy_from_slice(b"mvhd");
    meta[16..20].copy_from_slice(&100u32.to_be_bytes());
    meta[20..24].copy_from_slice(&600u32.to_be_bytes());
    meta[42..46].copy_from_slice(b"hdlr");
    meta[54..58].copy_from_slice(b"vide");
    meta[62..66].copy_from_slice(b"tkhd");
    meta[142..146].copy_from_slice(&(1280u32 << 16).to_be_bytes());
    meta[146..150].copy_from_slice(&(720u32 << 16).to_be_bytes());
    push(b"moov", &meta);
    push(b"mdat", &[6; 256]);
    data
}
fn put(p: &Path, data: &[u8]) -> Result<()> {
    fs::create_dir_all(p.parent().unwrap())?;
    fs::write(p, data)?;
    Ok(())
}
fn env() -> Result<(Fixture, Desk, Db, Config)> {
    let f = Fixture::new()?;
    let db = Db::open(&f.sys)?;
    let out = f.sys.home.join(r"Videos\Archive");
    fs::create_dir_all(&out)?;
    let cfg = Config {
        destination: text(out),
        rules: Rules { kinds: vec!["wechat".into(), "qq".into()], ..Default::default() },
        ..Default::default()
    };
    Ok((f, Desk::default(), db, cfg))
}
fn cfg(cfg: &Config) -> Request {
    Request { extra: serde_json::to_string(cfg).unwrap(), flag: true, ..request("videoConfig") }
}
fn quick() -> Request {
    Request { mode: "quick".into(), ..request("videoScan") }
}
#[test]
fn source_shapes_and_untrusted_names() {
    for (s, kind, acct) in [
        (r"D:\xwechat_files\wxid_23\msg\video\2026-11\a.mp4", "wechat", "wxid_23"),
        (r"C:\WeChat Files\wxid_a\FileStorage\Video\2026\1.mp4", "wechat", "wxid_a"),
        (r"F:\Tencent Files\123\nt_qq\nt_data\Video\2026-01\Ori\clip.mp4", "qq", "123"),
        (r"F:\TENCENT FILES\098\FileRecv\vid.mkv", "qq", "098"),
        (r"D:\QQ\movie.mp4", "unknown", ""),
        (r"D:\wechat work\myQQvideo.mp4", "local", ""),
        (r"D:\Downloads\Telegram Desktop\movie.mp4", "telegram", ""),
        (r"D:\wxwork\data\a.mp4", "wecom", ""),
    ] {
        let v = scan::origin(Path::new(s));
        assert_eq!((v.0, v.1.as_str()), (kind, acct))
    }
}
#[test]
fn complete_changed_encrypted_and_renamed() -> Result<()> {
    let (f, d, db, settings) = env()?;
    let home = &f.sys.home;
    let call = |r| d.handle(&f.sys, &db, &r, &Job::default());
    let root = home.join(r"Documents\xwechat_files\wxid_aa\msg\video\2026-12");
    let data = sample();
    put(&root.join("a.dat"), &data)?;
    put(&root.join("cipher.dat"), b"encrypted")?;
    put(&root.join("partial.mp4"), &data[..200])?;
    put(&home.join(r"Documents\Tencent Files\0001\FileRecv\b.mp4"), &data)?;
    put(&home.join(r"Downloads\Mine.mp4"), &data)?;
    call(cfg(&settings))?;
    call(quick())?;
    let c = catalog(&db)?;
    assert_eq!(c.items.len(), 4);
    assert_eq!(c.opaque, 1);
    assert_eq!(c.items.iter().filter(|v| !v.warning.is_empty()).count(), 1);
    let r = call(request("videoHash"))?;
    assert_eq!(
        r["catalog"]["items"].as_array().unwrap().iter().filter(|r| r["duplicate"] == true).count(),
        3
    );
    let plan = call(Request {
        ids: c.items.iter().map(|v| v.id.clone()).collect(),
        mode: "archive".into(),
        ..request("videoPlan")
    })?;
    assert_eq!(plan["entries"].as_array().unwrap().len(), 2);
    let commit = Request { id: plan["id"].as_str().unwrap().into(), flag: true, ..request("videoCommit") };
    let result = call(commit)?;
    assert_eq!(result["success"], 2);
    for row in plan["entries"].as_array().unwrap() {
        let p = Path::new(row["to"].as_str().unwrap());
        assert!(within(p, &settings.destination));
        assert_eq!(scan::extension(p), "mp4");
        assert_eq!(fs::read(p)?, data)
    }
    call(quick())?;
    let c = catalog(&db)?;
    assert_eq!(c.items.len(), 4);
    assert_eq!(c.updated, 0);
    let id = c.items.iter().find(|v| v.name == "a.dat").unwrap().id.clone();
    let protected = call(Request { ids: vec![id.clone()], mode: "trash".into(), ..request("videoPlan") })?;
    assert!(protected["entries"].as_array().unwrap().is_empty());
    let again = call(Request { ids: vec![id], mode: "archive".into(), ..request("videoPlan") })?;
    assert!(again["entries"].as_array().unwrap().is_empty());
    let receipt = db.all::<Receipt>("video-ticket", 2)?.remove(0);
    fs::write(&receipt.step.to, b"later")?;
    assert!(call(Request { flag: true, id: receipt.id, ..request("videoUndo") }).is_err());
    assert_eq!(fs::read(receipt.step.to)?, b"later");
    Ok(())
}
#[test]
fn watched_drop_no_loops_and_undo() -> Result<()> {
    let (f, d, db, mut conf) = env()?;
    let root = f.sys.home.join("Customer media");
    fs::create_dir(&root)?;
    let call = |r| d.handle(&f.sys, &db, &r, &Job::default());
    conf.sources = vec![Source { path: text(&root), kind: "qq".into(), account: "../A:Work".into() }];
    conf.auto = true;
    call(cfg(&conf))?;
    let p = root.join("test.mp4");
    put(&p, &sample())?;
    let file = fs::OpenOptions::new().write(true).open(&p)?;
    file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(90))?;
    drop(file);
    let tick = || call(request("videoTick"));
    assert_eq!(tick()?["success"], 0);
    assert_eq!(tick()?["success"], 1);
    assert_eq!(tick()?["success"], 0);
    let ticket = db.all::<Receipt>("video-ticket", 4)?.remove(0);
    assert!(within(&ticket.step.to, &conf.destination));
    assert!(p.exists());
    call(Request { id: ticket.id, flag: true, ..request("videoUndo") })?;
    assert!(!Path::new(&ticket.step.to).exists());
    assert!(p.exists());
    assert_eq!(tick()?["success"], 0);
    Ok(())
}
#[test]
fn stale_plan_no_overwrite_and_no_external_roots() -> Result<()> {
    let (f, d, db, mut conf) = env()?;
    let call = |r| d.handle(&f.sys, &db, &r, &Job::default());
    let p = f.sys.home.join("Downloads/clip.mp4");
    put(&p, &sample())?;
    call(quick())?;
    let id = catalog(&db)?.items[0].id.clone();
    let make = || {
        call(Request {
            ids: vec![id.clone()],
            mode: "copy".into(),
            path: conf.destination.clone(),
            ..request("videoPlan")
        })
    };
    let plan = make()?;
    let id = plan["id"].as_str().unwrap().to_owned();
    assert!(call(Request { id: id.clone(), ..request("videoCommit") }).is_err());
    let target = plan["entries"][0]["to"].as_str().unwrap();
    put(Path::new(target), b"KEEP")?;
    assert_eq!(call(Request { flag: true, id: id.clone(), ..request("videoCommit") })?["success"], 0);
    assert!(call(Request { flag: true, id, ..request("videoCommit") }).is_err());
    assert_eq!(fs::read(target)?, b"KEEP");
    let plan = make()?;
    let to = plan["entries"][0]["to"].as_str().unwrap();
    assert_ne!(to, target);
    fs::write(&p, b"new")?;
    assert_eq!(
        call(Request { flag: true, id: plan["id"].as_str().unwrap().into(), ..request("videoCommit") })?["success"],
        0
    );
    assert!(!Path::new(to).exists());
    conf.destination = r"C:\Windows".into();
    assert!(call(cfg(&conf)).is_err());
    Ok(())
}
#[test]
fn local_roundtrip_private_dirs_and_portable_marks() -> Result<()> {
    let (f, d, db, mut conf) = env()?;
    let call = |r| d.handle(&f.sys, &db, &r, &Job::default());
    let file = f.sys.home.join("Videos/demo.mp4");
    put(&file, &sample())?;
    put(&f.sys.home.join("Downloads/Private/ignore.mp4"), &sample())?;
    conf.hidden.push(text(f.sys.home.join("Downloads/Private")));
    call(cfg(&conf))?;
    call(quick())?;
    let c = catalog(&db)?;
    assert_eq!(c.items.len(), 1);
    let id = &c.items[0].id;
    let edit =
        |flag| call(Request { ids: vec![id.clone()], mode: "favorite".into(), flag, ..request("videoEdit") });
    edit(true)?;
    call(Request { path: conf.destination.clone(), ..request("videoExport") })?;
    edit(false)?;
    let imported = call(Request { flag: true, path: conf.destination.clone(), ..request("videoImport") })?;
    assert_eq!(imported, 1);
    assert!(catalog(&db)?.items[0].favorite);
    for mode in ["move", "rename", "copy", "trash"] {
        let p = call(Request {
            mode: mode.into(),
            path: conf.destination.clone(),
            ids: vec![id.clone()],
            ..request("videoPlan")
        })?;
        assert_eq!(p["entries"].as_array().unwrap().len(), 1);
        let result =
            call(Request { flag: true, id: p["id"].as_str().unwrap().into(), ..request("videoCommit") })?;
        assert_eq!(result["success"], 1, "{result}");
        if mode != "trash" {
            let ticket = db.all::<Receipt>("video-ticket", 1)?.remove(0);
            call(Request { flag: true, id: ticket.id, ..request("videoUndo") })?;
            assert_eq!(fs::read(&file)?, sample());
        }
    }
    assert!(!file.exists());
    Ok(())
}
#[test]
#[ignore = "Local ffmpeg test pattern in a temporary fixture"]
fn decoded_sample() -> Result<()> {
    let (f, d, db, _) = env()?;
    let p = f.sys.home.join("Videos/test.mp4");
    let input = std::env::var("AZ_VIDEO_TEST")?;
    put(&p, &fs::read(input)?)?;
    d.handle(&f.sys, &db, &quick(), &Job::default())?;
    let v = catalog(&db)?.items.remove(0);
    assert_eq!((v.width, v.height, v.duration), (320, 180, 2));
    assert!(v.warning.is_empty());
    let encoder = std::env::var("AZ_VIDEO_TOOL")?;
    let rt = Runtime {
        pin: organize::hash(Path::new(&encoder), &Job::default())?,
        ffmpeg: encoder,
        ..Default::default()
    };
    let _apt = Apartment::init();
    let cover = media::cover(&rt, &p, 148)?;
    assert!(cover.0.starts_with("data:image/png;base64,"));
    media::verify(&rt, &v, &Job::default())?;
    Ok(())
}

#[test]
fn marks_survive_scope_changes_and_undo_outside_the_scope() -> Result<()> {
    let (f, d, db, mut settings) = env()?;
    let call = |r| d.handle(&f.sys, &db, &r, &Job::default());
    let src = f.sys.home.join("Downloads");
    fs::create_dir_all(&src)?;
    settings.sources = vec![Source { path: text(&src), kind: "detect".into(), account: String::new() }];
    let p = f.sys.home.join(r"Documents\WeChat Files\wxid_c\FileStorage\Video\sample.cache");
    put(&p, &sample())?;
    call(cfg(&settings))?;
    call(quick())?;
    let id = catalog(&db)?.items[0].id.clone();
    for mode in ["favorite", "tags"] {
        call(Request {
            ids: vec![id.clone()],
            mode: mode.into(),
            flag: true,
            name: "私人资料".into(),
            ..request("videoEdit")
        })?;
    }
    let plan = call(Request { mode: "archive".into(), ids: vec![id], ..request("videoPlan") })?;
    call(Request { flag: true, id: plan["id"].as_str().unwrap().into(), ..request("videoCommit") })?;
    let hidden = call(Request { mode: "custom".into(), ..request("videoScan") })?;
    assert!(!hidden["catalog"].to_string().contains("私人资料"));
    let ticket = db.all::<Receipt>("video-ticket", 1)?.remove(0);
    call(Request { id: ticket.id, flag: true, ..request("videoUndo") })?;
    call(quick())?;
    let c = catalog(&db)?;
    let v = &c.items[0];
    assert!(v.archived.is_empty() && v.hold && v.favorite);
    assert_eq!(v.tags, "私人资料");
    assert_eq!(v.kind, "wechat");
    assert_eq!(fs::read(p)?, sample());
    Ok(())
}

#[test]
fn relocated_accounts_and_cleanup_guard() -> Result<()> {
    let (f, d, db, mut conf) = env()?;
    let alt = f.sys.home.join("Incoming");
    fs::create_dir(&alt)?;
    let call = |r| d.handle(&f.sys, &db, &r, &Job::default());
    conf.sources.push(Source { kind: "qq".into(), account: "公司".into(), path: text(&alt) });
    let orig = f.sys.home.join(r"Other\789012\nt_qq\nt_data\Video\2026-12\Ori\sample.bin");
    let wx = f.sys.home.join(r"Other\wxid_123\msg\video\data");
    put(&orig, &sample())?;
    put(&wx, &sample())?;
    call(cfg(&conf))?;
    call(Request { mode: "deep".into(), ..request("videoScan") })?;
    let c = catalog(&db)?;
    assert_eq!(c.items.len(), 2);
    for (kind, acc) in [("qq", "789012"), ("wechat", "wxid_123")] {
        assert!(c.items.iter().any(|v| v.kind == kind && v.account == acc));
    }
    let mut p = crate::scan::Plan::default();
    for folder in [
        &alt,
        &alt.join("2026"),
        &f.sys.home.join("Incoming-2"),
        &f.sys.home.join("Other"),
        Path::new(&conf.destination),
    ] {
        p.items.push(crate::scan::Item::new(&Default::default(), "folder", &text(folder), ""))
    }
    protect_plan(&db, &mut p)?;
    assert_eq!(
        p.items.iter().map(|i| i.blocked.is_empty()).collect::<Vec<_>>(),
        vec![false, false, true, false, false]
    );
    Ok(())
}
#[test]
fn many_duplicates_are_archived_once_per_account() -> Result<()> {
    let (f, d, db, mut conf) = env()?;
    let call = |r| d.handle(&f.sys, &db, &r, &Job::default());
    let root = f.sys.home.join("Documents/Tencent Files");
    for n in 0..512 {
        put(&root.join(format!("{}/FileRecv/片段{n}.mp4", 1000 + n % 2)), &sample())?
    }
    conf.rules.rename = true;
    conf.rules.names = "片段".into();
    call(cfg(&conf))?;
    call(quick())?;
    let c = catalog(&db)?;
    assert_eq!(c.items.len(), 512);
    let plan = call(Request {
        mode: "archive".into(),
        ids: c.items.iter().map(|v| v.id.clone()).collect(),
        ..request("videoPlan")
    })?;
    assert_eq!(plan["entries"].as_array().unwrap().len(), 2);
    let result =
        call(Request { flag: true, id: plan["id"].as_str().unwrap().into(), ..request("videoCommit") })?;
    assert_eq!(result["success"], 2);
    assert_eq!(result["skipped"], 510);
    assert!(catalog(&db)?.items.iter().all(|v| !v.archived.is_empty()));
    assert_eq!(result["issues"].as_array().unwrap().len(), 0);
    assert!(db.all::<Receipt>("video-ticket", 10)?.iter().all(|t| t.step.to.contains("QQ_")));
    Ok(())
}

#[test]
fn stop_saves_results_and_unvisited_marks_then_resumes_after_reopen() -> Result<()> {
    use std::time::{Duration, Instant};
    let (f, desk, db, _) = env()?;
    let file = f.sys.home.join("Documents/kept.mp4");
    put(&file, &sample())?;
    desk.handle(&f.sys, &db, &quick(), &Job::default())?;
    let id = catalog(&db)?.items[0].id.clone();
    desk.handle(
        &f.sys,
        &db,
        &Request { mode: "favorite".into(), flag: true, ids: vec![id.clone()], ..request("videoEdit") },
        &Job::default(),
    )?;
    for n in 0..420 {
        put(&f.sys.home.join(format!("Videos/录制/clip{n:04}.mp4")), &sample())?;
    }
    let app = crate::engine::Engine::new(f.sys.clone())?;
    let call = |r| app.handle(r, &Job::default(), None);
    let start = call(Request { mode: "quick".into(), ..request("videoScanStart") })?;
    let control = |mode: &str| {
        call(Request {
            id: start["id"].as_str().unwrap().into(),
            mode: mode.into(),
            ..request("videoScanControl")
        })
    };
    let wait = |state: &str, min: u64| -> Result<Value> {
        let start = Instant::now();
        loop {
            let v = call(request("videoScanStatus"))?;
            if v["state"] == state && v["found"].as_u64().unwrap() >= min {
                return Ok(v);
            }
            ensure!(
                start.elapsed() < Duration::from_secs(12)
                    && v["state"] != "failed"
                    && v["state"] != "complete",
                "{v}"
            );
            std::thread::sleep(Duration::from_millis(8))
        }
    };
    wait("running", 1)?;
    control("pause")?;
    let paused = wait("paused", 1)?;
    assert_eq!(app.prepare_exit(), Err("working"));
    assert!(call(request("videoTick"))?.is_null());
    assert!(call(request("videoPlan")).is_err());
    assert!(call(Request { mode: "deep".into(), ..request("videoScanStart") }).is_err());
    assert!(call(request("status")).is_ok());
    assert!(
        call(Request { id: "wrong".into(), mode: "stop".into(), ..request("videoScanControl") }).is_err()
    );
    let shown = call(request("videoList"))?;
    assert_eq!(
        shown["catalog"]["items"].as_array().unwrap().len() as u64,
        paused["found"].as_u64().unwrap() + 1
    );
    control("stop")?;
    let stopped = wait("stopped", 1)?;
    assert_eq!(paused["examined"], stopped["examined"]);
    assert_eq!(app.prepare_exit(), Ok(()));
    drop(app);
    drop(db);
    let reopened = Db::open(&f.sys)?;
    let checkpoint = catalog(&reopened)?;
    assert!(checkpoint.pending.is_some());
    assert!(checkpoint.items.iter().any(|v| v.id == id && v.favorite));
    Desk::default().handle(
        &f.sys,
        &reopened,
        &Request { mode: "resume".into(), ..request("videoScan") },
        &Job::default(),
    )?;
    let end = catalog(&reopened)?;
    assert!(end.pending.is_none() && end.baseline.is_some());
    assert_eq!(end.items.len(), 421);
    assert_eq!(end.examined, 421);
    assert_eq!(end.items.iter().map(|v| &v.id).collect::<HashSet<_>>().len(), 421);
    assert!(end.items.iter().any(|v| v.id == id && v.favorite));
    Ok(())
}

#[test]
fn incremental_fallback_detects_changes_and_reuses_only_candidate_free_folders() -> Result<()> {
    let (f, d, db, mut config) = env()?;
    let scan = |mode: &str| {
        d.handle(&f.sys, &db, &Request { mode: mode.into(), ..request("videoScan") }, &Job::default())
    };
    let folder = f.sys.home.join("Downloads/Images");
    let first = f.sys.home.join("Videos/demo.mp4");
    let second = f.sys.home.join("Videos/remove.mp4");
    let obs = f.sys.home.join("MyRecordings");
    put(
        &f.sys.roaming.join(r"obs-studio\basic\profiles\default\basic.ini"),
        format!("[SimpleOutput]\nFilePath={}", text(&obs)).as_bytes(),
    )?;
    put(&obs.join("obs.mp4"), &sample())?;
    put(&first, &sample())?;
    put(&second, &sample())?;
    for n in 0..100 {
        put(&folder.join(format!("{n}.png")), b"fixture")?;
    }
    assert!(scan("incremental").is_err());
    scan("quick")?;
    let before = catalog(&db)?;
    assert_eq!(before.items.len(), 3);
    assert_eq!(before.examined, 103);
    scan("incremental")?;
    let same = catalog(&db)?;
    if crate::volume::query(&folder)?.fs == "NTFS" {
        assert_eq!(same.examined, 3);
    }
    assert_eq!(same.updated, 0);
    fs::remove_file(&second)?;
    put(&first, &[sample(), vec![0; 256]].concat())?;
    put(&folder.join("new.mp4"), &sample())?;
    scan("incremental")?;
    let next = catalog(&db)?;
    assert_eq!(next.items.len(), 3);
    assert_eq!(next.updated, 2);
    assert!(next.items.iter().any(|v| v.name == "new.mp4"));
    assert!(!next.items.iter().any(|v| v.name == "remove.mp4"));
    config.hidden.push(text(&folder));
    d.handle(&f.sys, &db, &cfg(&config), &Job::default())?;
    assert!(scan("incremental").is_err());
    assert_eq!(catalog(&db)?.items.len(), 2);
    Ok(())
}
