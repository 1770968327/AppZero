//! Explicit desktop integration. Launch arguments only route to an inspection
//! or installer confirmation. Nothing passed on a command line is uninstalled.
use crate::{
    db::Db,
    platform::*,
    registry::{self, Tree, Value},
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{env, path::Path};
use tauri::{
    AppHandle, Emitter, Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, TrayIconBuilder, TrayIconEvent},
};
use winreg::{enums::KEY_READ, types::ToRegValue};

#[derive(Clone, Serialize)]
pub struct Intent {
    pub kind: String,
    pub paths: Vec<String>,
}
pub fn parse(args: Vec<String>) -> Option<Intent> {
    let mut params = args.into_iter().skip(1);
    let first = params.next()?;
    if matches!(first.to_ascii_lowercase().as_str(), "/store_apps" | "--store-apps") {
        return Some(Intent { kind: "store".into(), paths: vec![] });
    }
    if first == "--review-locked" {
        return Some(Intent { kind: "vault".into(), paths: vec![] });
    }
    let setup = first == "--track-install";
    let paths = std::iter::once(first)
        .chain(params)
        .filter(|s| local_path(Path::new(s)) && !s.contains(['\0', '\n', '\r']))
        .take(30)
        .collect::<Vec<_>>();
    if paths.is_empty() || setup && paths.len() != 1 {
        return None;
    }
    Some(Intent { kind: if setup { "track" } else { "lookup" }.into(), paths })
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        economy(&w, false);
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}
pub fn tray(app: &AppHandle, hide: bool) -> Result<()> {
    if !hide {
        if app.tray_by_id("trace").is_some() {
            show_main(app);
            let _ = app.remove_tray_by_id("trace");
        }
        return Ok(());
    }
    if app.tray_by_id("trace").is_none() {
        let view = MenuItem::with_id(app, "view", "查看安装跟踪", true, None::<&str>)?;
        let finish = MenuItem::with_id(app, "finish", "结束并保存…", true, None::<&str>)?;
        let menu = Menu::with_items(app, &[&view, &finish])?;
        let icon = app.default_window_icon().context("找不到程序图标")?.clone();
        TrayIconBuilder::with_id("trace")
            .tooltip("AppZero 轻卸 · 正在跟踪安装")
            .icon(icon)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .on_menu_event(|app, event| {
                if matches!(event.id.0.as_str(), "view" | "finish") {
                    show_main(app);
                    let _ = app.emit_to("main", "trace-tray", event.id.0.as_str());
                }
            })
            .on_tray_icon_event(|tray, event| {
                if matches!(event, TrayIconEvent::DoubleClick { button: MouseButton::Left, .. }) {
                    show_main(tray.app_handle());
                    let _ = tray.app_handle().emit_to("main", "trace-tray", "view");
                }
            })
            .build(app)?;
    }
    let w = app.get_webview_window("main").context("找不到主窗口")?;
    w.hide()?;
    economy(&w, true);
    Ok(())
}

const FILE_MENU: &str = r"HKCU\Software\Classes\*\shell\AppZero.FileOwner";
const KEYS: [&str; 3] = [
    r"HKCU\Software\Classes\exefile\shell\AppZero.Track",
    r"HKCU\Software\Classes\Msi.Package\shell\AppZero.Track",
    r"HKCU\Software\Classes\Directory\shell\AppZero.Inspect",
];
fn definition(index: usize, exe: &str) -> Tree {
    branded_menu(index, exe, "轻卸")
}
fn branded_menu(index: usize, exe: &str, name: &str) -> Tree {
    let mut tree = Tree::default();
    let mut cmd = Tree::default();
    let (label, arg) = if index == 3 {
        (format!("用{name}查文件归属"), "--inspect")
    } else if index == 2 {
        (format!("使用{name}识别软件"), "--inspect")
    } else {
        (format!("使用{name}跟踪安装"), "--track-install")
    };
    let value = |s: &str| Value::from_raw(s.to_reg_value());
    tree.values.insert("".into(), value(&label));
    tree.values.insert("Icon".into(), value(&format!(r#""{exe}",0"#)));
    tree.values.insert("AppZeroOwner".into(), value(exe));
    cmd.values.insert("".into(), value(&format!(r#""{exe}" {arg} "%1""#)));
    tree.children.insert("command".into(), cmd);
    tree
}
#[derive(Serialize)]
pub struct Integration {
    enabled: bool,
    partial: bool,
    repairable: bool,
    location: String,
}
const DIRECTORY_MENU: &str = r"HKCU\Software\Classes\Directory\shell\AppZero.FileOwner";
fn repairable_menu(index: usize, prior: &Tree, current: &str) -> bool {
    use winreg::types::FromRegValue;
    let Some(value) = prior.values.get("AppZeroOwner") else { return false };
    let Some(path) = value.raw().ok().and_then(|r| String::from_reg_value(&r).ok()) else { return false };
    // The old label is repairable only when the entire registered menu still matches.
    let legacy = *prior == branded_menu(index, &path, "净空");
    if path == current {
        return legacy;
    }
    let p = Path::new(&path);
    p.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe"))
        && plain(p).is_ok()
        && p.ancestors().last().is_some_and(Path::is_dir)
        && matches!(p.try_exists(), Ok(false))
        && (legacy || *prior == definition(index, &path))
}
pub fn integration(sys: &System, db: &Db, enable: Option<bool>) -> Result<Integration> {
    menus(sys, db, enable, false)
}
pub fn menus(sys: &System, db: &Db, enable: Option<bool>, files: bool) -> Result<Integration> {
    manage(sys, db, enable, files, false)
}
pub fn manage(sys: &System, db: &Db, enable: Option<bool>, files: bool, repair: bool) -> Result<Integration> {
    let path = text(env::current_exe()?);
    let mut keys = vec![];
    let list: &[&str] = if files { &[FILE_MENU, DIRECTORY_MENU] } else { &KEYS };
    let mut can_fix = true;
    let mut mismatched = false;
    for (i, key) in list.iter().enumerate() {
        let index = if files { 3 } else { i };
        let expected = definition(index, &path);
        let existing = match sys.reg(key, KEY_READ) {
            Ok(_) => Some(registry::snapshot(sys, key)?),
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|v| v.kind() == std::io::ErrorKind::NotFound) =>
            {
                None
            }
            Err(e) => return Err(e),
        };
        if let Some(before) = &existing
            && *before != expected
        {
            mismatched = true;
            can_fix &= repairable_menu(index, before, &path)
        }
        keys.push((*key, expected, existing));
    }
    let enabled = keys.iter().all(|(_, data, tree)| tree.as_ref() == Some(data));
    let partial = !enabled && keys.iter().any(|(_, _, v)| v.is_some());
    if let Some(desired) = enable {
        ensure!(can_fix && (!mismatched || repair), "另一副本仍存在或菜单已被修改，原内容受到保护");
        ensure!(!repair || partial, "菜单状态已变化，请刷新");
        registry::menus(sys, &keys, desired)?;
        let _ = db.log(
            "settings",
            if repair {
                "已修复资源管理器菜单"
            } else if desired {
                "已添加资源管理器菜单"
            } else {
                "已移除资源管理器菜单"
            },
            &path,
            "",
            "ok",
        );
        return menus(sys, db, None, files);
    }
    Ok(Integration { enabled, partial, repairable: partial && can_fix, location: path })
}

/// Ask Evergreen to release caches while inactive. Older WebView2 runtimes
/// can lack ICoreWebView2_19, in which case the default policy is preserved.
/// No suspension: background install observation remains live.
pub fn economy(window: &tauri::WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows::core::Interface;
    let _ = window.with_webview(move |w| unsafe {
        if let Ok(web) = w.controller().CoreWebView2()
            && let Ok(web) = web.cast::<ICoreWebView2_19>()
        {
            let _ = web.SetMemoryUsageTargetLevel(if low {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
            } else {
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    use std::fs;
    #[test]
    fn old_brand_menus_require_explicit_repair_and_exact_ownership() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let exe = text(env::current_exe()?);
        for (files, key, index) in [(false, KEYS[0], 0), (true, FILE_MENU, 3)] {
            let old = branded_menu(index, &exe, "净空");
            registry::restore(sys, key, &old)?;
            assert!(menus(sys, &db, None, files)?.repairable);
            assert!(menus(sys, &db, Some(true), files).is_err());
            assert_eq!(registry::snapshot(sys, key)?, old);
            assert!(manage(sys, &db, Some(true), files, true)?.enabled);
            assert_eq!(registry::snapshot(sys, key)?, definition(index, &exe));
            menus(sys, &db, Some(false), files)?;
        }
        let mut changed = branded_menu(2, &exe, "净空");
        changed.children.clear();
        assert!(!repairable_menu(2, &changed, &exe));
        Ok(())
    }
    #[test]
    fn repair_only_a_complete_stale_menu_definition() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        integration(sys, &db, Some(true))?;
        let old = f.root.join("旧版.exe");
        fs::write(&old, b"fixture")?;
        registry::restore(sys, FILE_MENU, &definition(3, &text(&old)))?;
        assert!(!menus(sys, &db, None, true)?.repairable);
        fs::remove_file(old)?;
        assert!(menus(sys, &db, None, true)?.repairable);
        assert!(menus(sys, &db, Some(true), true).is_err());
        assert!(manage(sys, &db, Some(true), true, true)?.enabled);
        assert!(sys.reg(DIRECTORY_MENU, KEY_READ).is_ok());
        menus(sys, &db, Some(false), true)?;
        assert!(integration(sys, &db, None)?.enabled);
        Ok(())
    }
    #[test]
    fn cli_never_performs_an_uninstall() {
        let args = |s: &str| vec!["AppZero.exe".into(), s.to_string()];
        assert!(parse(args("--remove")).is_none());
        assert_eq!(parse(args("/store_apps")).unwrap().kind, "store");
        let mut cmd = args("--track-install");
        cmd.push(r"C:\apps\setup.exe".into());
        assert_eq!(parse(cmd).unwrap().kind, "track");
        assert!(parse(args(r"\\server\apps\setup.exe")).is_none());
    }
    #[test]
    fn integration_is_opt_in_and_preserves_other_values() -> Result<()> {
        let f = Fixture::new()?;
        let s = &f.sys;
        let db = Db::open(s)?;
        assert!(!integration(s, &db, None)?.enabled);
        assert!(integration(s, &db, Some(true))?.enabled);
        assert!(!integration(s, &db, Some(false))?.enabled);
        integration(s, &db, Some(true))?;
        f.reg(KEYS[1])?.set_value("ThirdParty", &"custom")?;
        assert!(integration(s, &db, Some(false)).is_err());
        assert_eq!(f.reg(KEYS[1])?.get_value::<String, _>("ThirdParty")?, "custom");
        Ok(())
    }
}
