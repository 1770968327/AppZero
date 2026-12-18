use super::*;
use std::time::{Duration, Instant};

#[derive(Serialize)]
pub(super) struct Plan {
    pub id: String,
    mode: String,
    #[serde(skip)]
    created: Instant,
    pub entries: Vec<Step>,
    skipped: Vec<Skip>,
    bytes: u64,
    #[serde(skip)]
    anchor: Option<(PathBuf, String)>,
    #[serde(skip)]
    equivalents: HashMap<String, Vec<String>>,
}
impl Plan {
    pub fn valid(&self) -> bool {
        self.created.elapsed() < Duration::from_secs(900)
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Step {
    id: String,
    from: String,
    pub(super) to: String,
    hash: String,
    size: u64,
}
#[derive(Serialize)]
struct Skip {
    path: String,
    reason: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Receipt {
    pub(super) id: String,
    time: i64,
    mode: String,
    pub(super) step: Step,
    after: String,
}
pub(super) fn destination(sys: &System, p: &Path) -> Result<()> {
    scan::allowed(sys, p)?;
    ensure!(
        p.parent().is_some() && p.is_dir() && key(p) != key(&sys.home) && !within(&sys.data, p),
        "请选择专用收纳文件夹，不支持根目录"
    );
    ensure!(
        !key(p).split('\\').any(|n| matches!(
            n,
            "nt_data" | "tencent files" | "xwechat_files" | "wechat files" | "filestorage" | "wxwork"
        )),
        "请将收纳目录选在聊天应用目录外"
    );
    Ok(())
}
fn safe_name(raw: &str) -> String {
    let mut s = raw
        .chars()
        .map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .take(85)
        .collect::<String>()
        .trim_matches([' ', '.'])
        .to_string();
    let first = s.split('.').next().unwrap_or_default().to_ascii_uppercase();
    if s.is_empty()
        || matches!(first.as_str(), "AUX" | "PRN" | "CON" | "NUL" | "CONIN$" | "CONOUT$")
        || first.starts_with("COM")
        || first.starts_with("LPT")
    {
        s.insert(0, '_')
    }
    s
}
fn label(kind: &str) -> &'static str {
    match kind {
        "wechat" => "微信",
        "qq" => "QQ",
        "wecom" => "企业微信",
        "telegram" => "Telegram",
        "discord" => "Discord",
        "dingtalk" => "钉钉",
        "other" => "其他社交",
        _ => "本地视频",
    }
}
pub(super) fn matches(v: &Video, r: &Rules) -> bool {
    let mb = 1024 * 1024;
    r.kinds.contains(&v.kind)
        && v.size >= r.min_mb as u64 * mb
        && (r.max_mb == 0 || v.size <= r.max_mb as u64 * mb)
        && v.duration >= r.min_seconds as u64
        && v.height >= r.min_height
        && v.name.to_lowercase().contains(&r.names.trim().to_lowercase())
}
fn pump(p: &Path, mut out: Option<&mut fs::File>, job: &Job) -> Result<String> {
    plain(p)?;
    let mut f = fs::OpenOptions::new().read(true).share_mode(1).open(p)?;
    ensure!(f.metadata()?.is_file(), "不是普通文件");
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1024 * 256];
    loop {
        job.check()?;
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        if let Some(w) = out.as_mut() {
            w.write_all(&buf[..n])?
        }
    }
    Ok(hasher.finalize().to_hex().to_string())
}
pub(super) fn hash(p: &Path, j: &Job) -> Result<String> {
    pump(p, None, j)
}

struct Reservation {
    taken: HashSet<String>,
    contents: HashMap<(String, String), String>,
    equivalents: HashMap<String, Vec<String>>,
    known: HashMap<(String, String), String>,
}
fn propose(
    sys: &System,
    rt: &Runtime,
    r: &Request,
    v: &mut Video,
    base: Option<&Path>,
    used: &mut Reservation,
    job: &Job,
) -> Result<Step> {
    let archive = r.mode == "archive";
    let from = Path::new(&v.path);
    let links = scan::current(sys, v)?;
    ensure!(v.warning.is_empty() || r.mode == "trash", "完整性未确认，已跳过");
    ensure!(!scan::excluded(from, rt), "此项位于排除范围");
    if archive {
        ensure!(
            ORIGINS.contains(&v.kind.as_str()) && matches(v, &rt.config.rules),
            "不是指定的社交来源或未命中规则"
        );
    } else if matches!(r.mode.as_str(), "move" | "rename" | "trash") {
        ensure!(
            v.kind == "local" && scan::origin(from).0 == "local" && scan::video_ext(&scan::extension(from)),
            "保护聊天原件及来源不明项目，只允许复制"
        );
        ensure!(links == 1, "多个硬链接，已保护");
    }
    let fingerprint = hash(from, job)?;
    scan::current(sys, v)?;
    v.hash = fingerprint.clone();
    let mut step = Step {
        id: v.id.clone(),
        from: v.path.clone(),
        to: String::new(),
        hash: fingerprint.clone(),
        size: v.size,
    };
    if r.mode == "trash" {
        return Ok(step);
    }
    let mut dir = base.unwrap_or(from.parent().context("原路径无效")?).to_path_buf();
    let date = stamp(v.modified);
    if archive {
        dir.push(label(&v.kind));
        if !v.account.is_empty() {
            dir.push(safe_name(&v.account))
        }
        if !rt.config.rules.no_month {
            dir.push(date.get(..7).unwrap_or("未标日期"))
        }
        let k = (key(&dir), fingerprint.clone());
        if let Some(peer) = used.contents.get(&k) {
            used.equivalents.entry(peer.clone()).or_default().push(v.id.clone());
            bail!("本批同目录中已有相同内容")
        }
        if let Some(p) = used.known.get(&k)
            && hash(Path::new(p), job).is_ok_and(|h| h == fingerprint)
        {
            v.archived = p.clone();
            bail!("已存在校验一致的副本")
        }
    }
    scan::allowed(sys, &dir)?;
    let ext = scan::extension(from);
    let ext = if scan::video_ext(&ext) { ext.as_str() } else { v.format.as_str() };
    ensure!(scan::video_ext(ext), "未能判断视频封装");
    let name = if r.mode == "rename" || (archive && rt.config.rules.rename) {
        let prefix = if r.mode == "rename" && !r.name.trim().is_empty() {
            safe_name(&r.name)
        } else {
            label(&v.kind).to_string()
        };
        format!("{}_{}_{}", prefix, date.replace([' ', ':'], "-"), &fingerprint[..8])
    } else {
        safe_name(&from.file_stem().unwrap_or_default().to_string_lossy())
    };
    for n in 0..10000 {
        let leaf = if n == 0 { format!("{name}.{ext}") } else { format!("{name} ({n}).{ext}") };
        let target = dir.join(leaf);
        scan::allowed(sys, &target)?;
        ensure!(key(&target) != key(from), "已经在目标位置");
        if used.taken.contains(&key(&target)) {
            continue;
        }
        if target.try_exists()? {
            if archive && fs::metadata(&target)?.len() == v.size && hash(&target, job)? == fingerprint {
                v.archived = text(&target);
                bail!("已存在校验一致的副本")
            }
            continue;
        }
        used.taken.insert(key(&target));
        used.contents.insert((key(&dir), fingerprint), v.id.clone());
        step.to = text(target);
        return Ok(step);
    }
    bail!("同名文件过多，请另选目录")
}
pub(super) fn prepare(sys: &System, rt: &Runtime, c: &mut Catalog, r: &Request, job: &Job) -> Result<Plan> {
    ensure!(matches!(r.mode.as_str(), "archive" | "copy" | "move" | "rename" | "trash"), "无效的视频操作");
    let mut ids = subset(&r.ids)?;
    let mut base = match r.mode.as_str() {
        "archive" => Some(&rt.config.destination),
        "copy" | "move" => Some(&r.path),
        _ => None,
    }
    .map(PathBuf::from);
    let anchor = if let Some(d) = base.take() {
        destination(sys, &d)?;
        let fid = identity(&d)?.0;
        if r.mode == "archive" {
            ensure!(rt.anchor == fid, "收纳盘已变化，请重新选择目标目录")
        }
        Some((d, fid))
    } else {
        None
    };
    let mut plan = Plan {
        id: uid(),
        mode: r.mode.clone(),
        created: Instant::now(),
        entries: vec![],
        skipped: vec![],
        bytes: 0,
        anchor,
        equivalents: HashMap::new(),
    };
    let known = c
        .items
        .iter()
        .filter(|v| !v.hash.is_empty() && !v.archived.is_empty())
        .filter_map(|v| Some(((key(Path::new(&v.archived).parent()?), v.hash.clone()), v.archived.clone())))
        .collect();
    let mut used =
        Reservation { taken: HashSet::new(), contents: HashMap::new(), equivalents: HashMap::new(), known };
    for v in &mut c.items {
        if !ids.remove(v.id.as_str()) {
            continue;
        }
        job.report("核对视频和目标位置", &v.name, (r.ids.len() - ids.len() - 1) as u64, r.ids.len() as u64);
        match propose(sys, rt, r, v, plan.anchor.as_ref().map(|v| v.0.as_path()), &mut used, job) {
            Ok(s) => {
                plan.bytes = plan.bytes.saturating_add(s.size);
                plan.entries.push(s)
            }
            Err(e) => plan.skipped.push(Skip { path: v.path.clone(), reason: e.to_string() }),
        }
        job.check()?
    }
    ensure!(ids.is_empty(), "清单已更新，请重新选择视频");
    plan.equivalents = used.equivalents;
    check_space(&plan)?;
    scan::group(c);
    Ok(plan)
}
fn check_space(p: &Plan) -> Result<()> {
    if let Some((dest, _)) = &p.anchor {
        let (total, largest) = p
            .entries
            .iter()
            .filter(|s| p.mode != "move" || !one_drive(Path::new(&s.from), dest))
            .fold((0u64, 0u64), |(sum, max), s| (sum.saturating_add(s.size), max.max(s.size)));
        if total > 0 {
            crate::volume::query(dest)?.check(total, largest)?;
        }
    }
    Ok(())
}
fn copy_safe(sys: &System, source: &Path, target: &Path, expected: &str, job: &Job) -> Result<()> {
    let dir = target.parent().context("缺少目标目录")?;
    scan::allowed(sys, source)?;
    scan::allowed(sys, target)?;
    ensure!(!target.try_exists()?, "目标已被占用");
    fs::create_dir_all(dir)?;
    scan::allowed(sys, dir)?;
    let part = dir.join(format!(".appzero-{}.part", uid()));
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&part)?;
    let fid = identity(&part)?.0;
    let result = (|| -> Result<()> {
        let value = pump(source, Some(&mut f), job)?;
        f.sync_all()?;
        drop(f);
        ensure!(value == expected && hash(&part, job)? == expected, "副本校验失败");
        job.check()?;
        move_new(&part, target)
    })();
    if result.is_err() && plain(&part).is_ok() && identity(&part).is_ok_and(|v| v.0 == fid) {
        let _ = fs::remove_file(&part);
    }
    result
}
fn discard(sys: &System, p: &Path) -> Result<()> {
    scan::allowed(sys, p)?;
    ensure!(p.is_file() && identity(p)?.1 == 1, "此文件受保护");
    if sys.is_lab() {
        let trash = sys.data.join("模拟回收站");
        fs::create_dir_all(&trash)?;
        return move_new(p, &trash.join(uid()));
    }
    crate::recycle::send_video(p)
}
fn relocate(sys: &System, from: &Path, to: &Path, expected: &str, job: &Job) -> Result<()> {
    scan::allowed(sys, from)?;
    scan::allowed(sys, to)?;
    ensure!(!to.try_exists()?, "目标已存在，未覆盖");
    if one_drive(from, to) {
        return move_new(from, to);
    }
    copy_safe(sys, from, to, expected, job)?;
    ensure!(hash(from, job)? == expected, "原件已变动，保留两份");
    discard(sys, from).context("副本已保留，原件未能移入回收站")
}

fn run_step(sys: &System, db: &Db, v: &mut Video, p: &Plan, s: &Step, job: &Job) -> Result<()> {
    let from = Path::new(&s.from);
    let to = Path::new(&s.to);
    ensure!(s.id == v.id && s.from == v.path, "文件已更换");
    if let Some((d, id)) = &p.anchor {
        ensure!(identity(d)?.0 == *id && within(to, d), "收纳盘已更换");
    }
    let links = scan::current(sys, v)?;
    let modify = matches!(p.mode.as_str(), "move" | "rename" | "trash");
    ensure!(!modify || links == 1, "多重链接，已保护");
    ensure!(hash(from, job)? == s.hash, "视频内容已变化");
    scan::current(sys, v)?;
    job.check()?;
    if p.mode == "trash" {
        return discard(sys, from);
    }
    if modify {
        relocate(sys, from, to, &s.hash, job)?
    } else {
        copy_safe(sys, from, to, &s.hash, job)?
    }
    let (id, _, modified, _) = scan::version(to)?;
    if modify {
        v.name = to.file_name().unwrap().to_string_lossy().into();
        v.id = id.clone();
        v.path = s.to.clone();
        v.modified = modified;
    } else if p.mode == "archive" {
        v.archived = s.to.clone();
        v.hold = false
    }
    v.hash = s.hash.clone();
    let rec = Receipt { id: uid(), time: now(), mode: p.mode.clone(), step: s.clone(), after: id };
    db.save("video-ticket", &rec.id, &rec).context("操作已完成但记录写入失败，请检查目标")
}
pub(super) fn commit(
    sys: &System,
    db: &Db,
    rt: &Runtime,
    c: &mut Catalog,
    p: Plan,
    job: &Job,
    auto: bool,
) -> Result<Value> {
    check_space(&p)?;
    let mut issues = Vec::new();
    let skipped = p.skipped.len();
    let mut success = 0;
    let by_id = c.items.iter().enumerate().map(|(i, v)| (v.id.clone(), i)).collect::<HashMap<_, _>>();
    let mut removed = HashSet::new();
    for (i, s) in p.entries.iter().enumerate() {
        if job.canceled() {
            break;
        }
        job.report(
            if auto { "自动收纳视频" } else { "处理视频" },
            format!("第 {} 项", i + 1),
            i as u64,
            p.entries.len() as u64,
        );
        let result = (|| -> Result<()> {
            let idx = by_id.get(&s.id).context("文件已不在列表中")?;
            ensure!(!scan::excluded(Path::new(&s.from), rt), "项目已隐藏");
            run_step(sys, db, &mut c.items[*idx], &p, s, job)?;
            if p.mode == "trash" {
                removed.insert(s.id.clone());
            }
            Ok(())
        })();
        match result {
            Ok(()) => {
                success += 1;
                if p.mode == "archive"
                    && let Some(others) = p.equivalents.get(&s.id)
                {
                    for other in others {
                        if let Some(idx) = by_id.get(other) {
                            let v = &mut c.items[*idx];
                            v.archived = s.to.clone();
                            v.hold = false;
                        }
                    }
                }
            }
            Err(e) => issues.push(Skip { path: s.from.clone(), reason: e.to_string() }),
        }
    }
    c.items.retain(|v| !removed.contains(&v.id));
    scan::group(c);
    write_catalog(db, c)?;
    let total = p.entries.len();
    if success > 0 || !issues.is_empty() {
        db.log(
            "videos",
            if auto { "自动收纳视频" } else { "视频管理" },
            &format!("完成 {success} 项，共 {total} 项，预览跳过 {skipped} 项"),
            "",
            if success == total { "info" } else { "warn" },
        )?;
    }
    Ok(
        json!({"success":success,"skipped":skipped,"issues":issues,"stopped":job.canceled(),"total":total,"updated":c.updated}),
    )
}
pub(super) fn undo(sys: &System, db: &Db, c: &mut Catalog, id: &str, job: &Job) -> Result<Value> {
    let receipt = db.get::<Receipt>("video-ticket", id)?.context("找不到视频操作记录")?;
    let s = receipt.step;
    let from = Path::new(&s.from);
    let to = Path::new(&s.to);
    scan::allowed(sys, to)?;
    scan::allowed(sys, from)?;
    ensure!(
        scan::version(to)?.0 == receipt.after && hash(to, job)? == s.hash && identity(to)?.1 == 1,
        "目标已经变化，保留现状"
    );
    if matches!(receipt.mode.as_str(), "rename" | "move") {
        ensure!(!from.try_exists()?, "原位置已被使用，未覆盖");
        relocate(sys, to, from, &s.hash, job)?;
        if let Some(v) = c.items.iter_mut().find(|v| v.id == receipt.after) {
            v.id = scan::version(from)?.0;
            v.path = s.from.clone();
            v.name = from.file_name().unwrap().to_string_lossy().into();
        }
    } else {
        ensure!(scan::version(from)?.0 == s.id && hash(from, job)? == s.hash, "原件缺失或已变动，保留副本");
        job.check()?;
        discard(sys, to)?;
        for v in &mut c.items {
            if v.archived == s.to {
                v.archived.clear();
                v.hold = true
            }
        }
        for m in c.inactive.values_mut() {
            if m.archived == s.to {
                m.archived.clear();
                m.hold = true
            }
        }
        c.items.retain(|v| v.id != receipt.after)
    }
    db.erase("video-ticket", id)?;
    scan::group(c);
    write_catalog(db, c)?;
    db.log("videos", "撤回视频整理", "已核对内容并撤回一项", "", "info")?;
    Ok(json!(true))
}
#[derive(Serialize, Deserialize)]
struct Portable {
    version: u32,
    rules: Rules,
    marks: HashMap<String, (bool, String)>,
}
pub(super) fn transfer(
    sys: &System,
    db: &Db,
    rt: &mut Runtime,
    c: &mut Catalog,
    r: &Request,
    job: &Job,
) -> Result<Value> {
    let folder = Path::new(&r.path);
    scan::allowed(sys, folder)?;
    ensure!(folder.is_dir(), "请选择备份所在文件夹");
    let file = folder.join("AppZero-视频资料.json");
    scan::allowed(sys, &file)?;
    if r.op == "videoExport" {
        let mut marks = HashMap::new();
        for v in c.items.iter_mut().filter(|v| v.favorite || !v.tags.is_empty()) {
            scan::current(sys, v)?;
            v.hash = hash(Path::new(&v.path), job)?;
            marks.insert(v.hash.clone(), (v.favorite, v.tags.clone()));
        }
        let data =
            serde_json::to_vec_pretty(&Portable { version: 1, rules: rt.config.rules.clone(), marks })?;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)
            .context("无法创建备份，请选空目录，已有文件不会覆盖")?;
        f.write_all(&data)?;
        f.sync_all()?;
        write_catalog(db, c)?;
        return Ok(json!(text(file)));
    }
    ensure!(r.flag && fs::metadata(&file)?.len() < 16 * 1024 * 1024, "请确认导入或检查文件大小");
    let portable: Portable = serde_json::from_slice(&fs::read(&file)?)?;
    ensure!(
        portable.version == 1 && portable.marks.values().all(|(_, t)| t.chars().count() <= 160),
        "资料格式错误"
    );
    validate_rules(&portable.rules)?;
    let mut count = 0;
    for v in &mut c.items {
        scan::current(sys, v)?;
        v.hash = hash(Path::new(&v.path), job)?;
        if let Some((star, tags)) = portable.marks.get(&v.hash) {
            v.favorite = *star;
            v.tags = tags.clone();
            count += 1;
        }
    }
    rt.config.rules = portable.rules;
    rt.config.auto = false;
    db.save(BUCKET, "settings", rt)?;
    scan::group(c);
    write_catalog(db, c)?;
    Ok(json!(count))
}

#[cfg(test)]
#[test]
fn insufficient_space_and_cancel_leave_source_and_target_intact() -> Result<()> {
    use std::sync::atomic::Ordering;
    let f = crate::fixtures::Fixture::new()?;
    let dest = f.sys.home.join("Outputs");
    fs::create_dir(&dest)?;
    let source = f.sys.home.join("source.mp4");
    let target = dest.join("target.mp4");
    fs::write(&source, b"unchanged")?;
    let p = Plan {
        id: uid(),
        mode: "archive".into(),
        created: Instant::now(),
        entries: vec![Step {
            id: uid(),
            from: text(&source),
            to: text(&target),
            hash: "x".into(),
            size: u64::MAX,
        }],
        skipped: vec![],
        bytes: u64::MAX,
        anchor: Some((dest.clone(), identity(&dest)?.0)),
        equivalents: HashMap::new(),
    };
    assert!(check_space(&p).is_err());
    let canceled = Job::default();
    canceled.stop.store(true, Ordering::Release);
    for job in [&canceled, &Job::default()] {
        // Exercise both a cancelled stream and a failed post-write checksum.
        assert!(copy_safe(&f.sys, &source, &target, "wrong", job).is_err());
        assert_eq!(fs::read(&source)?, b"unchanged");
        assert_eq!(fs::read_dir(&dest)?.count(), 0);
    }
    Ok(())
}
