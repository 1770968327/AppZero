use super::*;
use crate::platform::uid;

#[test]
fn requires_unique_current_ids_and_explicit_delete_confirmation() {
    let mut r = Request { mode: "delete".into(), ..Default::default() };
    assert!(Action::parse(&r).is_err());
    r.ids = vec![digest(b"one")];
    assert!(Action::parse(&r).is_err());
    r.flag = true;
    assert!(Action::parse(&r).is_ok());
    r.path = r"C:\temp\other.txt".into();
    assert!(Action::parse(&r).is_err());
    r.path.clear();
    r.ids.push(r.ids[0].clone());
    assert!(Action::parse(&r).is_err());
    r.ids = (0_u32..501).map(|n| digest(n.to_le_bytes())).collect();
    assert!(Action::parse(&r).is_err());
    r.ids = vec![r"C:\anything".into()];
    assert!(Action::parse(&r).is_err());
    assert!(recycle_path(Path::new(r"F:\$RECYCLE.BIN\S-1-5-21-99\$R12345.txt")));
    assert!(!recycle_path(Path::new(r"F:\$Recycle.Bin\S-1-5-21-99\$Iabc")));
    assert!(!recycle_path(Path::new(r"F:\$Recycle.Bin\S-1-5-21-99\$Rabc\child")));
    assert!(!recycle_path(Path::new(r"F:\other\S-1-5-21-99\$Rabc")));
}

#[test]
fn cancel_does_not_run_remaining_actions() {
    let job = Job::default();
    let ids = vec![digest(b"1"), digest(b"2")];
    let done = process(&ids, Action::Restore, &job, |_| {
        job.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    });
    assert_eq!(done.succeeded, ids[..1]);
    assert!(done.stopped);
    assert!(done.issues.is_empty());
}

#[test]
fn isolated_items_never_touch_system_bin() -> Result<()> {
    let lab = crate::fixtures::Fixture::new()?;
    let db = Db::open(&lab.sys)?;
    let desk = Desk::default();
    let job = Job::default();
    let list =
        || desk.handle(&lab.sys, &db, &Request { op: "recycleList".into(), ..Default::default() }, &job);
    let rows = list()?;
    let ids = rows["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["name"] == "封面.png")
        .map(|row| row["id"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    let r = Request {
        op: "recycleApply".into(),
        mode: "delete".into(),
        flag: true,
        ids: vec![ids[0].clone()],
        ..Default::default()
    };
    let first = desk.handle(&lab.sys, &db, &r, &job)?;
    assert_eq!(first["succeeded"][0], ids[0]);
    let second = desk.handle(&lab.sys, &db, &r, &job)?;
    assert_eq!(second["issues"][0]["id"], ids[0]);
    assert!(list()?["items"].as_array().unwrap().iter().any(|v| v["id"] == ids[1]));
    Ok(())
}

// Opt in explicitly. The only candidates are uniquely named fixtures created
// here. Both the original parent and file identity must match before any action.
#[test]
#[ignore = "Requires an interactive Windows desktop with recycling enabled on the project volume"]
fn windows_roundtrip() -> Result<()> {
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    plain(&base)?;
    let root = base.join(format!("AppZero-Recycle-{}", uid()));
    fs::create_dir(&root)?;
    plain(&root)?;
    let file = root.join("净空样本.two.txt");
    let folder = root.join("图像文件夹");
    let remove = root.join("永久删除测试.txt");
    let tree = root.join("仅测试目录");
    let nested = root.join("临时父目录");
    let note = nested.join("记录.txt");
    let sample = b"appzero recycle roundtrip";
    fs::create_dir(&folder)?;
    fs::create_dir(&tree)?;
    fs::create_dir(&nested)?;
    for p in [&file, &remove, &note, &folder.join("保留.txt"), &tree.join("样本.txt")] {
        fs::write(p, sample)?;
    }
    let job = Job::default();
    let recycle = |path: &Path| -> Result<String> {
        ensure!(path.starts_with(&root), "outside the test directory");
        let before = identity(path)?.0;
        sta(|| {
            let a = operation(FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO)?;
            unsafe {
                a.DeleteItem(&shell_path(path)?, None)?;
            }
            finish(a)?;
            let mut found = None;
            enumerate(&job, |entry| {
                if entry.file_id.as_deref() == Some(before.as_str())
                    && Path::new(&entry.row.from).join(&entry.row.name) == path
                {
                    assert!(entry.row.deleted > 0);
                    assert_eq!(entry.row.folder, path == folder || path == tree);
                    found = Some(entry.row.id)
                }
            })?;
            found.context("test fixture not found in the Windows Recycle Bin")
        })
    };
    let id = recycle(&file)?;
    let dir_id = recycle(&folder)?;
    let remove_id = recycle(&remove)?;
    let tree_id = recycle(&tree)?;
    let nested_id = recycle(&note)?;
    fs::remove_dir(&nested)?;
    fs::write(&file, b"already exists")?;
    let other_id = recycle(&file)?;
    assert_ne!(id, other_id);
    fs::write(&file, b"do not replace")?;
    let first = apply_native(&[id.clone(), dir_id.clone(), nested_id.clone()], Action::Restore, &job)?;
    assert_eq!(first.succeeded, [dir_id, nested_id]);
    assert_eq!(first.issues.len(), 1);
    assert_eq!(fs::read(&file)?, b"do not replace");
    assert_eq!(fs::read(folder.join("保留.txt"))?, sample);
    assert_eq!(fs::read(&note)?, sample);
    fs::remove_file(&file)?;
    let restore = apply_native(std::slice::from_ref(&id), Action::Restore, &job)?;
    assert_eq!(restore.succeeded, std::slice::from_ref(&id));
    assert_eq!(fs::read(&file)?, sample);
    let purge = apply_native(&[id.clone(), remove_id.clone(), tree_id.clone()], Action::Delete, &job)?;
    assert_eq!(purge.succeeded, [remove_id, tree_id]);
    assert_eq!(purge.issues.len(), 1);
    assert_eq!(purge.issues[0].id, id);
    assert_eq!(fs::read(&file)?, sample);
    let last = apply_native(std::slice::from_ref(&other_id), Action::Delete, &job)?;
    assert_eq!(last.succeeded, [other_id]);
    let remaining = sta(|| {
        let mut count = 0;
        enumerate(&job, |e| {
            if Path::new(&e.row.from).starts_with(&root) {
                count += 1
            }
        })?;
        Ok(count)
    })?;
    assert_eq!(remaining, 0);
    for p in [&file, &folder.join("保留.txt"), &note] {
        fs::remove_file(p)?;
    }
    for p in [&folder, &nested, &root] {
        fs::remove_dir(p)?;
    }
    Ok(())
}
