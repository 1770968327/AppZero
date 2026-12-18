use crate::{
    db::Db,
    discover,
    inventory::{self, App},
    platform::*,
    scan::{self, Item, Plan},
    task::Job,
    vault::{Change, Vault},
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub name: String,
    pub ok: bool,
    pub message: String,
    pub target: String,
    pub bytes: u64,
    pub record: String,
    pub denied: bool,
    #[serde(default)]
    pub ticket: String,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub retry: String,
}
impl Outcome {
    pub fn new(name: &str, id: &str, result: Result<String>) -> Self {
        let locked = result.as_ref().is_err_and(|e| {
            e.to_string().contains("仍在运行")
                || e.chain().any(|v| {
                    v.downcast_ref::<std::io::Error>()
                        .is_some_and(|x| matches!(x.raw_os_error(), Some(32 | 33)))
                        || v.downcast_ref::<windows::core::Error>()
                            .is_some_and(|x| matches!(x.code().0 as u32, 0x80070020 | 0x80070021))
                })
        });
        let (ok, message, denied) = match result {
            Ok(s) => (true, s, false),
            Err(e) => {
                let denied = e.chain().any(|cause| {
                    cause
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|err| err.kind() == std::io::ErrorKind::PermissionDenied)
                        || cause
                            .downcast_ref::<windows::core::Error>()
                            .is_some_and(|err| err.code().0 == 0x80070005u32 as i32)
                });
                let msg = if denied {
                    "Windows 拒绝访问，可能需要管理员权限。此项尚未完成。".into()
                } else {
                    format!("{e:#}")
                };
                (false, msg, denied)
            }
        };
        Self {
            name: name.into(),
            ok,
            message,
            target: id.into(),
            bytes: 0,
            record: String::new(),
            denied,
            ticket: String::new(),
            locked,
            retry: String::new(),
        }
    }
}

fn recheck(sys: &System, a: &App, item: &Item, mode: &str, all: &[App], copy: bool) -> Result<()> {
    ensure!(!a.protected(), "软件或系统组件已受保护");
    if a.kind == "orphan" {
        crate::orphans::recheck(sys, a, all)?
    } else if a.kind == "portable" {
        discover::validate_portable(a)?
    } else {
        let current = inventory::refresh_one(sys, a)?;
        if mode == "remains" {
            ensure!(current.is_none(), "软件已经重新注册，停止残留清理");
        } else {
            let fresh = current.context("登记已变化，重新扫描后再继续")?;
            ensure!(a.fingerprint() == fresh.fingerprint(), "卸载信息已变化");
            if mode == "entry" {
                ensure!(fresh.invalid, "未确认失效，不能只移除登记")
            }
        }
    }
    if !item.registry {
        let path = Path::new(&item.path);
        plain(path)?;
        if let Some(reason) = scan::path_dependency(a, path, all) {
            bail!(reason)
        }
        if !copy
            && !sys.is_lab()
            && matches!(item.kind.as_str(), "install" | "portable")
            && let Some(name) = crate::running::busy_under(path)?
        {
            bail!("{} 仍在运行，请退出后重新预演", name)
        }
        if item.kind == "link" {
            let (file, _) = shortcut(path)?;
            ensure!(a.owns_path(Path::new(&file)), "快捷方式目标已改变");
        }
        if a.kind == "store" && !copy {
            ensure!(item.kind == "cache" || mode == "remains", "商店应用请先使用系统卸载")
        }
    } else if item.kind == "appPath" {
        crate::relations::recheck(sys, a, &item.path, all)?;
    } else if item.kind == "entry" {
        ensure!(item.path == a.registry && !a.msi, "Windows Installer 登记不支持手动移除")
    }
    if !copy
        && mode == "reset"
        && !sys.is_lab()
        && !a.location.is_empty()
        && let Some(name) = crate::running::busy_under(Path::new(&a.location))?
    {
        bail!("{} 仍在运行，请退出后重试重置", name)
    }
    if matches!(item.kind.as_str(), "data" | "cache" | "registry" | "private" | "setting")
        && let Some(other) = scan::family_dependency(a, all)
    {
        bail!(other)
    }
    Ok(())
}

pub fn apply(
    sys: &System,
    db: &Db,
    plan: &Plan,
    selected: &[String],
    action: &str,
    catalog: &[App],
    job: &Job,
) -> Result<Vec<Outcome>> {
    ensure!(action == "backup" || action == "isolate", "无效操作");
    let copy = action == "backup";
    let items = plan.find(selected, copy)?;
    if !copy {
        crate::relocate::unlocked(
            db,
            &plan.apps,
            &items.iter().filter(|x| !x.registry).map(|x| x.path.as_str()).collect::<Vec<_>>(),
        )?;
    }
    let refs = if copy { None } else { Some(crate::mods::References::build(sys, db)?) };
    let mut current = inventory::desktop(sys)?;
    current.extend(inventory::store(sys)?);
    current.extend(catalog.iter().filter(|a| a.kind == "portable").cloned());
    let locations = if items.iter().any(|i| !i.registry) {
        crate::locations::discover(sys, &current, job)?
    } else {
        vec![]
    };
    let evidence = if !copy && items.iter().any(|i| !i.registry) {
        Some(crate::evidence::Index::build(sys, db, &current, job, true)?)
    } else {
        None
    };
    let mut service_locks = std::collections::HashSet::new();
    if !copy && items.iter().any(|i| matches!(i.kind.as_str(), "install" | "portable")) {
        for hit in crate::relations::inspect(sys, &plan.apps, &current, false, job)? {
            if matches!(hit.kind, "service" | "driver") {
                service_locks.insert(hit.app.id.as_str());
            }
        }
    }
    let reset = plan.mode == "reset" && !copy;
    let _staged = if reset { Some(crate::reset::prepare(sys, &items, job)?) } else { None };
    let count = items.len();
    let mut outcomes: Vec<Outcome> = vec![];
    let vault = Vault { sys, db };
    for (i, item) in items.into_iter().enumerate() {
        if job.canceled() {
            break;
        }
        let app = plan.apps.iter().find(|a| a.id == item.app_id).context("预演中缺少软件")?;
        let act = if copy { "copy" } else { "isolate" };
        job.report(if copy { "备份所选内容" } else { "隔离所选内容" }, &item.path, i as u64, count as u64);
        let change =
            Change { batch: &plan.id, app: &app.name, kind: &item.kind, source: &item.path, action: act };
        let operation = (|| {
            if matches!(plan.mode.as_str(), "remains" | "orphan") {
                crate::trail::recheck(db, app, &current)?
            }
            if item.kind == "entry" && !copy && outcomes.iter().any(|out| !out.ok) {
                bail!("部分项目未处理，已保留原登记以便重试")
            }
            if !item.registry
                && let Some(why) = refs.as_ref().and_then(|m| m.conflict(&item.path))
            {
                bail!(why)
            }
            if matches!(item.kind.as_str(), "install" | "portable") && service_locks.contains(app.id.as_str())
            {
                bail!("已有服务或驱动引用此位置，停止隔离并保留程序文件")
            }
            if !item.registry {
                if let Some(idx) = &evidence
                    && let Some(link) =
                        idx.links(&item.path, &app.id).into_iter().find(|l| l.level == "component")
                {
                    bail!("有{}仍引用此位置 · {}，请先核对", link.relation, link.name)
                }
                if let Some(why) = crate::locations::shared(app, Path::new(&item.path), &locations) {
                    bail!(why)
                }
                if !item.location_source.is_empty() {
                    ensure!(
                        locations.iter().any(|loc| loc.app == app.id
                            && loc.cache
                            && loc.source == item.location_source
                            && key(&loc.path) == key(&item.path)),
                        "缓存登记已变更，请重新预演"
                    )
                }
            }
            recheck(sys, app, item, &plan.mode, &current, copy)?;
            if item.registry {
                vault.registry(change, &item.fingerprint)
            } else {
                vault.file(change, &item.fingerprint, job)
            }
        })();
        let result = match operation {
            Ok(record) => {
                let mut out = Outcome::new(
                    &item.path,
                    &item.id,
                    Ok(if copy { "备份校验通过".into() } else { "已移入恢复中心".into() }),
                );
                out.bytes = record.bytes;
                out.record = record.id;
                out
            }
            Err(e) => {
                let out = Outcome::new(&item.path, &item.id, Err(e));
                let _ = db.log(
                    "failure",
                    &format!("跳过 · {}", app.name),
                    &format!("{} · {}", item.path, out.message),
                    &out.target,
                    "warn",
                );
                out
            }
        };
        let stop = reset && !result.ok;
        outcomes.push(result);
        if stop {
            break;
        }
    }
    if reset && (outcomes.len() != count || outcomes.iter().any(|o| !o.ok)) {
        crate::reset::rollback(&mut outcomes, &vault);
    }
    Ok(outcomes)
}

pub fn uninstall_one(sys: &System, db: &Db, plan: &Plan, id: &str, job: &Job) -> Result<Outcome> {
    ensure!(plan.mode == "normal" && !plan.expired(), "卸载预演失效，请重新开始");
    let app = plan.apps.iter().find(|a| a.id == id).context("不在预演队列内")?;
    crate::relocate::unlocked(db, std::slice::from_ref(app), &[])?;
    let result = Outcome::new(
        &app.name,
        &app.id,
        inventory::uninstall(sys, app, plan.launch_hashes.get(&app.id), job),
    );
    let _ = db.log(
        "uninstall",
        &format!("卸载 · {}", app.name),
        &result.message,
        &app.id,
        if result.ok { "ok" } else { "warn" },
    );
    if result.ok {
        db.save("missing", &digest(app.stable()), app)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    use std::fs;
    #[test]
    fn replacing_uninstaller_after_preview_blocks_launch() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let exe = sys.programs[0].join("Test Gallery").join("Remove.exe");
        f.register("Test Gallery", &format!(r#""{}" /u"#, exe.display()))?;
        fs::write(&exe, "inert file a")?;
        let all = inventory::desktop(sys)?;
        let plan = scan::plan(sys, &all, &all, "normal", &Job::default())?;
        assert_eq!(plan.launch_hashes.len(), 1);
        fs::write(&exe, "inert file b")?;
        let outcome = uninstall_one(sys, &db, &plan, &all[0].id, &Job::default())?;
        assert!(!outcome.ok && outcome.message.contains("卸载程序文件已变化"), "{}", outcome.message);
        assert_eq!(inventory::desktop(sys)?.len(), 1);
        Ok(())
    }
    #[test]
    fn newly_registered_service_protects_install_directory() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        f.register("Test Gallery", "missing")?;
        let all = inventory::desktop(sys)?;
        let job = Job::default();
        let plan = scan::plan(sys, &all, &all, "force", &job)?;
        let i = plan.items.iter().find(|x| x.kind == "install" && x.blocked.is_empty()).unwrap();
        let service = f.reg(r"HKLM\SYSTEM\CurrentControlSet\Services\DemoService")?;
        service.set_value("ImagePath", &format!(r#""{}\DemoService.exe" -svc"#, i.path))?;
        let result = apply(sys, &db, &plan, std::slice::from_ref(&i.id), "isolate", &all, &job)?;
        assert!(!result[0].ok && result[0].message.contains("服务或驱动"));
        assert!(Path::new(&i.path).is_dir());
        Ok(())
    }
    #[test]
    fn shared_and_personal_items_never_selectable() -> Result<()> {
        let f = Fixture::new()?;
        f.seed()?;
        let sys = &f.sys;
        let a = inventory::desktop(sys)?;
        let selected = a
            .iter()
            .filter(|a| a.name == "Maple Reader" || a.name == "Orbit Notes")
            .cloned()
            .collect::<Vec<_>>();
        let p = scan::plan(sys, &selected, &a, "force", &Job::default())?;
        let roots = p.items.iter().filter(|i| i.kind == "install").collect::<Vec<_>>();
        assert_eq!(roots.len(), 2);
        assert!(roots.iter().any(|i| i.blocked.contains("存档")));
        assert!(roots.iter().any(|i| i.blocked.contains("共享")));
        assert!(p.find(&[roots[0].id.clone()], false).is_err());
        assert!(p.find(&["invented".into()], false).is_err());
        Ok(())
    }
    #[test]
    fn force_backup_restore_and_overlap() -> Result<()> {
        let f = Fixture::new()?;
        f.seed()?;
        let sys = &f.sys;
        let job = Job::default();
        let db = Db::open(sys)?;
        let a = inventory::desktop(sys)?;
        let app = a.iter().find(|a| a.name == "Lake Tools").unwrap();
        let p = scan::plan(sys, std::slice::from_ref(app), &a, "force", &job)?;
        let all = p.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert!(p.find(&all, false).is_err());
        let ids = p
            .items
            .iter()
            .filter(|i| !i.nested && i.blocked.is_empty())
            .map(|i| i.id.clone())
            .collect::<Vec<_>>();
        let outcome = apply(sys, &db, &p, &ids, "isolate", &a, &job)?;
        assert!(outcome.len() >= 4, "{}", outcome.len());
        assert!(outcome.iter().all(|o| o.ok), "{:?}", outcome.iter().map(|o| &o.message).collect::<Vec<_>>());
        assert!(inventory::refresh_one(sys, app)?.is_none());
        let v = Vault { sys, db: &db };
        for r in &outcome {
            v.restore(&r.record, false, &job)?;
        }
        assert!(inventory::refresh_one(sys, app)?.is_some());
        assert_eq!(fs::read(sys.local.join("Lake Tools").join("settings.ini"))?, b"[config]\nmode=2");
        let p = scan::plan(sys, std::slice::from_ref(app), &a, "entry", &job)?;
        assert_eq!(p.items.len(), 1);
        let removed = apply(sys, &db, &p, &[p.items[0].id.clone()], "isolate", &a, &job)?;
        assert!(removed[0].ok);
        assert!(sys.local.join("Lake Tools").is_dir());
        Ok(())
    }
}
