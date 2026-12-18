use crate::{Operation, Plan, Settings};
use anyhow::{Context, Result, bail, ensure};
use appzero_setup::{regular, version, wide};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
};
use tauri::{AppHandle, Emitter};
use windows::{
    Win32::System::ApplicationInstallationAndServicing::*,
    core::{PCWSTR, PWSTR, w},
};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    product: String,
    pub upgrade: String,
    pub version: String,
    pub bytes: u64,
    pub desktop: String,
    pub menu: String,
    sha256: String,
    app_hash: String,
}
pub static PACKAGE: LazyLock<Package> = LazyLock::new(|| {
    serde_json::from_str(include_str!(concat!(env!("APPZERO_MSI_DIR"), "/payload.json")))
        .expect("setup manifest")
});
const MSI: &[u8] = include_bytes!(concat!(env!("APPZERO_MSI_DIR"), "/AppZero.msi"));

pub struct Installed {
    product: String,
    pub version: String,
    pub folder: PathBuf,
    pub desktop: bool,
    pub menu: bool,
}

fn property(product: PCWSTR, key: PCWSTR) -> Result<String> {
    let mut buf = vec![0u16; 2048];
    let mut len = buf.len() as u32;
    let status = unsafe { MsiGetProductInfoW(product, key, Some(PWSTR(buf.as_mut_ptr())), Some(&mut len)) };
    ensure!(status == 0, "无法读取 Windows 安装记录（{status}）");
    Ok(String::from_utf16(&buf[..len as usize])?)
}

pub fn installed() -> Result<Option<Installed>> {
    let mut found = None;
    let upgrade = wide(&PACKAGE.upgrade);
    for i in 0..32 {
        let mut code = [0u16; 39];
        let result =
            unsafe { MsiEnumRelatedProductsW(PCWSTR(upgrade.as_ptr()), None, i, PWSTR(code.as_mut_ptr())) };
        if result == 259 {
            return Ok(found);
        }
        ensure!(result == 0, "Windows Installer 查询失败（{result}）");
        let id = PCWSTR(code.as_ptr());
        if unsafe { MsiQueryProductStateW(id) } != INSTALLSTATE_DEFAULT {
            continue;
        }
        ensure!(found.is_none(), "存在多个已安装版本，请先在 Windows 设置中检查净空的安装记录");
        let product = String::from_utf16(&code[..38])?;
        let folder = PathBuf::from(property(id, w!("InstallLocation"))?);
        ensure!(folder.is_absolute(), "Windows 安装目录记录不完整，请从系统设置中处理");
        let current = property(id, w!("VersionString"))?;
        ensure!(
            version(&current)? != version(&PACKAGE.version)?
                || product.eq_ignore_ascii_case(&PACKAGE.product),
            "同版本安装标识不一致，请先从 Windows 设置中检查"
        );
        found = Some(Installed {
            product,
            folder,
            version: current,
            desktop: unsafe { MsiQueryFeatureStateW(id, w!("DesktopLink")) == INSTALLSTATE_LOCAL },
            menu: unsafe { MsiQueryFeatureStateW(id, w!("MenuLink")) == INSTALLSTATE_LOCAL },
        });
    }
    bail!("安装记录异常，请检查 Windows 的已安装应用列表")
}

fn digest(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
pub fn verify_exe(path: &Path) -> Result<()> {
    ensure!(
        regular(path)? && digest(&fs::read(path)?) == PACKAGE.app_hash,
        "程序文件校验失败。请重新打开本安装程序进行修复"
    );
    Ok(())
}

// Each run owns just one file. Hold it open with deny-write until MSI has finished.
struct Staged(PathBuf);
impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("AppZero.msi"));
        let _ = fs::remove_dir(&self.0);
    }
}

// The MSI client has one external handler per process. The native busy guard serializes changes.
static PROGRESS: Mutex<Option<AppHandle>> = Mutex::new(None);
pub fn progress(app: &AppHandle, step: &str) {
    let _ = app.emit_to("main", "setup-progress", step);
}
unsafe extern "system" fn watch(_ctx: *mut core::ffi::c_void, kind: u32, record: MSIHANDLE) -> i32 {
    if kind >> 24 == 8 {
        let mut value = [0u16; 100];
        let mut len = value.len() as u32;
        if unsafe { MsiRecordGetStringW(record, 1, Some(PWSTR(value.as_mut_ptr())), Some(&mut len)) } == 0 {
            let action = String::from_utf16_lossy(&value[..len as usize]);
            let step = match action.as_str() {
                "InstallInitialize" | "RemoveExistingProducts" => "prepare",
                "InstallFiles" | "RemoveFiles" => "files",
                "CreateShortcuts" | "WriteRegistryValues" | "RegisterProduct" => "shortcuts",
                "InstallFinalize" => "commit",
                _ => return 0,
            };
            if let Ok(guard) = PROGRESS.lock()
                && let Some(app) = guard.as_ref()
            {
                progress(app, step)
            }
        }
    }
    0
}

fn run_transaction(app: &AppHandle, package: Option<&Path>, product: &str, params: &str) -> Result<bool> {
    let args = wide(params);
    let id = wide(product);
    let path = package.map(|p| p.to_str().map(wide).context("临时目录名称无法读取")).transpose()?;
    *PROGRESS.lock().unwrap() = Some(app.clone());
    let result = unsafe {
        let previous = MsiSetInternalUI(INSTALLUILEVEL_NONE, None);
        MsiSetExternalUIRecord(Some(watch), INSTALLLOGMODE_ACTIONSTART.0 as u32, None, None);
        let ret = if let Some(msi) = path {
            MsiInstallProductW(PCWSTR(msi.as_ptr()), PCWSTR(args.as_ptr()))
        } else {
            MsiConfigureProductExW(
                PCWSTR(id.as_ptr()),
                INSTALLLEVEL_DEFAULT,
                INSTALLSTATE_ABSENT,
                PCWSTR(args.as_ptr()),
            )
        };
        MsiSetExternalUIRecord(None, 0, None, None);
        MsiSetInternalUI(previous, None);
        ret
    };
    *PROGRESS.lock().unwrap() = None;
    match result {
        0 => Ok(false),
        3010 => Ok(true),
        1602 => bail!("操作已取消，请核对安装状态后重试"),
        1618 => bail!("Windows 正在安装其他软件，请等待完成后再试"),
        1625 => bail!("系统策略阻止了安装，请联系此电脑的管理员"),
        1603 | 5 => bail!("无法写入文件。请先退出净空，确认有权访问目标文件夹后重试（{result}）"),
        1638 => bail!("此版本已安装，请重新打开安装程序检查"),
        _ => bail!("Windows Installer 未完成操作（{result}）。请先检查磁盘空间和目录权限"),
    }
}

pub fn transact(
    app: &AppHandle,
    plan: &Plan,
    settings: &Settings,
    existing: Option<&Installed>,
) -> Result<bool> {
    let exe = plan.folder.join("AppZero.exe");
    if existing.is_some() && regular(&exe)? {
        OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(&exe)
            .context("正在使用净空或文件不可写。请先退出净空（包括托盘）再重试")?;
    }
    let common = "REBOOT=ReallySuppress MSIRESTARTMANAGERCONTROL=DisableShutdown";
    if plan.operation == Operation::Remove {
        let old = existing.context("找不到已安装的净空")?;
        let restart = run_transaction(app, None, &old.product, common)?;
        progress(app, "verify");
        ensure!(restart || installed()?.is_none(), "Windows 仍保留安装记录，请重新打开安装程序检查");
        return Ok(restart);
    }
    ensure!(digest(MSI) == PACKAGE.sha256, "安装包校验失败，请重新获取安装程序");
    let temp = std::env::temp_dir().join(format!("AppZeroSetup-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&temp).context("无法创建安装临时目录")?;
    let stage = Staged(temp);
    let msi = stage.0.join("AppZero.msi");
    let mut f = OpenOptions::new().create_new(true).write(true).open(&msi)?;
    f.write_all(MSI)?;
    f.sync_all()?;
    drop(f);
    let mut lock = OpenOptions::new().read(true).share_mode(1).open(&msi)?;
    ensure!(
        regular(&msi)?
            && format!("{:x}", {
                let mut h = Sha256::new();
                std::io::copy(&mut lock, &mut h)?;
                h.finalize()
            }) == PACKAGE.sha256,
        "临时安装文件校验失败"
    );
    let features = if plan.operation == Operation::Repair {
        "REINSTALL=ALL REINSTALLMODE=vamus".to_string()
    } else {
        let mut value = "ADDLOCAL=Core".to_string();
        if plan.desktop {
            value.push_str(",DesktopLink")
        }
        if plan.menu {
            value.push_str(",MenuLink")
        }
        value
    };
    let args = format!(r#"INSTALLDIR="{}" {} {}"#, settings.folder.display(), features, common);
    let restart = run_transaction(app, Some(&msi), &PACKAGE.product, &args)?;
    drop(lock);
    progress(app, "verify");
    let receipt = installed()?.context("系统没有返回安装记录，请重试")?;
    ensure!(
        receipt.product == PACKAGE.product
            && receipt
                .folder
                .as_os_str()
                .to_string_lossy()
                .trim_end_matches('\\')
                .eq_ignore_ascii_case(&plan.folder.to_string_lossy()),
        "安装位置或版本与预期不符，请检查系统安装记录"
    );
    ensure!(
        receipt.desktop == plan.desktop && receipt.menu == plan.menu,
        "快捷方式登记不完整，请重新运行安装程序进行修复"
    );
    if !restart {
        verify_exe(&exe)?;
    }
    Ok(restart)
}
