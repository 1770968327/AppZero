//! A locked item may be re-checked at the next sign-in. No blind delete at
//! boot. Re-open the original app/registration and compare file identity and
//! metadata; the resulting fresh preview needs a new confirmation.
use crate::{
    db::Db,
    execute::Outcome,
    inventory::{self, App},
    platform::*,
    registry::{self, Value},
    scan::{self, Item, Plan},
    task::Job,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, env};
use winreg::{enums::KEY_READ, types::ToRegValue};

const RUN: &str = r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\RunOnce";
const NAME: &str = "AppZero - Review";
#[derive(Clone, Serialize, Deserialize)]
pub struct Target {
    app: String,
    owner: String,
    location: String,
    stamp: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Deferred {
    pub id: String,
    pub created: i64,
    pub title: String,
    pub mode: String,
    pub targets: Vec<Target>,
}
fn item_stamp(item: &Item) -> String {
    digest(format!("{}\0{}\0{}", item.kind, key(&item.path), item.fingerprint))
}
pub fn offer(plan: &Plan, rows: &mut [Outcome]) -> Option<Deferred> {
    if !matches!(plan.mode.as_str(), "force" | "cache" | "remains") {
        return None;
    }
    let mut d = Deferred {
        id: uid(),
        mode: plan.mode.clone(),
        created: now(),
        title: String::new(),
        targets: vec![],
    };
    let mut titles = vec![];
    for r in rows.iter_mut().filter(|r| r.locked) {
        let Some(item) = plan.items.iter().find(|i| i.id == r.target && !i.registry && i.blocked.is_empty())
        else {
            continue;
        };
        let Some(a) = plan.apps.iter().find(|a| a.id == item.app_id && a.kind != "portable") else {
            continue;
        };
        d.targets.push(Target {
            app: a.id.clone(),
            owner: a.fingerprint(),
            location: item.path.clone(),
            stamp: item_stamp(item),
        });
        if !titles.contains(&a.name) {
            titles.push(a.name.clone())
        }
        r.retry = d.id.clone();
    }
    d.title = titles.join("、");
    (!d.targets.is_empty()).then_some(d)
}
fn command() -> Result<Value> {
    let exe = env::current_exe()?;
    plain(&exe)?;
    let cmd = format!(r#""{}" --review-locked"#, exe.display());
    ensure!(cmd.encode_utf16().count() <= 260, "净空程序路径过长，可选择仅加入恢复中心");
    Ok(Value::from_raw(cmd.to_reg_value()))
}
fn existing(s: &System) -> Option<Value> {
    s.reg(RUN, KEY_READ).ok().and_then(|k| k.get_raw_value(NAME).ok()).map(Value::from_raw)
}
pub fn save(sys: &System, db: &Db, d: &Deferred, next_login: bool) -> Result<()> {
    ensure!(now().abs_diff(d.created) < 30 * 60 * 1000, "预演已过期");
    db.save("deferred", &d.id, d)?;
    if next_login {
        let result = (|| -> Result<()> {
            let value = command()?;
            if existing(sys).as_ref() != Some(&value) {
                registry::edit_value(sys, RUN, NAME, None, Some(&value))?
            }
            Ok(())
        })();
        if let Err(e) = result {
            db.erase("deferred", &d.id)?;
            return Err(e);
        }
    }
    let _ = db.log(
        "deferred",
        &format!("已加入复查 · {}", d.title),
        if next_login { "下次登录提示复查" } else { "稍后手动复查" },
        &d.id,
        "info",
    );
    Ok(())
}
pub fn forget(sys: &System, db: &Db, id: &str) -> Result<()> {
    let item = db.take::<Deferred>("deferred", id)?.context("复查记录不存在")?;
    if db.all::<Deferred>("deferred", 1)?.is_empty()
        && let Ok(cmd) = command()
        && existing(sys).as_ref() == Some(&cmd)
    {
        registry::edit_value(sys, RUN, NAME, Some(&cmd), None)?;
    }
    let _ = db.log("deferred", &format!("结束复查 · {}", item.title), "原始文件不受影响", id, "info");
    Ok(())
}
pub fn review(sys: &System, db: &Db, id: &str, job: &Job) -> Result<Plan> {
    let d = db.get::<Deferred>("deferred", id)?.context("复查记录不存在")?;
    let mut all = inventory::desktop(sys)?;
    all.extend(inventory::store(sys)?);
    let historical = db.all::<App>("missing", 2000)?;
    let pool = if d.mode == "remains" { &historical } else { &all };
    let mut seen = HashSet::new();
    let selected = d
        .targets
        .iter()
        .filter(|r| seen.insert(&r.app))
        .map(|r| {
            pool.iter()
                .find(|a| a.id == r.app && a.fingerprint() == r.owner)
                .cloned()
                .context("软件已更新或移除。请取消旧记录，再重新预演。")
        })
        .collect::<Result<Vec<_>>>()?;
    let mut p = scan::plan(sys, &selected, &all, &d.mode, job)?;
    for t in &d.targets {
        let _ = scan::resolve_child(sys, &mut p, &all, &t.app, &t.location, job);
        job.check()?;
    }
    p.folders.clear();
    p.items.retain(|i| {
        i.blocked.is_empty() && d.targets.iter().any(|t| t.app == i.app_id && item_stamp(i) == t.stamp)
    });
    ensure!(!p.items.is_empty(), "目标已变化、受保护或不存在。没有执行操作，请取消旧记录并重新预演。");
    for i in &mut p.items {
        i.nested = false;
        i.browsable = false;
    }
    p.warnings.push(format!(
        "重新验证通过 {} / {} 项。只显示与之前一致的项目，完成后可移除复查记录。",
        p.items.len(),
        d.targets.len()
    ));
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{execute, fixtures::Fixture};
    use std::{fs, os::windows::fs::OpenOptionsExt};
    #[test]
    fn deferred_requires_exact_match_and_never_autodeletes() -> Result<()> {
        let f = Fixture::new()?;
        f.seed()?;
        let sys = &f.sys;
        let j = Job::default();
        let db = Db::open(sys)?;
        let apps = inventory::desktop(sys)?;
        let a = apps.iter().find(|a| a.name == "Nova Audio").unwrap();
        let p = scan::plan(sys, std::slice::from_ref(a), &apps, "cache", &j)?;
        let file = sys.local.join(r"Nova Audio\Cache\abc.dat");
        let hold = fs::OpenOptions::new().read(true).share_mode(0).open(&file)?;
        let mut results = execute::apply(sys, &db, &p, &[p.items[0].id.clone()], "isolate", &apps, &j)?;
        assert!(!results[0].ok, "cache should be locked");
        let d = offer(&p, &mut results).context("lock was not detected")?;
        save(sys, &db, &d, true)?;
        drop(hold);
        assert!(existing(sys).is_some());
        assert_eq!(review(sys, &db, &d.id, &j)?.items.len(), 1);
        fs::write(&file, "different file contents")?;
        assert!(review(sys, &db, &d.id, &j).is_err());
        forget(sys, &db, &d.id)?;
        assert!(existing(sys).is_none());
        assert!(file.exists());
        Ok(())
    }
}
