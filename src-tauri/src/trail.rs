//! Historical clues never grant removal rights. The current inventory, disk and
//! evidence have to pass the same checks at planning time and at execution.
use crate::{
    db::{Db, Event},
    inventory::{self, App},
    monitor::Trace,
    orphans,
    platform::*,
    scan,
    vault::Vault,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, path::Path};

#[derive(Clone, Serialize, Deserialize)]
pub struct Seen {
    pub app: App,
    pub time: i64,
    pub reason: String,
    pub volume: String,
}

pub fn volume(path: &str) -> String {
    let p = Path::new(path);
    if !local_path(p) {
        return String::new();
    }
    let Some(root) = p.ancestors().last() else { return String::new() };
    identity(root).map(|(id, _, _)| id).unwrap_or_default()
}
impl Seen {
    pub fn new(a: &App, reason: &str) -> Self {
        Self { app: a.clone(), time: now(), reason: reason.into(), volume: volume(&a.location) }
    }
}
pub fn report_scan(db: &Db, items: &[App]) -> Result<()> {
    for a in items.iter().take(1500) {
        let k = digest(&a.id);
        if db.get::<Seen>("trail_old", &k)?.is_none() {
            db.save("trail_old", &k, &Seen::new(a, "首次发现失效安装路径，卸载时间未知"))?;
        }
    }
    Ok(())
}
fn find(db: &Db, current: &[App], id: &str) -> Result<(App, bool)> {
    if let Some(a) = current.iter().find(|a| a.id == id) {
        return Ok((a.clone(), false));
    }
    let a = db.all::<App>("missing", 2000)?.into_iter().find(|a| a.id == id);
    if let Some(a) = a {
        return Ok((a, false));
    }
    let archived = db.get::<Seen>("trail_old", &digest(id))?.context("缺少历史线索，请重新扫描")?;
    Ok((archived.app, true))
}
pub fn list(db: &Db, current: &[App]) -> Result<Value> {
    let mut ids: HashSet<_> = current.iter().map(|a| a.id.clone()).collect();
    let ignored = db.all::<String>("trail_ignored", 4000)?;
    let mut archive = vec![];
    for entry in db.all::<Seen>("trail_old", 2000)? {
        if ids.insert(entry.app.id.clone()) {
            archive.push(entry.app)
        }
    }
    Ok(json!({"ignored":ignored,"archived":archive}))
}
pub fn toggle(db: &Db, current: &[App], id: &str, hide: bool) -> Result<()> {
    let _ = find(db, current, id)?;
    if hide { db.save("trail_ignored", &digest(id), &id) } else { db.erase("trail_ignored", &digest(id)) }
}
pub fn recheck(db: &Db, a: &App, all: &[App]) -> Result<()> {
    let name = scan::normalized(&a.name);
    ensure!(
        !all.iter().any(|b| b.stable() == a.stable()
            || (!name.is_empty() && scan::normalized(&b.name) == name)
            || !a.location.is_empty()
                && !b.location.is_empty()
                && (within(&b.location, &a.location) || within(&a.location, &b.location))),
        "软件可能已重装，或原位置有其他软件。旧记录仅供查看"
    );
    if !a.location.is_empty() {
        let dir = Path::new(&a.location);
        ensure!(local_path(dir), "原磁盘未连接或不受支持，保留现状");
        plain(dir).context("原位置不可读、为链接或已搬家，保留现状")?;
        let seen = db.get::<Seen>("trail_old", &digest(&a.id))?;
        if let Some(old) = seen.filter(|e| !e.volume.is_empty()) {
            ensure!(old.volume == volume(&a.location), "同一盘符指向不同的卷，保留原位置")
        }
        let _ = dir.try_exists().context("原位置不可读，不能推断文件已消失")?;
    }
    Ok(())
}
#[derive(Serialize)]
struct Line {
    time: i64,
    title: String,
    detail: String,
}
pub fn inspect(sys: &System, db: &Db, id: &str, selected: &[App], portable: &[App]) -> Result<Value> {
    let (a, archived) = find(db, selected, id)?;
    let mut all = inventory::desktop(sys)?;
    all.extend(inventory::store(sys)?);
    all.extend(portable.iter().filter(|b| b.kind == "portable").cloned());
    let orphan = a.kind == "orphan";
    let validation = if orphan {
        orphans::recheck(sys, &a, &all).and_then(|_| recheck(db, &a, &all))
    } else {
        recheck(db, &a, &all)
    };
    let location = if a.location.is_empty() {
        "未记录原位置"
    } else if !local_path(Path::new(&a.location)) {
        "磁盘未连接或路径无法核实"
    } else if plain(Path::new(&a.location)).is_err() {
        "目录不可访问或包含链接"
    } else {
        match Path::new(&a.location).try_exists() {
            Ok(true) => "位置仍存在",
            Ok(false) => "未找到原位置",
            Err(_) => "位置状态未知",
        }
    };
    let mut lines = vec![];
    let mut add = |time, title: &str, detail: String| lines.push(Line { time, title: title.into(), detail });
    let mut known = false;
    if let Some(seen) = db.get::<Seen>("trail_old", &digest(id))? {
        add(seen.time, &seen.reason, format!("{} · {}", seen.app.version, seen.app.location));
        known = true;
    }
    let mut confirmed = false;
    let mut lost = false;
    for event in db.all::<Event>("events", 5000)? {
        if event.target == a.id {
            if event.kind == "uninstall" && event.level == "ok" {
                confirmed = true
            }
            if event.kind == "removed" {
                lost = true
            }
            add(event.time, &event.title, event.detail)
        }
    }
    if !known && !lost && !confirmed {
        add(0, "旧记录", "开始记录之前的安装和卸载时间未知".into())
    }
    for rec in db.all::<Trace>("trace_headers", 200)? {
        if rec.apps.iter().any(|v| v.stable() == a.stable()) {
            add(
                rec.end,
                "安装跟踪",
                format!(
                    "{} · {} 段 · {} 条变化。同期事件需要独立核对",
                    rec.title,
                    rec.segments.len(),
                    rec.total
                ),
            )
        }
    }
    for rec in (Vault { sys, db }).records()? {
        if rec.info.app == a.name {
            add(
                rec.info.time,
                "恢复中心 · 同名线索",
                format!(
                    "{} · {} · 仅凭名称不能确认归属",
                    match rec.info.action.as_str() {
                        "copy" => "备份",
                        "isolate" => "隔离",
                        _ => "停用",
                    },
                    rec.info.source
                ),
            )
        }
    }
    let ignored = db.get::<String>("trail_ignored", &digest(id))?.is_some();
    let conclusion = if orphan {
        "失效路径 · 卸载时间未知"
    } else if confirmed {
        "曾确认卸载"
    } else if lost {
        "清单登记消失"
    } else {
        "缺少可核对的卸载时间"
    };
    let reason = if let Err(e) = &validation {
        format!("{e}")
    } else if archived {
        "之前的线索，需重新扫描后核对".into()
    } else if orphan {
        "存在独立的失效路径证据，可预演专属缓存。存档、配置和其他文件保留。".into()
    } else {
        "可重新预演。历史记录只说明过去的状态，当前仍在使用的内容受保护。".into()
    };
    lines.sort_by_key(|line| std::cmp::Reverse(line.time));
    Ok(
        json!({"app":a,"conclusion":conclusion,"location":location,"reason":reason,"current":now(),"lines":lines,"ignored":ignored,"eligible":!archived&&validation.is_ok()&&!a.protected()}),
    )
}
