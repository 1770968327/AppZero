//! Shared client for an on-demand, user-authorized installer trace.
//! No startup task, driver, shell script, credential data or network telemetry.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Com::CoTaskMemFree, Services::*},
    UI::Shell::*,
};
pub mod download;
pub mod pipe;

pub const SERVICE: &str = "AppZeroTrace";
pub const TITLE: &str = "AppZero 净空 · 安装跟踪服务";
pub const ARP: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\AppZero.Trace";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const LIMIT: usize = 12000;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
/// # Safety
/// The caller must supply a live, null-terminated UTF-16 string from a Win32 API.
pub unsafe fn string(p: *const u16) -> Result<String> {
    ensure!(!p.is_null(), "缺少字符串");
    let n = (0..32768).find(|&i| unsafe { *p.add(i) == 0 }).context("字符串过长")?;
    Ok(String::from_utf16(unsafe { std::slice::from_raw_parts(p, n) })?)
}
pub fn ok(result: i32) -> Result<()> {
    if result == 0 {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}
pub fn folder() -> Result<PathBuf> {
    let mut p = null_mut();
    unsafe {
        ensure!(
            SHGetKnownFolderPath(&FOLDERID_ProgramFilesX64, 0, null_mut(), &mut p) >= 0,
            "Windows 程序目录不可用"
        );
        let path = string(p);
        CoTaskMemFree(p.cast());
        Ok(PathBuf::from(path?).join("AppZero Trace"))
    }
}
pub fn expected(digest: &str) -> Result<PathBuf> {
    ensure!(
        digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit()),
        "本版本未指定受信任的独立组件"
    );
    Ok(folder()?.join(format!("AppZeroTrace-{}.exe", digest.to_ascii_lowercase())))
}
pub fn safe(path: &Path) -> Result<()> {
    ensure!(path.is_absolute() && path.to_str().is_some(), "无效的服务位置");
    for p in path.ancestors() {
        match fs::symlink_metadata(p) {
            Ok(md) => ensure!(md.file_attributes() & 0x400 == 0, "拒绝重解析点"),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
pub fn lock_file(path: &Path, hash: &str) -> Result<fs::File> {
    safe(path)?;
    let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.len() < 64 * 1024 * 1024, "组件文件格式错误");
    let mut h = Sha256::new();
    io::copy(&mut file, &mut h)?;
    ensure!(format!("{:x}", h.finalize()) == hash.to_ascii_lowercase(), "组件 SHA-256 不匹配，已停止");
    Ok(file)
}

pub struct Sc(pub SC_HANDLE);
impl Drop for Sc {
    fn drop(&mut self) {
        unsafe {
            CloseServiceHandle(self.0);
        }
    }
}
impl Sc {
    pub fn manager(rights: u32) -> Result<Self> {
        let h = unsafe { OpenSCManagerW(null(), null(), rights) };
        if h.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Self(h))
    }
    pub fn service(&self, rights: u32) -> Result<Option<Self>> {
        let h = unsafe { OpenServiceW(self.0, wide(SERVICE).as_ptr(), rights) };
        if h.is_null() {
            let e = io::Error::last_os_error();
            if e.raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST as i32) {
                return Ok(None);
            }
            return Err(e.into());
        }
        Ok(Some(Self(h)))
    }
    pub fn process(&self) -> Result<SERVICE_STATUS_PROCESS> {
        let mut s = SERVICE_STATUS_PROCESS::default();
        unsafe {
            ok(QueryServiceStatusEx(
                self.0,
                SC_STATUS_PROCESS_INFO,
                std::ptr::addr_of_mut!(s).cast(),
                std::mem::size_of_val(&s) as u32,
                &mut 0,
            ))?;
        }
        Ok(s)
    }
    pub fn config(&self) -> Result<(u32, String)> {
        let mut config = vec![0u64; 2048];
        let p = config.as_mut_ptr().cast::<QUERY_SERVICE_CONFIGW>();
        unsafe {
            ok(QueryServiceConfigW(self.0, p, (config.len() * 8) as u32, &mut 0))?;
            let x = &*p;
            ensure!(
                x.dwServiceType == SERVICE_WIN32_OWN_PROCESS
                    && string(x.lpServiceStartName)?.eq_ignore_ascii_case(r"NT AUTHORITY\LocalService"),
                "同名服务的运行账户或服务类型不匹配"
            );
            let command = string(x.lpBinaryPathName)?;
            Ok((x.dwStartType, command))
        }
    }
}
pub fn command(path: &Path) -> String {
    format!(r#""{}" --service"#, path.display())
}
#[derive(Clone, Serialize, Default)]
pub struct Status {
    pub state: String,
    pub path: PathBuf,
    pub version: String,
    pub digest: String,
    pub pid: u32,
    pub disabled: bool,
}
pub fn status() -> Result<Status> {
    let scm = Sc::manager(SC_MANAGER_CONNECT)?;
    let Some(service) = scm.service(SERVICE_QUERY_STATUS | SERVICE_QUERY_CONFIG)? else {
        return Ok(Status { state: "missing".into(), path: folder()?, ..Default::default() });
    };
    let (mode, cmd) = service.config()?;
    let p = service.process()?;
    let path = PathBuf::from(
        cmd.strip_prefix('"')
            .and_then(|s| s.strip_suffix(r#"" --service"#))
            .context("同名服务来自其他位置，保留现状")?,
    );
    let hash = path
        .file_name()
        .and_then(|x| x.to_str())
        .and_then(|name| name.strip_prefix("AppZeroTrace-"))
        .and_then(|s| s.strip_suffix(".exe"))
        .context("服务路径不匹配")?
        .to_owned();
    ensure!(path == expected(&hash)? && command(&path) == cmd, "服务登记已变化，拒绝管理");
    let _hold = lock_file(&path, &hash)?;
    let state = match (p.dwCurrentState, mode) {
        (SERVICE_RUNNING, _) => "running",
        (SERVICE_STOPPED, SERVICE_DEMAND_START) => "ready",
        (SERVICE_STOPPED, SERVICE_DISABLED) => "disabled",
        (SERVICE_STOPPED, _) => bail!("服务启动方式被更改，请核对"),
        _ => "pending",
    };
    let version = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE)
        .open_subkey(ARP)
        .and_then(|k| k.get_value("DisplayVersion"))
        .unwrap_or_default();
    Ok(Status {
        state: state.into(),
        path,
        version,
        digest: hash,
        pid: p.dwProcessId,
        disabled: mode == SERVICE_DISABLED,
    })
}
pub fn status_note() -> Result<Status> {
    match status() {
        Err(e)
            if e.downcast_ref::<io::Error>().and_then(io::Error::raw_os_error)
                == Some(ERROR_SERVICE_MARKED_FOR_DELETE as i32) =>
        {
            Ok(Status { state: "pending".into(), ..Default::default() })
        }
        result => result,
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub pid: u32,
    pub image: String,
    pub kind: String,
    pub path: String,
    pub time: i64,
}
#[derive(Serialize, Deserialize, Debug)]
pub enum Signal {
    Ready,
    Attach(u32, u64),
    Pause(bool),
    Stop,
    Item(Evidence),
    Warning(String),
    Heartbeat,
}
