#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[cfg(feature = "acceptance")]
mod acceptance;
mod admin;
mod assist;
mod companion;
mod db;
mod deferred;
mod desktop;
mod discover;
mod engine;
mod evidence;
mod execute;
mod export;
mod family;
#[cfg(any(test, feature = "lab"))]
mod fixtures;
mod games;
mod icons;
mod inventory;
mod locations;
mod mods;
mod monitor;
mod orphans;
mod platform;
mod recycle;
mod registry;
mod relations;
mod relocate;
mod reset;
mod rules;
mod running;
mod scan;
mod startup;
mod task;
mod trail;
mod transfer;
mod tree;
mod typefaces;
mod vault;
mod video;
mod volume;
use engine::{Engine, cancel_task, request, set_exit_guard};
use platform::wide;
use std::sync::{Arc, Weak};

fn run() -> anyhow::Result<()> {
    #[cfg(feature = "acceptance")]
    let started = std::time::Instant::now();
    #[cfg(feature = "lab")]
    let engine = {
        if std::env::args().nth(1).as_deref() == Some("--fixture-chain") {
            return fixtures::chain(false);
        }
        if std::env::args().nth(1).as_deref() == Some("--fixture-late") {
            return fixtures::chain(true);
        }
        if std::env::args().nth(1).as_deref() == Some("--fixture-setup") {
            return fixtures::setup_fixture(false);
        }
        if std::env::args().nth(1).as_deref() == Some("--fixture-complete") {
            return fixtures::setup_fixture(true);
        }
        if std::env::args().nth(1).as_deref() == Some("--fixture-remove") {
            return fixtures::mock_uninstall();
        }
        if std::env::args().nth(1).as_deref() == Some("--fixture-cancel") {
            std::process::exit(1602)
        }
        let f = fixtures::Fixture::new()?;
        f.seed()?;
        let mut e = Engine::new(f.sys.clone())?;
        e.fixture = Some(f);
        #[cfg(debug_assertions)]
        if std::env::args().nth(1).as_deref() == Some("--lab-transport") {
            return fixtures::transport(e);
        }
        e
    };
    #[cfg(not(feature = "lab"))]
    let engine = {
        let sys = platform::System::production()?;
        #[cfg(feature = "acceptance")]
        let sys = acceptance::system(sys)?;
        Engine::new(sys)?
    };
    // Tauri and WebView2 may retain callbacks until process teardown. Keep
    // the engine owner on this stack so an idle exit also closes SQLite.
    let shared = Arc::new(engine);
    let app = tauri::Builder::default();
    #[cfg(not(any(feature = "lab", feature = "acceptance")))]
    let app = app.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
        use tauri::{Emitter, Manager};
        desktop::show_main(app);
        if let Some(intent) = desktop::parse(args)
            && let Some(engine) = app.state::<Weak<Engine>>().upgrade()
        {
            *engine.intent.lock().unwrap() = Some(intent);
            let _ = app.emit_to("main", "app-intent", ());
        }
    }));
    let app = app
        .plugin(tauri_plugin_dialog::init())
        .manage(Arc::downgrade(&shared))
        .setup(|app| {
            use tauri::Manager;
            // WebView2 creation pumps Win32 messages before Tauri has
            // registered the window. Only expose a fully closable HWND.
            let main = app.get_webview_window("main").ok_or("找不到主窗口")?;
            main.show()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![request, cancel_task, set_exit_guard])
        .on_page_load(|webview, payload| {
            use tauri::Manager;
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started)
                && let Some(engine) = webview.state::<Weak<Engine>>().upgrade()
            {
                // A reload abandons renderer-only dialogs, never a native job.
                engine.set_ui_guard(false);
            }
        })
        .on_window_event(|win, event| {
            use tauri::{Emitter, Manager};
            // Let Tauri close the last window normally. A JS close listener
            // vetoes that path and otherwise needs the unguarded destroy API.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && let Some(engine) = win.state::<Weak<Engine>>().upgrade()
                && let Err(reason) = engine.prepare_exit()
            {
                api.prevent_close();
                let _ = win.emit_to("main", "exit-blocked", reason);
            }
            if let tauri::WindowEvent::Focused(focused) = event
                && let Some(w) = win.get_webview_window("main")
            {
                desktop::economy(&w, !focused)
            }
        })
        .build(tauri::generate_context!())?;
    #[cfg(feature = "acceptance")]
    acceptance::watch(app.handle().clone(), started);
    app.run_return(|_, _| {});
    drop(shared);
    Ok(())
}

fn main() {
    #[cfg(not(any(feature = "lab", feature = "acceptance")))]
    if std::env::args_os().nth(1).is_some_and(|a| a == "--approved-action") {
        let args = std::env::args_os().collect::<Vec<_>>();
        let success =
            args.len() == 4 && admin::worker(&args[2].to_string_lossy(), &args[3].to_string_lossy()).is_ok();
        std::process::exit(if success { 0 } else { 1 });
    }
    if let Err(e) = run() {
        let reason = format!(
            "净空无法启动。\n\n{e:#}\n\n如果系统缺少 Microsoft Edge WebView2 Runtime，请安装官方 Evergreen 运行时后再试。"
        );
        #[cfg(feature = "lab")]
        if std::env::args().nth(1).is_some_and(|a| a.starts_with("--fixture-") || a == "--lab-transport") {
            eprintln!("{e:#}");
            std::process::exit(1)
        }
        use windows::{
            Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
            core::PCWSTR,
        };
        unsafe {
            let _ = MessageBoxW(
                None,
                PCWSTR(wide(reason).as_ptr()),
                PCWSTR(wide("AppZero · 净空").as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
        std::process::exit(1)
    }
}
