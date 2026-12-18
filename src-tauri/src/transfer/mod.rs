//! Versioned offline data migration. Original paths are display metadata only.
//! Drop the old machine's database and the independent package is still usable.
mod catalog;
mod coverage;
pub(crate) mod format;
mod game;
mod journal;
pub(crate) mod personal;
mod report;
mod restore;
mod templates;
use crate::{
    db::Db,
    engine::Request,
    inventory::{self, App},
    platform::*,
    task::Job,
};
use age::secrecy::SecretString;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use zeroize::Zeroizing;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Software {
    #[serde(default)]
    omitted: usize,
    #[serde(default)]
    failures: Vec<String>,
    id: String,
    name: String,
    publisher: String,
    version: String,
    arch: String,
    kind: String,
    family: String,
    #[serde(default)]
    product: String,
    #[serde(skip)]
    origin: String,
}
impl Software {
    fn from_app(a: &App) -> Self {
        Self {
            id: uid(),
            omitted: 0,
            failures: vec![],
            product: coverage::identity_key(a),
            origin: a.id.clone(),
            name: a.name.clone(),
            publisher: a.publisher.clone(),
            version: a.version.clone(),
            arch: a.arch.clone(),
            kind: a.kind.clone(),
            family: a.family.clone(),
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: String,
    owner: String,
    kind: String,
    anchor: String,
    relative: String,
    source: String,
    size: u64,
    stamp: u64,
    hash: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    caution: String,
    #[serde(skip)]
    identity: String,
    #[serde(default)]
    users: Vec<String>,
}
impl Row {
    fn registry(&self) -> bool {
        self.kind == "登记偏好"
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Bundle {
    #[serde(default)]
    bindings: Vec<game::Binding>,
    version: u32,
    id: String,
    created: i64,
    apps: Vec<Software>,
    files: Vec<Row>,
    notes: Vec<String>,
    #[serde(default)]
    incomplete: bool,
    skipped: usize,
}
impl Bundle {
    fn new() -> Self {
        Self {
            bindings: vec![],
            version: 1,
            id: uid(),
            created: now(),
            apps: vec![],
            files: vec![],
            notes: vec![],
            incomplete: false,
            skipped: 0,
        }
    }
    fn skip(&mut self, note: String) {
        self.skipped += 1;
        if self.notes.len() < 500 {
            self.notes.push(note)
        }
    }
    fn size(&self) -> u64 {
        self.files.iter().fold(0u64, |x, f| x.saturating_add(f.size))
    }
    fn app(&self, id: &str) -> Result<&Software> {
        self.apps.iter().find(|a| a.id == id).context("缺少资料对应的软件")
    }
}
#[derive(Default)]
pub struct Desk {
    outgoing: Mutex<Option<Bundle>>,
    incoming: Mutex<Option<restore::Review>>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Receipt {
    id: String,
    path: String,
    time: i64,
    apps: usize,
    files: usize,
    bytes: u64,
    local: bool,
    skipped: usize,
    kind: String,
}
fn receipt(db: &Db, pack: &Bundle, file: &Path, local: bool, kind: &str) -> Result<Receipt> {
    let rec = Receipt {
        id: pack.id.clone(),
        path: text(file),
        time: now(),
        apps: pack.apps.len(),
        files: pack.files.len(),
        bytes: pack.size(),
        local,
        skipped: pack.skipped,
        kind: kind.into(),
    };
    db.save("migrations", &rec.id, &rec)?;
    let _ = db.log(
        "vault",
        kind,
        &format!("{} 款 · {} 个文件及设置 · {}", rec.apps, rec.files, rec.path),
        "",
        "ok",
    );
    Ok(rec)
}

struct Live {
    apps: Vec<App>,
    missing: Vec<&'static str>,
}
impl Live {
    fn scan(sys: &System, all: &[App]) -> Self {
        let mut state = Self { apps: Vec::new(), missing: Vec::new() };
        for (source, result) in [("桌面软件", inventory::desktop(sys)), ("商店应用", inventory::store(sys))]
        {
            match result {
                Ok(mut list) => state.apps.append(&mut list),
                Err(_) => state.missing.push(source),
            }
        }
        state.apps.extend(
            all.iter()
                .filter(|a| a.kind == "portable" && crate::discover::validate_portable(a).is_ok())
                .cloned(),
        );
        state
    }
    fn compare(
        &self,
        sys: &System,
        pack: Bundle,
        path: String,
        local: bool,
        maps: BTreeMap<String, String>,
        job: &Job,
    ) -> Result<restore::Review> {
        let warning = if pack.incomplete {
            "备份时原机软件清单不完整，无法确认全部使用者。本包可试还原或另存到独立目录。".to_owned()
        } else if !self.missing.is_empty() {
            format!(
                "本机暂时无法读取{}清单。可以试还原或按软件另存，恢复访问后请刷新匹配。",
                self.missing.join("、")
            )
        } else {
            String::new()
        };
        // An inventory failure must not strand the user with an unreadable package.
        // Do not infer exclusive ownership or allow a direct write during the gap.
        let apps = if warning.is_empty() { self.apps.as_slice() } else { &[] };
        let mut view = restore::inspect(sys, pack, path, local, apps, maps, job)?;
        if !warning.is_empty() {
            for m in &mut view.matches {
                if m.status == "等你安装" {
                    m.status = "清单待核对".into()
                }
            }
            for (r, t) in view.pack.files.iter().zip(view.targets.iter_mut()) {
                if view.maps.contains_key(&format!("file:{}", r.id))
                    || (!view.maps.contains_key("*") && !view.maps.contains_key(&r.owner))
                {
                    t.path.clear();
                    t.state = "protected".into();
                    t.note = warning.clone();
                }
            }
            view.warning = warning;
        }
        Ok(view)
    }
}
impl Desk {
    pub fn handle(&self, sys: &System, db: &Db, apps: &[App], mut r: Request, job: &Job) -> Result<Value> {
        let pass = Zeroizing::new(std::mem::take(&mut r.query));
        let path = Path::new(&r.path);
        match r.op.as_str() {
            "transferPersonal" => Ok(personal::list(sys)),
            "transferHistory" => Ok(json!(db.all::<Receipt>("migrations", 500)?)),
            "transferList" => {
                let live = Live::scan(sys, apps);
                let selected = r
                    .ids
                    .iter()
                    .map(|id| {
                        live.apps.iter().find(|a| &a.id == id).cloned().context("清单有变化，请刷新后再试")
                    })
                    .collect::<Result<Vec<_>>>()?;
                let mut pack = catalog::draft(sys, &selected, &r.paths, job)?;
                if !live.missing.is_empty() {
                    pack.incomplete = true;
                    pack.skip(format!(
                        "未能读取{}清单，无法复核所有共用者。本次仅能试还原或另存，请恢复访问后再备份。",
                        live.missing.join("、")
                    ));
                }
                coverage::annotate(sys, &mut pack, &live.apps, job)?;
                let view = json!(&pack);
                *self.outgoing.lock().unwrap() = Some(pack);
                Ok(view)
            }
            "transferSpace" | "transferWrite" => {
                let guard = self.outgoing.lock().unwrap();
                let draft = guard.as_ref().filter(|d| d.id == r.id).context("请重新检查要备份的资料")?;
                ensure!(
                    (0..=60 * 60 * 1000).contains(&now().saturating_sub(draft.created)),
                    "备份预演已超时"
                );
                let ids = r.ids.iter().collect::<HashSet<_>>();
                let mut pack = draft.clone();
                let owners = pack
                    .apps
                    .iter_mut()
                    .enumerate()
                    .map(|(idx, a)| (a.id.clone(), idx))
                    .collect::<BTreeMap<_, _>>();
                pack.files.retain(|f| {
                    if ids.contains(&f.id) {
                        true
                    } else {
                        if let Some(&idx) = owners.get(&f.owner) {
                            pack.apps[idx].omitted += 1
                        }
                        false
                    }
                });
                game::retain(&mut pack);
                ensure!(ids.len() == pack.files.len() && ids.len() == r.ids.len(), "无效的勾选项");
                ensure!(!pack.files.is_empty() || r.flag, "请确认只导出软件清单");
                pack.id = uid();
                pack.created = now();
                let local = match r.mode.as_str() {
                    "local" => true,
                    "portable" => false,
                    _ => bail!("请指定备份用途"),
                };
                let folder = if local { sys.data.join("Protection") } else { path.to_owned() };
                if !local {
                    catalog::permitted(sys, &folder)?
                }
                let check_path = if local { &sys.data } else { &folder };
                plain(check_path)?;
                ensure!(check_path.is_dir(), "保存位置无法读取，请重选");
                let disk = crate::volume::query(check_path)?;
                let binding =
                    digest(format!("{}|{}|{}", disk.key(), identity(check_path)?.0, key(check_path)));
                if r.op == "transferSpace" {
                    let same = crate::volume::query(&sys.windows).ok().and_then(|v| disk.same_disk(&v));
                    let plain_size = pack
                        .size()
                        .saturating_add(serde_json::to_vec(&pack)?.len() as u64)
                        .saturating_add(pack.files.len() as u64 * 64);
                    let needed = plain_size.saturating_add(plain_size / 1000).saturating_add(65536);
                    let error = disk.check(needed, needed).err().map(|e| e.to_string()).unwrap_or_default();
                    return Ok(
                        json!({"volume":disk,"estimated":needed,"same":same,"error":error,"binding":binding,"folder":folder}),
                    );
                }
                ensure!(r.extra == binding, "保存位置或磁盘身份变化，请重新选择并检查");
                let (saved, failed) = format::write(sys, &mut pack, &folder, &pass, local, job)?;
                let summary =
                    receipt(db, &pack, &saved, local, if local { "同机重装保护" } else { "独立迁移包" })?;
                Ok(json!({"receipt":summary,"failed":failed,"notes":pack.notes}))
            }
            "transferOpen" => {
                plain(path)?;
                if !within(path, sys.data.join("Protection")) {
                    catalog::permitted(sys, path)?
                }
                job.report("解密清单并核对文件", &r.path, 0, 0);
                let (pack, local) = format::verify(&mut format::locked(path)?, &pass, job)?;
                let live = Live::scan(sys, apps);
                let mut view = live.compare(sys, pack, r.path.clone(), local, BTreeMap::new(), job)?;
                journal::protect(db, &mut view)?;
                let value = json!(&view);
                let _ = receipt(db, &view.pack, path, local, "已验证迁移资料");
                *self.incoming.lock().unwrap() = Some(view);
                Ok(value)
            }
            "transferReport" | "transferGame" | "transferGameCopy" | "transferProgress" | "transferUndo"
            | "transferMap" | "transferRestore" => {
                let mut lock = self.incoming.lock().unwrap();
                let review = lock.as_ref().filter(|v| v.id == r.id).context("请重新打开迁移包")?;
                if r.op == "transferReport" {
                    return Ok(json!(report::write(sys, db, review, path, job)?));
                }
                if matches!(r.op.as_str(), "transferGame" | "transferGameCopy") {
                    return game::invoke(sys, review, &r, job);
                }
                if matches!(r.op.as_str(), "transferProgress" | "transferUndo") {
                    return journal::invoke(sys, db, &review.pack, &r, job);
                }
                let live = Live::scan(sys, apps);
                if r.op == "transferRestore" {
                    ensure!(
                        (0..=30 * 60 * 1000).contains(&now().saturating_sub(review.created)),
                        "差异清单已过期，请刷新匹配"
                    );
                    return Ok(json!(restore::run(sys, db, review, &live, &r, &pass, job)?));
                }
                let mut maps = review.maps.clone();
                if !r.name.is_empty() {
                    if r.name == "trial" {
                        catalog::permitted(sys, path)?;
                        ensure!(path.is_dir(), "请选择试还原位置");
                        let key = uid();
                        ensure!(
                            !path.join(format!("AppZero-试还原-{key}")).try_exists()?,
                            "试还原位置已占用"
                        );
                        maps.clear();
                        maps.insert("trial".into(), key);
                        maps.insert("*".into(), r.path.clone());
                    } else {
                        if let Some(row) = r.name.strip_prefix("file:") {
                            ensure!(
                                review.pack.files.iter().any(|f| f.id == row && restore::direct(f)),
                                "不支持单独映射此文件"
                            );
                        } else {
                            ensure!(
                                r.name == "*" || review.pack.apps.iter().any(|a| a.id == r.name),
                                "无效的软件选择"
                            );
                            if r.name == "*" {
                                maps.clear()
                            } else {
                                for f in review.pack.files.iter().filter(|f| f.owner == r.name) {
                                    maps.remove(&format!("file:{}", f.id));
                                }
                            }
                        }
                        ensure!(!maps.contains_key("trial"), "请先退出试还原，再单独指定位置");
                        if r.path.is_empty() {
                            maps.remove(&r.name);
                        } else {
                            catalog::permitted(sys, path)?;
                            maps.insert(r.name, r.path.clone());
                        }
                    }
                }
                let mut next =
                    live.compare(sys, review.pack.clone(), review.path.clone(), review.local, maps, job)?;
                journal::protect(db, &mut next)?;
                let value = json!(&next);
                *lock = Some(next);
                Ok(value)
            }
            "transferClear" => {
                *self.incoming.lock().unwrap() = None;
                *self.outgoing.lock().unwrap() = None;
                Ok(Value::Null)
            }
            _ => bail!("不支持的迁移任务"),
        }
    }
}

#[cfg(test)]
mod tests;
