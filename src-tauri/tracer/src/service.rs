//! The service has no automatic start path. It needs both a fresh SCM
//! argument and a live local AppZero channel, and only serves one trace.
use crate::capture::Capture;
use anyhow::{Result, bail, ensure};
use appzero_trace::{SERVICE, Signal, ok, pipe::Pipe, string, wide};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::System::{RemoteDesktop::ProcessIdToSessionId, Services::*};

static STOP: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn handler(ctrl: u32, _event: u32, _p: *mut c_void, _ctx: *mut c_void) -> u32 {
    match ctrl {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            STOP.store(true, Ordering::Release);
            0
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        _ => 120,
    }
}
fn state(h: SERVICE_STATUS_HANDLE, value: u32, code: u32) -> Result<()> {
    let status = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: value,
        dwControlsAccepted: if value == SERVICE_RUNNING {
            SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN
        } else {
            0
        },
        dwWin32ExitCode: code,
        dwWaitHint: if value == SERVICE_STOP_PENDING { 4000 } else { 0 },
        ..Default::default()
    };
    unsafe { ok(SetServiceStatus(h, &status)) }
}
fn session(pid: u32) -> Result<u32> {
    let mut n = 0;
    unsafe { ok(ProcessIdToSessionId(pid, &mut n))? }
    ensure!(n != 0, "无法使用非交互会话");
    Ok(n)
}
fn pump(capture: &Capture, channel: &mut Pipe) -> Result<()> {
    for item in capture.messages.try_iter().take(256) {
        channel.send(&item)?
    }
    Ok(())
}
fn run(channel: &mut Pipe, foreground: u32) -> Result<()> {
    let user = session(foreground)?;
    let mut capture = Capture::open()?;
    channel.send(&Signal::Ready)?;
    let mut attached = false;
    let mut heartbeat = Instant::now();
    while !STOP.load(Ordering::Acquire) {
        capture.poll()?;
        while let Some(message) = channel.receive()? {
            heartbeat = Instant::now();
            match message {
                Signal::Attach(pid, born) if !attached => {
                    ensure!(user == session(pid)? && pid != foreground, "只可关联当前会话中新启动的安装器");
                    capture.attach(pid, born)?;
                    attached = true
                }
                Signal::Heartbeat => (),
                Signal::Pause(p) if attached => {
                    capture.pause(p)?;
                    channel.send(&Signal::Pause(p))?
                }
                Signal::Stop => {
                    STOP.store(true, Ordering::Release);
                    break;
                }
                _ => bail!("超出服务操作范围"),
            }
        }
        if heartbeat.elapsed() > Duration::from_secs(if attached { 25 } else { 180 }) {
            bail!("已失去主程序连接")
        }
        pump(&capture, channel)?;
        thread::sleep(Duration::from_millis(35));
    }
    let missed = capture.finish();
    while let Ok(item) = capture.messages.try_recv() {
        channel.send(&item)?;
    }
    if missed > 0 {
        channel.send(&Signal::Warning(format!("至少 {missed} 个事件丢失、受限或未能关联，未补造记录")))?
    }
    channel.send(&Signal::Stop)?;
    Ok(())
}
unsafe extern "system" fn entry(argc: u32, argv: *mut *mut u16) {
    let handle = unsafe { RegisterServiceCtrlHandlerExW(wide(SERVICE).as_ptr(), Some(handler), null()) };
    if handle.is_null() {
        return;
    }
    let out = (|| -> Result<()> {
        state(handle, SERVICE_RUNNING, 0)?;
        ensure!(argc == 3 && !argv.is_null(), "必须从净空开始跟踪");
        let token = unsafe { string(*argv.add(1))? };
        let pid = unsafe { string(*argv.add(2))? }.parse::<u32>()?;
        let mut channel = Pipe::connect(&token, pid)?;
        let result = run(&mut channel, pid);
        if let Err(e) = &result {
            let _ = channel.send(&Signal::Warning(e.to_string()));
        }
        let _ = state(handle, SERVICE_STOP_PENDING, 0);
        // Leave a short window for the peer to drain the final packet.
        for _ in 0..30 {
            if matches!(channel.receive(), Ok(Some(Signal::Stop)) | Err(_)) {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        result
    })();
    let _ = state(handle, SERVICE_STOPPED, if out.is_ok() { 0 } else { 1067 });
}
pub fn dispatch() -> Result<()> {
    let mut name = wide(SERVICE);
    let table = [
        SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(entry) },
        SERVICE_TABLE_ENTRYW { lpServiceName: null_mut(), lpServiceProc: None },
    ];
    unsafe { ok(StartServiceCtrlDispatcherW(table.as_ptr())) }
}
