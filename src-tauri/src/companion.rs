//! Optional service package. Only a byte-identical match to the release
//! build may be staged. Download and installation are distinct actions.
use crate::{
    db::Db,
    engine::Request,
    inventory::{self, Launch},
    monitor::Trace,
    platform::*,
    task::Job,
    transfer::format,
};
use anyhow::{Context, Result, bail, ensure};
use appzero_trace::{self as addon, Signal, Status, pipe::Pipe};
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    thread,
    time::{Duration, Instant},
};
const HASH: &str = match option_env!("APPZERO_TRACE_SHA256") {
    Some(v) => v,
    None => "",
};

#[cfg(any(test, feature = "lab"))]
const MOCK: &[u8] = b"AppZero component integration test only.";
fn expected(sys: &System) -> (String, usize) {
    #[cfg(any(test, feature = "lab"))]
    if sys.is_lab() {
        return (digest(MOCK), MOCK.len());
    }
    let _ = sys;
    (HASH.to_ascii_lowercase(), option_env!("APPZERO_TRACE_SIZE").and_then(|x| x.parse().ok()).unwrap_or(0))
}
fn status(sys: &System, db: &Db) -> Result<Status> {
    #[cfg(any(test, feature = "lab"))]
    if sys.is_lab() {
        let state = db.get::<String>("lab", "service")?.unwrap_or_else(|| "missing".into());
        let present = state != "missing";
        return Ok(Status {
            disabled: state == "disabled",
            state,
            path: sys.data.join("lab-service"),
            version: if present { addon::VERSION.into() } else { "".into() },
            digest: if present { digest(MOCK) } else { "".into() },
            ..Default::default()
        });
    }
    let _ = (sys, db);
    addon::status_note()
}
fn run(file: &Path, hash: &str, args: String) -> Result<()> {
    let _hold = addon::lock_file(file, hash)?;
    let handle = inventory::start(&Launch { program: file.to_owned(), args }, Some("runas"))
        .context("Windows 未授权，任务未启动")?;
    let code = inventory::wait(handle)?;
    ensure!(code == 0, "组件操作未完成，请核对系统提示");
    Ok(())
}
pub fn handle(sys: &System, db: &Db, r: &Request, job: &Job) -> Result<Value> {
    let (expected, bytes) = expected(sys);
    let enabled = bytes > 0 && expected.len() == 64;
    let dir = sys.data.join("Components");
    let cached = dir.join(format!("Trace-{expected}.exe"));
    let verified = || enabled && addon::lock_file(&cached, &expected).is_ok();
    if r.op == "addonInfo" {
        let (state, note) = match status(sys, db) {
            Ok(status) => (status, String::new()),
            Err(e) => (Status { state: "blocked".into(), ..Default::default() }, format!("{e:#}")),
        };
        return Ok(
            json!({"status":state,"note":note,"enabled":enabled,"version":addon::VERSION,"hash":expected,
            "bytes":bytes,"verified":verified(),"cache":text(cached),"available":state.digest==expected&&enabled,"lab":sys.is_lab()}),
        );
    }
    ensure!(r.flag && enabled, "尚未确认组件操作，或此版本未绑定跟踪组件");
    if matches!(r.op.as_str(), "addonStage" | "addonDownload") {
        if verified() {
            return Ok(json!(true));
        }
        let buffer = if r.op == "addonDownload" {
            ensure!(!sys.is_lab(), "测试模式禁止外部下载");
            addon::download::fetch(&r.path, bytes, &expected, |n| {
                job.check()?;
                job.report("下载并校验跟踪组件", "", n as u64, bytes as u64);
                Ok(())
            })?
        } else {
            let p = Path::new(&r.path);
            #[cfg(any(test, feature = "lab"))]
            if let Some((root, _)) = &sys.sandbox {
                ensure!(within(p, root), "隔离环境禁止使用外部安装包")
            }
            plain(p)?;
            let _hold = addon::lock_file(p, &expected)?;
            ensure!(p.metadata()?.len() == bytes as u64, "文件大小不一致");
            fs::read(p)?
        };
        ensure!(digest(&buffer) == expected, "文件摘要不一致，已拒绝");
        job.check()?;
        plain(&dir)?;
        fs::create_dir_all(&dir)?;
        let (temp, mut file) = format::Temp::create(&dir)?;
        file.write_all(&buffer)?;
        file.sync_all()?;
        drop(file);
        drop(addon::lock_file(temp.path(), &expected)?);
        job.check()?;
        temp.publish(&cached)?;
        ensure!(verified(), "本地组件校验失败");
        return Ok(json!(true));
    }
    ensure!(r.op == "addonManage", "无效的组件操作");
    let s = status(sys, db)?;
    let action = r.mode.as_str();
    let (file, args, title) = match action {
        "install"
            if (s.state == "missing"
                || matches!(s.state.as_str(), "ready" | "disabled") && s.digest != expected)
                && verified() =>
        {
            (&cached, format!("--install {expected}"), "安装或更新")
        }
        "disable" if s.state == "ready" && s.digest == expected => (&s.path, "--disable".into(), "停用"),
        "enable" if s.state == "disabled" && s.digest == expected => (&s.path, "--enable".into(), "启用"),
        "remove" if matches!(s.state.as_str(), "ready" | "disabled") && s.digest == expected => {
            (&s.path, "--remove".into(), "卸载")
        }
        _ => bail!("组件状态变化或文件未通过核验，请刷新检查"),
    };
    if sys.is_lab() {
        #[cfg(any(test, feature = "lab"))]
        db.save(
            "lab",
            "service",
            &match action {
                "disable" => "disabled",
                "remove" => "missing",
                _ => "ready",
            },
        )?;
    } else {
        run(file, &expected, args)?
    }
    let _ = db.log("settings", &format!("{title}安装跟踪服务"), addon::VERSION, "", "info");
    Ok(json!(true))
}

pub struct Observer {
    pipe: Option<Pipe>,
    last: Instant,
    submitted: bool,
}
impl Observer {
    pub fn connect(sys: &System, db: &Db) -> Result<Self> {
        let s = status(sys, db)?;
        let (hash, _) = expected(sys);
        ensure!(
            s.state == "ready" && s.digest == hash && !hash.is_empty(),
            "请检查增强跟踪服务，或取消选择增强跟踪"
        );
        if sys.is_lab() {
            return Ok(Self { pipe: None, last: Instant::now(), submitted: false });
        }
        let token = uid();
        let mut pipe = Pipe::listen(&token)?;
        run(&s.path, &hash, format!("--session {token} {}", std::process::id()))?;
        let start = Instant::now();
        let mut connected = false;
        loop {
            ensure!(start.elapsed() < Duration::from_secs(24), "组件未就绪，未启动安装器。可选择普通跟踪");
            if !connected && let Some(peer) = pipe.accept()? {
                let live = addon::status()?;
                ensure!(
                    peer != 0 && peer == live.pid && live.digest == hash && live.state == "running",
                    "服务进程身份不一致"
                );
                connected = true
            }
            if connected && let Some(signal) = pipe.receive()? {
                match signal {
                    Signal::Ready => break,
                    Signal::Warning(w) => bail!("{w}，未启动安装器。可改用普通跟踪"),
                    _ => bail!("组件响应无效"),
                }
            }
            thread::sleep(Duration::from_millis(50))
        }
        Ok(Self { pipe: Some(pipe), last: Instant::now(), submitted: false })
    }
    pub fn attach(&mut self, pid: u32, handle: windows::Win32::Foundation::HANDLE) -> Result<()> {
        use windows::Win32::{Foundation::FILETIME, System::Threading::GetProcessTimes};
        if let Some(pipe) = &mut self.pipe {
            let mut started = FILETIME::default();
            unsafe {
                GetProcessTimes(
                    handle,
                    &mut started,
                    &mut FILETIME::default(),
                    &mut FILETIME::default(),
                    &mut FILETIME::default(),
                )?
            }
            let tick = (u64::from(started.dwHighDateTime) << 32) | u64::from(started.dwLowDateTime);
            pipe.send(&Signal::Attach(pid, tick))?;
        }
        Ok(())
    }
    pub fn drive(&mut self, trace: &std::sync::Mutex<Trace>, stop: bool) -> Result<()> {
        let paused = trace.lock().unwrap().proof_paused;
        if paused != self.submitted {
            if let Some(pipe) = &mut self.pipe {
                pipe.send(&Signal::Pause(paused))?
            }
            self.submitted = paused;
        }
        let Some(pipe) = &mut self.pipe else {
            if stop {
                trace.lock().unwrap().proof_active = false
            }
            return Ok(());
        };
        if stop {
            pipe.send(&Signal::Stop)?
        } else if self.last.elapsed() > Duration::from_secs(3) {
            pipe.send(&Signal::Heartbeat)?;
            self.last = Instant::now()
        }
        let begin = Instant::now();
        let mut read = 0;
        loop {
            ensure!(begin.elapsed() < Duration::from_secs(5), "组件结束超时");
            let Some(signal) = pipe.receive()? else {
                if !stop {
                    break;
                }
                thread::sleep(Duration::from_millis(25));
                continue;
            };
            let mut t = trace.lock().unwrap();
            match signal {
                Signal::Stop => {
                    let _ = pipe.send(&Signal::Stop);
                    t.proof_active = false;
                    if !stop {
                        t.warn("增强组件停止，普通跟踪继续".into())
                    }
                    break;
                }
                Signal::Item(e) if !t.proof_paused && t.proof.len() < addon::LIMIT => {
                    t.proof.push(e);
                    t.proof_total = t.proof.len()
                }
                Signal::Warning(w) => t.warn(w),
                _ => (),
            }
            read += 1;
            if !stop && read >= 1024 {
                break;
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_requires_verified_artifact_and_explicit_management() -> Result<()> {
        let f = crate::fixtures::Fixture::new()?;
        let s = &f.sys;
        let db = Db::open(s)?;
        let job = Job::default();
        let file = f.root.join("sample.exe");
        let call = |op: &str, mode: &str, flag: bool| {
            handle(
                s,
                &db,
                &Request { op: op.into(), path: text(&file), mode: mode.into(), flag, ..Default::default() },
                &job,
            )
        };
        assert!(call("addonManage", "install", true).is_err());
        fs::write(&file, b"bad")?;
        assert!(call("addonStage", "", true).is_err());
        fs::write(&file, MOCK)?;
        assert!(call("addonStage", "", false).is_err());
        call("addonStage", "", true)?;
        let info = call("addonInfo", "", false)?;
        assert_eq!(info["status"]["state"], "missing");
        assert_eq!(info["verified"], true);
        call("addonManage", "install", true)?;
        call("addonManage", "disable", true)?;
        assert!(Observer::connect(s, &db).is_err());
        call("addonManage", "enable", true)?;
        assert!(Observer::connect(s, &db).is_ok());
        call("addonManage", "remove", true)?;
        fs::write(info["cache"].as_str().unwrap(), b"changed")?;
        assert!(call("addonManage", "install", true).is_err());
        assert_eq!(call("addonInfo", "", false)?["status"]["state"], "missing");
        Ok(())
    }
}
