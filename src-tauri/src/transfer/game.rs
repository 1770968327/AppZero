//! ME3 references are informational and can only produce an inert text copy.
//! Resource identity is a row ID. Imported legacy absolute paths are never opened.
use super::*;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use toml_edit::DocumentMut;
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    profile: String,
    group: String,
    index: usize,
    name: String,
    source: String,
    folder: bool,
    pub(super) expected: usize,
    pub(super) members: Vec<String>,
    blocked: String,
}
pub fn attach(sys: &System, pack: &mut Bundle, job: &Job) -> Result<()> {
    let profiles = pack
        .files
        .iter()
        .filter(|r| r.kind == "MOD 资源")
        .map(|r| (key(&r.source), r.id.clone()))
        .collect::<HashMap<_, _>>();
    if profiles.is_empty() {
        return Ok(());
    }
    ensure!(profiles.len() <= 300, "一次最多核对 300 份 ME3 配置，请分批");
    let files =
        pack.files.iter().filter(|r| r.kind == "MOD 资源").map(|r| r.source.clone()).collect::<Vec<_>>();
    let mut paths = HashMap::<String, Vec<usize>>::new();
    for profile in crate::mods::profiles(sys, &files) {
        job.check()?;
        let Some(profile_id) = profiles.get(&key(&profile.path)) else { continue };
        if !profile.error.is_empty() {
            pack.skip(format!("ME3 仅保留原件，未能解析依赖 · {}", profile.path));
            continue;
        }
        let mut add = |group: &str, index: usize, name: String, source: String| {
            let folder = Path::new(&source).is_dir();
            paths.entry(key(&source)).or_default().push(pack.bindings.len());
            pack.bindings.push(Binding {
                profile: profile_id.clone(),
                group: group.to_owned(),
                index,
                name,
                source,
                folder,
                expected: 0,
                members: vec![],
                blocked: profile.blocked.clone(),
            })
        };
        for m in profile.mods {
            add(&m.kind, m.index, m.name, m.path)
        }
        if !profile.save.is_empty() {
            let path = profile.saves.first().cloned().unwrap_or_else(|| profile.save.clone());
            add("savefile", 0, "独立存档".into(), path);
            if profile.saves.len() != 1 {
                pack.bindings.last_mut().unwrap().blocked = "存档位置不明确，需手动核对".into()
            }
        }
        ensure!(pack.bindings.len() <= 5000, "ME3 引用过多，请分批");
    }
    let mut refs = 0;
    for row in pack.files.iter().filter(|f| !f.registry()) {
        job.check()?;
        for p in Path::new(&row.source).ancestors() {
            if let Some(ids) = paths.get(&key(p)) {
                for idx in ids {
                    let link = &mut pack.bindings[*idx];
                    if link.profile == row.id {
                        continue;
                    }
                    refs += 1;
                    ensure!(refs <= 250000, "共享引用过多，请分批");
                    link.members.push(row.id.clone());
                    link.expected += 1;
                }
            }
        }
    }
    Ok(())
}
pub fn retain(pack: &mut Bundle) {
    let chosen = pack.files.iter().map(|r| &r.id).collect::<HashSet<_>>();
    pack.bindings.retain(|b| chosen.contains(&b.profile));
    for b in &mut pack.bindings {
        b.members.retain(|m| chosen.contains(m))
    }
}
pub fn validate(pack: &Bundle) -> Result<()> {
    let files = pack.files.iter().map(|r| (&r.id, r)).collect::<HashMap<_, _>>();
    let mut seen = HashSet::new();
    let mut total = 0;
    ensure!(pack.bindings.len() <= 5000, "引用清单过大");
    for b in &pack.bindings {
        total += b.members.len();
        ensure!(
            files.get(&b.profile).is_some_and(|f| f.kind == "MOD 资源")
                && matches!(b.group.as_str(), "packages" | "natives" | "savefile")
                && b.index < 5000
                && seen.insert((&b.profile, &b.group, b.index)),
            "ME3 引用不匹配"
        );
        ensure!(
            total <= 250000
                && b.expected <= 100000
                && b.members.len() <= b.expected
                && b.members
                    .iter()
                    .all(|id| files.get(id).is_some_and(|f| !f.registry() && id != &b.profile)),
            "ME3 资源清单不完整或不规范"
        );
    }
    Ok(())
}

type FilePair<'a> = (&'a Row, &'a restore::Target);
fn destination(b: &Binding, rows: &HashMap<&str, FilePair<'_>>) -> Result<String> {
    ensure!(b.blocked.is_empty(), "{}", b.blocked);
    ensure!(!b.members.is_empty() && b.members.len() == b.expected, "资源遗漏或只选择了部分内容");
    let mut root = None;
    for id in &b.members {
        let (f, t) = *rows.get(id.as_str()).context("资料未打包")?;
        ensure!(
            matches!(t.state.as_str(), "new" | "same" | "conflict") && !t.path.is_empty(),
            "请先为资料指定另存目录"
        );
        let mut dest = Path::new(&t.path);
        if b.folder {
            let source = Path::new(&f.source).strip_prefix(&b.source).context("资源结构不匹配")?;
            ensure!(catalog::relative(&text(source)), "资源相对路径异常");
            for _ in source.components() {
                dest = dest.parent().context("目标层级不足")?;
            }
            ensure!(dest.components().count() >= 3, "目标层级异常");
        }
        if let Some(previous) = &root {
            ensure!(*previous == text(dest), "资源分散在多个目标目录中");
        } else {
            root = Some(text(dest))
        }
    }
    root.context("没有已验证的目标位置")
}

pub fn invoke(sys: &System, review: &restore::Review, req: &Request, job: &Job) -> Result<Value> {
    let files = review
        .pack
        .files
        .iter()
        .zip(&review.targets)
        .map(|(r, t)| (r.id.as_str(), (r, t)))
        .collect::<HashMap<_, _>>();
    if req.op == "transferGame" {
        let lines=review.pack.bindings.iter().map(|b|{
            let dest=destination(b,&files);
            json!({"profile":b.profile,"name":b.name,"group":b.group,"from":b.source,"to":dest.as_ref().ok(),"reason":dest.as_ref().err().map(|err|err.to_string())})
        }).collect::<Vec<_>>();
        return Ok(json!(lines));
    }
    let find = |id: &str| -> Result<FilePair<'_>> {
        let (row, t) = *files.get(id).context("找不到指定资料")?;
        ensure!(
            !row.registry() && matches!(t.state.as_str(), "new" | "same" | "conflict"),
            "需要先恢复到单独的资料目录"
        );
        let p = Path::new(&t.path);
        catalog::permitted(sys, p)?;
        ensure!(
            catalog::stamp(p)?.1 == row.size && format::hash(p, job)? == row.hash,
            "资料尚未恢复或后来发生过变化"
        );
        Ok((row, t))
    };
    let (profile, target) = find(&req.extra)?;
    ensure!(profile.kind == "MOD 资源" && profile.size <= 2 * 1024 * 1024, "只能处理已验证的 ME3 配置");
    let p = Path::new(&target.path);
    let bytes = fs::read(p)?;
    ensure!(digest(&bytes) == profile.hash, "配置已改变");
    let mut doc = std::str::from_utf8(&bytes)?.trim_start_matches('\u{feff}').parse::<DocumentMut>()?;
    ensure!(doc.get("profileVersion").and_then(|v| v.as_str()) == Some("v1"), "仅支持 v1 路径预览");
    let mut count = 0;
    for b in review.pack.bindings.iter().filter(|b| b.profile == profile.id) {
        job.check()?;
        for id in &b.members {
            find(id)?;
        }
        let dest = destination(b, &files)?;
        if b.group == "savefile" {
            doc["savefile"] = toml_edit::value(dest)
        } else {
            let table = doc
                .get_mut(&b.group)
                .and_then(|v| v.as_array_of_tables_mut())
                .and_then(|t| t.get_mut(b.index))
                .context("原配置没有该资源")?;
            table["path"] = toml_edit::value(dest)
        }
        count += 1;
    }
    ensure!(count > 0, "没有可预览的关联路径");
    let mut output = doc.to_string();
    output.insert_str(0, "# AppZero 路径核对副本。请检查存档、资源、插件状态与加载顺序。\n");
    let _ = output.parse::<DocumentMut>()?;
    let folder = p.parent().context("缺少目标目录")?;
    let dest = folder.join(format!("AppZero-路径预览-{}.me3.txt", &uid()[..10]));
    catalog::permitted(sys, &dest)?;
    let (temp, mut file) = format::Temp::create(folder)?;
    file.write_all(output.as_bytes())?;
    file.sync_all()?;
    drop(file);
    ensure!(format::hash(temp.path(), job)? == digest(output.as_bytes()), "副本校验失败");
    temp.publish(&dest)?;
    Ok(json!(text(dest)))
}
