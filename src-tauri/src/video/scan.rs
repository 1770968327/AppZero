use super::*;
use walkdir::WalkDir;

pub(super) fn allowed(sys: &System, p: &Path) -> Result<()> {
    plain(p)?;
    ensure!(
        p.to_str().is_some()
            && !within(p, &sys.windows)
            && !within(p, &sys.data)
            && !sys.programs.iter().any(|s| within(p, s))
            && !within(p, &sys.shared)
            && !key(p).split('\\').any(skip_name),
        "系统、应用和备份目录不参与视频整理"
    );
    #[cfg(any(test, feature = "lab"))]
    if let Some((base, _)) = &sys.sandbox {
        ensure!(within(p, base), "测试只能使用隔离目录")
    }
    Ok(())
}
pub(super) fn skip_name(s: &str) -> bool {
    matches!(
        s,
        "$recycle.bin"
            | "system volume information"
            | "windows"
            | "boot"
            | "recovery"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "windowsapps"
            | ".appzero-vault"
            | "appzero.sqlite3"
            | "db_storage"
            | "nt_db"
            | "node_modules"
            | ".git"
            | ".checks"
            | ".tools"
    )
}
pub(super) fn excluded(p: &Path, rt: &Runtime) -> bool {
    rt.config.hidden.iter().chain(&rt.directories).any(|s| within(p, s))
}
pub(super) fn version(p: &Path) -> Result<(String, u64, i64, u32)> {
    let m = fs::symlink_metadata(p)?;
    ensure!(
        m.is_file() && m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) == 0,
        "非本地完整文件"
    );
    let (fid, n, _) = identity(p)?;
    let id = digest(serde_json::to_vec(&(key(p), &fid, m.creation_time(), m.last_write_time(), m.len()))?);
    Ok((id, m.len(), (m.last_write_time() / 10000) as i64 - 11644473600000, n))
}
pub(super) fn current(sys: &System, v: &Video) -> Result<u32> {
    let p = Path::new(&v.path);
    allowed(sys, p)?;
    let (id, _, _, links) = version(p)?;
    ensure!(id == v.id, "文件已变化，请刷新");
    Ok(links)
}
pub(super) fn origin(p: &Path) -> (&'static str, String, String, Option<String>) {
    let parts = p.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>();
    let lower = parts.iter().map(|c| c.to_lowercase()).collect::<Vec<_>>();
    for (i, v) in lower.iter().enumerate() {
        let part = |d: usize| lower.get(i + d).map(String::as_str).unwrap_or("");
        // A user may have relocated just one account, without its original parent.
        let qq_account = v.len() >= 4 && v.len() <= 20 && v.bytes().all(|n| n.is_ascii_digit());
        if qq_account
            && part(1) == "nt_qq"
            && part(2) == "nt_data"
            && matches!(part(3), "video" | "file" | "videorecv" | "multimedia")
        {
            let root = parts.iter().take(i + 1).collect::<PathBuf>();
            return ("qq", parts[i].clone(), "QQ · 独立 NT 账号目录".into(), Some(text(root)));
        }
        if v.starts_with("wxid_")
            && ((part(1) == "msg" && matches!(part(2), "video" | "file" | "attach"))
                || (part(1) == "filestorage" && matches!(part(2), "video" | "file" | "msgattach")))
        {
            let root = parts.iter().take(i + 1).collect::<PathBuf>();
            return ("wechat", parts[i].clone(), "微信 · 独立账号目录".into(), Some(text(root)));
        }
        let (kind, desc, account) = match v.as_str() {
            "xwechat_files" if matches!(part(2), "msg" | "cache" | "biz" | "filestorage" | "temp") => {
                ("wechat", "微信 · xwechat_files", true)
            }
            "wechat files" if matches!(part(2), "filestorage" | "video" | "msgattach" | "msg" | "file") => {
                ("wechat", "微信 · WeChat Files", true)
            }
            "tencent files" if part(2) == "nt_qq" && part(3) == "nt_data" => ("qq", "QQ · NT 数据目录", true),
            "tencent files"
                if matches!(
                    part(2),
                    "filerecv"
                        | "video"
                        | "mobilefilerecv"
                        | "file_recv"
                        | "filerecvdata"
                        | "multimedia"
                        | "video_recv"
                ) =>
            {
                ("qq", "QQ · 接收文件", true)
            }
            "wxwork" | "wecom"
                if lower[i + 1..]
                    .iter()
                    .any(|v| matches!(v.as_str(), "cache" | "file" | "video" | "data")) =>
            {
                ("wecom", "企业微信目录", false)
            }
            "telegram desktop" => ("telegram", "Telegram 保存目录", false),
            "dingtalk" | "钉钉下载" => ("dingtalk", "钉钉目录", false),
            "discord" if matches!(part(1), "downloads" | "videos" | "cache") => {
                ("discord", "Discord 目录", false)
            }
            _ => continue,
        };
        let base = parts.iter().take(i + 1).collect::<PathBuf>();
        return (
            kind,
            if account { parts[i + 1].clone() } else { String::new() },
            desc.into(),
            Some(text(base)),
        );
    }
    if lower.iter().any(|s| {
        matches!(
            s.as_str(),
            "filerecv"
                | "nt_qq"
                | "tencent files"
                | "wechat files"
                | "xwechat_files"
                | "wxid"
                | "wechat"
                | "qq"
                | "微信"
                | "filestorage"
                | "msgattach"
        )
    }) {
        ("unknown", String::new(), "目录线索不足，请指定来源".into(), None)
    } else {
        ("local", String::new(), "本地文件".into(), None)
    }
}
pub(super) fn label(v: &mut Video, rt: &Runtime) {
    let (kind, account, evidence, _) = origin(Path::new(&v.path));
    v.kind = kind.into();
    v.account = account;
    v.evidence = evidence;
    if let Some(rule) = rt
        .config
        .sources
        .iter()
        .filter(|s| s.kind != "detect" && within(&v.path, &s.path))
        .max_by_key(|s| s.path.len())
    {
        if rule.kind != v.kind {
            v.account.clear()
        }
        v.kind = rule.kind.clone();
        if !rule.account.trim().is_empty() {
            v.account = rule.account.trim().into()
        }
        v.evidence = "手动指定的来源目录".into();
    }
}

pub(super) fn roots(sys: &System, rt: &Runtime, mode: &str) -> Result<Vec<PathBuf>> {
    let mut roots = Vec::new();
    ensure!(matches!(mode, "quick" | "deep" | "custom" | "auto"), "未知扫描方式");
    if mode == "deep" {
        if sys.is_lab() {
            roots.push(sys.home.clone())
        } else {
            roots.extend(disks().into_iter().filter(|d| !d.external).map(|d| PathBuf::from(d.root)))
        }
    }
    if matches!(mode, "quick" | "auto") {
        let mut docs = vec![sys.home.join("Documents")];
        let mut downloads = vec![sys.home.join("Downloads")];
        if !sys.is_lab() {
            docs.extend(dirs::document_dir());
            downloads.extend(dirs::download_dir());
            if let Ok(k) = sys.reg(r"HKCU\Software\Tencent\WeChat", winreg::enums::KEY_READ)
                && let Ok(base) = k.get_value::<String, _>("FileSavePath")
                && local_path(Path::new(&base))
            {
                docs.push(PathBuf::from(base));
            }
        }
        for p in docs {
            if mode == "quick" {
                roots.push(p.clone())
            }
            for name in ["WeChat Files", "xwechat_files", "Tencent Files", "WXWork", "DingTalk"] {
                roots.push(p.join(name))
            }
        }
        for p in downloads {
            if mode == "quick" {
                roots.push(p.clone())
            }
            roots.push(p.join("Telegram Desktop"));
        }
        for p in [&sys.local, &sys.roaming] {
            for name in
                [r"Tencent\WeChat", r"Tencent\xwechat", r"Tencent\WXWork", r"Tencent\QQ", r"discord\Cache"]
            {
                roots.push(p.join(name))
            }
        }
        if mode == "quick" {
            // User-selected recording paths from OBS profiles, limited to ordinary local folders.
            let profiles = sys.roaming.join(r"obs-studio\basic\profiles");
            if allowed(sys, &profiles).is_ok()
                && !excluded(&profiles, rt)
                && let Ok(profiles) = fs::read_dir(profiles)
            {
                for profile in profiles.flatten().take(64) {
                    let ini = profile.path().join("basic.ini");
                    if excluded(&ini, rt)
                        || allowed(sys, &ini).is_err()
                        || !ini.metadata().is_ok_and(|m| m.len() < 256 * 1024)
                    {
                        continue;
                    }
                    if let Ok(content) = fs::read_to_string(ini) {
                        for (k, value) in content.lines().filter_map(|line| line.split_once('=')) {
                            let dir = PathBuf::from(value.trim());
                            if matches!(k.trim(), "FilePath" | "RecFilePath" | "FFFilePath")
                                && dir.parent().is_some()
                                && local_path(&dir)
                            {
                                roots.push(dir);
                            }
                        }
                    }
                }
            }
            for folder in ["Captures", "Recordings", "OBS", "录屏", "录像", "Bandicam"] {
                roots.push(sys.home.join(folder));
            }
            roots.extend(sys.desktops());
            roots.extend([sys.home.join("Videos"), sys.home.join("Pictures")]);
            if !sys.is_lab() {
                roots.extend(dirs::video_dir());
                roots.extend(dirs::picture_dir())
            }
        }
        roots.extend(rt.learned.iter().map(PathBuf::from));
    }
    roots.extend(
        rt.config
            .sources
            .iter()
            .filter(|s| mode != "auto" || s.kind != "local")
            .map(|s| PathBuf::from(&s.path)),
    );
    if mode == "custom" {
        ensure!(!roots.is_empty(), "请先添加扫描目录")
    }
    roots.retain(|p| allowed(sys, p).is_ok() && p.is_dir() && !excluded(p, rt));
    roots.sort_by_key(|p| p.as_os_str().len());
    let mut pruned: Vec<PathBuf> = vec![];
    for p in roots {
        if !pruned.iter().any(|q| within(&p, q)) {
            pruned.push(p)
        }
    }
    Ok(pruned)
}
pub(crate) fn extension(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase()
}
pub(crate) fn video_ext(e: &str) -> bool {
    matches!(
        e,
        "mp4"
            | "mov"
            | "m4v"
            | "3gp"
            | "3g2"
            | "mkv"
            | "webm"
            | "flv"
            | "avi"
            | "wmv"
            | "asf"
            | "mpeg"
            | "mpg"
            | "ts"
            | "mts"
            | "m2ts"
            | "vob"
            | "rm"
            | "rmvb"
            | "ogv"
            | "f4v"
    )
}
pub(crate) fn protect(p: &Path) -> bool {
    let ext = extension(p);
    (video_ext(&ext) || matches!(ext.as_str(), "dat" | "video" | "cache" | "bin" | ""))
        && origin(p).0 != "local"
}
pub(super) fn candidate(p: &Path) -> bool {
    let ext = extension(p);
    video_ext(&ext) || matches!(ext.as_str(), "" | "dat" | "video" | "cache" | "bin")
}

pub(super) fn read_video(
    sys: &System,
    rt: &Runtime,
    c: &mut Catalog,
    p: &Path,
    previous: Option<&Video>,
    learned: &mut HashSet<String>,
) -> Option<Video> {
    let ext = extension(p);
    let normal = video_ext(&ext);
    if !normal
        && (!matches!(ext.as_str(), "" | "dat" | "video" | "cache" | "bin")
            || (!protect(p)
                && !rt
                    .config
                    .sources
                    .iter()
                    .any(|s| ORIGINS.contains(&s.kind.as_str()) && within(p, &s.path))))
    {
        return None;
    }
    if excluded(p, rt) || allowed(sys, p).is_err() {
        c.skipped += 1;
        return None;
    }
    let Ok((id, size, modified, _)) = version(p) else {
        c.skipped += 1;
        return None;
    };
    let mut v = if let Some(prev) = previous.filter(|prev| prev.id == id) {
        Video { fresh: false, ..prev.clone() }
    } else {
        let Ok(info) = media::inspect(p, &ext, size) else {
            c.skipped += 1;
            return None;
        };
        if !normal && (info.format.is_empty() || !info.warning.is_empty()) {
            c.opaque += 1;
            return None;
        }
        if info.format.is_empty() && ext == "ts" {
            return None;
        }
        c.updated += 1;
        Video {
            id,
            path: text(p),
            name: p.file_name()?.to_string_lossy().into_owned(),
            size,
            modified,
            fresh: true,
            ..info
        }
    };
    c.recall(&mut v);
    label(&mut v, rt);
    if let Some(dir) = origin(p).3
        && learned.len() < 128
        && ORIGINS.contains(&v.kind.as_str())
    {
        learned.insert(dir);
    }
    if !v.archived.is_empty() && !Path::new(&v.archived).is_file() {
        c.updated += 1;
        v.archived.clear()
    }
    Some(v)
}

// Auto-archive requires two sightings. It never consumes a manual scan's resume point.
pub(super) fn collect_auto(sys: &System, rt: &mut Runtime, c: &mut Catalog, job: &Job) -> Result<()> {
    let roots = roots(sys, rt, "auto")?;
    let mut old =
        std::mem::take(&mut c.items).into_iter().map(|v| (key(&v.path), v)).collect::<HashMap<_, _>>();
    let mut learned = rt.learned.iter().cloned().collect::<HashSet<_>>();
    let mut next = Catalog {
        pending: c.pending.take(),
        baseline: c.baseline.take(),
        inactive: std::mem::take(&mut c.inactive),
        time: now(),
        roots: roots.len(),
        scope: "quick".into(),
        ..Default::default()
    };
    let _apt = Apartment::init();
    for root in &roots {
        let walk =
            WalkDir::new(root).follow_links(false).follow_root_links(false).into_iter().filter_entry(|e| {
                !job.canceled()
                    && !e.file_type().is_symlink()
                    && (!e.file_type().is_dir()
                        || (!skip_name(&e.file_name().to_string_lossy().to_lowercase())
                            && !excluded(e.path(), rt)
                            && allowed(sys, e.path()).is_ok()
                            && fs::symlink_metadata(e.path()).is_ok_and(|m| {
                                m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) == 0
                            })))
            });
        for item in walk {
            job.check()?;
            let Ok(e) = item else {
                next.skipped += 1;
                continue;
            };
            if !e.file_type().is_file() {
                continue;
            }
            next.examined += 1;
            if !candidate(e.path()) {
                continue;
            }
            let k = key(e.path());
            if let Some(v) = read_video(sys, rt, &mut next, e.path(), old.get(&k), &mut learned) {
                if let Some(prev) = old.remove(&k)
                    && prev.id != v.id
                {
                    next.remember(prev)
                }
                next.items.push(v);
            }
        }
    }
    job.check()?;
    for v in old.into_values() {
        if !roots.iter().any(|r| within(&v.path, r)) {
            next.items.push(v)
        } else {
            next.updated += 1;
            next.remember(v)
        }
    }
    if c.time > 0 {
        next.time = c.time;
        next.scope = c.scope.clone();
        next.roots = c.roots;
        next.skipped = c.skipped;
        next.examined = c.examined;
        next.opaque = c.opaque;
    }
    rt.learned = learned.into_iter().collect();
    next.items.sort_by_key(|v| std::cmp::Reverse(v.modified));
    group(&mut next);
    *c = next;
    Ok(())
}

pub(super) fn group(c: &mut Catalog) {
    let mut counts = HashMap::new();
    for v in &c.items {
        if !v.hash.is_empty() {
            *counts.entry(v.hash.clone()).or_insert(0) += 1;
        }
    }
    for v in &mut c.items {
        v.duplicate = counts.get(&v.hash).is_some_and(|n| *n > 1)
    }
}
pub(super) fn analyse(sys: &System, rt: &Runtime, c: &mut Catalog, r: &Request, job: &Job) -> Result<()> {
    let mut sizes = HashMap::new();
    for v in &c.items {
        *sizes.entry(v.size).or_insert(0) += 1;
    }
    let _apt = Apartment::init();
    let total = c.items.len();
    let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
    for i in 0..total {
        job.check()?;
        let v = &mut c.items[i];
        let title = match r.op.as_str() {
            "videoHash" => "按内容核对重复视频",
            "videoCheck" => "检查视频完整性",
            _ => "比较画面指纹",
        };
        job.report(title, format!("第 {} 项", i + 1), i as u64, total as u64);
        if r.op == "videoSimilar" {
            v.similar.clear()
        }
        if !r.ids.is_empty() && !r.ids.contains(&v.id) {
            continue;
        }
        if r.op == "videoHash" && sizes[&v.size] < 2 {
            continue;
        }
        if current(sys, v).is_err() {
            v.warning = "文件变化或不可读，请重新扫描".into();
            v.hash.clear();
            continue;
        }
        let path = Path::new(&v.path);
        match r.op.as_str() {
            "videoHash" => match organize::hash(path, job) {
                Ok(h) => v.hash = h,
                Err(_) => {
                    v.hash.clear();
                    v.warning = "文件正在使用或不可读".into()
                }
            },
            "videoCheck" => {
                if let Ok(info) = media::inspect(path, &extension(path), v.size) {
                    v.warning = info.warning;
                    if !rt.ffmpeg.is_empty()
                        && !info.format.is_empty()
                        && (v.warning.is_empty() || info.format != "mp4")
                    {
                        v.warning = if media::verify(rt, v, job).is_ok() {
                            String::new()
                        } else {
                            "解码未通过，可能损坏、超时或格式不支持".into()
                        };
                    }
                } else {
                    v.warning = "视频无法读取".into()
                }
            }
            _ => {
                if v.signature.is_none() {
                    v.signature = media::cover(rt, path, 144).ok().map(|p| p.1)
                }
                let Some(sig) = v.signature else { continue };
                if v.duration == 0 {
                    continue;
                }
                let t = v.duration;
                let found =
                    (t.saturating_sub(2)..=t + 2).filter_map(|s| buckets.get(&s)).flatten().copied().find(
                        |j| {
                            let prev = &c.items[*j];
                            (prev.signature.unwrap_or_default() ^ sig).count_ones() <= 6
                                && (prev.hash.is_empty() || prev.hash != c.items[i].hash)
                        },
                    );
                if let Some(j) = found {
                    if c.items[j].similar.is_empty() {
                        c.items[j].similar = c.items[j].id.clone()
                    }
                    c.items[i].similar = c.items[j].similar.clone();
                }
                buckets.entry(t).or_default().push(i);
            }
        }
    }
    job.check()?;
    group(c);
    Ok(())
}
