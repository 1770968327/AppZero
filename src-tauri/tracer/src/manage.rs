//! Fixed binary path, fixed LocalService identity, demand start only. All
//! machine changes happen after an explicit user action and system approval.
use anyhow::{Context, Result, bail, ensure};
use appzero_trace::{
    ARP, SERVICE, Sc, Status, TITLE, VERSION, command, expected, folder, lock_file, ok, safe, status, wide,
};
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    os::windows::fs::OpenOptionsExt,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Storage::FileSystem::{DELETE, MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW},
    System::Services::*,
    UI::Shell::{IsUserAnAdmin, ShellExecuteW},
    UI::WindowsAndMessaging::*,
};
use winreg::{RegKey, enums::*};

const MARK: &str = "AppZero.Trace.v1";
fn arp() -> RegKey {
    RegKey::predef(HKEY_LOCAL_MACHINE)
}
fn owned(only_new: bool) -> Result<()> {
    match arp().open_subkey(ARP) {
        Ok(k) => ensure!(
            !only_new && k.get_value::<String, _>("AppZeroOwner").is_ok_and(|o| o == MARK),
            "同名卸载登记已存在，保留原样"
        ),
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
fn registration(path: &Path) -> Result<()> {
    let k = arp().create_subkey(ARP)?.0;
    k.set_value("AppZeroOwner", &MARK)?;
    k.set_value("DisplayName", &TITLE)?;
    k.set_value("DisplayVersion", &VERSION)?;
    k.set_value("Publisher", &"AppZero")?;
    k.set_value("DisplayIcon", &format!(r#""{}",0"#, path.display()))?;
    k.set_value("NoModify", &1u32)?;
    k.set_value("NoRepair", &1u32)?;
    k.set_value("EstimatedSize", &(path.metadata()?.len().div_ceil(1024) as u32))?;
    k.set_value("UninstallString", &format!(r#""{}" --remove"#, path.display()))?;
    Ok(())
}
fn create(path: &Path) -> Result<Sc> {
    let scm = Sc::manager(SC_MANAGER_CONNECT | SC_MANAGER_CREATE_SERVICE)?;
    let h = unsafe {
        CreateServiceW(
            scm.0,
            wide(SERVICE).as_ptr(),
            wide(TITLE).as_ptr(),
            SERVICE_CHANGE_CONFIG | DELETE,
            SERVICE_WIN32_OWN_PROCESS,
            SERVICE_DEMAND_START,
            SERVICE_ERROR_NORMAL,
            wide(&command(path)).as_ptr(),
            null(),
            null_mut(),
            null(),
            wide(r"NT AUTHORITY\LocalService").as_ptr(),
            null(),
        )
    };
    if h.is_null() {
        return Err(io::Error::last_os_error().into());
    }
    let handle = Sc(h);
    if let Err(e) = set_description(&handle) {
        unsafe {
            DeleteService(h);
        }
        return Err(e);
    }
    Ok(handle)
}
fn set_description(service: &Sc) -> Result<()> {
    let mut label =
        wide("轻卸开始增强安装跟踪时按需运行，仅向发起跟踪的本机窗口传回安装进程事件。可停用或卸载。");
    let description = SERVICE_DESCRIPTIONW { lpDescription: label.as_mut_ptr() };
    unsafe {
        ok(ChangeServiceConfig2W(
            service.0,
            SERVICE_CONFIG_DESCRIPTION,
            std::ptr::addr_of!(description).cast(),
        ))
    }
}
fn update(service: &Sc, mode: u32, exe: Option<&Path>) -> Result<()> {
    let cmd = exe.map(|p| wide(&command(p)));
    let title = exe.map(|_| wide(TITLE));
    unsafe {
        ok(ChangeServiceConfigW(
            service.0,
            SERVICE_NO_CHANGE,
            mode,
            SERVICE_NO_CHANGE,
            cmd.as_ref().map_or(null(), |s| s.as_ptr()),
            null(),
            null_mut(),
            null(),
            null(),
            null(),
            title.as_ref().map_or(null(), |s| s.as_ptr()),
        ))
    }
}
fn query(s: &Status, access: u32) -> Result<Sc> {
    let scm = Sc::manager(SC_MANAGER_CONNECT)?;
    let handle =
        scm.service(access | SERVICE_QUERY_STATUS | SERVICE_QUERY_CONFIG)?.context("安装跟踪服务已不存在")?;
    let (mode, cmd) = handle.config()?;
    ensure!(
        cmd == command(&s.path)
            && mode == if s.disabled { SERVICE_DISABLED } else { SERVICE_DEMAND_START }
            && handle.process()?.dwCurrentState == SERVICE_STOPPED,
        "安装跟踪服务状态已变化，请结束跟踪后再试"
    );
    Ok(handle)
}
fn remove_file(s: &Status) -> Result<bool> {
    ensure!(s.path == expected(&s.digest)?, "组件路径变化");
    drop(lock_file(&s.path, &s.digest)?);
    if fs::remove_file(&s.path).is_ok() {
        return Ok(false);
    }
    unsafe { ok(MoveFileExW(wide(&s.path.to_string_lossy()).as_ptr(), null(), MOVEFILE_DELAY_UNTIL_REBOOT))? }
    Ok(true)
}
fn publish_component(input: &mut impl io::Read, dest: &Path, hash: &str) -> Result<bool> {
    use std::{
        io::{Seek, Write},
        os::windows::io::AsRawHandle,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_DISPOSITION_INFO, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FileDispositionInfo,
        MOVEFILE_WRITE_THROUGH, SetFileInformationByHandle,
    };
    safe(dest)?;
    if dest.try_exists()? {
        // A power failure can leave a verified image but no service registration.
        drop(lock_file(dest, hash)?);
        return Ok(false);
    }
    let part = dest.with_file_name(format!(".appzero-{}.part", uuid::Uuid::new_v4().simple()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
        .write(true)
        .share_mode(1 | 4)
        .open(&part)?;
    let result = (|| -> Result<()> {
        io::copy(input, &mut file)?;
        file.flush()?;
        file.sync_all()?;
        file.rewind()?;
        let mut h = Sha256::new();
        io::copy(&mut file, &mut h)?;
        ensure!(format!("{:x}", h.finalize()) == hash, "组件暂存后内容校验失败");
        unsafe {
            ok(MoveFileExW(
                wide(&part.to_string_lossy()).as_ptr(),
                wide(&dest.to_string_lossy()).as_ptr(),
                MOVEFILE_WRITE_THROUGH,
            ))?
        }
        Ok(())
    })();
    if let Err(e) = result {
        // Dispose only the still-open scratch handle we created.
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::addr_of!(info).cast(),
                std::mem::size_of_val(&info) as u32,
            );
        }
        return Err(e);
    }
    Ok(true)
}
fn install(s: &Status, hash: &str) -> Result<()> {
    let new = s.state == "missing";
    ensure!(
        new || matches!(s.state.as_str(), "ready" | "disabled") && s.digest != hash,
        "组件已是本版或当前状态不可更新"
    );
    let from = env::current_exe()?;
    let mut input = lock_file(&from, hash)?;
    use io::Seek;
    input.rewind()?;
    let dest = expected(hash)?;
    let dir = folder()?;
    safe(&dir)?;
    if !dir.exists() {
        fs::create_dir(&dir)?;
    }
    safe(&dest)?;
    let _dir = fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(3)
        .custom_flags(0x02000000 | 0x00200000)
        .open(dir)?;
    owned(new)?;
    let published = publish_component(&mut input, &dest, hash)?;
    let result = (|| -> Result<()> {
        let _held = lock_file(&dest, hash)?;
        if new {
            let service = create(&dest)?;
            if let Err(e) = registration(&dest) {
                unsafe {
                    DeleteService(service.0);
                }
                if owned(false).is_ok() {
                    let _ = arp().delete_subkey(ARP);
                }
                return Err(e);
            }
        } else {
            let service = query(s, SERVICE_CHANGE_CONFIG)?;
            set_description(&service)?;
            update(&service, SERVICE_NO_CHANGE, Some(&dest))?;
            if let Err(e) = registration(&dest) {
                update(&service, SERVICE_NO_CHANGE, Some(&s.path))?;
                let _ = registration(&s.path);
                if let Ok(k) = arp().open_subkey_with_flags(ARP, KEY_WRITE) {
                    let _ = k.set_value("DisplayVersion", &s.version);
                }
                return Err(e);
            }
        }
        Ok(())
    })();
    if result.is_err() {
        if published && matches!(status(),Ok(meta)if meta.path!=dest) && lock_file(&dest, hash).is_ok() {
            let _ = fs::remove_file(&dest);
        }
        return result;
    }
    if !new {
        remove_file(s)?;
    }
    Ok(())
}
fn approved(note: &str) -> bool {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(note).as_ptr(),
            wide(TITLE).as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) == IDYES
    }
}
pub fn alert(msg: &str) {
    unsafe {
        MessageBoxW(null_mut(), wide(msg).as_ptr(), wide(TITLE).as_ptr(), MB_OK | MB_ICONINFORMATION);
    }
}
pub fn execute(args: &[String]) -> Result<()> {
    let mode = args.first().map(String::as_str).unwrap_or_default();
    if !matches!(mode, "--install" | "--disable" | "--enable" | "--remove" | "--session") {
        alert("这是轻卸的可选跟踪服务。请在 AppZero 主程序的安装跟踪页面选择组件并确认安装。");
        return Ok(());
    }
    let self_path = env::current_exe()?;
    let s = status()?;
    if mode != "--install" {
        ensure!(s.path == self_path, "只能管理已安装的轻卸跟踪组件")
    }
    if unsafe { IsUserAnAdmin() } == 0 {
        ensure!(mode == "--remove", "需要 Windows 管理员同意，请从轻卸重新操作");
        let h = unsafe {
            ShellExecuteW(
                null_mut(),
                wide("runas").as_ptr(),
                wide(&self_path.to_string_lossy()).as_ptr(),
                wide("--remove").as_ptr(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        ensure!((h as isize) > 32, "未能取得管理员授权");
        return Ok(());
    }
    if mode == "--session" {
        ensure!(s.state == "ready" && args.len() == 3, "跟踪服务当前不可用");
        ensure!(
            args[1].len() == 32
                && args[1].bytes().all(|v| v.is_ascii_hexdigit())
                && args[2].parse::<u32>()? > 4,
            "会话无效"
        );
        let service = query(&s, SERVICE_START)?;
        let token = wide(&args[1]);
        let pid = wide(&args[2]);
        unsafe {
            ok(StartServiceW(service.0, 2, [token.as_ptr(), pid.as_ptr()].as_ptr()))?;
        }
        return Ok(());
    }
    ensure!(matches!(s.state.as_str(), "ready" | "disabled" | "missing"), "请先保存并结束跟踪，稍后再试");
    match mode {
        "--install" => {
            let hash = format!("{:x}", Sha256::digest(fs::read(&self_path)?));
            ensure!(args.get(1) == Some(&hash), "文件与主程序确认的组件摘要不一致");
            ensure!(
                approved(&format!(
                    "安装或更新轻卸跟踪组件 {VERSION}？\n\n会向 {} 写入服务，按需运行。跟踪期间记录所选安装进程树的程序名、文件与登记路径和时间。文件内容和登记原值不会写入记录。拔出便携盘后服务仍在。可在已安装的应用中卸载。",
                    folder()?.display()
                )),
                "用户已取消"
            );
            install(&s, &hash)
        }
        "--disable" | "--enable" => {
            let service = query(&s, SERVICE_CHANGE_CONFIG)?;
            update(&service, if mode == "--disable" { SERVICE_DISABLED } else { SERVICE_DEMAND_START }, None)
        }
        "--remove" => {
            ensure!(
                approved(
                    "要卸载轻卸安装跟踪服务吗？\n将保留本机跟踪历史、恢复中心和迁移包。仍在使用的组件文件会在重启后移除。"
                ),
                "用户已取消"
            );
            let handle = query(&s, DELETE)?;
            owned(false)?;
            unsafe { ok(DeleteService(handle.0))? }
            drop(handle);
            if arp().open_subkey(ARP).is_ok() {
                arp().delete_subkey(ARP)?
            }
            if remove_file(&s)? {
                alert("服务登记已移除，组件文件待重启后删除。无需立即重启。")
            } else {
                let _ = fs::remove_dir(folder()?);
            }
            Ok(())
        }
        _ => bail!("未知命令"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn component_copy_publishes_only_verified_images_and_handles_retries() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("AppZeroTrace-test-{}", uuid::Uuid::new_v4().simple()));
        safe(&dir)?;
        fs::create_dir(&dir)?;
        let out = dir.join("test.payload");
        let data = b"isolated component bytes";
        let hash = format!("{:x}", Sha256::digest(data));
        assert!(publish_component(&mut &b"partial"[..], &out, &hash).is_err());
        assert!(!out.exists() && fs::read_dir(&dir)?.next().is_none());
        assert!(publish_component(&mut &data[..], &out, &hash)?);
        assert!(!publish_component(&mut &data[..], &out, &hash)?);
        assert_eq!(fs::read(&out)?, data);
        fs::write(&out, b"unrelated")?;
        assert!(publish_component(&mut &data[..], &out, &hash).is_err());
        assert_eq!(fs::read(&out)?, b"unrelated");
        fs::remove_file(&out)?;
        fs::remove_dir(&dir)?;
        Ok(())
    }
}
