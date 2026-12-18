//! User-directed, plain text hand-off checklist. Do not export locations,
//! usernames, registry keys, error strings, content or manual source names.
use super::*;
use std::collections::HashMap;

fn label(s: &str) -> String {
    if s.contains(['\\', '/', ':', '@']) {
        return "已隐藏".into();
    }
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(120)
        .collect()
}

pub(super) fn write(
    sys: &System,
    db: &Db,
    view: &restore::Review,
    folder: &Path,
    job: &Job,
) -> Result<String> {
    use std::fmt::Write as _;
    catalog::permitted(sys, folder)?;
    ensure!(folder.is_dir(), "导出位置已失效");
    let directory = identity(folder)?.0;
    let pack = &view.pack;
    let mut textout = String::from("\u{feff}AppZero 净空 · 环境迁移核对单\r\n");
    let key = &pack.id[..10];
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    writeln!(
        textout,
        "{now}    包编号 {key}    {}\r",
        if view.local { "仅原用户可用" } else { "独立加密包" }
    )?;
    let counts: HashSet<_> = pack.files.iter().map(|f| &f.owner).collect();
    writeln!(
        textout,
        "来源 {}    已验包 {} 项    仅清单 {}    未纳入 {}    合计 {} 字节\r",
        pack.apps.len(),
        pack.files.len(),
        pack.apps.len() - counts.len(),
        pack.skipped,
        pack.size()
    )?;
    writeln!(textout, "清单不含安装程序。请自行安装所需软件，重新核对版本和本机资料后再恢复。\r")?;
    writeln!(textout, "匹配反映本次预览。写入记录为历史操作，含另存与试还原，不能证明软件已可用。\r\n\r")?;
    writeln!(
        textout,
        "导出时未选 {} 项，已选但未备份 {} 项。未选内容不记录名称。\r\n\r",
        pack.apps.iter().map(|a| a.omitted).sum::<usize>(),
        pack.apps.iter().map(|a| a.failures.len()).sum::<usize>()
    )?;
    let mut owners = HashMap::<&str, Vec<(&Row, &restore::Target)>>::new();
    for (row, to) in pack.files.iter().zip(&view.targets) {
        owners.entry(&row.owner).or_default().push((row, to));
    }
    let entries = journal::entries(db, &journal::bucket(pack)?)?;
    let mut records = HashMap::new();
    for e in entries.iter() {
        records.entry(e.row.as_str()).or_insert(e.state.as_str());
    }
    for (i, (app, m)) in pack.apps.iter().zip(&view.matches).enumerate() {
        job.check()?;
        let name = if app.kind == "manual" { "自选资料".into() } else { label(&app.name) };
        writeln!(
            textout,
            "{:03}   {}   {}   {}   {}\r",
            i + 1,
            name,
            label(&app.version),
            label(&app.arch),
            m.status
        )?;
        if app.omitted > 0 || !app.failures.is_empty() {
            writeln!(textout, "      未选 {} 项   已选但未备份 {} 项\r", app.omitted, app.failures.len())?;
        }
        let Some(items) = owners.get(app.id.as_str()) else {
            writeln!(textout, "      仅清单，无可还原内容\r\n\r")?;
            continue;
        };
        let mut groups = BTreeMap::<(&str, &str, &str), usize>::new();
        for (f, t) in items {
            let state = match t.state.as_str() {
                "new" => "可恢复",
                "same" => "相同",
                "pending" => "待匹配",
                "conflict" => "有差异",
                _ => "保护中",
            };
            let last = match records.get(f.id.as_str()) {
                Some(&"ok") => "曾写入",
                Some(&"pending") => "待复核",
                Some(&"undone") => "已撤回",
                Some(&"failed") => "未完成",
                _ => "无操作记录",
            };
            *groups.entry((&f.kind, state, last)).or_default() += 1;
        }
        for ((kind, state, last), count) in groups {
            writeln!(textout, "      {kind}   {count} 项   {state}   {last}\r")?;
        }
        textout.push_str("\r\n")
    }
    job.check()?;
    let dest = folder.join(format!("AppZero-迁移核对单-{key}-{}.txt", &uid()[..6]));
    let (temp, mut output) = format::Temp::create(folder)?;
    output.write_all(textout.as_bytes())?;
    output.sync_all()?;
    drop(output);
    ensure!(
        identity(folder)?.0 == directory && format::hash(temp.path(), job)? == digest(textout.as_bytes()),
        "写入核对单失败"
    );
    temp.publish(&dest)?;
    Ok(text(dest))
}
