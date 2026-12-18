//! Windows environment, stable file identifiers and read-only shell utilities.
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    env, fs, io,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{HANDLE, HLOCAL, LocalFree},
        Storage::FileSystem::*,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ},
            Environment::ExpandEnvironmentStringsW,
            WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        },
        UI::Shell::{IShellLinkW, ShellLink},
    },
    core::{Interface, PCWSTR},
};
use winreg::{RegKey, enums::*};

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
pub fn unwide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(s.len())])
}
pub fn text(p: impl AsRef<Path>) -> String {
    p.as_ref().to_string_lossy().into_owned()
}
/// Registry paths and ordinary file paths stay lexical. When Windows emits
/// an 8.3 alias (e.g. %TEMP%), expand just the short ancestor so even a
/// missing child compares correctly against ShellLink's long target.
fn expand_short(s: &str) -> Option<String> {
    let end = s
        .split_inclusive('\\')
        .scan(0, |n, segment| {
            *n += segment.len();
            Some((*n, segment))
        })
        .filter(|(_, part)| part.as_bytes().windows(2).any(|v| v[0] == b'~' && v[1].is_ascii_digit()))
        .map(|v| v.0)
        .last()?;
    let prefix = &s[..end].trim_end_matches('\\');
    if !local_path(Path::new(prefix)) || plain(Path::new(prefix)).is_err() {
        return None;
    }
    let buf = wide(prefix);
    let len = unsafe { GetLongPathNameW(PCWSTR(buf.as_ptr()), None) };
    if len == 0 || len > 32768 {
        return None;
    }
    let mut out = vec![0u16; len as usize];
    let n = unsafe { GetLongPathNameW(PCWSTR(buf.as_ptr()), Some(&mut out)) };
    if n == 0 || n >= len {
        return None;
    }
    let suffix = &s[prefix.len()..];
    Some(format!("{}{suffix}", unwide(&out)))
}
pub fn key(p: impl AsRef<Path>) -> String {
    let raw = text(p).replace('/', "\\");
    let expanded = if raw.contains('~') { expand_short(&raw).unwrap_or(raw) } else { raw };
    expanded.trim_end_matches('\\').to_lowercase()
}
pub fn within(child: impl AsRef<Path>, parent: impl AsRef<Path>) -> bool {
    let (a, b) = (key(child), key(parent));
    !b.is_empty() && (a == b || a.strip_prefix(&b).is_some_and(|s| s.starts_with('\\')))
}
pub fn digest(bytes: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
pub fn uid() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
pub fn now() -> i64 {
    chrono::Local::now().timestamp_millis()
}
pub fn stamp(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

pub struct Apartment(bool);
impl Apartment {
    pub fn init() -> Self {
        Self(unsafe { RoInitialize(RO_INIT_MULTITHREADED).is_ok() })
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            unsafe { RoUninitialize() }
        }
    }
}

pub fn expand(s: &str) -> String {
    if !s.contains('%') {
        return s.to_owned();
    }
    let mut buffer = vec![0u16; 32768];
    let n = unsafe { ExpandEnvironmentStringsW(PCWSTR(wide(s).as_ptr()), Some(&mut buffer)) };
    if n == 0 || n as usize > buffer.len() { s.to_owned() } else { unwide(&buffer) }
}
pub fn local_path(p: &Path) -> bool {
    let s = p.as_os_str().as_encoded_bytes();
    if s.len() < 3
        || !s[0].is_ascii_alphabetic()
        || s[1] != b':'
        || !matches!(s[2], b'\\' | b'/')
        || s[2..].iter().any(|x| matches!(x, b':' | b'"' | b'*' | b'?' | b'|' | 0..=31))
    {
        return false;
    }
    if p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return false;
    }
    let root = [s[0] as u16, 58, 92, 0];
    matches!(unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) }, 2 | 3)
}
pub fn plain(p: &Path) -> Result<()> {
    ensure!(local_path(p), "只支持本地磁盘上的规范路径");
    ensure!(p.to_str().is_some(), "路径编码无法无损保存");
    for comp in p.components() {
        if let Component::Normal(part) = comp {
            let part = part.to_string_lossy();
            ensure!(!part.ends_with([' ', '.']), "路径包含不明确的名称");
            let stem = part.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
            ensure!(
                !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
                    && !((stem.starts_with("com") || stem.starts_with("lpt"))
                        && stem.len() == 4
                        && stem.as_bytes()[3].is_ascii_digit()),
                "跳过 Windows 设备名称"
            );
        }
    }
    for a in p.ancestors() {
        if a.as_os_str().is_empty() {
            continue;
        }
        match fs::symlink_metadata(a) {
            Ok(m) => ensure!(
                m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0,
                "跳过重解析点、符号链接或云端占位文件"
            ),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}
pub fn one_drive(a: &Path, b: &Path) -> bool {
    local_path(a)
        && local_path(b)
        && a.as_os_str().as_encoded_bytes()[0].eq_ignore_ascii_case(&b.as_os_str().as_encoded_bytes()[0])
}

pub fn identity(p: &Path) -> Result<(String, u32, u64)> {
    let file = fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(7)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(p)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info)?;
    }
    ensure!(info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0, "重解析点不能更改");
    let mut standard = FILE_STANDARD_INFO::default();
    let got = unsafe {
        GetFileInformationByHandleEx(
            HANDLE(file.as_raw_handle()),
            FileStandardInfo,
            (&mut standard as *mut FILE_STANDARD_INFO).cast(),
            std::mem::size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    let n = if got.is_ok() {
        standard.AllocationSize.max(0) as u64
    } else {
        ((info.nFileSizeHigh as u64) << 32) | info.nFileSizeLow as u64
    };
    Ok((
        format!("{:08x}-{:08x}{:08x}", info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow),
        info.nNumberOfLinks,
        n,
    ))
}
pub fn move_new(src: &Path, to: &Path) -> Result<()> {
    plain(src)?;
    plain(to)?;
    ensure!(!to.try_exists()?, "原位置已有同名内容，请选择还原副本");
    unsafe {
        MoveFileW(PCWSTR(wide(src).as_ptr()), PCWSTR(wide(to).as_ptr()))?;
    }
    Ok(())
}
pub fn shortcut(p: &Path) -> Result<(String, String)> {
    ensure!(p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")), "不是快捷方式");
    plain(p)?;
    let _apt = Apartment::init();
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        let persist: IPersistFile = link.cast()?;
        persist.Load(PCWSTR(wide(p).as_ptr()), STGM_READ)?;
        let mut path = vec![0u16; 32768];
        let mut args = vec![0u16; 32768];
        link.GetPath(&mut path, std::ptr::null_mut(), 4)?;
        let _ = link.GetArguments(&mut args);
        let file = expand(&unwide(&path));
        ensure!(local_path(Path::new(&file)), "快捷方式未指向本地文件");
        Ok((file, unwide(&args)))
    }
}

pub fn crypt(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    use windows::Win32::Security::Cryptography::*;
    let input = CRYPT_INTEGER_BLOB { cbData: bytes.len().try_into()?, pbData: bytes.as_ptr() as _ };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if encrypt {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        }
        ensure!(!output.pbData.is_null(), "备份数据为空");
        let data = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(data)
    }
}

#[derive(Clone, Serialize)]
pub struct Disk {
    pub root: String,
    pub free: u64,
    pub total: u64,
    pub external: bool,
}
pub fn disks() -> Vec<Disk> {
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(|i| mask & (1 << i) != 0)
        .filter_map(|i| {
            let root = format!("{}:\\", (b'A' + i) as char);
            let w = wide(&root);
            let drive = unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) };
            if !matches!(drive, 2 | 3) {
                return None;
            }
            let (mut total, mut free) = (0, 0);
            unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), Some(&mut total), None).ok()? }
            Some(Disk { root, free, total, external: drive == 2 })
        })
        .collect()
}

#[derive(Clone, Debug)]
pub struct System {
    pub home: PathBuf,
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub shared: PathBuf,
    pub windows: PathBuf,
    pub programs: Vec<PathBuf>,
    pub data: PathBuf,
    #[cfg(any(test, feature = "lab"))]
    pub sandbox: Option<(PathBuf, String)>,
}
impl System {
    pub fn production() -> Result<Self> {
        let home = dirs::home_dir().context("找不到用户目录")?;
        let local = dirs::data_local_dir().context("找不到本地应用数据目录")?;
        let roaming = dirs::data_dir().context("找不到应用数据目录")?;
        let shared = PathBuf::from(env::var_os("ProgramData").unwrap_or("C:\\ProgramData".into()));
        let windows = PathBuf::from(env::var_os("SystemRoot").unwrap_or("C:\\Windows".into()));
        let programs =
            ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(env::var_os).map(PathBuf::from).collect();
        let data = local.join("AppZero");
        Ok(Self {
            home,
            local,
            roaming,
            shared,
            windows,
            programs,
            data,
            #[cfg(any(test, feature = "lab"))]
            sandbox: None,
        })
    }
    pub fn is_lab(&self) -> bool {
        #[cfg(any(test, feature = "lab"))]
        {
            self.sandbox.is_some()
        }
        #[cfg(not(any(test, feature = "lab")))]
        {
            false
        }
    }
    pub fn reg_parts(&self, path: &str) -> Result<(RegKey, String)> {
        let (hive, sub) = path.split_once('\\').context("注册表路径不完整")?;
        ensure!(
            !sub.is_empty() && !sub.contains('\0') && !sub.contains("\\\\") && !sub.ends_with('\\'),
            "无效的注册表路径"
        );
        #[cfg(any(test, feature = "lab"))]
        if let Some((_, prefix)) = &self.sandbox {
            return Ok((RegKey::predef(HKEY_CURRENT_USER), format!("{}\\{}", prefix, path)));
        }
        let hive = match hive {
            "HKCU" => HKEY_CURRENT_USER,
            "HKLM" => HKEY_LOCAL_MACHINE,
            _ => bail!("注册表根节点无效"),
        };
        Ok((RegKey::predef(hive), sub.into()))
    }
    pub fn reg(&self, path: &str, access: u32) -> Result<RegKey> {
        let (hive, sub) = self.reg_parts(path)?;
        Ok(hive.open_subkey_with_flags(sub, access | KEY_WOW64_64KEY)?)
    }
    pub fn menus(&self) -> Vec<PathBuf> {
        [&self.roaming, &self.shared].map(|p| p.join(r"Microsoft\Windows\Start Menu\Programs")).to_vec()
    }
    pub fn desktops(&self) -> Vec<PathBuf> {
        if self.is_lab() {
            return vec![self.home.join("Desktop")];
        }
        [dirs::desktop_dir(), env::var_os("PUBLIC").map(|x| PathBuf::from(x).join("Desktop"))]
            .into_iter()
            .flatten()
            .collect()
    }
    pub fn safe_shortcut_path(&self, p: &Path) -> bool {
        self.desktops().iter().any(|d| p.parent() == Some(d.as_path()))
            && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            && !within(p, &self.windows)
            && !within(p, &self.data)
            && !key(p).split('\\').any(|s| s.starts_with("onedrive"))
            && plain(p).is_ok()
    }
    pub fn guarded(&self, p: &Path) -> bool {
        #[cfg(any(test, feature = "lab"))]
        if let Some((root, _)) = &self.sandbox
            && !within(p, root)
        {
            return true;
        }
        if !local_path(p) || p.parent().is_none() || within(p, &self.windows) || within(p, &self.data) {
            return true;
        }
        let mut critical = vec![
            self.home.clone(),
            self.local.clone(),
            self.roaming.clone(),
            self.shared.clone(),
            self.local.join("Programs"),
            self.local.join("Packages"),
            self.local.join("Temp"),
        ];
        critical.extend(self.programs.iter().cloned());
        critical.extend(self.desktops());
        critical.extend(self.menus());
        if critical.iter().any(|root| within(root, p)) {
            return true;
        }
        if env::current_exe().is_ok_and(|e| within(e, p)) {
            return true;
        }
        let k = key(p);
        let protected = [
            "documents",
            "pictures",
            "downloads",
            "desktop",
            "videos",
            "music",
            "saved games",
            "onedrive",
            "common files",
            "windowsapps",
            "windows kits",
            "microsoft.net",
            "driverstore",
            "system volume information",
            "$recycle.bin",
            "recovery",
            "boot",
            ".appzero-vault",
            "appzero",
            "winsxs",
        ];
        if k.split('\\').any(|s| protected.contains(&s) || s.starts_with("onedrive - ")) {
            return true;
        }
        let leaf = k.rsplit('\\').next().unwrap_or("");
        [
            "program files",
            "program files (x86)",
            "programdata",
            "users",
            "windows",
            "windows.old",
            "apps",
            "games",
            "steamapps",
            "common",
            "software",
            "tools",
            "programs",
            "软件",
            "游戏",
            "microsoft",
            "packages",
            "appdata",
            "bin",
            "temp",
            "local",
            "roaming",
            "public",
        ]
        .contains(&leaf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_boundaries() {
        assert!(within("C:/Programs/APP/a.txt", r"c:\programs\App"));
        assert!(!within("C:/Programs/Apple", r"c:\programs\App"));
        assert!(!local_path(Path::new(r"\\server\share\x")));
        assert!(!local_path(Path::new(r"C:\apps\..\Windows")));
        assert!(!local_path(Path::new(r"C:\apps\name:stream")));
        let sys = System::production().unwrap();
        assert!(sys.guarded(&sys.programs[0]));
        assert!(sys.guarded(&sys.roaming.join("..")));
    }
    #[test]
    fn backup_crypto() {
        let mut b = crypt(b"appzero-test", true).unwrap();
        assert_eq!(crypt(&b, false).unwrap(), b"appzero-test");
        let index = b.len() / 2;
        b[index] ^= 1;
        assert!(crypt(&b, false).is_err());
    }
}
