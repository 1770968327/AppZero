//! This mover accepts only plain single-stream NTFS files. It verifies owner,
//! access list, attributes, creation/modify times and contents on the second volume.
use super::*;
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use windows::{
    Win32::{
        Foundation::{ERROR_HANDLE_EOF, FILETIME, HANDLE},
        Security::*,
        Storage::FileSystem::*,
    },
    core::{BOOL, PCWSTR},
};

fn descriptor(path: &Path) -> Result<Vec<u32>> {
    let f = wide(path);
    let flags = (DACL_SECURITY_INFORMATION | OWNER_SECURITY_INFORMATION).0;
    let mut bytes = 0;
    unsafe {
        let _ = GetFileSecurityW(PCWSTR(f.as_ptr()), flags, None, 0, &mut bytes);
    }
    ensure!((1..=1024 * 1024).contains(&bytes), "无法读取文件权限");
    let mut buf = vec![0u32; bytes.div_ceil(4) as usize];
    let sd = PSECURITY_DESCRIPTOR(buf.as_mut_ptr().cast());
    unsafe {
        GetFileSecurityW(PCWSTR(f.as_ptr()), flags, Some(sd), bytes, &mut bytes).ok()?;
    }
    Ok(buf)
}
pub fn access_key(path: &Path) -> Result<String> {
    let mut buf = descriptor(path)?;
    let sd = PSECURITY_DESCRIPTOR(buf.as_mut_ptr().cast());
    let mut present = BOOL(0);
    let mut defaulted = BOOL(0);
    let mut acl = std::ptr::null_mut();
    let mut owner = PSID::default();
    // Both returned views live inside the self-relative descriptor in buf.
    unsafe {
        GetSecurityDescriptorDacl(sd, &mut present, &mut acl, &mut defaulted)?;
        GetSecurityDescriptorOwner(sd, &mut owner, &mut defaulted)?;
        ensure!(present.as_bool() && !acl.is_null() && !owner.0.is_null(), "不支持无访问控制列表的目录");
        let rights = std::slice::from_raw_parts(acl.cast::<u8>(), (*acl).AclSize as usize);
        let owner = std::slice::from_raw_parts(owner.0.cast::<u8>(), GetLengthSid(owner) as usize);
        Ok(format!("{}:{}", digest(owner), digest(rights)))
    }
}
pub fn protect(src: &Path, dst: &Path, expected: &str) -> Result<()> {
    if access_key(dst)? == expected {
        return Ok(());
    }
    let mut sd = descriptor(src)?;
    let flags = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
    unsafe {
        SetFileSecurityW(PCWSTR(wide(dst).as_ptr()), flags, PSECURITY_DESCRIPTOR(sd.as_mut_ptr().cast()))
            .ok()
            .context("目标无法保留原访问权限")?
    }
    ensure!(access_key(dst)? == expected, "所有者或访问权限不能等价保留，请改用手动重装");
    Ok(())
}
fn single_stream(path: &Path, is_dir: bool) -> Result<()> {
    let mut data = WIN32_FIND_STREAM_DATA::default();
    let info = std::ptr::addr_of_mut!(data).cast();
    let handle = unsafe { FindFirstStreamW(PCWSTR(wide(path).as_ptr()), FindStreamInfoStandard, info, None) };
    match handle {
        Err(e) if e.code() == ERROR_HANDLE_EOF.to_hresult() && is_dir => Ok(()),
        Err(e) => Err(e.into()),
        Ok(h) => {
            let stream = unwide(&data.cStreamName);
            let next = unsafe { FindNextStreamW(h, info) };
            unsafe { FindClose(h)? }
            ensure!(
                stream == "::$DATA" && next.is_err_and(|e| e.code() == ERROR_HANDLE_EOF.to_hresult()),
                "包含附加数据流，保留原件 · {}",
                text(path)
            );
            Ok(())
        }
    }
}
fn filetime(n: u64) -> FILETIME {
    FILETIME { dwLowDateTime: n as u32, dwHighDateTime: (n >> 32) as u32 }
}
pub fn finish(path: &Path, entry: &Leaf) -> Result<()> {
    plain(path)?;
    let handle = fs::OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let start = filetime(entry.created);
    let changed = filetime(entry.changed);
    unsafe { SetFileTime(HANDLE(handle.as_raw_handle()), Some(&start), None, Some(&changed))? }
    drop(handle);
    let raw = entry.flags & !FILE_ATTRIBUTE_DIRECTORY.0;
    unsafe {
        SetFileAttributesW(
            PCWSTR(wide(path).as_ptr()),
            if raw == 0 { FILE_ATTRIBUTE_NORMAL } else { FILE_FLAGS_AND_ATTRIBUTES(raw) },
        )?
    }
    Ok(())
}
pub fn leaf(root: &Path, path: &Path, job: &Job) -> Result<Leaf> {
    plain(path)?;
    let meta = fs::symlink_metadata(path)?;
    let (id, links, used) = identity(path)?;
    ensure!(meta.is_dir() || meta.is_file() && links == 1, "目录内存在硬链接或特殊对象，保留原件");
    let allowed = FILE_ATTRIBUTE_NORMAL.0
        | FILE_ATTRIBUTE_DIRECTORY.0
        | FILE_ATTRIBUTE_ARCHIVE.0
        | FILE_ATTRIBUTE_HIDDEN.0
        | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED.0;
    ensure!(meta.file_attributes() & !allowed == 0, "有只读、系统、压缩、加密或特殊文件 · {}", text(path));
    single_stream(path, meta.is_dir())?;
    let rights = access_key(path)?;
    let hash = if meta.is_file() { crate::transfer::format::hash(path, job)? } else { String::new() };
    let rel = text(path.strip_prefix(root)?);
    ensure!(relative(&rel), "不规范的相对位置");
    Ok(Leaf {
        rel,
        hash,
        dir: meta.is_dir(),
        size: if meta.is_file() { meta.len() } else { 0 },
        used: if meta.is_file() { used } else { 0 },
        id,
        changed: meta.last_write_time(),
        created: meta.creation_time(),
        flags: meta.file_attributes(),
        rights,
    })
}
pub fn junction_id(path: &Path, target: &Path) -> Result<String> {
    plain(path.parent().context("无上级位置")?)?;
    let actual = junction::get_target(path).context("原位置不再是目录联接")?;
    ensure!(key(text(&actual).trim_start_matches(r"\\?\")) == key(target), "联接已改指向，禁止自动处理");
    let file = fs::OpenOptions::new()
        .access_mode(0)
        .share_mode(7)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info)? }
    ensure!(info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0, "没有找到预期的目录联接");
    Ok(format!("{}-{}-{}", info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow))
}
pub fn rename_link(src: &Path, dst: &Path, target: &Path, id: &str) -> Result<()> {
    ensure!(src.parent() == dst.parent() && junction_id(src, target)? == id, "旧目录联接已变化");
    plain(dst)?;
    ensure!(!dst.try_exists()?, "目标目录被占用");
    // Move only the exact junction, never follow or recreate a user-provided path.
    unsafe { MoveFileW(PCWSTR(wide(src).as_ptr()), PCWSTR(wide(dst).as_ptr()))? }
    ensure!(junction_id(dst, target)? == id, "移动后的联接发生变化");
    Ok(())
}

pub fn discard(file: &Path, expected: &Leaf) -> Result<()> {
    plain(file)?;
    let mut current = fs::OpenOptions::new()
        .access_mode(DELETE.0 | FILE_READ_ATTRIBUTES.0 | if expected.dir { 0 } else { FILE_GENERIC_READ.0 })
        .share_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(file)?;
    let handle = HANDLE(current.as_raw_handle());
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(handle, &mut info)? }
    let id =
        format!("{:08x}-{:08x}{:08x}", info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow);
    ensure!(
        expected.id == id
            && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 == 0
            && expected.dir == current.metadata()?.is_dir(),
        "旧副本身份变化，停止释放"
    );
    if !expected.dir {
        let meta = current.metadata()?;
        ensure!(
            info.nNumberOfLinks == 1
                && meta.len() == expected.size
                && meta.last_write_time() == expected.changed,
            "旧副本被修改"
        );
        let hash = crate::transfer::format::copy(
            &mut current,
            &mut std::io::sink(),
            expected.size,
            &Job::default(),
        )?;
        ensure!(hash == expected.hash, "旧副本内容发生变化")
    }
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    unsafe {
        SetFileInformationByHandle(
            handle,
            FileDispositionInfo,
            std::ptr::addr_of!(info).cast(),
            std::mem::size_of_val(&info) as u32,
        )?;
    }
    Ok(())
}
