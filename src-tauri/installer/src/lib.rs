//! Destination checks for the AppZero Windows Installer bootstrapper.
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    io::ErrorKind,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::{
    Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW},
    core::PCWSTR,
};

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub fn version(value: &str) -> Result<[u16; 3]> {
    let parts = value.split('.').map(str::parse).collect::<Result<Vec<_>, _>>()?;
    parts.try_into().map_err(|_| anyhow::anyhow!("版本格式错误"))
}

pub fn selected(base: &Path) -> PathBuf {
    if base.file_name().is_some_and(|s| s.eq_ignore_ascii_case("AppZero")) {
        base.into()
    } else {
        base.join("AppZero")
    }
}

fn validate_name(name: &str) -> Result<()> {
    let bytes = name.as_bytes();
    ensure!(
        bytes.len() >= 4 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\",
        "请选择本机磁盘上的目录"
    );
    ensure!(name.encode_utf16().count() <= 200, "安装路径太长，请选较短的路径");
    for segment in name[3..].split('\\') {
        ensure!(
            !segment.is_empty()
                && !segment.ends_with([' ', '.'])
                && !segment.chars().any(|c| c.is_control() || r#"/<>:"|?*"#.contains(c)),
            "路径中含有无效字符"
        );
        let upper = segment.split('.').next().unwrap_or_default().trim().to_ascii_uppercase();
        ensure!(
            !matches!(
                upper.as_str(),
                "CON"
                    | "PRN"
                    | "NUL"
                    | "AUX"
                    | "CONIN$"
                    | "CONOUT$"
                    | "$RECYCLE"
                    | "SYSTEM VOLUME INFORMATION"
            ) && !["COM", "LPT"].iter().any(|p| upper
                .strip_prefix(p)
                .is_some_and(|s| s.len() == 1 && s.as_bytes()[0].is_ascii_digit())),
            "请选择普通文件夹"
        );
    }
    ensure!(
        Path::new(name).file_name().is_some_and(|s| s.eq_ignore_ascii_case("AppZero")),
        "请选择专用的 AppZero 文件夹"
    );
    Ok(())
}

pub fn regular(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(m.file_attributes() & 0x400 == 0, "路径包含目录联接或符号链接，请更换位置");
            Ok(true)
        }
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).context("无法检查安装目录，请检查访问权限"),
    }
}

fn within(path: &Path, root: &Path) -> bool {
    path.ancestors().any(|p| p.as_os_str().eq_ignore_ascii_case(root.as_os_str()))
}

pub fn check_path(name: &str, existing: bool) -> Result<()> {
    validate_name(name)?;
    let root = Path::new(name);
    ensure!(unsafe { GetDriveTypeW(PCWSTR(wide(&name[..3]).as_ptr())) } == 3, "请选择本机固定磁盘");
    for component in root.ancestors().collect::<Vec<_>>().into_iter().rev() {
        if regular(component)? {
            ensure!(component.is_dir(), "目标位置存在同名文件");
        }
    }
    if !existing {
        if let Some(local) = dirs::data_local_dir() {
            ensure!(!within(root, &local.join("AppZero")), "此处保存净空备份和恢复记录，请更换目录");
        }
        for key in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData"] {
            if let Some(path) = std::env::var_os(key) {
                ensure!(!within(root, &PathBuf::from(path)), "请选择当前账户可写的非系统目录");
            }
        }
        if root.is_dir() {
            ensure!(
                fs::read_dir(root)?.next().is_none(),
                "此目录已有文件。为保护现有内容，请选空目录或其他位置"
            );
        }
    } else {
        for name in [
            "AppZero.exe",
            "THIRD-PARTY-NOTICES.txt",
            "docs",
            "docs\\AppZero-迁移与换盘.md",
            "docs\\AppZero-重装核对表.html",
            "docs\\AppZero-跟踪组件.md",
        ] {
            let p = root.join(name);
            if regular(&p)? {
                ensure!(p.is_dir() == (name == "docs"), "已安装文件类型异常，请检查安装目录")
            }
        }
    }
    Ok(())
}

pub fn free_bytes(name: &str) -> Result<u64> {
    let parent = Path::new(name).ancestors().find(|p| p.is_dir()).context("磁盘不可用")?;
    let mut available = 0;
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide(&parent.to_string_lossy()).as_ptr()),
            Some(&mut available),
            None,
            None,
        )
    }
    .context("无法读取磁盘空间")?;
    Ok(available)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_aliases_devices_and_property_injection() {
        for bad in [
            r"\\server\data\AppZero",
            r"\\?\C:\AppZero",
            r"D:\..\AppZero",
            r"C:\aux.txt\AppZero",
            r#"D:\a" ADDLOCAL=Other "\AppZero"#,
            r"D:\data:stream\AppZero",
            r"C:\.\AppZero",
            r"C:\tmp.\AppZero",
            r"C:\nul\AppZero",
            r"D:\\AppZero",
            "D:\\bad\0xx\\AppZero",
            r"C:\AppZero2",
        ] {
            assert!(validate_name(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn chinese_spaces_and_drive_roots() {
        for name in
            [r"D:\AppZero", r"F:\我的 软件\AppZero", r"C:\Users\Example\AppData\Local\Programs\AppZero"]
        {
            validate_name(name).unwrap();
            assert_eq!(selected(Path::new(name)), Path::new(name));
        }
        assert_eq!(selected(Path::new(r"F:\软件")), Path::new(r"F:\软件\AppZero"));
    }
    #[test]
    fn version_order_is_numeric() {
        assert!(version("0.9.9").unwrap() < version("0.10.0").unwrap());
        assert!(version("0.10.0").unwrap() < version("0.10.12").unwrap());
        assert!(version("0.10").is_err());
    }
    #[test]
    fn nonempty_portable_and_data_are_protected() {
        let home = std::env::temp_dir().join(format!("AppZeroSetup-{}", uuid::Uuid::new_v4()));
        let root = home.join("AppZero");
        fs::create_dir_all(&root).unwrap();
        let path = root.to_str().unwrap();
        check_path(path, false).unwrap();
        let other = root.join("important.txt");
        fs::write(&other, "keep").unwrap();
        assert!(check_path(path, false).is_err());
        assert!(check_path(path, true).is_ok());
        assert_eq!(fs::read_to_string(&other).unwrap(), "keep");
        fs::remove_file(other).unwrap();
        fs::remove_dir(root).unwrap();
        fs::remove_dir(home).unwrap();
    }
}
