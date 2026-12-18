//! Local restore ledger. Destinations only come from the validated, user-bound
//! record, never from source file names in a package or values supplied by the UI.
use super::*;
use crate::{
    execute::Outcome,
    vault::{Change, Vault},
};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct Entry {
    id: String,
    pub(super) row: String,
    name: String,
    time: i64,
    path: String,
    backup: String,
    pub(super) state: String,
    expected: String,
    before: String,
    hash: String,
    message: String,
}

pub(super) fn bucket(pack: &Bundle) -> Result<String> {
    Ok(format!("transfer_{}", digest(serde_json::to_vec(pack)?)))
}
fn active(bucket: &str) -> String {
    format!("incoming_{bucket}")
}
pub(super) fn protect(db: &Db, view: &mut restore::Review) -> Result<()> {
    // Read only unfinished entries, including those which predate thousands of successes.
    let pending = db.all::<Entry>(&active(&bucket(&view.pack)?), i64::MAX as usize)?;
    if pending.is_empty() {
        return Ok(());
    }
    let blocked = pending.iter().map(|e| key(&e.path)).collect::<HashSet<_>>();
    for target in &mut view.targets {
        if !target.path.is_empty() && blocked.contains(&key(&target.path)) {
            target.state = "protected".into();
            target.note =
                "上次还原中断，请在“本机恢复记录与撤回”中先核对并撤回需复核项，或另存到其他位置".into()
        }
    }
    Ok(())
}
fn signature(p: &Path, hash: &str, job: &Job) -> Result<String> {
    let (id, len, stamp) = catalog::stamp(p)?;
    ensure!(format::hash(p, job)? == hash, "资料内容已改变");
    ensure!(catalog::stamp(p)? == (id.clone(), len, stamp), "资料在校验时改变");
    Ok(format!("{id}-{stamp}-{hash}"))
}
pub(super) struct Log<'a> {
    pub db: &'a Db,
    pub bucket: &'a str,
    pub row: &'a Row,
}
impl Log<'_> {
    pub fn begin(&self, path: &str, prior: Option<&Path>, token: &str, temp: Option<&Path>) -> Result<Entry> {
        let expected = if let Some(p) = temp {
            let (id, _, stamp) = catalog::stamp(p)?;
            format!("{id}-{stamp}-{}", self.row.hash)
        } else {
            self.row.hash.clone()
        };
        let entry = Entry {
            id: uid(),
            row: self.row.id.clone(),
            name: self.row.relative.clone(),
            time: now(),
            path: path.into(),
            backup: prior.map(text).unwrap_or_default(),
            state: "pending".into(),
            expected,
            before: token.into(),
            hash: self.row.hash.clone(),
            message: String::new(),
        };
        self.db.save(&active(self.bucket), &entry.id, &entry).context("无法保存恢复进度，已停止写入")?;
        Ok(entry)
    }
    pub fn finish(&self, mut entry: Entry, message: String) -> Result<String> {
        if !entry.path.starts_with("HKCU\\") {
            ensure!(
                signature(Path::new(&entry.path), &entry.hash, &Job::default())? == entry.expected,
                "新文件已变化，请检查恢复记录"
            )
        }
        entry.state = "ok".into();
        entry.message = message.clone();
        self.db
            .finish_record(&active(self.bucket), self.bucket, &entry.id, &entry)
            .context("项目已写入，记录未完成，需重新打开核对")?;
        Ok(message)
    }
    pub fn failed(&self, path: &str, msg: &str) {
        let entry = Entry {
            id: uid(),
            row: self.row.id.clone(),
            name: self.row.relative.clone(),
            time: now(),
            path: path.into(),
            backup: String::new(),
            state: "failed".into(),
            expected: String::new(),
            before: String::new(),
            hash: self.row.hash.clone(),
            message: msg.into(),
        };
        let _ = self.db.save(self.bucket, &entry.id, &entry);
    }
}
fn closed(db: &Db, bucket: &str, e: &mut Entry, message: String) -> Result<String> {
    e.state = "undone".into();
    e.message = message.clone();
    db.finish_record(&active(bucket), bucket, &e.id, e)?;
    Ok(message)
}
fn rollback(
    sys: &System,
    db: &Db,
    bucket: &str,
    row: &Row,
    app: &Software,
    e: &mut Entry,
    job: &Job,
) -> Result<String> {
    ensure!(matches!(e.state.as_str(), "ok" | "pending") && e.hash == row.hash, "该记录不可撤回");
    job.check()?;
    let message = if e.path.starts_with("HKCU\\") {
        if row.registry() && e.state == "pending" {
            if let Err(error) = sys.reg(&e.path, winreg::enums::KEY_READ) {
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)
                {
                    return closed(db, bucket, e, "中断时尚未写入登记，已解除保护".into());
                }
                return Err(error);
            }
            bail!("登记写入曾中断，无法确认现有值由谁创建，已保留。可另存为 JSON 核对")
        }
        ensure!(
            row.registry() && e.state == "ok" && digest(catalog::registry_bytes(sys, &e.path)?) == row.hash,
            "登记缺失、状态未确认或已有更改，保持原样"
        );
        let vault = Vault { sys, db };
        vault.registry(
            Change { app: &app.name, source: &e.path, batch: &e.id, action: "isolate", kind: "registry" },
            &row.hash,
        )?;
        "已将本次新建的偏好登记移入恢复中心".to_owned()
    } else {
        let p = Path::new(&e.path);
        catalog::permitted(sys, p)?;
        crate::relocate::unlocked(db, &[], &[&e.path])?;
        let old = Path::new(&e.backup);
        if e.state == "pending" && e.backup.is_empty() && !p.try_exists()? {
            return closed(db, bucket, e, "中断时新文件尚未放入，已解除保护".into());
        }
        if !e.backup.is_empty() {
            catalog::permitted(sys, old)?;
            ensure!(
                old.parent() == p.parent() && old.extension().is_some_and(|s| s == "azprev"),
                "旧版备份位置不一致"
            );
            let hash = e.before.rsplit('-').next().context("缺少原始校验值")?;
            if e.state == "pending"
                && !old.try_exists()?
                && p.try_exists()?
                && signature(p, hash, job)? == e.before
            {
                return closed(db, bucket, e, "原件完整且未替换，已解除保护".into());
            }
            ensure!(signature(old, hash, job)? == e.before, "原文件备份已改变，保持现状")
        }
        let mut kept = None;
        if p.try_exists()? {
            ensure!(
                signature(p, &row.hash, job)? == e.expected,
                "还原后文件已改变或被其他文件替代，保持现状"
            );
            let side = p.with_file_name(format!(".appzero-{}.azundo", uid()));
            catalog::permitted(sys, &side)?;
            move_new(p, &side)?;
            if !signature(&side, &row.hash, &Job::default()).is_ok_and(|s| s == e.expected) {
                let _ = move_new(&side, p);
                bail!("撤回时检测到文件变化，请核对 {}", text(&side))
            }
            kept = Some(side)
        } else {
            ensure!(e.state == "pending" && !e.backup.is_empty(), "原位置已变化，不自动补写")
        }
        if !e.backup.is_empty()
            && let Err(err) = move_new(old, p)
        {
            if let Some(path) = &kept {
                let _ = move_new(path, p);
            }
            bail!("无法放回原文件，请检查 {} · {err}", text(old))
        }
        let mut msg = if e.backup.is_empty() {
            "已撤回新文件".to_owned()
        } else {
            "已放回原文件".to_owned()
        };
        if let Some(path) = kept {
            msg.push_str(&format!(" · 迁入副本保留为 {}", text(&path)))
        }
        msg
    };
    closed(db, bucket, e, message)
}
pub(super) fn entries(db: &Db, bucket: &str) -> Result<Vec<Entry>> {
    let mut items = db.all::<Entry>(&active(bucket), i64::MAX as usize)?;
    items.extend(db.all::<Entry>(bucket, 100_000)?);
    Ok(items)
}
pub(super) fn invoke(sys: &System, db: &Db, pack: &Bundle, r: &Request, job: &Job) -> Result<Value> {
    let bucket = bucket(pack)?;
    if r.op == "transferProgress" {
        return Ok(json!(entries(db, &bucket)?));
    }
    ensure!(!r.ids.is_empty() && r.ids.len() <= 100000, "请勾选需要撤回的已写入记录");
    let mut results = vec![];
    let mut used = HashSet::new();
    let rows = pack.files.iter().map(|r| (r.id.as_str(), r)).collect::<HashMap<_, _>>();
    for id in &r.ids {
        if job.canceled() {
            break;
        }
        if !used.insert(id) {
            continue;
        }
        let mut entry: Entry = match db.get(&active(&bucket), id)? {
            Some(entry) => entry,
            None => db.get(&bucket, id)?.context("找不到这条本机恢复记录")?,
        };
        let row = *rows.get(entry.row.as_str()).context("不是这个包的记录")?;
        let app = pack.app(&row.owner)?;
        job.report("撤回未变更的资料", &row.relative, results.len() as u64, r.ids.len() as u64);
        let outcome = rollback(sys, db, &bucket, row, app, &mut entry, job);
        results.push(Outcome::new(&row.relative, id, outcome))
    }
    let _ = db.log(
        "restore",
        "撤回迁入资料",
        &format!("已撤回 {} / {} 项", results.iter().filter(|o| o.ok).count(), r.ids.len()),
        &pack.id,
        "info",
    );
    Ok(json!(results))
}
