//! Reset has two phases. All selected settings must be readable and backed up
//! before changing any one of them. Any failed rollback stays in the vault.
use crate::{
    db::Db,
    execute::Outcome,
    inventory,
    platform::*,
    registry,
    scan::Item,
    task::Job,
    tree,
    vault::{Change, Vault},
};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

pub fn sensitive(raw: &[u8]) -> bool {
    let data = String::from_utf8_lossy(raw).to_ascii_lowercase();
    [
        "access_token",
        "refresh_token",
        "auth_token",
        "password",
        "passwd",
        "secretkey",
        "accesskey",
        "private key",
        "client_secret",
        "licensekey",
        "apikey",
        "api_key",
        "sessionid",
        "session_token",
        "authorization: bearer",
        "activationkey",
        "[credentials]",
        "[license]",
        "登录密码",
        "激活码",
        "[profile_data]",
        "savegame",
        "savedgames",
    ]
    .iter()
    .any(|s| data.contains(s))
}
pub fn inspect_config(p: &Path) -> Result<()> {
    plain(p)?;
    ensure!(p.metadata()?.len() <= 8 * 1024 * 1024, "配置文件过大，保留原件");
    let raw = fs::read(p)?;
    ensure!(!raw.contains(&0) && !sensitive(&raw), "配置含敏感字段、存档或无法单独识别，已保留");
    Ok(())
}
pub fn check_tree(t: &registry::Tree) -> Result<()> {
    for (name, value) in &t.values {
        let mut raw = value.raw()?.bytes;
        raw.retain(|c| *c != 0);
        ensure!(!sensitive(name.as_bytes()) && !sensitive(&raw), "含敏感登记，保留设置")
    }
    for (name, child) in &t.children {
        ensure!(!sensitive(name.as_bytes()), "含敏感登记，保留设置");
        check_tree(child)?
    }
    Ok(())
}

#[derive(Default)]
pub struct Stage(Vec<(PathBuf, String)>);
impl Drop for Stage {
    fn drop(&mut self) {
        for (p, id) in &self.0 {
            if plain(p).is_ok() && identity(p).is_ok_and(|e| e.0 == *id) {
                let _ = fs::remove_file(p);
            }
        }
    }
}
pub fn prepare(sys: &System, items: &[&Item], job: &Job) -> Result<Stage> {
    let mut tmp = Stage::default();
    for (n, i) in items.iter().enumerate() {
        job.check()?;
        ensure!(i.kind == "setting" && i.blocked.is_empty(), "该项不属于可重置的设置");
        job.report("验证全部设置的临时备份", &i.path, n as u64, items.len() as u64);
        let raw = if i.registry {
            let t = registry::snapshot(sys, &i.path)?;
            check_tree(&t)?;
            let data = serde_json::to_vec(&t)?;
            ensure!(digest(&data) == i.fingerprint, "设置已修改，请重新预演");
            data
        } else {
            let p = Path::new(&i.path);
            inspect_config(p)?;
            ensure!(tree::inspect(p, job)?.fingerprint == i.fingerprint, "配置已变动");
            fs::read(p)?
        };
        let path = sys.data.join(format!("check-{}.aztmp", uid()));
        plain(&path)?;
        let mut file = fs::File::create_new(&path)?;
        tmp.0.push((path.clone(), identity(&path)?.0));
        file.write_all(&crypt(&raw, true)?)?;
        file.sync_all()?;
        drop(file);
        ensure!(crypt(&fs::read(&path)?, false)? == raw, "回读校验失败，取消整批重置")
    }
    Ok(tmp)
}
pub fn rollback(rows: &mut [Outcome], vault: &Vault<'_>) {
    for row in rows.iter_mut().rev().filter(|r| r.ok && !r.record.is_empty()) {
        row.ok = false;
        row.message = match vault.restore(&row.record, false, &Job::default()) {
            Ok(_) => "本批重置未完成，已退回原设置".to_string(),
            Err(e) => format!("自动退回失败，原件仍在恢复中心 · {e}"),
        }
    }
}
pub fn swap(sys: &System, db: &Db, id: &str, job: &Job) -> Result<String> {
    let vault = Vault { sys, db };
    let rec = vault.get(id)?;
    ensure!(rec.info.kind == "setting" && rec.info.action == "isolate", "仅适用于净空重置的设置");
    vault.verify(&rec, job)?;
    let apps = inventory::desktop(sys)?;
    let targets = apps.iter().filter(|a| a.name == rec.info.app && !a.protected()).collect::<Vec<_>>();
    ensure!(targets.len() == 1, "需要唯一匹配的在用软件");
    let app = targets[0];
    let plan = crate::scan::plan(sys, std::slice::from_ref(app), &apps, "reset", job)?;
    let fresh = plan
        .items
        .iter()
        .find(|i| i.path == rec.info.source && i.blocked.is_empty())
        .context("未找到安全的新设置。若尚无同名内容，请直接还原")?;
    if !sys.is_lab() && !app.location.is_empty() {
        ensure!(crate::running::busy_under(Path::new(&app.location))?.is_none(), "请先退出软件")
    }
    let _staged = prepare(sys, &[fresh], job)?;
    let batch = uid();
    let change =
        Change { batch: &batch, app: &rec.info.app, kind: "setting", source: &fresh.path, action: "isolate" };
    let saved = if fresh.registry {
        vault.registry(change, &fresh.fingerprint)?
    } else {
        ensure!(crate::mods::References::build(sys, db)?.conflict(&fresh.path).is_none(), "设置被 ME3 引用");
        vault.file(change, &fresh.fingerprint, job)?
    };
    match vault.restore(id, false, job) {
        Ok(_) => Ok("已恢复旧设置，新设置单独保留在恢复中心".into()),
        Err(e) => {
            if vault.restore(&saved.id, false, &Job::default()).is_err() {
                anyhow::bail!("请从恢复中心核对两个版本 · {e}")
            }
            anyhow::bail!("已退回当前设置 · {e}")
        }
    }
}
