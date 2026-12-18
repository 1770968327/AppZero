use super::*;
use crate::{execute::Outcome, locations, registry};
use std::{
    collections::HashMap,
    io::Seek,
    time::{Duration, UNIX_EPOCH},
};

#[derive(Clone, Serialize, PartialEq, Eq)]
pub struct Target {
    direct: bool,
    newer: bool,
    prior_size: u64,
    prior_stamp: u64,
    prior_hash: String,
    pub(super) id: String,
    pub(super) path: String,
    pub(super) state: String,
    pub(super) note: String,
    #[serde(skip)]
    old: String,
    #[serde(skip)]
    parent: Option<(PathBuf, String)>,
}
#[derive(Clone, Serialize)]
pub struct Match {
    owner: String,
    name: String,
    installed: String,
    pub(super) status: String,
    directory: String,
}
#[derive(Serialize)]
pub struct Review {
    pub warning: String,
    pub id: String,
    pub created: i64,
    pub path: String,
    pub local: bool,
    pub pack: Bundle,
    pub matches: Vec<Match>,
    pub targets: Vec<Target>,
    pub maps: BTreeMap<String, String>,
}
fn safe_name(s: &str) -> String {
    let mut out: String =
        s.chars().filter(|ch| ch.is_alphanumeric() || "-_ ".contains(*ch)).take(48).collect();
    if out.trim().is_empty() {
        out = "资料".to_string()
    }
    out.trim().to_string()
}
fn match_app<'a>(a: &Software, apps: &'a [App]) -> Vec<&'a App> {
    apps.iter()
        .filter(|b| {
            !b.protected()
                && b.kind == a.kind
                && if a.kind == "store" {
                    !a.family.is_empty() && b.family == a.family
                } else {
                    !a.name.is_empty()
                        && a.name.to_lowercase() == b.name.to_lowercase()
                        && a.publisher.to_lowercase() == b.publisher.to_lowercase()
                        && (a.arch.is_empty() || b.arch.is_empty() || a.arch == b.arch)
                }
        })
        .collect()
}
fn anchor_id(p: &Path) -> Result<(PathBuf, String)> {
    for parent in p.ancestors().skip(1) {
        if parent.try_exists()? {
            ensure!(parent.is_dir(), "上级位置不是文件夹");
            return Ok((parent.to_owned(), identity(parent)?.0));
        }
    }
    bail!("目标磁盘未连接")
}
fn confirm_parent(p: &Path, key: &Option<(PathBuf, String)>) -> Result<()> {
    let (dir, stamp) = key.as_ref().context("无磁盘身份信息")?;
    plain(p)?;
    ensure!(within(p, dir) && identity(dir)?.0 == *stamp, "目标盘或上级目录已改变，请重新核对");
    Ok(())
}
fn existing(sys: &System, target: &mut Target, f: &Row, job: &Job) -> Result<()> {
    if f.registry() && target.path.starts_with("HKCU\\") {
        match sys.reg(&target.path, winreg::enums::KEY_READ) {
            Ok(_) => {
                if catalog::registry_bytes(sys, &target.path).is_ok_and(|b| digest(b) == f.hash) {
                    target.state = "same".into();
                    target.note = "内容相同".into()
                } else {
                    target.state = "protected".into();
                    target.note = "已有登记，保留新版本。可将旧值另存成 JSON".into()
                }
            }
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound) => {}
            Err(e) => return Err(e),
        }
        return Ok(());
    }
    let p = Path::new(&target.path);
    catalog::permitted(sys, p)?;
    ensure!(
        !key(p).split('\\').any(|c| c.starts_with("onedrive - ") || c == "onedrive"),
        "云盘资料请另存后由本人合并"
    );
    target.parent = Some(anchor_id(p)?);
    if p.try_exists()? {
        let (id, original_size, mtime) = catalog::stamp(p)?;
        let hash = format::hash(p, job)?;
        target.prior_stamp = mtime;
        target.prior_size = original_size;
        target.prior_hash = hash.clone();
        target.old = format!("{id}-{mtime}-{hash}");
        if hash == f.hash {
            target.state = "same".into();
            target.note = "内容相同，无须写入".into()
        } else {
            target.state = "conflict".into();
            target.newer = mtime > f.stamp || f.stamp == 0;
            target.note = if target.newer {
                "现有文件更新，默认保留"
            } else {
                "现有文件内容不同，默认保留"
            }
            .into()
        }
    }
    Ok(())
}
pub fn direct(row: &Row) -> bool {
    let ext = Path::new(&row.relative).extension().and_then(|v| v.to_str()).unwrap_or("").to_lowercase();
    matches!(row.kind.as_str(), "游戏存档" | "个人资料")
        && matches!(
            ext.as_str(),
            "sl2"
                | "co2"
                | "ess"
                | "save"
                | "sav"
                | "es3"
                | "fos"
                | "txt"
                | "md"
                | "jpg"
                | "jpeg"
                | "png"
                | "webp"
                | "bmp"
                | "pdf"
                | "docx"
                | "xlsx"
                | "pptx"
                | "csv"
                | "mp4"
                | "mov"
                | "mp3"
                | "ogg"
                | "wav"
                | "flac"
                | "psd"
                | "kra"
        )
}
pub fn inspect(
    sys: &System,
    pack: Bundle,
    source: String,
    local: bool,
    apps: &[App],
    maps: BTreeMap<String, String>,
    job: &Job,
) -> Result<Review> {
    let places = locations::discover(sys, apps, job)?;
    let claims = coverage::Index::build(sys, apps, &places, job)?;
    let mut defaults = HashMap::new();
    let mut matched = HashMap::new();
    let mut registry_targets = HashMap::new();
    let mut mapped = HashMap::new();
    let mut matches = vec![];
    for (idx, a) in pack.apps.iter().enumerate() {
        let explicit = maps.get(&a.id).or_else(|| maps.get("*"));
        let candidates = match_app(a, apps);
        let installed = if let [b] = candidates.as_slice() { b.version.clone() } else { String::new() };
        let status = if let Some(folder) = explicit {
            let dir = Path::new(folder);
            catalog::permitted(sys, dir)?;
            ensure!(dir.is_dir(), "另存目录不可用");
            let prefix = maps.get("trial").map_or_else(
                || format!("AppZero-资料-{}", &pack.id[..10]),
                |id| format!("AppZero-试还原-{id}"),
            );
            let sub = dir.join(prefix).join(format!("{:03}-{}", idx + 1, safe_name(&a.name)));
            mapped.insert(a.id.clone(), sub);
            "独立目录"
        } else if a.kind == "manual" {
            "选择另存位置"
        } else if candidates.is_empty() {
            "等你安装"
        } else if candidates.len() != 1 {
            "多个安装实例"
        } else if a.version.is_empty() || installed.is_empty() {
            "版本待核对"
        } else if a.version != installed {
            "版本不同"
        } else if a.product.is_empty() || a.product != coverage::identity_key(candidates[0]) {
            "安装标识有差异"
        } else if a.publisher.is_empty() && a.kind != "store" {
            "身份待核对"
        } else {
            matched.insert(a.id.as_str(), candidates[0].id.as_str());
            defaults.insert(a.id.clone(), catalog::roots(sys, candidates[0], &places));
            registry_targets.insert(a.id.clone(), catalog::reg_roots(candidates[0]));
            "匹配"
        };
        matches.push(Match {
            owner: a.id.clone(),
            name: a.name.clone(),
            installed,
            status: status.into(),
            directory: explicit.cloned().unwrap_or_default(),
        })
    }
    let mut targets: Vec<Target> = vec![];
    let mut destinations: HashMap<String, usize> = HashMap::new();
    for (i, f) in pack.files.iter().enumerate() {
        job.check()?;
        if i % 24 == 0 {
            job.report("核对新系统与同名内容", &f.relative, i as u64, pack.files.len() as u64)
        }
        let mut t = Target {
            direct: direct(f),
            newer: false,
            prior_size: 0,
            prior_stamp: 0,
            prior_hash: String::new(),
            id: f.id.clone(),
            path: String::new(),
            state: "new".into(),
            note: "可还原".into(),
            old: String::new(),
            parent: None,
        };
        let result = (|| -> Result<()> {
            let file_map = maps.get(&format!("file:{}", f.id));
            if let Some(path) = file_map {
                ensure!(direct(f), "此类资料只能另存到独立资料目录");
                let folder = Path::new(path);
                catalog::permitted(sys, folder)?;
                ensure!(folder.is_dir(), "文件目标目录不可用");
                let leaf = Path::new(&f.relative).file_name().context("缺少文件名")?;
                let dest = folder.join(leaf);
                ensure!(
                    dest.parent() == Some(folder)
                        && !sys.programs.iter().any(|dir| within(&dest, dir))
                        && !apps.iter().any(|a| a.owns_path(&dest)),
                    "不能直接写入程序位置，请另存"
                );
                ensure!(
                    !key(folder).split('\\').any(|s| matches!(
                        s,
                        "microsoft"
                            | "packages"
                            | "program files"
                            | "program files (x86)"
                            | "programdata"
                            | "common files"
                    )),
                    "请另选个人资料文件夹"
                );
                t.path = text(dest);
                t.note = "已指定此文件的位置，按原文件名恢复".into();
            } else if let Some(out) = mapped.get(&f.owner) {
                let leaf = if f.kind == "插件附件" {
                    format!("{}.disabled", f.relative)
                } else {
                    f.relative.clone()
                };
                let dir = out.join(format!("{}-{}", safe_name(&f.anchor), &digest(&f.anchor)[..6]));
                let dest = dir.join(leaf);
                ensure!(within(&dest, out), "另存路径越界");
                t.path = text(dest);
                t.note =
                    if f.kind == "插件附件" { "另存为禁用附件" } else { "另存为独立资料" }.into();
            } else if !f.caution.is_empty() {
                t.state = "pending".into();
                t.note = f.caution.clone();
                return Ok(());
            } else if !f.users.is_empty() {
                t.state = "pending".into();
                t.note = format!("来源可能共用 · {}，请另存核对", f.users.join("、"));
                return Ok(());
            } else if f.kind == "插件附件"
                || f.kind == "MOD 资源"
                || templates::separate(&f.anchor)
                || f.anchor.starts_with("程序资料·")
            {
                t.state = "pending".into();
                t.note = "独立配置、同步数据、插件或程序内的资料需另存后手动核对".into();
                return Ok(());
            } else if let Some(root) = defaults.get(&f.owner).and_then(|r| r.get(&f.anchor)) {
                let dest = templates::target(root, f)?;
                if f.kind == "游戏存档"
                    && f.relative.split('\\').any(|x| x.len() >= 6 && x.bytes().all(|c| c.is_ascii_digit()))
                {
                    ensure!(
                        dest.parent().is_some_and(Path::is_dir),
                        "账号目录尚未建立，请确认游戏账号后另存"
                    );
                }
                ensure!(
                    within(&dest, root) && !sys.programs.iter().any(|dir| within(&dest, dir)),
                    "不能直接写入程序目录"
                );
                ensure!(!apps.iter().any(|a| a.owns_path(&dest)), "与程序安装目录重叠，请另存");
                ensure!(!f.registry(), "登记偏好不能作为普通文件还原");
                t.path = text(dest)
            } else if f.registry()
                && let Some(target) = registry_targets.get(&f.owner).and_then(|r| r.get(&f.anchor))
            {
                t.path = target.to_owned();
            } else {
                t.state = "pending".into();
                let status = matches.iter().find(|m| m.owner == f.owner).context("未知软件")?.status.as_str();
                t.note = if status == "匹配" {
                    "位置已变化，请另存".into()
                } else {
                    format!("{status} · 可稍后恢复或另存")
                };
                return Ok(());
            }
            if file_map.is_none() && !mapped.contains_key(&f.owner) {
                let owner = matched.get(f.owner.as_str()).context("缺少所属软件")?;
                let users = claims.others(&t.path, owner);
                ensure!(users.is_empty(), "新系统另有软件使用此位置 · {}，请另存", users.join("、"));
            }
            ensure!(key(&t.path) != key(&source), "不能写回迁移包");
            existing(sys, &mut t, f, job)?;
            ensure!(
                !maps.contains_key("trial") || t.state == "new" || t.state == "same",
                "试还原目录出现其他内容，请重选位置"
            );
            let target = key(&t.path);
            ensure!(!target.contains(".aztmp\\"), "临时路径异常");
            if let Some(previous) = destinations.insert(target, targets.len()) {
                targets[previous].state = "protected".into();
                targets[previous].note = "多个来源指向相同位置，需另存".into();
                bail!("多个来源指向相同位置，需另存")
            }
            Ok(())
        })();
        if let Err(e) = result {
            job.check()?;
            t.note = e.to_string();
            t.state = "protected".into()
        }
        targets.push(t)
    }
    Ok(Review {
        warning: String::new(),
        id: uid(),
        created: now(),
        path: source,
        local,
        pack,
        matches,
        targets,
        maps,
    })
}

fn sibling(p: &Path, suffix: &str) -> Result<PathBuf> {
    let name = p.file_stem().context("文件名无效")?.to_string_lossy();
    Ok(p.with_file_name(match p.extension() {
        Some(ext) => format!("{name}.{suffix}.{}", ext.to_string_lossy()),
        None => format!("{name}.{suffix}"),
    }))
}
#[cfg(test)]
std::thread_local! {
    pub(super) static FULL_ROW:std::cell::RefCell<String>=const{std::cell::RefCell::new(String::new())};
}
fn restore_one(
    sys: &System,
    log: &journal::Log,
    t: &Target,
    policy: &str,
    stream: &mut impl Read,
    job: &Job,
) -> Result<String> {
    let row = log.row;
    if t.state == "same" {
        return Ok(format!("相同，已跳过 · {}", t.path));
    }
    ensure!(matches!(t.state.as_str(), "new" | "conflict"), "未写入 · {}", t.note);
    if row.registry() && t.path.starts_with("HKCU\\") {
        ensure!(t.state == "new", "已有登记，保留");
        let mut raw = vec![];
        ensure!(format::copy(stream, &mut raw, row.size, job)? == row.hash, "登记内容校验失败");
        let tree: registry::Tree = serde_json::from_slice(&raw)?;
        catalog::registry_safe(&tree)?;
        job.check()?;
        let entry = log.begin(&t.path, None, "", None)?;
        registry::restore(sys, &t.path, &tree)?;
        ensure!(catalog::registry_bytes(sys, &t.path)? == raw, "登记还原后复核失败，保留迁移包");
        return log.finish(entry, format!("已还原偏好 · {}", t.path));
    }
    let original = Path::new(&t.path);
    let mut target = original.to_owned();
    let replace = t.state == "conflict" && policy == "replace";
    if t.state == "conflict" && !replace {
        ensure!(policy == "copy", "已有文件，按选择保留现状");
        target = sibling(original, &format!("净空副本-{}", &row.id[..8]))?;
        catalog::permitted(sys, &target)?;
        if target.try_exists()? {
            ensure!(format::hash(&target, job)? == row.hash, "之前另存的副本已改变，未覆盖");
            return Ok(format!("副本已验证 · {}", text(&target)));
        }
    }
    let dir = target.parent().context("无法确定目标目录")?;
    catalog::permitted(sys, &target)?;
    confirm_parent(&target, &t.parent)?;
    fs::create_dir_all(dir)?;
    confirm_parent(&target, &t.parent)?;
    let (temp, mut file) = format::Temp::create(dir)?;
    #[cfg(test)]
    if FULL_ROW.with_borrow(|id| id == &row.id) {
        let _ = format::copy(stream, &mut file, row.size / 2, job)?;
        return Err(std::io::Error::from_raw_os_error(112)).context("模拟写入期间磁盘已满");
    }
    ensure!(format::copy(stream, &mut file, row.size, job)? == row.hash, "还原内容校验失败");
    if row.stamp > 116444736000000000
        && let Some(stamp) =
            UNIX_EPOCH.checked_add(Duration::from_nanos((row.stamp - 116444736000000000).saturating_mul(100)))
    {
        let _ = file.set_modified(stamp);
    }
    file.sync_all()?;
    drop(file);
    ensure!(format::hash(temp.path(), job)? == row.hash, "写入后校验失败，原件未动");
    job.check()?;
    confirm_parent(&target, &t.parent)?;
    let mut backup = None;
    let entry;
    if replace {
        let (id, _, time) = catalog::stamp(original)?;
        let hash = format::hash(original, job)?;
        ensure!(format!("{id}-{time}-{hash}") == t.old, "同名文件又有变化，未替换");
        let old = original.with_file_name(format!(
            "{}.还原前-{}.azprev",
            text(original.file_name().unwrap()),
            &uid()[..10]
        ));
        catalog::permitted(sys, &old)?;
        entry = log.begin(&text(&target), Some(&old), &t.old, Some(temp.path()))?;
        move_new(original, &old)?;
        if !format::hash(&old, &Job::default()).is_ok_and(|v| v == hash) {
            let _ = move_new(&old, original);
            bail!("原件复核失败，停止替换。请核对 {}", text(&old))
        }
        backup = Some(old)
    } else {
        entry = log.begin(&text(&target), None, "", Some(temp.path()))?
    }
    if let Err(e) = temp.publish(&target) {
        if let Some(old) = &backup
            && move_new(old, original).is_err()
        {
            bail!("原件仍在 {} · {e}", text(old))
        }
        return Err(e);
    }
    let mut detail = format!("已校验 · {}", text(&target));
    if let Some(old) = backup {
        detail.push_str(&format!(" · 原文件已保留为 {}", text(&old)))
    }
    log.finish(entry, detail)
}

pub fn run(
    sys: &System,
    db: &Db,
    view: &Review,
    live: &Live,
    r: &Request,
    pass: &str,
    job: &Job,
) -> Result<Vec<Outcome>> {
    let ids = r.ids.iter().collect::<HashSet<_>>();
    ensure!(
        !ids.is_empty()
            && ids.len() == r.ids.len()
            && view.pack.files.iter().filter(|f| ids.contains(&f.id)).count() == ids.len(),
        "请选择已验证的资料"
    );
    ensure!(matches!(r.mode.as_str(), "keep" | "copy" | "replace"), "请选择冲突处理方式");
    let package = Path::new(&view.path);
    let mut file = format::locked(package)?;
    job.report("写入前复核整个迁移包", &view.path, 0, 0);
    let (pack, local) = format::verify(&mut file, pass, job)?;
    ensure!(
        view.local == local && serde_json::to_vec(&pack)? == serde_json::to_vec(&view.pack)?,
        "迁移包已更换，请重新打开"
    );
    let mut fresh = live.compare(sys, pack, view.path.clone(), local, view.maps.clone(), job)?;
    journal::protect(db, &mut fresh)?;
    let mut required = BTreeMap::<String, (u64, u64)>::new();
    let mut owners = HashSet::new();
    for (row, t) in fresh.pack.files.iter().zip(&fresh.targets) {
        if !ids.contains(&row.id) || !matches!(t.state.as_str(), "new" | "conflict") {
            continue;
        }
        if !fresh.maps.contains_key("*")
            && !fresh.maps.contains_key(&row.owner)
            && !fresh.maps.contains_key(&format!("file:{}", row.id))
        {
            owners.insert(&row.owner);
        }
        if !t.path.starts_with("HKCU\\") {
            let (total, largest) = required.entry(t.path.chars().take(3).collect()).or_default();
            *total = total.saturating_add(row.size.saturating_add(8192));
            *largest = (*largest).max(row.size);
        }
    }
    let paths = fresh
        .targets
        .iter()
        .filter(|t| {
            ids.contains(&t.id)
                && matches!(t.state.as_str(), "new" | "conflict")
                && !t.path.starts_with("HKCU\\")
        })
        .map(|t| t.path.as_str())
        .collect::<Vec<_>>();
    crate::relocate::unlocked(db, &[], &paths)?;
    for (drive, (size, max_file)) in required {
        crate::volume::query(Path::new(&drive))?.check(size, max_file)?
    }
    if !sys.is_lab() {
        for owner in owners {
            if let [app] = match_app(fresh.pack.app(owner)?, &live.apps).as_slice()
                && !app.location.is_empty()
                && let Some(name) = crate::running::busy_under(Path::new(&app.location))?
            {
                bail!("请先退出 {name} 再还原")
            }
        }
    }
    file.rewind()?;
    let (_, _, mut stream) = format::unlock(&mut file, pass)?;
    let bucket = journal::bucket(&view.pack)?;
    let mut rows = vec![];
    for ((row, t), prev) in fresh.pack.files.iter().zip(&fresh.targets).zip(&view.targets) {
        if job.canceled() {
            break;
        }
        let mut part = (&mut stream).take(row.size);
        if ids.contains(&row.id) {
            job.report("还原已选资料", &row.relative, rows.len() as u64, ids.len() as u64);
            let log = journal::Log { db, bucket: &bucket, row };
            let result = if row.kind == "游戏存档" && t.state != "same" && !r.flag {
                Err(anyhow::anyhow!("请单独确认游戏存档"))
            } else if row.kind == "游戏存档" && r.mode == "replace" && t.state == "conflict" && t.newer {
                Err(anyhow::anyhow!("本机进度更新，请另存存档再核对"))
            } else if t.state != "same" && t != prev {
                Err(anyhow::anyhow!("目标状态已变化，请刷新预览后再决定"))
            } else {
                restore_one(sys, &log, t, &r.mode, &mut part, job)
            };
            let mut outcome = Outcome::new(&row.relative, &row.id, result);
            outcome.bytes = if outcome.ok && t.state != "same" { row.size } else { 0 };
            if !outcome.ok {
                log.failed(&t.path, &outcome.message)
            }
            rows.push(outcome);
        }
        if job.canceled() {
            break;
        }
        let remaining = part.limit();
        if remaining > 0 {
            format::copy(&mut part, &mut std::io::sink(), remaining, job)?;
        }
    }
    let _ = db.log(
        "restore",
        "环境迁移 · 还原所选",
        &format!("已核验 {} / {} 项 · {}", rows.iter().filter(|r| r.ok).count(), ids.len(), view.path),
        "",
        if rows.len() == ids.len() && rows.iter().all(|r| r.ok) { "ok" } else { "warn" },
    );
    Ok(rows)
}
