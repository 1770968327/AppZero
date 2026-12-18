//! Reversible relocation of independently verified, local NTFS application roots.
//! One record per application. A copy alone never counts as space released.
mod metadata;
mod switch;
use crate::{
    db::Db,
    engine::Request,
    inventory::{self, App},
    platform::*,
    scan,
    task::Job,
    volume,
};
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use walkdir::WalkDir;
const MAX: usize = 120000;
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Leaf {
    rel: String,
    id: String,
    dir: bool,
    hash: String,
    rights: String,
    created: u64,
    changed: u64,
    flags: u32,
    size: u64,
    used: u64,
}
struct Tree {
    items: Vec<Leaf>,
    tag: String,
    content: String,
    size: u64,
    used: u64,
}
fn relative(rel: &str) -> bool {
    rel.is_empty()
        || (!rel.starts_with(['\\', '/'])
            && !rel.contains([':', '/'])
            && rel.split('\\').all(|n| !n.is_empty() && n != ".." && n != "." && !n.ends_with([' ', '.'])))
}
fn tree(root: &Path, job: &Job) -> Result<Tree> {
    plain(root)?;
    ensure!(root.is_dir(), "原程序目录不可用");
    let mut items = vec![];
    let mut size = 0u64;
    let mut used = 0u64;
    for node in WalkDir::new(root).follow_root_links(false).follow_links(false).sort_by_file_name() {
        job.check()?;
        let e = node?;
        ensure!(items.len() < MAX && e.depth() <= 96, "应用规模超出可核验范围，请使用官方搬家");
        if items.len() % 40 == 0 {
            job.report("校验文件内容与权限", text(e.path()), items.len() as u64, 0)
        }
        let file = metadata::leaf(root, e.path(), job)?;
        size = size.checked_add(file.size).context("容量异常")?;
        used = used.checked_add(file.used).context("占用大小异常")?;
        items.push(file)
    }
    let tag = digest(serde_json::to_vec(&items)?);
    let content = digest(serde_json::to_vec(
        &items
            .iter()
            .map(|i| (&i.rel, i.dir, &i.hash, &i.rights, i.created, i.changed, i.flags, i.size))
            .collect::<Vec<_>>(),
    )?);
    Ok(Tree { items, tag, content, size, used })
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Move {
    id: String,
    app_id: String,
    name: String,
    version: String,
    method: String,
    reason: String,
    from: String,
    to: String,
    backup: String,
    stage: String,
    time: i64,
    size: u64,
    used: u64,
    files: usize,
    freed: u64,
    free_change: Option<i64>,
    link: String,
    fingerprint: String,
    source_volume: String,
    target_volume: String,
    parent_id: String,
    old_parent: String,
    source_id: String,
    target_id: String,
    source_tag: String,
    target_tag: String,
    content: String,
    exe: String,
    tried: bool,
    shortcuts: Vec<String>,
    recovery: String,
    recovery_id: String,
    temporary: String,
    detail: String,
}
impl Move {
    fn src(&self) -> &Path {
        Path::new(&self.from)
    }
    fn dst(&self) -> &Path {
        Path::new(&self.to)
    }
    fn keep(&self) -> &Path {
        Path::new(&self.backup)
    }
    fn save(&mut self, db: &Db, stage: &str) -> Result<()> {
        self.time = now();
        self.stage = stage.into();
        db.save("relocations", &self.id, self)?;
        let _ = db.log(
            "relocate",
            &format!("软件换盘 · {}", self.name),
            &format!("{} → {} · {}", self.from, self.to, stage_name(stage)),
            &self.app_id,
            "info",
        );
        Ok(())
    }
    fn ready(&self) -> bool {
        matches!(self.method.as_str(), "portable" | "junction")
    }
    fn require_space(&self, t: &Tree, reverse: bool) -> Result<()> {
        let v = volume::query(if reverse { self.src() } else { self.dst() })?;
        let required = t.size.saturating_add(8192 * t.items.len() as u64).saturating_add(1024 * 1024);
        v.check(required, 0)
    }
    fn check_volumes(&self) -> Result<()> {
        let src = self.src().parent().context("原路径无上级目录")?;
        let dest = self.dst().parent().context("新路径无上级目录")?;
        plain(src)?;
        plain(dest)?;
        ensure!(
            volume::query(src)?.key() == self.source_volume
                && volume::query(dest)?.key() == self.target_volume,
            "磁盘身份发生变化或原磁盘未连接，停止操作"
        );
        ensure!(
            identity(src)?.0 == self.old_parent && identity(dest)?.0 == self.parent_id,
            "上级目录已变化，停止操作"
        );
        Ok(())
    }
}
fn stage_name(s: &str) -> &'static str {
    match s {
        "copying" => "复制中",
        "staged" => "副本已验证",
        "switching" => "等待核对切换",
        "saved" => "已保留源副本",
        "active" => "已切换，保留原件",
        "releasing" => "正在核对旧副本",
        "released" => "已释放旧副本",
        "preparing" => "准备搬回",
        "returning" => "等待完成搬回",
        "finished" => "已结束管理",
        "returned" => "已搬回，保留目标副本",
        "cancelled" => "已取消切换",
        "verified" => "平台位置已更新",
        "tested" => "已试用",
        "error" => "需要复查",
        _ => "待处理",
    }
}
fn portable_clear(a: &App, source: &Path) -> Result<()> {
    crate::discover::validate_portable(a)?;
    let mut exes = vec![];
    for f in fs::read_dir(source)? {
        let entry = f?;
        if entry.path().extension().is_some_and(|s| s.eq_ignore_ascii_case("exe")) {
            exes.push(entry.path())
        }
    }
    ensure!(exes.len() == 1 && key(&exes[0]) == key(&a.icon), "多入口或缺少可核实的主程序，建议手动处理");
    let exe = scan::normalized(&text(exes[0].file_stem().unwrap_or_default()));
    let folder = scan::normalized(&text(source.file_name().unwrap_or_default()));
    ensure!(exe.len() >= 3 && folder.contains(&exe), "无法确认为该绿色软件独占的目录");
    Ok(())
}
fn shared(
    sys: &System,
    db: &Db,
    a: &App,
    all: &[App],
    source: &Path,
    job: &Job,
    skip_active: bool,
) -> Result<Vec<String>> {
    if let Some(reason) = scan::path_dependency(a, source, all) {
        bail!("{reason}")
    }
    let refs = crate::evidence::Index::build(sys, db, all, job, true)?;
    ensure!(refs.warnings.is_empty(), "部分后台或 MOD 引用无法读取，暂不切换");
    if let Some(link) = refs.links(&text(source), &a.id).first() {
        bail!("仍有{}引用 · {}", link.relation, link.name)
    }
    let mut checking = a.clone();
    checking.location = text(source);
    if let Some(hit) =
        crate::relations::inspect(sys, std::slice::from_ref(&checking), all, true, job)?.first()
    {
        bail!("存在后台服务、驱动或注册组件引用 · {}", hit.root)
    }
    if !skip_active
        && !sys.is_lab()
        && let Some(name) = crate::running::busy_under(source)?
    {
        bail!("请先正常退出 {name}，再重新检查")
    }
    let mut links = vec![];
    let mut n = 0;
    for parent in sys.desktops().into_iter().chain(sys.menus()) {
        if !parent.is_dir() || plain(&parent).is_err() {
            continue;
        }
        for e in WalkDir::new(parent).follow_links(false).max_depth(8) {
            job.check()?;
            n += 1;
            ensure!(n < 20000, "快捷方式过多，无法完成核对");
            let Ok(e) = e else { continue };
            let path = e.path();
            if e.file_type().is_file()
                && path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
                && let Ok((exe, _)) = shortcut(path)
                && within(&exe, source)
            {
                links.push(text(path))
            }
        }
    }
    Ok(links)
}
fn target_safe(sys: &System, target: &Path) -> bool {
    #[cfg(test)]
    if sys.is_lab() {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
        if let Ok(rel) = target.strip_prefix(&base)
            && let Some(r) = rel.components().next()
        {
            let name = text(r.as_os_str());
            if name
                .strip_prefix("AppZeroLab-")
                .is_some_and(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return true;
            }
        }
    }
    !sys.guarded(target)
}
fn fixed(path: &Path) -> bool {
    disks().iter().any(|d| !d.external && within(path, &d.root))
}
fn qualify(
    sys: &System,
    db: &Db,
    a: &App,
    all: &[App],
    base: &Path,
    job: &Job,
    rec: &mut Move,
) -> Result<()> {
    ensure!(!a.protected() && !a.location.is_empty(), "受保护或缺少独立安装位置");
    let source = Path::new(&a.location);
    plain(source)?;
    plain(base)?;
    ensure!(
        !sys.guarded(source) && source.components().count() >= 3 && source.is_dir(),
        "不支持系统、公共、用户主目录或不存在的目录"
    );
    ensure!(
        !sys.programs.iter().any(|p| within(source, p)) || sys.is_lab(),
        "受系统权限管理，请选择官方移动或手动重装"
    );
    ensure!(base.is_dir(), "请选择已存在的本地目录");
    let dest = base.join(source.file_name().context("安装位置无效")?);
    rec.to = text(&dest);
    ensure!(
        target_safe(sys, &dest)
            && !sys.programs.iter().any(|p| within(&dest, p))
            && dest.components().count() >= 3,
        "目标位于受保护位置"
    );
    ensure!(!within(&dest, source) && !within(source, &dest), "源和目标重叠");
    plain(&dest)?;
    ensure!(!dest.try_exists()?, "目标已存在，请另选目录，不合并已有文件");
    let x = volume::query(source)?;
    let y = volume::query(base)?;
    ensure!(
        !one_drive(source, base)
            && !x.guid.is_empty()
            && !y.guid.is_empty()
            && x.guid != y.guid
            && x.serial != y.serial,
        "请选择不同的本地卷，不能同卷搬家"
    );
    ensure!(
        x.fs == "NTFS" && y.fs == "NTFS" && fixed(source) && fixed(base),
        "仅支持本机固定 NTFS 磁盘之间搬家"
    );
    if let Some(reason) = scan::path_dependency(a, &dest, all) {
        bail!("目标位置已有引用 · {reason}")
    }
    ensure!(!a.msi, "Windows Installer 管理的安装位置请用官方方式更改");
    if a.kind == "portable" {
        portable_clear(a, source)?
    } else {
        ensure!(
            matches!(a.kind.as_str(), "desktop") && !a.invalid && !a.publisher.is_empty(),
            "缺少稳定的软件登记，建议手动重装"
        );
        let command = inventory::split_program(&a.command).context("无法核实卸载入口")?.0;
        ensure!(within(&command, source) && Path::new(&command).is_file(), "卸载入口不在专属安装目录内");
        let leaf = scan::normalized(&text(source.file_name().unwrap_or_default()));
        ensure!(
            scan::aliases(a).iter().any(|n| scan::normalized(n) == leaf),
            "登记和目录名称不一致，请用官方方式"
        );
    }
    rec.shortcuts = shared(sys, db, a, all, source, job, false)?;
    let snapshot = tree(source, job)?;
    ensure!(snapshot.items.iter().any(|n| !n.dir), "程序目录没有文件");
    for i in &snapshot.items {
        let n = i.rel.to_lowercase();
        ensure!(
            !n.ends_with(".sys")
                && !n.ends_with(".msi")
                && !n.contains("anticheat")
                && !n.contains("anti-cheat"),
            "含驱动、反作弊或安装组件，建议手动重装"
        );
        ensure!(
            !Path::new(&n).ancestors().any(crate::tree::private_name),
            "目录内有个人资料、存档或插件。请先备份并使用官方方式移动"
        );
    }
    rec.require_space(&snapshot, false)?;
    rec.source_tag = snapshot.tag;
    rec.content = snapshot.content;
    rec.source_id = identity(source)?.0;
    rec.size = snapshot.size;
    rec.used = snapshot.used;
    rec.files = snapshot.items.iter().filter(|i| !i.dir).count();
    rec.target_volume = y.key();
    rec.source_volume = x.key();
    let parent = source.parent().context("无父目录")?;
    rec.parent_id = identity(base)?.0;
    rec.old_parent = identity(parent)?.0;
    rec.backup = text(parent.join(format!(".AppZero-旧副本-{}", rec.id)));
    rec.method =
        if a.kind == "portable" && rec.shortcuts.is_empty() { "portable" } else { "junction" }.into();
    rec.reason = if rec.method == "portable" {
        "独立绿色程序。先复制验证，试用新位置后再释放原件。"
    } else {
        "旧路径将指向新位置。两侧编辑、删除会作用于同一份文件，目标盘需保持连接。"
    }
    .into();
    Ok(())
}

fn pending(r: &Move) -> bool {
    matches!(
        r.stage.as_str(),
        "copying"
            | "staged"
            | "switching"
            | "saved"
            | "active"
            | "tested"
            | "releasing"
            | "released"
            | "preparing"
            | "returning"
    )
}
fn overlaps(r: &Move, path: &str) -> bool {
    !path.is_empty()
        && [&r.from, &r.to, &r.backup, &r.temporary, &r.recovery]
            .iter()
            .any(|root| !root.is_empty() && (within(path, root) || within(root, path)))
}
pub fn unlocked(db: &Db, apps: &[App], paths: &[&str]) -> Result<()> {
    for rec in db.all::<Move>("relocations", 100_000)?.iter().filter(|r| pending(r)) {
        if apps.iter().any(|a| a.id == rec.app_id || overlaps(rec, &a.location))
            || paths.iter().any(|p| overlaps(rec, p))
        {
            bail!("{} 正在使用换盘路径，请先在「搬家与备份 → 换盘记录」检查或搬回", rec.name)
        }
    }
    Ok(())
}
fn current(sys: &System, all: &[App]) -> Result<Vec<App>> {
    let mut items = inventory::desktop(sys)?;
    items.extend(inventory::store(sys)?);
    items.extend(
        all.iter().filter(|a| a.kind == "portable" && crate::discover::validate_portable(a).is_ok()).cloned(),
    );
    Ok(items)
}
fn preview(sys: &System, db: &Db, a: &App, all: &[App], base: &Path, job: &Job) -> Move {
    let mut r = Move {
        id: uid(),
        app_id: a.id.clone(),
        name: a.name.clone(),
        version: a.version.clone(),
        fingerprint: a.fingerprint(),
        from: a.location.clone(),
        exe: a.icon.clone(),
        stage: "plan".into(),
        ..Default::default()
    };
    let source = key(&a.location);
    let steam =
        source.contains(r"\steamapps\common\") || a.registry.to_ascii_lowercase().contains(r"\steam app ");
    let launcher = steam || source.contains(r"\epic games\") || source.contains(r"\xboxgames\");
    if a.protected() {
        r.method = "skip".into();
        r.reason = "受保护组件，保留原样。".into()
    } else if let Err(e) = unlocked(db, std::slice::from_ref(a), &[]) {
        r.method = "skip".into();
        r.reason = e.to_string()
    } else if a.kind == "store" || launcher {
        r.method = if launcher { "launcher" } else { "official" }.into();
        r.reason = if steam {
            "请在 Steam → 设置 → 存储空间中移动。外部 MOD 和存档请另行备份。"
        } else if launcher {
            "请使用游戏平台的移动或管理安装功能。平台外资料请另行备份。"
        } else {
            "请在 Windows 已安装的应用中查看是否提供移动，完成后回来核对位置。"
        }
        .into();
    } else if let Err(e) = qualify(sys, db, a, all, base, job, &mut r) {
        let message = e.to_string();
        r.method =
            if !a.location.is_empty() && scan::path_dependency(a, Path::new(&a.location), all).is_some() {
                "skip"
            } else if ["同卷", "目标已存在", "另选目录", "退出", "空间不足", "目标位于", "新位置", "本地卷"]
                .iter()
                .any(|s| message.contains(s))
            {
                "retry"
            } else {
                "manual"
            }
            .into();
        r.reason = format!("{e:#}")
    }
    r
}
#[derive(Serialize)]
struct Queue {
    id: String,
    created: i64,
    rows: Vec<Move>,
}
#[derive(Default)]
pub struct Desk(Mutex<Option<Queue>>);
impl Desk {
    pub fn handle(&self, sys: &System, db: &Db, catalog: &[App], req: &Request, job: &Job) -> Result<Value> {
        match req.op.as_str() {
            "movePlan" => {
                let base = Path::new(&req.path);
                plain(base)?;
                ensure!(base.is_dir() && (!sys.is_lab() || target_safe(sys, base)), "请选择有效的本地目录");
                ensure!(!req.ids.is_empty() && req.ids.len() <= 200, "一次请选择 1 至 200 款软件");
                let all = current(sys, catalog)?;
                let mut rows = vec![];
                let mut ids = HashSet::new();
                let mut targets = HashSet::new();
                for id in &req.ids {
                    job.check()?;
                    ensure!(ids.insert(id), "软件清单重复");
                    let a = all.iter().find(|a| a.id == *id).context("软件清单已变化，请刷新")?;
                    let mut rec = preview(sys, db, a, &all, base, job);
                    if rec.ready() && !targets.insert(key(&rec.to)) {
                        rec.method = "skip".into();
                        rec.reason = "与本批次其他项目目标重名，另选目录后重试".into()
                    }
                    rows.push(rec);
                }
                job.check()?;
                let q = Queue { id: uid(), created: now(), rows };
                let result = json!(q);
                self.0.lock().unwrap().replace(q);
                Ok(result)
            }
            "moveOfficial" => {
                let guard = self.0.lock().unwrap();
                let row = guard
                    .as_ref()
                    .filter(|p| p.id == req.id)
                    .and_then(|p| p.rows.iter().find(|r| r.id == req.extra))
                    .context("请重新评估")?;
                ensure!(matches!(row.method.as_str(), "official" | "launcher"), "只核对官方移动项目");
                let all = current(sys, catalog)?;
                let app = all
                    .iter()
                    .find(|a| {
                        a.id == row.app_id
                            || (!a.family.is_empty()
                                && catalog.iter().any(|c| c.id == row.app_id && c.family == a.family))
                    })
                    .context("无法找到软件的新登记")?;
                ensure!(
                    !row.from.is_empty()
                        && !app.location.is_empty()
                        && app.name == row.name
                        && !one_drive(row.src(), Path::new(&app.location))
                        && Path::new(&app.location).is_dir(),
                    "还未检测到其他盘上的登记，等待平台完成或刷新重试"
                );
                let mut result = row.clone();
                result.to = app.location.clone();
                result.detail = "仅核对登记和新位置，数据完整性请在平台内检查。".into();
                result.save(db, "verified")?;
                Ok(json!(result))
            }
            "moveRun" => {
                let mut guard = self.0.lock().unwrap();
                let plan = guard
                    .as_ref()
                    .filter(|p| p.id == req.id && (0..=1800000).contains(&(now() - p.created)))
                    .context("换盘预演已过期")?;
                let selected: HashSet<_> = req.ids.iter().collect();
                ensure!(
                    !selected.is_empty()
                        && selected.len() == req.ids.len()
                        && selected.iter().all(|id| plan
                            .rows
                            .iter()
                            .any(|r| r.id == **id && r.ready() && (r.method != "junction" || req.flag))),
                    "请选择可换盘的软件并确认联接风险"
                );
                let plan = guard.take().unwrap();
                drop(guard);
                let mut result = vec![];
                for mut r in plan.rows.into_iter().filter(|r| selected.contains(&r.id)) {
                    let out = (|| -> Result<()> {
                        job.check()?;
                        let all = current(sys, catalog)?;
                        let a = all.iter().find(|a| a.id == r.app_id).context("原软件已不可用")?;
                        unlocked(db, std::slice::from_ref(a), &[&r.to])?;
                        switch::migrate(sys, db, &mut r, a, &all, job)
                    })();
                    if let Err(e) = out {
                        r.detail = format!("{e:#}");
                        if r.stage == "plan" {
                            r.stage = "error".into()
                        }
                        db.save("relocations", &r.id, &r)?;
                    }
                    result.push(r)
                }
                Ok(json!(result))
            }
            "moveHistory" => Ok(json!(db.all::<Move>("relocations", 10000)?)),
            "moveCheck" | "moveRepair" | "moveTested" | "moveReturn" | "moveRelease" | "moveFinish" => {
                let mut r = db.get::<Move>("relocations", &req.id)?.context("未找到换盘记录")?;
                ensure!(req.op == "moveCheck" || req.flag, "请确认操作及风险");
                ensure!(pending(&r), "任务已结束");
                r.detail.clear();
                let out = (|| -> Result<()> {
                    match req.op.as_str() {
                        "moveTested" => {
                            ensure!(r.stage == "active", "需要先完成切换");
                            switch::validate_active(&r)?;
                            r.tried = true;
                            r.save(db, "tested")?
                        }
                        "moveRelease" => switch::release(sys, db, &mut r, &current(sys, catalog)?, job)?,
                        "moveFinish" => {
                            ensure!(
                                r.method == "portable" && r.stage == "released",
                                "只有已释放旧副本的绿色软件可以独立管理"
                            );
                            switch::validate_active(&r)?;
                            ensure!(fs::symlink_metadata(r.src()).is_err(), "旧位置已被占用，请先核对");
                            r.save(db, "finished")?
                        }
                        "moveReturn" => switch::return_home(sys, db, &mut r, job)?,
                        _ => r.detail = switch::check(db, &mut r, job, req.op == "moveRepair")?,
                    }
                    Ok(())
                })();
                if let Err(e) = out {
                    r.detail = format!("{e:#}");
                    db.save("relocations", &r.id, &r)?;
                    return Err(e);
                }
                db.save("relocations", &r.id, &r)?;
                Ok(json!(r))
            }
            _ => bail!("未知换盘请求"),
        }
    }
}
#[cfg(test)]
mod tests;
