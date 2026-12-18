#![windows_subsystem = "windows"]

mod msi;

use anyhow::{Context, Result, ensure};
use appzero_setup::{check_path, free_bytes, regular, selected, version, wide};
use msi::{Installed, PACKAGE};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;
use windows::{
    Win32::{
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ},
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::{
            Shell::{
                FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
                ShellLink,
            },
            WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW},
        },
    },
    core::{Interface, PCWSTR, w},
};

#[derive(Default)]
struct Session {
    busy: AtomicBool,
    selection: Mutex<Option<PathBuf>>,
    complete: Mutex<Option<PathBuf>>,
}
#[derive(Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Operation {
    Install,
    Update,
    Repair,
    Remove,
    Newer,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    operation: Operation,
    folder: PathBuf,
    desktop: bool,
    menu: bool,
    previous: Option<String>,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    version: String,
    bytes: u64,
    operation: Operation,
    previous: Option<String>,
    folder: PathBuf,
    free: u64,
    desktop: bool,
    menu: bool,
    desktop_blocked: bool,
    menu_blocked: bool,
    issue: Option<String>,
    lab: bool,
}

fn as_error(e: anyhow::Error) -> String {
    format!("{e:#}")
}

fn default_path() -> Result<PathBuf> {
    #[cfg(feature = "setup-lab")]
    return Ok(std::env::current_exe()?
        .parent()
        .context("测试路径不可用")?
        .join("演练 目录")
        .join("AppZero"));
    #[cfg(not(feature = "setup-lab"))]
    Ok(dirs::data_local_dir().context("无法读取本地应用目录")?.join("Programs").join("AppZero"))
}

fn link_file(desktop: bool, folder: &Path) -> Result<PathBuf> {
    let name = if desktop { &PACKAGE.desktop } else { &PACKAGE.menu };
    let dir = if cfg!(feature = "setup-lab") {
        folder.join(if desktop { "Desktop" } else { "Menu" })
    } else {
        unsafe {
            let id = if desktop { FOLDERID_Desktop } else { FOLDERID_Programs };
            let ptr = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None)?;
            let out = ptr.to_string();
            CoTaskMemFree(Some(ptr.0 as _));
            PathBuf::from(out?)
        }
    };
    Ok(dir.join(format!("{name}.lnk")))
}

fn matches_shortcut(path: &Path, folder: &Path) -> Result<bool> {
    let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() };
    let result = (|| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let file: IPersistFile = link.cast()?;
        file.Load(PCWSTR(wide(path.to_str().context("快捷方式路径不可用")?).as_ptr()), STGM_READ)?;
        let mut target = vec![0u16; 2048];
        let mut args = vec![0u16; 1024];
        link.GetPath(&mut target, std::ptr::null_mut(), 4)?;
        link.GetArguments(&mut args)?;
        let end = target.iter().position(|&v| v == 0).unwrap_or(target.len());
        Ok(args[0] == 0
            && String::from_utf16(&target[..end])?
                .eq_ignore_ascii_case(&folder.join("AppZero.exe").to_string_lossy()))
    })();
    if initialized {
        unsafe { RoUninitialize() }
    }
    result
}

fn link_blocked(desktop: bool, folder: &Path, owned: bool) -> Result<bool> {
    let link = link_file(desktop, folder)?;
    if !regular(&link)? {
        return Ok(false);
    }
    Ok(!owned || !matches_shortcut(&link, folder)?)
}

fn inspect(session: &Session, old: Option<&Installed>) -> Result<Settings> {
    let mut desktop = true;
    let mut menu = true;
    let (folder, operation) = if let Some(item) = old {
        desktop = item.desktop;
        menu = item.menu;
        let operation = match version(&item.version)?.cmp(&version(&PACKAGE.version)?) {
            std::cmp::Ordering::Equal => Operation::Repair,
            std::cmp::Ordering::Less => Operation::Update,
            std::cmp::Ordering::Greater => Operation::Newer,
        };
        let mut folder = item.folder.clone();
        folder.set_file_name("AppZero");
        ensure!(
            item.folder == folder
                || item
                    .folder
                    .as_os_str()
                    .to_string_lossy()
                    .trim_end_matches('\\')
                    .eq_ignore_ascii_case(&folder.to_string_lossy()),
            "安装记录的路径有误"
        );
        (folder, operation)
    } else {
        (session.selection.lock().unwrap().clone().unwrap_or(default_path()?), Operation::Install)
    };
    #[cfg(feature = "setup-lab")]
    ensure!(folder == default_path()?, "此演练仅允许在独立演练目录中进行");
    let name = folder.to_str().context("无法读取目标路径")?;
    let result = check_path(name, old.is_some()).and_then(|_| free_bytes(name));
    let mut issue = result.as_ref().err().map(|e| format!("{e:#}"));
    let free = result.unwrap_or_default();
    let desk_block = link_blocked(true, &folder, desktop && old.is_some()).unwrap_or(true);
    let menu_block = link_blocked(false, &folder, menu && old.is_some()).unwrap_or(true);
    if old.is_some() && ((desktop && desk_block) || (menu && menu_block)) {
        issue = Some("同名快捷方式已被其他程序使用或无法读取，请先移开它再试".into());
    }
    Ok(Settings {
        version: PACKAGE.version.clone(),
        bytes: PACKAGE.bytes,
        operation,
        previous: old.map(|i| i.version.clone()),
        folder,
        free,
        desktop: desktop && !desk_block,
        menu: menu && !menu_block,
        desktop_blocked: desk_block,
        menu_blocked: menu_block,
        issue,
        lab: cfg!(feature = "setup-lab"),
    })
}
#[tauri::command]
async fn read_setup(state: State<'_, Session>) -> Result<Settings, String> {
    let old = msi::installed().map_err(as_error)?;
    inspect(&state, old.as_ref()).map_err(as_error)
}

#[tauri::command]
async fn choose_folder(window: WebviewWindow, state: State<'_, Session>) -> Result<Option<Settings>, String> {
    if state.busy.load(Ordering::Acquire) || msi::installed().map_err(as_error)?.is_some() {
        return Err("当前无法更改目录".into());
    }
    let last = state.selection.lock().unwrap().clone().unwrap_or(default_path().map_err(as_error)?);
    let mut dialog =
        window.dialog().file().set_title("选择安装位置，将自动创建 AppZero 子目录").set_parent(&window);
    if let Some(p) = last.parent().and_then(|p| p.ancestors().find(|p| p.is_dir())) {
        dialog = dialog.set_directory(p)
    }
    let Some(path) = dialog.blocking_pick_folder() else { return Ok(None) };
    let path = selected(&path.into_path().map_err(|_| "请选择本机文件夹")?);
    if state.busy.load(Ordering::Acquire) {
        return Err("正在处理另一个操作".into());
    }
    *state.selection.lock().unwrap() = Some(path);
    Ok(Some(inspect(&state, None).map_err(as_error)?))
}
#[tauri::command]
async fn inspect_folder(state: State<'_, Session>) -> Result<Settings, String> {
    *state.selection.lock().unwrap() = None;
    read_setup(state).await
}

fn commit(app: &AppHandle, plan: Plan) -> Result<bool> {
    let state = app.state::<Session>();
    msi::progress(app, "check");
    let old = msi::installed()?;
    let settings = inspect(&state, old.as_ref())?;
    ensure!(
        settings.folder == plan.folder
            && plan.previous == settings.previous
            && (settings.operation == plan.operation
                || (plan.operation == Operation::Remove && old.is_some()))
            && plan.operation != Operation::Newer,
        "安装状态已变化，请刷新重试"
    );
    if let Some(reason) = &settings.issue {
        anyhow::bail!("{reason}")
    }
    if plan.operation != Operation::Remove {
        ensure!(settings.free >= settings.bytes, "目标驱动器空间不足，请更换安装目录");
        ensure!(!plan.menu || !settings.menu_blocked, "开始菜单中有同名快捷方式");
        ensure!(!plan.desktop || !settings.desktop_blocked, "桌面有同名快捷方式");
        if plan.operation == Operation::Repair {
            ensure!(
                settings.menu == plan.menu && settings.desktop == plan.desktop,
                "修复将保留原有快捷方式选项"
            )
        }
    }
    *state.complete.lock().unwrap() = None;
    let restart = msi::transact(app, &plan, &settings, old.as_ref())?;
    if !restart && plan.operation != Operation::Remove {
        *state.complete.lock().unwrap() = Some(settings.folder);
    }
    Ok(restart)
}
#[tauri::command]
async fn apply_setup(app: AppHandle, plan: Plan) -> Result<bool, String> {
    let state = app.state::<Session>();
    state
        .busy
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .map_err(|_| "另一个操作正在进行")?;
    let handle = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || commit(&handle, plan)).await;
    state.busy.store(false, Ordering::Release);
    result.map_err(|_| "操作意外中断，请检查安装状态")?.map_err(as_error)
}

#[tauri::command]
async fn start_installed(state: State<'_, Session>) -> Result<(), String> {
    let folder = state.complete.lock().unwrap().clone().ok_or("请先完成安装")?;
    let file = folder.join("AppZero.exe");
    msi::verify_exe(&file).map_err(as_error)?;
    if !cfg!(feature = "setup-lab") {
        std::process::Command::new(&file)
            .current_dir(&folder)
            .spawn()
            .map_err(|e| format!("启动失败，请手动打开净空（{e}）"))?;
    }
    Ok(())
}

fn run() -> Result<()> {
    #[cfg(not(feature = "setup-lab"))]
    ensure!(PACKAGE.upgrade == "{FA2A8983-BD79-5C84-9483-6D9C1636A8F5}", "安装包标识错误");
    #[cfg(feature = "setup-lab")]
    ensure!(PACKAGE.upgrade == "{26BB950D-3874-5CD3-92A6-252E213C7502}", "演练包标识错误");
    ensure!(PACKAGE.version == env!("CARGO_PKG_VERSION"), "安装包版本不一致");
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .manage(Session::default())
        .invoke_handler(tauri::generate_handler![
            read_setup,
            choose_folder,
            inspect_folder,
            apply_setup,
            start_installed
        ])
        .setup(|app| {
            let window = app.get_webview_window("main").ok_or("窗口创建失败")?;
            window.show()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.state::<Session>().busy.load(Ordering::Acquire)
            {
                api.prevent_close();
                msi::progress(window.app_handle(), "busy")
            }
        })
        .run(tauri::generate_context!())?;
    Ok(())
}
fn main() {
    if tauri::webview_version().is_err() {
        use windows::Win32::UI::{
            Shell::ShellExecuteW,
            WindowsAndMessaging::{IDYES, MB_ICONINFORMATION, MB_YESNO, SW_SHOWNORMAL},
        };
        unsafe {
            if MessageBoxW(
                None,
                w!(
                    "安装程序和净空需要 Microsoft Edge WebView2 Runtime。\n\n是否打开微软官方下载页？安装 Evergreen 运行时后，请重新打开本程序。"
                ),
                w!("AppZero 净空 · 需要 WebView2"),
                MB_YESNO | MB_ICONINFORMATION,
            ) == IDYES
            {
                ShellExecuteW(
                    None,
                    w!("open"),
                    w!("https://developer.microsoft.com/microsoft-edge/webview2/"),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                );
            }
        }
        std::process::exit(1);
    }
    if let Err(error) = run() {
        let detail = wide(&format!(
            "无法打开净空安装程序。\n\n{error:#}\n\n请确认已安装 Microsoft Edge WebView2 Runtime，然后重新打开安装程序。"
        ));
        unsafe {
            let _ = MessageBoxW(
                None,
                PCWSTR(detail.as_ptr()),
                w!("AppZero 净空 · 安装程序"),
                MB_OK | MB_ICONERROR,
            );
        }
        std::process::exit(1)
    }
}
