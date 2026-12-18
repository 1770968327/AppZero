//! Read-only Windows volume preflight. A different letter is not evidence of
//! independent storage. Unknown or virtual layouts must be reported as such.
use crate::platform::*;
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{
    fs::OpenOptions,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
};
use windows::{
    Win32::{
        Foundation::HANDLE,
        Storage::FileSystem::{
            GetDiskFreeSpaceExW, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW,
            IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
        },
        System::{IO::DeviceIoControl, Ioctl::DISK_EXTENT},
    },
    core::PCWSTR,
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    pub root: String,
    pub free: u64,
    pub total: u64,
    pub fs: String,
    pub label: String,
    pub serial: u32,
    pub guid: String,
    pub disks: Vec<u32>,
    pub max_file: u64,
}
#[repr(C)]
struct Extents {
    count: u32,
    entries: [DISK_EXTENT; 64],
}
fn physical(root: &str) -> Option<Vec<u32>> {
    let path = format!(r"\\.\{}", root.get(..2)?);
    let file = OpenOptions::new().access_mode(0).share_mode(3).open(&path).ok()?;
    let mut extents = Extents { count: 0, entries: [DISK_EXTENT::default(); 64] };
    let mut count = 0;
    // The handle and aligned fixed buffer remain live until the synchronous call returns.
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
            None,
            0,
            Some(std::ptr::addr_of_mut!(extents).cast()),
            std::mem::size_of::<Extents>() as u32,
            Some(&mut count),
            None,
        )
        .ok()?
    }
    let n = extents.count as usize;
    if n == 0
        || n > 64
        || (count as usize) < std::mem::offset_of!(Extents, entries) + n * std::mem::size_of::<DISK_EXTENT>()
    {
        return None;
    }
    let mut disks = extents.entries[..n].iter().map(|e| e.DiskNumber).collect::<Vec<_>>();
    disks.sort_unstable();
    disks.dedup();
    Some(disks)
}
pub fn query(path: &Path) -> Result<Volume> {
    ensure!(local_path(path), "目标磁盘未连接或不是本地磁盘");
    let root = text(path.ancestors().last().context("无法确定磁盘")?);
    let w = wide(&root);
    let drive = PCWSTR(w.as_ptr());
    let mut label = [0; 261];
    let mut serial = 0;
    let mut system = [0; 64];
    let mut name = [0; 128];
    let mut free = 0;
    let mut total = 0;
    unsafe {
        GetDiskFreeSpaceExW(drive, Some(&mut free), Some(&mut total), None)
            .context("无法读取磁盘可用空间")?;
        GetVolumeInformationW(drive, Some(&mut label), Some(&mut serial), None, None, Some(&mut system))
            .context("无法确认文件系统")?;
        let _ = GetVolumeNameForVolumeMountPointW(drive, &mut name);
    }
    let fs = unwide(&system);
    let max_file =
        if matches!(fs.to_ascii_uppercase().as_str(), "FAT" | "FAT32") { u32::MAX.into() } else { 0 };
    let disks = physical(&root).unwrap_or_default();
    Ok(Volume { root, free, total, fs, label: unwide(&label), serial, guid: unwide(&name), disks, max_file })
}
impl Volume {
    pub fn check(&self, need: u64, largest: u64) -> Result<()> {
        ensure!(
            self.max_file == 0 || largest <= self.max_file,
            "目标盘文件系统的单文件上限不足，请换用 NTFS 或 exFAT 位置"
        );
        ensure!(self.free >= need, "目标盘可用空间不足，请换盘或减少所选内容");
        Ok(())
    }
    pub fn same_disk(&self, other: &Self) -> Option<bool> {
        if self.root.eq_ignore_ascii_case(&other.root) || !self.guid.is_empty() && self.guid == other.guid {
            return Some(true);
        }
        if self.disks.is_empty() || other.disks.is_empty() {
            return None;
        }
        Some(self.disks.iter().any(|d| other.disks.contains(d)))
    }
    pub fn key(&self) -> String {
        digest(format!("{}|{}|{}|{:?}", self.root, self.guid, self.serial, self.disks))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_limits_and_free_space() -> Result<()> {
        let mut v = query(&std::env::temp_dir())?;
        assert!(v.free > 0 && !v.fs.is_empty());
        assert_eq!(v.same_disk(&v), Some(true));
        v.free = 500;
        assert!(v.check(501, 0).is_err());
        v.free = u64::MAX;
        v.max_file = u32::MAX.into();
        assert!(v.check(v.free, 1u64 << 32).is_err());
        Ok(())
    }
}
