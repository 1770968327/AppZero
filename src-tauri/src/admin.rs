//! Short-lived elevated worker. Its CLI accepts only a one-use ID and digest.
//! The worker does not start a WebView or run an arbitrary program. It rebuilds
//! approved actions from live Windows data, then prompts with exact targets.
use crate::{
    db::Db,
    execute::{self, Outcome},
    inventory::{self, App, Launch},
    platform::*,
    scan::{self, Item, Plan},
    startup,
    task::Job,
    vault::Vault,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, env, path::Path};
use windows::{
    Win32::{
        System::Restore::*,
        UI::{Shell::IsUserAnAdmin, WindowsAndMessaging::*},
    },
    core::PCWSTR,
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Claim {
    application: String,
    stamp: String,
    item: String,
    #[serde(default)]
    file: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub enum Operation {
    RestorePoint,
    Isolate { mode: String, claims: Vec<Claim> },
    Startup { category: String, ids: Vec<String>, action: String },
    CommonStartup { kind: String, name: String, path: String, stamp: String },
    Restore { ids: Vec<String> },
}
#[derive(Serialize, Deserialize)]
pub struct Ticket {
    id: String,
    created: i64,
    op: Operation,
}
#[derive(Serialize, Deserialize)]
struct Reply {
    result: Vec<Outcome>,
    error: String,
}
fn hex_id(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|v| v.is_ascii_hexdigit())
}
fn valid_time(created: i64) -> bool {
    now().abs_diff(created) < 180_000
}
fn signature<T: Serialize>(value: &T) -> Result<String> {
    Ok(digest(serde_json::to_vec(value)?))
}
fn item_stamp(i: &Item) -> String {
    digest(format!("{}\0{}\0{}", i.kind, key(&i.path), i.fingerprint))
}
fn scope(sys: &System, path: &str) -> bool {
    if path.to_ascii_uppercase().starts_with(r"HKLM\SOFTWARE\") {
        if crate::relations::valid_app_path(path) {
            return true;
        }
        let lower = key(path);
        let parts = lower.split('\\').collect::<Vec<_>>();
        if parts.len() < 3
            || path.contains(['\0', '\r', '\n', '/'])
            || parts.iter().any(|v| v.is_empty() || *v == "." || *v == "..")
        {
            return false;
        }
        let company = if parts[2] == "wow6432node" { parts.get(3).copied().unwrap_or("") } else { parts[2] };
        return inventory::UNINSTALL_ROOTS[..2]
            .iter()
            .any(|root| path.rsplit_once('\\').is_some_and(|(p, _)| p.eq_ignore_ascii_case(root)))
            || ![
                "",
                "classes",
                "microsoft",
                "windows",
                "policies",
                "clients",
                "registeredapplications",
                "wow6432node",
                "appzero",
                "odbc",
                "microsoft.net",
                "mozilla plugins",
                "intel",
                "nvidia corporation",
                "realtek",
            ]
            .contains(&company);
    }
    let p = Path::new(path);
    if sys.guarded(p) || plain(p).is_err() {
        return false;
    }
    if p.components().count() < 3 {
        return false;
    }
    let permitted = sys.programs.iter().chain(std::iter::once(&sys.shared)).any(|dir| within(p, dir));
    let protected = [
        "appdata",
        "system32",
        "syswow64",
        "microsoft",
        "windows defender",
        "windows nt",
        "microsoft shared",
        "common files",
        "startup",
        "windowsapps",
        "internet explorer",
        "microsoft office",
        "packages",
        "appzero",
        "drivers",
        "security",
        "users",
    ];
    permitted && !key(p).split('\\').any(|s| protected.contains(&s))
}

impl Ticket {
    pub fn new(op: Operation) -> Self {
        Self { id: uid(), created: now(), op }
    }
    pub fn issue(op: Operation, results: &mut [Outcome]) -> Option<(String, Self)> {
        if unsafe { IsUserAnAdmin().as_bool() } {
            return None;
        }
        let t = Self::new(op);
        let mut count = 0;
        for item in results.iter_mut().filter(|r| r.denied) {
            item.ticket = t.id.clone();
            count += 1
        }
        (count > 0).then(|| (t.id.clone(), t))
    }
    pub fn isolate(sys: &System, p: &Plan, rows: &mut [Outcome]) -> Option<(String, Self)> {
        if !matches!(p.mode.as_str(), "force" | "entry" | "remains" | "cache") {
            return None;
        }
        let denied = rows.iter().filter(|r| r.denied).map(|r| r.target.as_str()).collect::<HashSet<_>>();
        let mut claims = Vec::new();
        let mut permitted = HashSet::new();
        for i in p.items.iter().filter(|i| denied.contains(i.id.as_str())) {
            let a = p.apps.iter().find(|a| a.id == i.app_id)?;
            if !a.registry.starts_with("HKLM\\") || !scope(sys, &i.path) || !i.blocked.is_empty() {
                continue;
            }
            permitted.insert(i.id.clone());
            claims.push(Claim {
                application: a.id.clone(),
                stamp: a.fingerprint(),
                item: item_stamp(i),
                file: if i.registry { String::new() } else { i.path.clone() },
            });
        }
        if claims.is_empty() {
            return None;
        }
        let result = Self::issue(Operation::Isolate { mode: p.mode.clone(), claims }, rows);
        for item in rows.iter_mut().filter(|r| !permitted.contains(&r.target)) {
            item.ticket.clear()
        }
        result
    }
    fn authenticate(&self, id: &str, hash: &str) -> Result<()> {
        ensure!(
            self.id == id
                && hex_id(id, 32)
                && hex_id(hash, 64)
                && valid_time(self.created)
                && signature(self)? == hash,
            "授权内容已改变或过期"
        );
        Ok(())
    }
    pub fn submit(self, sys: &System, db: &Db) -> Result<Vec<Outcome>> {
        ensure!(!sys.is_lab() && valid_time(self.created), "测试环境不可授权，或授权已过期");
        if unsafe { IsUserAnAdmin().as_bool() } {
            return self.perform(sys, db);
        }
        let id = &self.id;
        let hash = signature(&self)?;
        db.save("pending_admin", id, &self)?;
        let result = (|| -> Result<Vec<Outcome>> {
            let launch =
                Launch { program: env::current_exe()?, args: format!("--approved-action {id} {hash}") };
            let h = inventory::start(&launch, Some("runas")).context("未获得 Windows 授权，没有重试")?;
            let code = inventory::wait(h)?;
            let reply = db
                .take::<Reply>("admin_reply", id)?
                .context("未收到授权操作结果。请使用同一 Windows 账户授权，并刷新清单。")?;
            ensure!(reply.error.is_empty(), "{}", reply.error);
            ensure!(code == 0, "授权进程提前结束，请刷新清单");
            Ok(reply.result)
        })();
        let _ = db.erase("pending_admin", id);
        result
    }
    fn perform(&self, sys: &System, db: &Db) -> Result<Vec<Outcome>> {
        let j = Job::default();
        ensure!(valid_time(self.created), "本次授权已过期");
        match &self.op {
            Operation::RestorePoint => {
                confirm(
                    "请求 Windows 创建系统还原点",
                    &["净空 · 软件操作前。Windows 可能复用已有还原点。".to_owned()],
                )?;
                let message = system_checkpoint()?;
                db.log("point", "已请求系统还原点", &message, "", "ok")?;
                Ok(vec![Outcome::new("Windows 系统保护", "point", Ok(message))])
            }
            Operation::Isolate { mode, claims } => {
                let (plan, selected, all) = resolve(sys, db, mode, claims)?;
                let targets = plan
                    .find(&selected, false)?
                    .iter()
                    .map(|i| format!("{}  ·  {}", i.app_name, i.path))
                    .collect::<Vec<_>>();
                confirm("隔离以下机器级项目", &targets)?;
                execute::apply(sys, db, &plan, &selected, "isolate", &all, &j)
            }
            Operation::CommonStartup { kind, name, path, stamp } => {
                let (owner, fresh) = startup::common_target(sys, path, kind)?;
                ensure!(&fresh == stamp, "启动程序或安装登记已变化");
                let launch = match kind.as_str() {
                    "run" => "所有用户登录时",
                    "once" => "下次符合条件的管理员登录时",
                    "folder" => "公共启动文件夹",
                    _ => anyhow::bail!("未知来源"),
                };
                confirm("新增所有用户范围的启动项", &[format!("{launch} · {owner} · {name}\n{path}")])?;
                startup::add_common(sys, db, name, path, kind, stamp)?;
                Ok(vec![Outcome::new(name, path, Ok("已添加公共启动项".to_owned()))])
            }
            Operation::Startup { category, ids, action } => {
                ensure!(
                    matches!(category.as_str(), "run" | "task")
                        && matches!(action.as_str(), "enable" | "disable" | "remove"),
                    "启动项授权类型无效"
                );
                let apps = inventory::desktop(sys)?;
                let rows = if category == "run" {
                    startup::items(sys, db, &apps)?
                } else {
                    startup::tasks(sys, &apps, &j)?
                };
                let mut targets = Vec::new();
                for id in ids {
                    let c = rows.iter().find(|r| r.id == *id).context("启动登记已变化")?;
                    ensure!(
                        c.blocked.is_empty()
                            && (c.category == "task"
                                || c.source.starts_with("HKLM\\")
                                || within(
                                    &c.source,
                                    sys.shared.join(r"Microsoft\Windows\Start Menu\Programs\Startup")
                                )),
                        "本项不提供管理员重试"
                    );
                    ensure!(
                        c.category != "task" || action != "remove" || c.publisher == "AppZero",
                        "不能删除其他计划任务"
                    );
                    targets.push(format!("{} · {}\n{}", c.name, c.source, c.command));
                }
                confirm(
                    match action.as_str() {
                        "enable" => "启用启动项",
                        "disable" => "禁用启动项",
                        _ => "移除启动项",
                    },
                    &targets,
                )?;
                startup::change(sys, db, &apps, category, ids, action, &j)
            }
            Operation::Restore { ids } => {
                let vault = Vault { sys, db };
                let mut targets = vec![];
                let mut records = vec![];
                for id in ids {
                    let r = vault.get(id)?;
                    let boot = r.info.kind == "startup"
                        && (r.value.is_some()
                            && r.info.source.starts_with("HKLM\\")
                            && startup::valid_source(&r.info.source)
                            || within(
                                &r.info.source,
                                sys.shared.join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
                            ));
                    ensure!(
                        r.info.status == "ready"
                            && r.info.action != "copy"
                            && (scope(sys, &r.info.source) || boot),
                        "只允许还原机器级隔离记录"
                    );
                    vault.verify(&r, &j)?;
                    targets.push(format!("{} · {}  {}", r.info.app, r.info.source, r.command));
                    records.push((id, signature(&r)?, r.info.source));
                }
                confirm("还原以下隔离记录，不覆盖已有内容", &targets)?;
                let mut out = vec![];
                for (id, seal, name) in records {
                    ensure!(signature(&vault.get(id)?)? == seal, "还原内容已改变");
                    out.push(Outcome::new(&name, id, vault.restore(id, false, &j)))
                }
                Ok(out)
            }
        }
    }
}

fn resolve(sys: &System, db: &Db, mode: &str, claims: &[Claim]) -> Result<(Plan, Vec<String>, Vec<App>)> {
    ensure!(
        matches!(mode, "entry" | "force" | "remains" | "cache") && !claims.is_empty() && claims.len() <= 2048,
        "不是允许的隔离计划"
    );
    let mut all = inventory::desktop(sys)?;
    all.extend(inventory::store(sys)?);
    let missing = if mode == "remains" { db.all::<App>("missing", 2000)? } else { vec![] };
    let pool = if mode == "remains" { &missing } else { &all };
    let mut selected = vec![];
    let mut seen = HashSet::new();
    for c in claims {
        let a = pool
            .iter()
            .find(|a| a.id == c.application && a.fingerprint() == c.stamp)
            .context("软件已更新或信息不一致，请重新预演")?;
        ensure!(
            !a.protected()
                && a.kind == "desktop"
                && inventory::UNINSTALL_ROOTS[..2]
                    .iter()
                    .any(|r| a.registry.rsplit_once('\\').is_some_and(|(p, _)| p == *r)),
            "只允许机器级软件登记"
        );
        if seen.insert(a.id.clone()) {
            selected.push(a.clone());
        }
    }
    let mut plan = scan::plan(sys, &selected, &all, mode, &Job::default())?;
    for c in claims {
        scan::resolve_child(sys, &mut plan, &all, &c.application, &c.file, &Job::default())?;
    }
    crate::mods::References::build(sys, db)?.protect(&mut plan);
    let mut ids = vec![];
    for c in claims {
        let item = plan
            .items
            .iter()
            .find(|i| i.app_id == c.application && item_stamp(i) == c.item)
            .context("内容已改变，请重新预演")?;
        ensure!(scope(sys, &item.path), "超出授权范围");
        ids.push(item.id.clone())
    }
    plan.find(&ids, false)?;
    Ok((plan, ids, all))
}

pub fn worker(id: &str, hash: &str) -> Result<()> {
    ensure!(hex_id(id, 32) && hex_id(hash, 64) && unsafe { IsUserAnAdmin().as_bool() }, "无效授权");
    let sys = System::production()?;
    ensure!(!sys.is_lab() && sys.data.join("appzero.sqlite3").is_file(), "当前用户没有授权请求");
    let db = Db::open(&sys)?;
    let ticket = db.take::<Ticket>("pending_admin", id)?.context("授权请求不存在或已处理")?;
    ticket.authenticate(id, hash)?;
    let reply = match ticket.perform(&sys, &db) {
        Ok(result) => Reply { result, error: String::new() },
        Err(e) => Reply { result: vec![], error: format!("{e:#}") },
    };
    db.save("admin_reply", id, &reply)
}

fn confirm(title: &str, targets: &[String]) -> Result<()> {
    ensure!(!targets.is_empty() && targets.len() <= 2048, "授权目标数量无效");
    for (n, items) in targets.chunks(5).enumerate() {
        let text = format!(
            "{}\n\n{}\n\n第 {} / {} 页。所有页面确认后才会执行。是否继续？",
            title,
            items.join("\n\n"),
            n + 1,
            targets.len().div_ceil(5)
        );
        ensure!(
            text.encode_utf16().count() < 4500
                && !text.contains(['\0', '\u{202e}', '\u{202d}', '\u{2066}', '\u{2067}', '\u{2068}']),
            "目标过长或包含方向控制字符，请手动核对"
        );
        let ok = unsafe {
            MessageBoxW(
                None,
                PCWSTR(wide(text).as_ptr()),
                PCWSTR(wide("AppZero · 请核对授权范围").as_ptr()),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND,
            )
        };
        ensure!(ok == IDYES, "已取消管理员操作");
    }
    Ok(())
}

fn system_checkpoint() -> Result<String> {
    let mut info = RESTOREPOINTINFOW {
        dwEventType: BEGIN_SYSTEM_CHANGE,
        dwRestorePtType: APPLICATION_UNINSTALL,
        ..Default::default()
    };
    let desc = wide("AppZero · 净空软件操作前");
    let mut buffer = [0u16; 256];
    buffer[..desc.len()].copy_from_slice(&desc);
    info.szDescription = buffer;
    let mut status = STATEMGRSTATUS::default();
    let ok = unsafe { SRSetRestorePointW(&info, &mut status) }.as_bool();
    let code = status.nStatus.0;
    ensure!(ok && code == 0, "Windows 未能创建还原点（{}）。请检查系统保护是否启用。", code);
    let seq = status.llSequenceNumber;
    info.dwEventType = END_SYSTEM_CHANGE;
    info.llSequenceNumber = seq;
    let ok = unsafe { SRSetRestorePointW(&info, &mut status) }.as_bool();
    let code = status.nStatus.0;
    ensure!(ok && code == 0, "Windows 尚未确认还原点，代码 {}", code);
    Ok(format!("Windows 已接受请求，还原点序号 {seq}。系统可能复用近期的还原点。"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn one_use_tickets_and_expiry() -> Result<()> {
        let f = Fixture::new()?;
        let db = Db::open(&f.sys)?;
        let mut t = Ticket::new(Operation::RestorePoint);
        let hash = signature(&t)?;
        t.authenticate(&t.id, &hash)?;
        assert!(t.authenticate(&t.id, &"0".repeat(64)).is_err());
        db.save("pending_admin", &t.id, &t)?;
        assert!(db.take::<Ticket>("pending_admin", &t.id)?.is_some());
        assert!(db.take::<Ticket>("pending_admin", &t.id)?.is_none());
        t.created -= 181000;
        assert!(t.authenticate(&t.id, &signature(&t)?).is_err());
        assert!(t.submit(&f.sys, &db).is_err());
        Ok(())
    }
    #[test]
    fn rederive_machine_selection_and_detect_change() -> Result<()> {
        let f = Fixture::new()?;
        let s = &f.sys;
        let db = Db::open(s)?;
        let path = format!(r"{}\Atlas", inventory::UNINSTALL_ROOTS[0]);
        let k = f.reg(&path)?;
        k.set_value("DisplayName", &"Atlas")?;
        let apps = inventory::desktop(s)?;
        let p = scan::plan(s, &apps, &apps, "entry", &Job::default())?;
        let claims = vec![Claim {
            application: apps[0].id.clone(),
            stamp: apps[0].fingerprint(),
            item: item_stamp(&p.items[0]),
            file: String::new(),
        }];
        resolve(s, &db, "entry", &claims)?;
        k.set_value("New", &"changed")?;
        assert!(resolve(s, &db, "entry", &claims).is_err());
        assert!(!scope(s, r"HKLM\Software\Classes"));
        assert!(!scope(s, r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run"));
        assert!(!scope(s, r"C:\Windows\System32"));
        Ok(())
    }
}
