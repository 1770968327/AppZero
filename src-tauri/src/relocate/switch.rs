use super::*;
use crate::transfer::format;
use std::{io::Write, os::windows::fs::OpenOptionsExt};
fn output(base: &Path, n: &Leaf) -> PathBuf {
    if n.rel.is_empty() { base.to_owned() } else { base.join(&n.rel) }
}
fn copy(src: &Path, dst: &Path, t: &Tree, job: &Job) -> Result<Tree> {
    plain(src)?;
    plain(dst)?;
    ensure!(!dst.try_exists()? && !within(src, dst) && !within(dst, src), "目标不为空或与源重叠");
    for (i, n) in t.items.iter().enumerate() {
        job.check()?;
        let from = output(src, n);
        let to = output(dst, n);
        plain(&from)?;
        plain(&to)?;
        ensure!(identity(&from)?.0 == n.id, "源文件身份已变，停止切换");
        if i % 10 == 0 {
            job.report("复制到新位置", &n.rel, i as u64, t.items.len() as u64)
        }
        if n.dir {
            fs::create_dir(&to)?;
            metadata::protect(&from, &to, &n.rights)?;
        } else {
            let mut input = format::access(&from)?;
            let mut file = fs::OpenOptions::new().write(true).create_new(true).share_mode(1).open(&to)?;
            metadata::protect(&from, &to, &n.rights)?;
            let hash = format::copy(&mut input, &mut file, n.size, job)?;
            file.flush()?;
            file.sync_all()?;
            drop(file);
            ensure!(hash == n.hash, "复制时源内容改变，请重新检查");
            metadata::finish(&to, n)?
        }
    }
    for n in t.items.iter().rev().filter(|n| n.dir) {
        metadata::finish(&output(dst, n), n)?
    }
    let other = tree(dst, job)?;
    ensure!(t.content == other.content, "新副本内容、时间或访问权限不同，保留原件");
    ensure!(t.tag == tree(src, job)?.tag, "复制后源又发生变化，不切换路径");
    Ok(other)
}
pub fn validate_active(rec: &Move) -> Result<()> {
    rec.check_volumes()?;
    plain(rec.dst())?;
    ensure!(identity(rec.dst())?.0 == rec.target_id, "新位置身份已改变或离线");
    if rec.method == "junction" {
        ensure!(metadata::junction_id(rec.src(), rec.dst())? == rec.link, "原路径联接已被替换")
    }
    Ok(())
}
fn switch(sys: &System, db: &Db, r: &mut Move, job: &Job) -> Result<()> {
    job.check()?;
    r.check_volumes()?;
    ensure!(
        tree(r.src(), job)?.tag == r.source_tag && tree(r.dst(), job)?.tag == r.target_tag,
        "切换前目录已变化"
    );
    ensure!(identity(r.dst())?.0 == r.target_id, "新位置已更换");
    if !sys.is_lab() {
        ensure!(
            crate::running::busy_under(r.src())?.is_none() && crate::running::busy_under(r.dst())?.is_none(),
            "仍有相关进程，请先退出"
        )
    }
    if r.method == "junction" {
        let temporary = r.src().with_file_name(format!(".AppZero-联接-{}", r.id));
        r.temporary = text(&temporary);
        plain(&temporary)?;
        ensure!(!temporary.try_exists()? && !r.keep().try_exists()?, "预留位置已占用");
        r.save(db, "switching")?;
        junction::create(r.dst(), &temporary).context("无法创建联接，保留旧路径")?;
        r.link = metadata::junction_id(&temporary, r.dst())?;
        r.save(db, "switching")?;
        job.check()?;
        move_new(r.src(), r.keep())?;
        let commit = (|| -> Result<()> {
            r.save(db, "saved")?;
            ensure!(identity(r.keep())?.0 == r.source_id, "旧副本身份已改变");
            metadata::rename_link(&temporary, r.src(), r.dst(), &r.link)?;
            Ok(())
        })();
        if let Err(e) = commit {
            if move_new(r.keep(), r.src()).is_ok() {
                let _ = r.save(db, "staged");
            }
            return Err(e);
        }
    } else {
        r.backup = r.from.clone()
    }
    r.save(db, "active")?;
    validate_active(r)
}
pub fn migrate(sys: &System, db: &Db, rec: &mut Move, a: &App, all: &[App], job: &Job) -> Result<()> {
    rec.check_volumes()?;
    ensure!(a.fingerprint() == rec.fingerprint, "软件安装信息已变化");
    let mut fresh = rec.clone();
    qualify(sys, db, a, all, rec.dst().parent().context("目标无上级")?, job, &mut fresh)?;
    ensure!(
        fresh.source_tag == rec.source_tag && fresh.method == rec.method && fresh.shortcuts == rec.shortcuts,
        "归属或软件内容已改变，请重新预演"
    );
    let t = tree(rec.src(), job)?;
    ensure!(t.tag == rec.source_tag, "源已更新，请重新预演");
    rec.save(db, "copying")?;
    let scratch = rec.dst().with_file_name(format!(".AppZero-复制-{}", rec.id));
    rec.temporary = text(&scratch);
    rec.save(db, "copying")?;
    let duplicate = copy(rec.src(), &scratch, &t, job)?;
    rec.check_volumes()?;
    job.check()?;
    rec.target_id = identity(&scratch)?.0;
    rec.target_tag = duplicate.tag;
    rec.save(db, "copying")?;
    move_new(&scratch, rec.dst())?;
    rec.temporary.clear();
    rec.save(db, "staged")?;
    let links = shared(sys, db, a, all, rec.src(), job, false)?;
    ensure!(links == rec.shortcuts, "快捷方式或引用已变化，请手动复核");
    switch(sys, db, rec, job)
}

fn has_copy(old: &[Leaf], new: &Tree) -> Result<()> {
    let copies: std::collections::HashMap<_, _> = new.items.iter().map(|n| (n.rel.as_str(), n)).collect();
    for n in old {
        let x = copies.get(n.rel.as_str()).context("新位置缺少原文件，保留旧副本")?;
        ensure!(
            n.dir == x.dir && n.hash == x.hash && n.size == x.size && n.rights == x.rights,
            "新位置的内容或权限已更改，保留旧副本 · {}",
            n.rel
        );
    }
    Ok(())
}
fn idle(sys: &System, r: &Move) -> Result<()> {
    if !sys.is_lab() {
        for root in [r.src(), r.dst(), r.keep()] {
            if let Some(name) = crate::running::busy_under(root)? {
                bail!("请先退出 {name} 再操作")
            }
        }
    }
    Ok(())
}
pub fn release(sys: &System, db: &Db, r: &mut Move, all: &[App], job: &Job) -> Result<()> {
    ensure!(r.tried && matches!(r.stage.as_str(), "tested" | "releasing"), "请先确认已从新位置试用");
    validate_active(r)?;
    idle(sys, r)?;
    if r.method == "portable" {
        let app = all.iter().find(|a| a.id == r.app_id).cloned().unwrap_or_else(|| App {
            id: r.app_id.clone(),
            name: r.name.clone(),
            location: r.from.clone(),
            kind: "portable".into(),
            icon: r.exe.clone(),
            ..Default::default()
        });
        ensure!(
            shared(sys, db, &app, all, r.keep(), job, false)?.is_empty(),
            "旧路径出现新的快捷方式，暂不释放"
        );
    } else {
        let app = App {
            id: r.app_id.clone(),
            name: r.name.clone(),
            location: r.backup.clone(),
            ..Default::default()
        };
        ensure!(shared(sys, db, &app, all, r.keep(), job, false)?.is_empty(), "旧副本出现新的引用，暂不释放");
    }
    ensure!(identity(r.keep())?.0 == r.source_id, "旧副本已更换");
    let source = tree(r.keep(), job)?;
    let active = tree(r.dst(), job)?;
    if r.stage == "tested" {
        ensure!(source.tag == r.source_tag, "旧副本已有更改，不能直接释放");
        has_copy(&source.items, &active)?;
        // Coverage is checked again against every original leaf when resuming.
        db.save("release_manifest", &r.id, &source.items)?;
    } else {
        let manifest =
            db.get::<Vec<Leaf>>("release_manifest", &r.id)?.context("原文件记录缺失，保留旧副本")?;
        ensure!(digest(serde_json::to_vec(&manifest)?) == r.source_tag, "旧副本清单不完整，停止释放");
        has_copy(&manifest, &active)?;
        let map: std::collections::HashMap<_, _> = manifest.iter().map(|n| (n.rel.as_str(), n)).collect();
        for f in &source.items {
            ensure!(
                map.get(f.rel.as_str()).is_some_and(|n| n.id == f.id
                    && n.hash == f.hash
                    && n.dir == f.dir
                    && n.rights == f.rights),
                "旧位置出现新内容，请先检查"
            );
        }
    }
    let uninterrupted = r.stage == "tested";
    let before = volume::query(r.keep())?.free;
    validate_active(r)?;
    idle(sys, r)?;
    job.check()?;
    r.save(db, "releasing")?;
    // There is no recursive deletion. Unknown additions prevent removing the directory.
    for (i, n) in source.items.iter().rev().enumerate() {
        job.check()?;
        if i % 25 == 0 {
            job.report("核对并释放旧副本", &n.rel, i as u64, source.items.len() as u64);
            job.check()?
        }
        validate_active(r)?;
        let other = output(r.dst(), n);
        plain(&other)?;
        if !n.dir {
            let mut duplicate = format::access(&other)?;
            let hash = format::copy(&mut duplicate, &mut std::io::sink(), n.size, job)?;
            ensure!(hash == n.hash, "新位置的对应文件发生变化，停止释放");
            metadata::discard(&output(r.keep(), n), n)?;
            drop(duplicate)
        } else {
            ensure!(other.is_dir(), "新位置缺少对应目录");
            metadata::discard(&output(r.keep(), n), n)?
        }
    }
    if uninterrupted && let Ok(after) = volume::query(r.keep()) {
        r.free_change = Some(after.free as i64 - before as i64);
    }
    r.freed = r.used;
    r.save(db, "released")?;
    let _ = db.erase("release_manifest", &r.id);
    Ok(())
}
fn remove_link(r: &Move, path: &Path) -> Result<()> {
    ensure!(!r.link.is_empty() && metadata::junction_id(path, r.dst())? == r.link, "联接身份无法确认");
    fs::remove_dir(path).context("目录已恢复，临时联接仍待清理")
}
pub fn return_home(sys: &System, db: &Db, r: &mut Move, job: &Job) -> Result<()> {
    ensure!(matches!(r.stage.as_str(), "active" | "tested" | "released"), "此阶段不能搬回，请先核对状态");
    validate_active(r)?;
    idle(sys, r)?;
    let temp = r.src().with_file_name(format!(".AppZero-联接-{}", r.id));
    ensure!(fs::symlink_metadata(&temp).is_err(), "临时联接位置被占用");
    let previous = r.stage.clone();
    let (restore, tag) = if previous == "released" {
        let live = tree(r.dst(), job)?;
        r.require_space(&live, true)?;
        let scratch = r.src().with_file_name(format!(".AppZero-搬回-{}-{}", r.id, &uid()[..8]));
        r.recovery = text(&scratch);
        if r.method == "portable" {
            ensure!(!r.src().try_exists()?, "旧位置已被占用，不覆盖")
        }
        r.save(db, "preparing")?;
        let original = copy(r.dst(), &scratch, &live, job)?;
        (scratch, original.tag)
    } else {
        ensure!(tree(r.keep(), job)?.tag == r.source_tag, "旧副本发生变化，保留两侧内容");
        (r.keep().to_path_buf(), r.source_tag.clone())
    };
    validate_active(r)?;
    ensure!(tree(&restore, job)?.tag == tag, "搬回前内容发生变化");
    idle(sys, r)?;
    r.recovery = text(&restore);
    r.recovery_id = identity(&restore)?.0;
    r.temporary = text(&temp);
    job.check()?;
    r.save(db, "returning")?;
    if r.method == "junction" {
        metadata::rename_link(r.src(), &temp, r.dst(), &r.link)?;
        if let Err(e) = move_new(&restore, r.src()) {
            let _ = metadata::rename_link(&temp, r.src(), r.dst(), &r.link);
            return Err(e);
        }
        remove_link(r, &temp)?;
    } else if previous == "released" {
        move_new(&restore, r.src())?;
    }
    ensure!(identity(r.src())?.0 == r.recovery_id, "搬回后目录已变化");
    r.freed = 0;
    r.free_change = None;
    r.recovery.clear();
    r.temporary.clear();
    r.save(db, "returned")
}
fn matches_id(path: &Path, id: &str) -> bool {
    !id.is_empty() && plain(path).is_ok() && identity(path).is_ok_and(|x| x.0 == id)
}
pub fn check(db: &Db, r: &mut Move, job: &Job, repair: bool) -> Result<String> {
    r.check_volumes()?;
    let tmp = PathBuf::from(&r.temporary);
    if matches!(r.stage.as_str(), "switching" | "saved" | "staged" | "copying") {
        if matches_id(r.src(), &r.source_id) {
            if repair {
                if !r.link.is_empty() && fs::symlink_metadata(&tmp).is_ok() {
                    remove_link(r, &tmp)?;
                    r.temporary.clear()
                }
                r.save(db, "cancelled")?;
            }
            return Ok("原件仍在原处。目标副本或未完成的复制会保留，检查后可自行处理。".into());
        }
        if matches_id(r.keep(), &r.source_id) && r.method == "junction" {
            if validate_active(r).is_ok() {
                if repair {
                    r.save(db, "active")?
                }
                return Ok("切换已完成，原副本仍保留。".into());
            }
            ensure!(
                fs::symlink_metadata(r.src()).is_err() && tree(r.keep(), job)?.tag == r.source_tag,
                "旧路径已被占用或副本变化"
            );
            if repair {
                move_new(r.keep(), r.src())?;
                if !r.link.is_empty() && fs::symlink_metadata(&tmp).is_ok() {
                    remove_link(r, &tmp)?;
                    r.temporary.clear()
                }
                r.save(db, "cancelled")?;
                return Ok("已将原件放回旧路径，新位置完整保留。".into());
            }
            return Ok("切换中断。可修复以将原件放回空闲旧路径。".into());
        }
        bail!("原件身份不明确，已停止自动修复")
    }
    if r.stage == "returning" {
        if matches_id(r.src(), &r.recovery_id) {
            if repair {
                if r.method == "junction" && fs::symlink_metadata(&tmp).is_ok() {
                    remove_link(r, &tmp)?
                }
                r.temporary.clear();
                r.recovery.clear();
                r.freed = 0;
                r.free_change = None;
                r.save(db, "returned")?;
            }
            return Ok("已回到原位置，新位置副本保留。".into());
        }
        if r.method == "junction"
            && fs::symlink_metadata(r.src()).is_err()
            && metadata::junction_id(&tmp, r.dst())? == r.link
        {
            if repair {
                metadata::rename_link(&tmp, r.src(), r.dst(), &r.link)?
            } else {
                return Ok("搬回时中断，可恢复原联接。".into());
            }
        }
        validate_active(r)?;
        if repair {
            let stage = if r.recovery != r.backup {
                "released"
            } else if r.tried {
                "tested"
            } else {
                "active"
            };
            r.save(db, stage)?
        }
        return Ok("联接或新目录仍有效。请核对并保留未完成的搬回副本。".into());
    }
    if matches!(r.stage.as_str(), "returned" | "cancelled") {
        return Ok("此任务已结束，未改动磁盘。".into());
    }
    validate_active(r)?;
    if r.stage == "releasing" && !r.keep().try_exists()? {
        let manifest = db.get::<Vec<Leaf>>("release_manifest", &r.id)?.context("核对清单缺失，需手动确认")?;
        ensure!(digest(serde_json::to_vec(&manifest)?) == r.source_tag, "旧副本清单不完整，请手动确认");
        has_copy(&manifest, &tree(r.dst(), job)?)?;
        if repair {
            r.freed = r.used;
            r.save(db, "released")?;
            let _ = db.erase("release_manifest", &r.id);
        }
        return Ok("旧副本已释放。".into());
    }
    if r.stage == "preparing" && repair {
        r.save(db, "released")?
    }
    let live = tree(r.dst(), job)?;
    if !matches!(r.stage.as_str(), "released" | "preparing") {
        ensure!(matches_id(r.keep(), &r.source_id), "旧副本已改变或无法访问");
    }
    Ok(if live.content == r.content {
        "磁盘、目录及文件校验通过。请另外试用软件和更新功能。"
    } else {
        "目录位置正确，新位置内容已有变化。请先备份当前数据。"
    }
    .into())
}
