use super::*;
use crate::fixtures::Fixture;
fn setup(f: &Fixture, portable: bool) -> Result<App> {
    let base = f.sys.programs[0].join("Daisy Paint");
    fs::create_dir_all(base.join("lib"))?;
    fs::write(base.join("lib").join("画布.bin"), vec![68; 600000])?;
    if portable {
        let exe = base.join("Daisy.exe");
        fs::write(&exe, "lab data")?;
        Ok(App {
            id: format!("file:{}", digest(key(&exe))),
            name: "Daisy".into(),
            kind: "portable".into(),
            icon: text(exe),
            location: text(base),
            ..Default::default()
        })
    } else {
        let exe = base.join("remove.exe");
        fs::write(&exe, "lab data")?;
        f.register("Daisy Paint", &format!(r#""{}""#, text(exe)))?;
        inventory::desktop(&f.sys)?.pop().context("无测试软件")
    }
}
fn action(api: &Desk, f: &Fixture, db: &Db, app: &App, id: &str, op: &str) -> Result<Move> {
    let res = api.handle(
        &f.sys,
        db,
        std::slice::from_ref(app),
        &Request { op: op.into(), id: id.into(), flag: true, ..Default::default() },
        &Job::default(),
    )?;
    Ok(serde_json::from_value(res)?)
}
fn exercise(portable: bool, release: bool) -> Result<()> {
    let f = Fixture::new()?;
    let dst = Fixture::on_project_disk()?;
    let db = Db::open(&f.sys)?;
    let desk = Desk::default();
    let a = setup(&f, portable)?;
    let all = std::slice::from_ref(&a);
    let job = Job::default();
    if one_drive(&f.root, &dst.root) {
        eprintln!("skipped - no second test volume");
        return Ok(());
    }
    let req = Request {
        op: "movePlan".into(),
        path: text(&dst.root),
        ids: vec![a.id.clone()],
        ..Default::default()
    };
    let plan = desk.handle(&f.sys, &db, all, &req, &job)?;
    let row = &plan["rows"][0];
    assert_eq!(row["method"], if portable { "portable" } else { "junction" }, "{}", row["reason"]);
    let id = row["id"].as_str().unwrap();
    let mut req = Request {
        op: "moveRun".into(),
        id: plan["id"].as_str().unwrap().into(),
        ids: vec![id.into()],
        ..Default::default()
    };
    if !portable {
        assert!(desk.handle(&f.sys, &db, all, &req, &job).is_err());
        req.flag = true;
    }
    let result = desk.handle(&f.sys, &db, all, &req, &job)?;
    let r: Move = serde_json::from_value(result[0].clone())?;
    assert_eq!(r.stage, "active", "{}", r.detail);
    let main = Path::new(r"lib\画布.bin");
    assert_eq!(fs::read(r.src().join(main))?, fs::read(r.dst().join(main))?);
    assert!(unlocked(&db, all, &[]).is_err());
    assert_eq!(plain(r.src()).is_ok(), portable);
    let request = |op: &str| action(&desk, &f, &db, &a, id, op);
    request("moveCheck")?;
    assert!(request("moveRelease").is_err());
    request("moveTested")?;
    if release {
        let after = request("moveRelease")?;
        assert_eq!(after.stage, "released");
        assert!(after.freed > 0 && !r.keep().exists());
        fs::write(r.dst().join(main), "updated app")?;
    } else {
        fs::write(r.dst().join(main), "a new version")?;
        assert!(request("moveRelease").is_err());
        assert!(r.keep().is_dir());
    }
    let returned = request("moveReturn")?;
    assert_eq!(returned.stage, "returned");
    plain(r.src())?;
    assert_eq!(
        fs::read(r.src().join(main))?,
        if release { b"updated app".to_vec() } else { vec![68; 600000] }
    );
    assert!(r.dst().is_dir());
    unlocked(&db, all, &[])?;
    Ok(())
}
#[test]
fn portable_across_volumes() -> Result<()> {
    exercise(true, true)
}
#[test]
fn install_across_volumes() -> Result<()> {
    exercise(false, true)
}
#[test]
fn preserve_two_versions_before_release() -> Result<()> {
    exercise(false, false)
}
#[test]
fn no_overwrite_and_no_personal_data() -> Result<()> {
    let f = Fixture::new()?;
    let dst = Fixture::on_project_disk()?;
    let db = Db::open(&f.sys)?;
    let a = setup(&f, true)?;
    let all = std::slice::from_ref(&a);
    let job = Job::default();
    let occupied = dst.root.join("Daisy Paint");
    fs::create_dir(&occupied)?;
    fs::write(occupied.join("file"), "do not modify")?;
    let check = |path: &Path| preview(&f.sys, &db, &a, all, path, &job);
    assert!(!check(&dst.root).ready());
    assert!(!check(&f.root).ready());
    let base = dst.root.join("other");
    fs::create_dir(&base)?;
    let mut r = check(&base);
    fs::write(Path::new(&a.location).join("slot.sl2"), "save")?;
    assert!(!check(&base).ready());
    assert!(switch::migrate(&f.sys, &db, &mut r, &a, all, &job).is_err());
    assert!(r.src().is_dir() && !r.dst().exists());
    assert_eq!(fs::read_to_string(occupied.join("file"))?, "do not modify");
    Ok(())
}

#[test]
fn interrupted_path_switch_and_changed_junction_are_safe() -> Result<()> {
    let f = Fixture::new()?;
    let dst = Fixture::on_project_disk()?;
    if one_drive(&f.root, &dst.root) {
        eprintln!("skipped - no second test volume");
        return Ok(());
    }
    let db = Db::open(&f.sys)?;
    let a = setup(&f, false)?;
    let all = std::slice::from_ref(&a);
    let job = Job::default();
    let mut r = preview(&f.sys, &db, &a, all, &dst.root, &job);
    switch::migrate(&f.sys, &db, &mut r, &a, all, &job)?;
    let temporary = PathBuf::from(&r.temporary);
    metadata::rename_link(r.src(), &temporary, r.dst(), &r.link)?;
    r.save(&db, "saved")?;
    assert!(!r.src().exists());
    let proof = dst.root.join("other");
    fs::create_dir(&proof)?;
    fs::write(proof.join("ours"), b"external")?;
    junction::create(&proof, r.src())?;
    assert!(switch::check(&db, &mut r, &job, true).is_err());
    assert!(r.keep().is_dir() && r.dst().is_dir());
    assert_eq!(fs::read(proof.join("ours"))?, b"external");
    assert!(metadata::junction_id(r.src(), &proof).is_ok());
    // Only the test-created alternate link is removed.
    fs::remove_dir(r.src())?;
    let mut reopened = db.get::<Move>("relocations", &r.id)?.unwrap();
    assert!(switch::check(&db, &mut reopened, &job, false)?.contains("中断"));
    assert!(!r.src().exists());
    switch::check(&db, &mut reopened, &job, true)?;
    assert_eq!(reopened.stage, "cancelled");
    assert_eq!(tree(r.src(), &job)?.tag, r.source_tag);
    assert_eq!(tree(r.dst(), &job)?.tag, r.target_tag);
    assert!(!temporary.exists());
    unlocked(&db, all, &[])?;
    Ok(())
}

fn stop_at(phase: &'static str, done: u64) -> Job {
    use tauri::ipc::{Channel, InvokeResponseBody};
    let mut job = Job::default();
    let stop = job.stop.clone();
    job.channel = Some(Channel::new(move |body| {
        if let InvokeResponseBody::Json(s) = body
            && let Ok(v) = serde_json::from_str::<Value>(&s)
            && v["stage"] == phase
            && v["done"] == done
        {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        Ok(())
    }));
    job
}
#[test]
fn release_resume_checks_the_entire_original_and_interrupted_return() -> Result<()> {
    let f = Fixture::new()?;
    let dst = Fixture::on_project_disk()?;
    if one_drive(&f.root, &dst.root) {
        eprintln!("skipped - no second test volume");
        return Ok(());
    }
    let db = Db::open(&f.sys)?;
    let a = setup(&f, false)?;
    let all = std::slice::from_ref(&a);
    for i in 0..56 {
        fs::write(Path::new(&a.location).join(format!("zz-{i:02}.bin")), format!("page-{i}"))?
    }
    let job = Job::default();
    let mut r = preview(&f.sys, &db, &a, all, &dst.root, &job);
    switch::migrate(&f.sys, &db, &mut r, &a, all, &job)?;
    r.tried = true;
    r.save(&db, "tested")?;
    let cancel = stop_at("核对并释放旧副本", 25);
    assert!(switch::release(&f.sys, &db, &mut r, all, &cancel).is_err());
    assert!(cancel.canceled());
    assert_eq!(r.stage, "releasing");
    assert!(r.keep().is_dir());
    assert!(!r.keep().join("zz-55.bin").exists());
    let left = tree(r.keep(), &job)?.tag;
    fs::write(r.dst().join("zz-55.bin"), b"unexpected edit")?;
    let mut record = db.get::<Move>("relocations", &r.id)?.unwrap();
    assert!(switch::release(&f.sys, &db, &mut record, all, &job).is_err());
    assert_eq!(tree(r.keep(), &job)?.tag, left);
    fs::write(r.dst().join("zz-55.bin"), b"page-55")?;
    fs::write(r.dst().join("after-move.txt"), b"fresh copy")?;
    switch::release(&f.sys, &db, &mut record, all, &job)?;
    assert_eq!(record.stage, "released");
    assert!(record.free_change.is_none());
    assert!(!r.keep().exists());
    let cancel = stop_at("复制到新位置", 10);
    assert!(switch::return_home(&f.sys, &db, &mut record, &cancel).is_err());
    assert!(cancel.canceled());
    let partial = PathBuf::from(&record.recovery);
    assert!(partial.is_dir());
    switch::check(&db, &mut record, &job, true)?;
    assert_eq!(record.stage, "released");
    switch::return_home(&f.sys, &db, &mut record, &job)?;
    assert_eq!(record.stage, "returned");
    assert!(partial.is_dir());
    assert_eq!(fs::read(r.src().join("after-move.txt"))?, b"fresh copy");
    assert_eq!(fs::read(r.dst().join("zz-55.bin"))?, b"page-55");
    Ok(())
}

#[test]
fn portable_release_can_become_independent() -> Result<()> {
    let f = Fixture::new()?;
    let dst = Fixture::on_project_disk()?;
    if one_drive(&f.root, &dst.root) {
        eprintln!("skipped - no second test volume");
        return Ok(());
    }
    let db = Db::open(&f.sys)?;
    let a = setup(&f, true)?;
    let all = std::slice::from_ref(&a);
    let job = Job::default();
    let desk = Desk::default();
    let mut r = preview(&f.sys, &db, &a, all, &dst.root, &job);
    switch::migrate(&f.sys, &db, &mut r, &a, all, &job)?;
    let request = |op: &str| action(&desk, &f, &db, &a, &r.id, op);
    assert!(request("moveFinish").is_err());
    request("moveTested")?;
    assert!(request("moveRelease")?.free_change.is_some());
    assert!(unlocked(&db, all, &[]).is_err());
    assert_eq!(request("moveFinish")?.stage, "finished");
    unlocked(&db, all, &[])?;
    assert!(request("moveReturn").is_err());
    assert!(!r.src().exists() && r.dst().join("Daisy.exe").is_file());
    Ok(())
}
