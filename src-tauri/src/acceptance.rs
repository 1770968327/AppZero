//! Compiled only for interactive-shell acceptance tests. Exits itself, reads
//! a handful of counters in our renderer and captures its embedded WebView.
//! The output folder is fixed relative to our QA binary, never a user argument.
use crate::platform::*;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::PathBuf,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::{
    CapturePreviewCompletedHandler,
    Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
};
use windows::Win32::{
    Foundation::HGLOBAL,
    System::{
        Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream},
        Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    },
};

fn folder() -> Result<PathBuf> {
    let exe = env::current_exe()?;
    let parent = exe.parent().context("missing parent")?;
    let dir =
        if parent.ends_with("native-portable") { parent.parent().context("missing parent")? } else { parent };
    ensure!(
        dir.ends_with(".checks")
            && exe.file_name().unwrap_or_default().eq_ignore_ascii_case("AppZero-acceptance.exe"),
        "must run under .checks as AppZero-acceptance.exe"
    );
    plain(dir)?;
    Ok(dir.to_owned())
}
pub fn system(mut sys: System) -> Result<System> {
    sys.data = folder()?.join("acceptance-data");
    Ok(sys)
}
pub fn watch(app: AppHandle, start: Instant) {
    thread::spawn(move || {
        let result = (|| -> Result<()> {
            let report = run(&app, start)?;
            let dir = folder()?;
            fs::write(dir.join("native.json"), report.to_string())?;
            // Do not let the test runner make an unclosable app look healthy.
            // The process should exit naturally before this thread wakes up.
            app.get_webview_window("main")
                .context("missing window before exit")?
                .eval("document.querySelector('.close-win')?.click()")?;
            thread::sleep(Duration::from_secs(6));
            anyhow::bail!("clicking the title-bar close button did not exit")
        })();
        if let Ok(dir) = folder() {
            let _ = fs::write(dir.join("native.json"), json!({"error":format!("{result:?}")}).to_string());
        }
        app.exit(2)
    });
}
fn inspect(win: &WebviewWindow) -> Result<Value> {
    let (tx, rx) = mpsc::channel();
    win.eval_with_callback(
        r#"(()=>({
   head:document.querySelector('h1')?.innerText,
   ready:!!document.querySelector('.app-row'),
   refreshing:!!document.querySelector('.subtitle .spin'),
   time:Math.round(performance.now()),
   rows:document.querySelectorAll('.app-row').length,
   icons:document.querySelectorAll('.app-row .has-icon').length,
   reduced:matchMedia('(prefers-reduced-motion: reduce)').matches,
   motionOff:document.documentElement.classList.contains('motion-off'),
   warning:!!document.querySelector('.note.warn,.error-toast'),
   count:Number(document.querySelector('.subtitle .num')?.textContent.replaceAll(',','')),
   fontSize:document.body?getComputedStyle(document.body).fontSize:null,
   fontsLoaded:Array.from(document.fonts||[]).filter(f=>f.family==='AZRound'&&f.status==='loaded').length,
   width:innerWidth,height:innerHeight
 }))()"#,
        move |v| {
            let _ = tx.send(v);
        },
    )?;
    let result = rx.recv_timeout(Duration::from_secs(3))?;
    // WebView2 can complete an early script with an empty response during first navigation.
    if result.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&result).context("startup inspection")
}
fn capture(win: &WebviewWindow) -> Result<()> {
    let path = folder()?.join("native.png");
    let (tx, rx) = mpsc::channel();
    win.with_webview(move |w| unsafe {
        let handle = || -> windows::core::Result<()> {
            let web = w.controller().CoreWebView2()?;
            let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let output = stream.clone();
            let done = tx.clone();
            let callback = CapturePreviewCompletedHandler::create(Box::new(move |result| {
                let res = (|| -> Result<()> {
                    result?;
                    let global = GetHGlobalFromStream(&output)?;
                    let ptr = GlobalLock(global);
                    ensure!(!ptr.is_null(), "capture memory unavailable");
                    let size = GlobalSize(global);
                    let bytes = std::slice::from_raw_parts(ptr as *const u8, size);
                    let saved = fs::write(&path, bytes);
                    let _ = GlobalUnlock(global);
                    saved?;
                    Ok(())
                })();
                let _ = done.send(res);
                Ok(())
            }));
            web.CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &callback)
        };
        if let Err(e) = handle() {
            let _ = tx.send(Err(e.into()));
        }
    })?;
    rx.recv_timeout(Duration::from_secs(6))?
}
fn run(app: &AppHandle, start: Instant) -> Result<Value> {
    let win = loop {
        if let Some(win) = app.get_webview_window("main") {
            break win;
        }
        ensure!(start.elapsed().as_secs() < 10, "missing webview");
        thread::sleep(Duration::from_millis(12));
    };
    let mut first = 0;
    for _ in 0..180 {
        let data = inspect(&win).context("initial document")?;
        if data["ready"] == true {
            if first == 0 {
                first = start.elapsed().as_millis()
            }
            if data["refreshing"] == false {
                let loaded = start.elapsed().as_millis();
                thread::sleep(Duration::from_millis(1250));
                let info = inspect(&win)?;
                let capture = capture(&win).map_or_else(|e| e.to_string(), |()| "ok".to_owned());
                let visible_memory = memory()?;
                // Check both built-in fonts and a local OS font under the real CSP. No preference is written.
                probe(
                    &win,
                    r#"(()=>{window.__sampleFont='loading'; Promise.all([400,500,700].map(w=>document.fonts.load(w+' 16px AZRound','轻卸 AppZero 01')).concat([new FontFace('CheckLocal','local("Segoe UI")').load()])).then(()=>window.__sampleFont='ok',()=>window.__sampleFont='error');return true})()"#,
                )?;
                let mut face_status = Value::Null;
                for _ in 0..60 {
                    face_status =
                        probe(&win, "({status:window.__sampleFont})").context("font probe")?["status"]
                            .clone();
                    if face_status != "loading" {
                        break;
                    }
                    thread::sleep(Duration::from_millis(45));
                }
                let pages = walk_views(&win).context("view checks")?;
                // Repeat in the same WebView so the report separates first-use
                // costs from an ordinary page change after returning home.
                let revisits = walk_views(&win).context("repeated view checks")?;
                let success = pages.iter().chain(&revisits).all(|p| {
                    p["ready"] == true && p["view"]["error"] == false && p["view"]["overflow"] == false
                });
                let visited = memory()?;
                let drop_checks = exercise_drop(&win).unwrap_or_else(|e| json!({"error":e.to_string()}));
                win.hide()?;
                crate::desktop::economy(&win, true);
                thread::sleep(Duration::from_millis(2250));
                let hidden = memory()?;
                return Ok(
                    json!({"view":info,"fontCheck":face_status,"firstMs":first,"completeMs":loaded,"screenshot":capture,"memory":visible_memory,"walkPassed":success,"pages":pages,"revisits":revisits,"visited":visited,"hidden":hidden,"dropChecks":drop_checks}),
                );
            }
        }
        thread::sleep(Duration::from_millis(55));
    }
    anyhow::bail!("no rows after launch")
}

/// A point-in-time measure restricted to this instance and its child tree.
/// Aggregate working set may double count shared pages; private commit does not.
fn memory() -> Result<Value> {
    use std::{collections::HashSet, mem::size_of};
    use windows::Win32::{
        Foundation::CloseHandle,
        System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
    };
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)?;
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut snapshot = vec![];
        if Process32FirstW(h, &mut p).is_ok() {
            loop {
                snapshot.push((p.th32ProcessID, p.th32ParentProcessID));
                if Process32NextW(h, &mut p).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(h);
        let pid = std::process::id();
        let mut ids = HashSet::from([pid]);
        loop {
            let old = ids.len();
            for (child, parent) in &snapshot {
                if ids.contains(parent) {
                    ids.insert(*child);
                }
            }
            if old == ids.len() {
                break;
            }
        }
        let (mut host, mut rss, mut commit, mut read) = (0usize, 0usize, 0usize, 0);
        for id in &ids {
            if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, *id)
            {
                let mut m = PROCESS_MEMORY_COUNTERS_EX {
                    cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
                    ..Default::default()
                };
                if K32GetProcessMemoryInfo(process, (&mut m as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), m.cb)
                    .as_bool()
                {
                    rss += m.WorkingSetSize;
                    commit += m.PrivateUsage;
                    read += 1;
                    if *id == pid {
                        host = m.PrivateUsage
                    }
                }
                let _ = CloseHandle(process);
            }
        }
        Ok(
            json!({"count":ids.len(),"measured":read,"workingSetBytes":rss,"privateBytes":commit,"hostPrivateBytes":host}),
        )
    }
}

/// This test-only renderer visits read-only views via the same React buttons
/// used in production. It never automates Windows dialogs or another app.
fn probe(win: &WebviewWindow, script: &str) -> Result<Value> {
    let (tx, rx) = mpsc::channel();
    win.eval_with_callback(script.to_string(), move |value| {
        let _ = tx.send(value);
    })?;
    let json = rx.recv_timeout(Duration::from_secs(3))?;
    Ok(serde_json::from_str(&json)?)
}
fn walk_views(win: &WebviewWindow) -> Result<Vec<Value>> {
    let mut reports = vec![];
    for (page, tab) in [
        ("软件管理", "商店应用"),
        ("软件管理", "系统与隐藏"),
        ("软件管理", "回收站"),
        ("残留扫描", ""),
        ("游戏与 MOD", ""),
        ("视频管理", ""),
        ("空间分析", ""),
        ("软件管理", "安装跟踪"),
        ("启动与后台", ""),
        ("启动与后台", "计划任务"),
        ("启动与后台", "系统服务"),
        ("恢复与记录", "恢复中心"),
        ("恢复与记录", "操作时间线"),
        ("搬家与备份", ""),
        ("偏好设置", ""),
        ("软件管理", "全部软件"),
    ] {
        let start = Instant::now();
        let section = matches!(tab, "安装跟踪" | "恢复中心" | "操作时间线");
        let heading = if page == "游戏与 MOD" { "本地游戏" } else { page };
        let group = if section { ".section-tabs" } else { ".tabs" };
        let script = format!(
            r#"(()=>{{
                const nav = document.querySelector('.nav-btn[title="{page}"]')
                if (!nav) return false
                if (!'{tab}') window.azMeasure('{heading}')
                if (!nav.hasAttribute('aria-current')) nav.click()
                return true
            }})()"#
        );
        // Sample during the transition. An overflow that disappears before the
        // readiness probe can still flash a native scrollbar in WebView2.
        probe(
            win,
            r#"(() => {
              const result = window.azHighlight = { frames: 0, x: 0, y: 0, maxGapMs: 0 }
              let title, group, tab, start, last
              window.azMeasure = (heading, selector, label) => {
                title = heading
                group = selector
                tab = label
                start = last = performance.now()
              }
              function sample() {
                result.frames++
                const now = performance.now()
                if (last != null && last - start < 500) {
                  result.maxGapMs = Math.max(result.maxGapMs, Math.round(now - last))
                  last = now
                  const page = document.querySelector('.page:not([inert])')
                  if (result.firstContentMs == null && page?.querySelector('h1')?.innerText === title) {
                    const selected = tab && page.querySelector(group + ' button[aria-pressed=true]')
                    if (!tab || (selected?.querySelector('span:not(.live-dot)') || selected)?.innerText.trim() === tab)
                      result.firstContentMs = Math.round(now - start)
                  }
                }
                for (const el of document.querySelectorAll('.sidebar nav, .page:not([inert]) :is(.section-tabs,.tabs)')) {
                  result.x = Math.max(result.x, el.scrollWidth - el.clientWidth)
                  result.y = Math.max(result.y, el.scrollHeight - el.clientHeight)
                }
                window.azFrame = requestAnimationFrame(sample)
              }
              window.azFrame = requestAnimationFrame(sample)
              return true
            })()"#,
        )?;
        let mut clicked = probe(win, &script)?;
        if !tab.is_empty() && clicked == true {
            let select = format!(
                r#"(()=>{{
                    const nav = document.querySelector('.nav-btn[aria-current=page]')
                    if (nav?.title !== '{page}') return false
                    const tabs = document.querySelectorAll('.page:not([inert]) {group} button')
                    const button = [...tabs].find(b => (b.querySelector('span:not(.live-dot)') || b).innerText.trim() === '{tab}')
                    if (button) {{
                      window.azMeasure('{heading}', '{group}', '{tab}')
                      button.click()
                    }}
                    return !!button
                }})()"#
            );
            // The page can be lazy-loaded, and its inert predecessor can still
            // contain a button with the same label while the transition ends.
            for _ in 0..30 {
                thread::sleep(Duration::from_millis(40));
                clicked = probe(win, &select)?;
                if clicked == true {
                    break;
                }
            }
        }
        thread::sleep(Duration::from_millis(360));
        for pass in 0..26 {
            thread::sleep(Duration::from_millis(95));
            let state = probe(
                win,
                r#"(()=>({
       page:document.querySelector('.page:not([inert]) h1')?.innerText,
       section:document.querySelector('.page:not([inert]) .section-tabs button[aria-pressed=true]')?.innerText.trim(),
       tab:document.querySelector('.page:not([inert]) .tabs button[aria-pressed=true] span')?.innerText,
       loading:!!document.querySelector('.page:not([inert]) .loading'),
       error:!!document.querySelector('.error-toast,.toast.error,.error-state,.bin-warning'),
       errorText:document.querySelector('.error-toast,.toast.error,.error-state')?.innerText.slice(0,110),
       rows:document.querySelectorAll('.app-row,.tool-row').length,
       tiles:document.querySelectorAll('.game-tile').length,
       printed:document.querySelectorAll('.game-tile .foil-art').length,
       posters:document.querySelectorAll('.game-picture[data-loaded]').length,
       highlight:window.azHighlight,
       overflow:document.documentElement.scrollWidth>innerWidth || !window.azHighlight.frames ||
         window.azHighlight.x>0 || window.azHighlight.y>0
     }))()"#,
            )?;
            let selected = if section { &state["section"] } else { &state["tab"] };
            let ready =
                state["page"] == heading && (tab.is_empty() || *selected == tab) && state["loading"] == false;
            if ready || pass == 25 || clicked == false {
                probe(win, "cancelAnimationFrame(window.azFrame); true")?;
                reports.push(json!({"target":if tab.is_empty(){page}else{tab},"ready":ready&&clicked==true,"ms":start.elapsed().as_millis(),"view":state}));
                break;
            }
        }
    }
    Ok(reports)
}

/// Test files live beside, never inside, the standalone binary's directory.
/// No production action can be performed by this harness. Throttle one
/// small preview so a cancellation can traverse the actual Tauri channel.
pub fn sample_request(r: &crate::engine::Request, job: &crate::task::Job) -> Result<bool> {
    let root = folder()?.join("native-drop");
    match r.op.as_str() {
        "lookup" => Ok(within(&r.path, &root) && local_path(std::path::Path::new(&r.path))),
        "profiles" => Ok(!r.paths.is_empty()
            && r.paths.iter().all(|p| within(p, &root) && local_path(std::path::Path::new(p)))),
        "discover" if r.paths == [text(&root)] => {
            for i in 0..90 {
                job.report("测试取消通道", "受控的测试目录", i, 90);
                thread::sleep(Duration::from_millis(20));
                job.check()?;
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}
fn sample_files() -> Result<Vec<String>> {
    use windows::{
        Win32::{
            System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile},
            UI::Shell::{IShellLinkW, ShellLink},
        },
        core::{Interface, PCWSTR},
    };
    let root = folder()?.join("native-drop");
    let dir = root.join("Demo Draw");
    plain(&dir)?;
    fs::create_dir_all(&dir)?;
    let exe = dir.join("Demo Draw.exe");
    let file = root.join("Readme.txt");
    let lnk = root.join("Demo Draw.lnk");
    let profile = root.join("Demo.me3");
    for (p, content) in [
        (&exe, "This is inert data, not a program"),
        (&file, "Fixture for read-only lookup"),
        (&profile, "profileVersion='v1'\n[[packages]]\npath='Demo Draw'\n"),
    ] {
        plain(p)?;
        if !p.try_exists()? {
            use std::io::Write;
            fs::File::create_new(p)?.write_all(content.as_bytes())?;
        }
        ensure!(fs::read_to_string(p)? == content, "changed fixture")
    }
    plain(&lnk)?;
    if !lnk.try_exists()? {
        let _apt = Apartment::init();
        unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(PCWSTR(wide(&exe).as_ptr()))?;
            let persist: IPersistFile = link.cast()?;
            persist.Save(PCWSTR(wide(&lnk).as_ptr()), true)?;
        }
    }
    ensure!(key(shortcut(&lnk)?.0) == key(&exe), "invalid shortcut");
    Ok(vec![text(exe), text(lnk), text(dir), text(profile), text(file)])
}
fn expect_ui(win: &WebviewWindow, condition: &str) -> Result<bool> {
    for _ in 0..38 {
        if probe(win, condition)? == true {
            return Ok(true);
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(false)
}
fn exercise_drop(win: &WebviewWindow) -> Result<Value> {
    use tauri::{Emitter, EventTarget};
    let files = sample_files()?;
    let mut report = serde_json::Map::new();
    for (n, path) in files.iter().enumerate() {
        let test = ["exe", "lnk", "folder", "me3", "text"][n];
        let ready =
            expect_ui(win, "!document.querySelector('[role=dialog],.scrim,.busy-scrim,.drag-cover')")?;
        let payload = json!({"paths":[path],"position":{"x":125,"y":140}});
        win.emit_to(EventTarget::window("main"), "tauri://drag-enter", payload.clone())?;
        let enter = expect_ui(win, "!!document.querySelector('.drag-cover')")?;
        win.emit_to(EventTarget::window("main"), "tauri://drag-drop", payload)?;
        let result = match test {
            "me3" => expect_ui(
                win,
                "!!document.querySelector('.mod-workbench .profile-list button[title$=\"Demo.me3\"]')",
            )?,
            "text" => expect_ui(win, "!!document.querySelector('.modal .empty')")?,
            _ => expect_ui(
                win,
                "!!document.querySelector('.modal .result-link') && document.querySelector('.modal').innerText.includes('Demo Draw')",
            )?,
        };
        report.insert(test.into(), json!(ready && enter && result));
        if !(ready && enter && result) {
            let details = probe(
                win,
                r#"(()=>({modal:document.querySelector('.modal-title')?.innerText,items:document.querySelectorAll('.result-link').length,empty:!!document.querySelector('.modal .empty'),demo:document.querySelector('.modal')?.innerText.includes('Demo Draw'),page:document.querySelector('h1')?.innerText,profiles:document.querySelectorAll('.profile-list button').length,error:document.querySelector('.toast')?.innerText.slice(0,60)}))()"#,
            )?;
            report.insert(
                format!("{test}Info"),
                json!({"ready":ready,"enter":enter,"result":result,"details":details}),
            );
        }
        if test == "text" && result {
            probe(win, "(()=>{document.querySelector('.modal .empty button')?.click();return true})()")?;
            let page = expect_ui(win, "document.querySelector('h1')?.innerText==='残留扫描'")?;
            thread::sleep(Duration::from_millis(320));
            probe(
                win,
                "(()=>{document.querySelector('.tool-banner button[data-slot=button]')?.click();return true})()",
            )?;
            let busy = expect_ui(win, "!!document.querySelector('.busy-box button')")?;
            thread::sleep(Duration::from_millis(230));
            let progress =
                probe(win, "document.querySelector('.busy-box')?.innerText.includes('测试取消通道')===true")?;
            win.close()?;
            let guarded = expect_ui(
                win,
                "!!document.querySelector('.busy-box')&&document.querySelector('.toast')?.innerText.includes('停止操作')===true",
            )?;
            report.insert("exitGuard".into(), json!(guarded));
            probe(win, "(()=>{document.querySelector('.busy-box button')?.click();return true})()")?;
            let canceled = expect_ui(
                win,
                "!document.querySelector('.busy-box')&&document.querySelector('.toast')?.innerText.includes('已停止')===true",
            )?;
            report.insert("channel".into(), json!(page && progress == true));
            report.insert("cancel".into(), json!(busy && canceled));
        } else if test != "me3" {
            probe(
                win,
                "(()=>{document.querySelector('.modal-head [aria-label=关闭]')?.click();return true})()",
            )?;
        }
        thread::sleep(Duration::from_millis(380));
    }
    Ok(Value::Object(report))
}
