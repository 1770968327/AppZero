use crate::{db::Event, inventory::App, monitor::Trace, platform::*, scan::Plan};
use anyhow::{Result, ensure};
use std::{fs, io::Write, path::Path};

fn cell(s: &str) -> String {
    let safe = s.replace('"', "\"\"").replace(['\t', '\r', '\n'], " ");
    let guard = if safe.trim_start().starts_with(['=', '+', '-', '@']) { "'" } else { "" };
    format!("\"{guard}{safe}\"")
}
fn esc(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t' | '\r'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
pub fn apps(list: &[App]) -> Vec<Vec<String>> {
    let mut out = vec![
        [
            "名称",
            "版本",
            "发布者",
            "类别",
            "登记大小 (B)",
            "日期",
            "日期依据",
            "位置",
            "登记来源",
            "保护原因",
        ]
        .map(str::to_string)
        .to_vec(),
    ];
    for a in list {
        out.push(vec![
            a.name.clone(),
            a.version.clone(),
            a.publisher.clone(),
            a.kind.clone(),
            a.bytes.to_string(),
            a.installed.clone(),
            match a.date_source.as_str() {
                "registry" => "卸载登记最后修改时间",
                "package" => "软件包安装日期",
                "installed" => "软件登记安装日期",
                _ => "",
            }
            .into(),
            a.location.clone(),
            a.registry.clone(),
            a.blocked.clone(),
        ])
    }
    out
}
pub fn plan(p: &Plan) -> Vec<Vec<String>> {
    let mut out =
        vec![["软件", "分类", "路径", "占用 (B)", "项目数", "依据", "保护原因"].map(str::to_string).to_vec()];
    for i in &p.items {
        out.push(vec![
            i.app_name.clone(),
            i.kind.clone(),
            i.path.clone(),
            i.bytes.to_string(),
            i.files.to_string(),
            i.reason.clone(),
            i.blocked.clone(),
        ])
    }
    out
}
pub fn trace(t: &Trace) -> Vec<Vec<String>> {
    let mut out = vec![["时间", "类型", "变更", "路径", "关联软件"].map(str::to_string).to_vec()];
    for c in &t.changes {
        out.push(vec![
            stamp(c.time),
            c.kind.clone(),
            c.op.clone(),
            c.path.clone(),
            t.apps.iter().find(|a| a.id == c.app).map(|a| a.name.clone()).unwrap_or_default(),
        ])
    }
    for e in &t.proof {
        out.push(vec![
            stamp(e.time),
            "进程证据".into(),
            e.kind.clone(),
            e.path.clone(),
            format!("{} · PID {}", e.image, e.pid),
        ]);
    }
    out
}
pub fn history(list: &[Event]) -> Vec<Vec<String>> {
    let mut out = vec![["时间", "类型", "操作", "详情", "状态"].map(str::to_string).to_vec()];
    for e in list {
        out.push(vec![stamp(e.time), e.kind.clone(), e.title.clone(), e.detail.clone(), e.level.clone()])
    }
    out
}
pub fn save(path: &Path, rows: &[Vec<String>], format: &str) -> Result<()> {
    ensure!(path.extension().is_some_and(|e| e.eq_ignore_ascii_case(format)), "文件后缀与所选格式不符");
    plain(path)?;
    let mut out = String::new();
    match format {
        "csv" => {
            out.push('\u{feff}');
            for r in rows {
                out.push_str(&r.iter().map(|s| cell(s)).collect::<Vec<_>>().join(","));
                out.push_str("\r\n")
            }
        }
        "xml" => {
            out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<AppZero>\n");
            for r in rows.iter().skip(1) {
                out.push_str("  <Row>");
                for (k, v) in rows[0].iter().zip(r) {
                    out.push_str(&format!("<Value name=\"{}\">{}</Value>", esc(k), esc(v)))
                }
                out.push_str("</Row>\n")
            }
            out.push_str("</AppZero>");
        }
        "html" => {
            out.push_str(r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8"><title>AppZero · 净空</title><style>body{font:14px 'Segoe UI','Microsoft YaHei',sans-serif;color:#1c273c;margin:32px}table{border-collapse:collapse;width:100%}td,th{padding:11px;text-align:left;border-bottom:1px solid #e3e9f3;overflow-wrap:anywhere}th{background:#eff3ff;color:#3b47c8}tr:nth-child(odd){background:#f9fbfe}</style><h1>AppZero · 净空</h1><table>"#);
            for (i, r) in rows.iter().enumerate() {
                let tag = if i == 0 { "th" } else { "td" };
                out.push_str("<tr>");
                for v in r {
                    out.push_str(&format!("<{tag}>{}</{tag}>", esc(v)))
                }
                out.push_str("</tr>")
            }
            out.push_str("</table></html>")
        }
        _ => anyhow::bail!("未知导出格式"),
    }
    let mut f = fs::File::create_new(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::AlreadyExists {
            anyhow::anyhow!("同名文件已存在，请另存为新文件")
        } else {
            e.into()
        }
    })?;
    f.write_all(out.as_bytes())?;
    f.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn exported_data_inert() -> Result<()> {
        let f = Fixture::new()?;
        let rows = vec![vec!["名".into()], vec!["=1+1<script>".into()]];
        for ext in ["csv", "html", "xml"] {
            let p = f.root.join(format!("记录.{ext}"));
            save(&p, &rows, ext)?;
            let raw = fs::read_to_string(&p)?;
            if ext == "csv" {
                assert!(raw.contains("'=1+1"))
            } else {
                assert!(!raw.contains("<script>"))
            }
            assert!(save(&p, &rows, ext).is_err())
        }
        Ok(())
    }
}
