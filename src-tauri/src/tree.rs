//! Deterministic, bounded inspection for a single candidate. Preview uses
//! identities and metadata. The vault additionally validates payload contents.
use crate::{platform::*, task::Job};
use anyhow::{Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::Read, os::windows::fs::MetadataExt, path::Path};
use walkdir::WalkDir;

pub const MAX_ENTRIES: usize = 250_000;
#[derive(Default, Debug, Clone)]
pub struct Stats {
    pub used: u64,
    pub logical: u64,
    pub files: u64,
    pub protected: String,
    pub fingerprint: String,
    pub cache: u64,
    pub private: u64,
    pub incomplete: bool,
    pub uncopyable: bool,
    pub hard_links: Vec<(String, u64, u8)>,
}

pub fn cache_name(name: &str) -> bool {
    matches!(
        name.to_lowercase().as_str(),
        "cache"
            | "caches"
            | "code cache"
            | "gpucache"
            | "gpu cache"
            | "cache_storage"
            | "log"
            | "logs"
            | "temp"
            | "tmp"
            | "crashpad"
            | "crashdumps"
            | "crashes"
            | "shadercache"
            | "webcache"
            | "localcache"
            | "tempstate"
            | "dawncache"
            | "dawnwebgpucache"
            | "dawngraphitecache"
            | "blob_storage"
    )
}
pub fn private_name(p: &Path) -> bool {
    let Some(n) = p.file_name().map(|s| s.to_string_lossy().to_lowercase()) else { return false };
    let n = n.as_str();
    if matches!(
        n,
        "save"
            | "saves"
            | "savegames"
            | "saved games"
            | "savedgames"
            | "savegame"
            | "userdata"
            | "user data"
            | "saved"
            | "players"
            | "profiles"
            | "projects"
            | "documents"
            | "bookmarks"
            | "passwords"
            | "login data"
            | "cookies"
            | "history"
            | "wallet"
            | "backups"
            | "screenshots"
            | "mods"
            | "mod"
            | "plugins"
            | "natives"
            | ".git"
            | ".ssh"
            | ".appzero-vault"
            | "存档"
            | "文档"
            | "项目"
            | "用户数据"
            | "游戏存档"
    ) {
        return true;
    }
    if crate::video::scan::protect(p) {
        return true;
    }
    if n.contains("savegame") || n.contains("存档") {
        return true;
    }
    matches!(
        p.extension().and_then(|v| v.to_str()).unwrap_or_default().to_lowercase().as_str(),
        "sl2"
            | "co2"
            | "sav"
            | "save"
            | "ess"
            | "sgm"
            | "d2s"
            | "fos"
            | "me3"
            | "me2"
            | "mod"
            | "kdbx"
            | "pst"
            | "ost"
            | "pdf"
            | "docm"
            | "odt"
            | "ods"
            | "odp"
            | "rtf"
            | "pages"
            | "numbers"
            | "keynote"
            | "indd"
            | "ai"
            | "sketch"
            | "fig"
            | "kra"
            | "clip"
            | "flp"
            | "als"
            | "veg"
            | "sln"
            | "xcodeproj"
            | "uproject"
            | "safetensors"
            | "gguf"
            | "vhd"
            | "vhdx"
            | "vmdk"
            | "doc"
            | "docx"
            | "xls"
            | "xlsx"
            | "ppt"
            | "pptx"
            | "psd"
            | "blend"
            | "dwg"
            | "prproj"
            | "aep"
            | "pfx"
            | "pem"
            | "key"
            | "wallet"
    )
}

pub fn inspect(p: &Path, job: &Job) -> Result<Stats> {
    plain(p)?;
    let mut stats = Stats::default();
    let mut hash = Sha256::new();
    let mut seen = HashSet::new();
    let mut walk =
        WalkDir::new(p).follow_links(false).follow_root_links(false).sort_by_file_name().into_iter();
    let mut visited = 0;
    let mut cache_depth = None;
    let mut private_depth = None;
    while let Some(res) = walk.next() {
        job.check()?;
        if visited >= MAX_ENTRIES {
            stats.incomplete = true;
            stats.protected = "目录过大，已显示部分统计".into();
            break;
        }
        visited += 1;
        if visited % 2000 == 0 {
            job.report("分析磁盘占用", format!("{} · {} 个项目", text(p), visited), visited as u64, 0)
        }
        let entry = match res {
            Ok(e) => e,
            Err(_) => {
                stats.incomplete = true;
                continue;
            }
        };
        let path = entry.path();
        let Ok(m) = fs::symlink_metadata(path) else {
            stats.incomplete = true;
            continue;
        };
        if m.file_attributes() & 0x400 != 0 || path.to_str().is_none() {
            if entry.file_type().is_dir() {
                walk.skip_current_dir()
            }
            stats.incomplete = true;
            stats.protected = "含链接、挂载点或无法安全还原的文件名".into();
            continue;
        }
        if entry.file_name().eq_ignore_ascii_case(".AppZero-Vault") {
            stats.uncopyable = true;
            stats.protected = "目录包含隔离区，不支持整目录处理".into()
        }
        let level = entry.depth();
        if cache_depth.is_some_and(|d| level <= d) {
            cache_depth = None
        }
        if private_depth.is_some_and(|d| level <= d) {
            private_depth = None
        }
        if cache_depth.is_none() && cache_name(&entry.file_name().to_string_lossy()) {
            cache_depth = Some(level)
        }
        if private_depth.is_none() && private_name(path) {
            private_depth = Some(level);
            if stats.protected.is_empty() {
                stats.protected =
                    format!("保护个人文件、插件或存档 · {}", entry.file_name().to_string_lossy())
            }
        }
        let Ok((id, links, alloc)) = identity(path) else {
            stats.incomplete = true;
            continue;
        };
        let rel = path.strip_prefix(p)?;
        hash.update(text(rel).as_bytes());
        hash.update([0]);
        hash.update(id.as_bytes());
        hash.update(m.last_write_time().to_le_bytes());
        hash.update(m.len().to_le_bytes());
        if m.is_dir() {
            continue;
        }
        hash.update(links.to_le_bytes());
        if links > 1 {
            stats.uncopyable = true;
            if stats.protected.is_empty() {
                stats.protected = "文件具有多个硬链接，可能由其他程序使用".into()
            }
            if !seen.insert(id.clone()) {
                continue;
            }
        }
        stats.files += 1;
        stats.logical = stats.logical.saturating_add(m.len());
        stats.used = stats.used.saturating_add(alloc);
        let is_private = private_depth.is_some() && private_depth >= cache_depth;
        if is_private {
            stats.private += alloc
        } else if cache_depth.is_some() {
            stats.cache += alloc
        }
        if links > 1 {
            stats.hard_links.push((
                id,
                alloc,
                if is_private {
                    1
                } else if cache_depth.is_some() {
                    2
                } else {
                    0
                },
            ))
        }
    }
    if stats.incomplete && stats.protected.is_empty() {
        stats.protected = "存在无法读取的项目，统计不完整".into()
    }
    stats.fingerprint = format!("{:x}", hash.finalize());
    Ok(stats)
}

/// Includes relative paths, empty directories and file lengths so even a
/// renamed or replaced backup is detected. No following links or overwriting.
pub fn contents(src: &Path, copy: Option<&Path>, job: &Job) -> Result<String> {
    let mut staging = Staging::default();
    let hash = transfer(src, copy, job, &mut staging)?;
    staging.0.clear();
    Ok(hash)
}

/// Roll back only output files actually created in this attempt. Compare
/// Windows file IDs before touching anything, never walk an untrusted tree
/// on cancellation and never remove a nonempty directory.
#[derive(Default)]
struct Staging(Vec<(std::path::PathBuf, String, bool, u64, u64)>);
impl Staging {
    fn remember(&mut self, p: &Path) -> Result<()> {
        let m = fs::symlink_metadata(p)?;
        self.0.push((p.to_owned(), identity(p)?.0, m.is_dir(), m.len(), m.last_write_time()));
        Ok(())
    }
}
impl Drop for Staging {
    fn drop(&mut self) {
        for (p, id, dir, size, stamp) in self.0.iter().rev() {
            if plain(p).is_err() || !identity(p).is_ok_and(|v| &v.0 == id) {
                continue;
            }
            if *dir {
                let _ = fs::remove_dir(p);
            } else if fs::symlink_metadata(p).is_ok_and(|m| m.len() == *size && m.last_write_time() == *stamp)
            {
                let _ = fs::remove_file(p);
            }
        }
    }
}
pub fn copy_verified(src: &Path, to: &Path, expected: &str, job: &Job, publish: Option<&Path>) -> Result<()> {
    let mut staging = Staging::default();
    ensure!(
        transfer(src, Some(to), job, &mut staging)? == expected && contents(to, None, job)? == expected,
        "副本校验未通过，原文件未改动"
    );
    job.check()?;
    if let Some(target) = publish {
        move_new(to, target)?
    }
    staging.0.clear();
    Ok(())
}
fn transfer(src: &Path, copy: Option<&Path>, job: &Job, staging: &mut Staging) -> Result<String> {
    plain(src)?;
    if let Some(to) = copy {
        plain(to)?;
        ensure!(!to.try_exists()?, "备份位置已有文件");
        ensure!(!within(to, src), "备份目标位于源目录内")
    }
    let mut hasher = Sha256::new();
    let mut block = vec![0u8; 256 * 1024];
    for (n, entry) in WalkDir::new(src)
        .follow_links(false)
        .follow_root_links(false)
        .sort_by_file_name()
        .into_iter()
        .enumerate()
    {
        job.check()?;
        ensure!(n < MAX_ENTRIES, "待处理项目太多");
        let e = entry?;
        let p = e.path();
        let m = fs::symlink_metadata(p)?;
        ensure!(m.file_attributes() & 0x400 == 0 && p.to_str().is_some(), "链接和云端占位文件禁止操作");
        let rel = p.strip_prefix(src)?;
        let dest = copy.map(|d| if n == 0 { d.to_owned() } else { d.join(rel) });
        hasher.update(text(rel).as_bytes());
        hasher.update([0]);
        if m.is_dir() {
            hasher.update([1]);
            if let Some(to) = dest {
                fs::create_dir(&to)?;
                staging.remember(&to)?
            }
            continue;
        }
        ensure!(m.is_file() && identity(p)?.1 == 1, "拒绝共享或特殊文件");
        hasher.update([2]);
        hasher.update(m.len().to_le_bytes());
        let mut file = fs::File::open(p)?;
        let mut total = 0;
        loop {
            job.check()?;
            let len = file.read(&mut block)?;
            if len == 0 {
                break;
            }
            hasher.update(&block[..len]);
            total += len as u64;
        }
        ensure!(total == m.len(), "备份期间源文件发生改变");
        if let Some(to) = dest {
            if to.try_exists()? {
                bail!("备份路径出现冲突")
            }
            use windows::{Win32::Storage::FileSystem::CopyFileW, core::PCWSTR};
            unsafe { CopyFileW(PCWSTR(wide(p).as_ptr()), PCWSTR(wide(&to).as_ptr()), true)? }
            staging.remember(&to)?;
        }
        if n % 256 == 0 {
            job.report("校验数据", text(src), n as u64, 0)
        }
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn failed_staging_only_rolls_back_its_own_files() -> Result<()> {
        let f = Fixture::new()?;
        let job = Job::default();
        let src = f.root.join("Source");
        fs::create_dir(&src)?;
        fs::write(src.join("ok"), b"correct")?;
        let staging = f.root.join("scratch");
        let target = f.root.join("target");
        fs::write(&target, b"collision")?;
        assert!(copy_verified(&src, &staging, "changed", &job, None).is_err());
        assert!(!staging.exists());
        let expected = contents(&src, None, &job)?;
        assert!(copy_verified(&src, &staging, &expected, &job, Some(&target)).is_err());
        assert!(!staging.exists());
        assert_eq!(fs::read(&target)?, b"collision");
        fs::create_dir(&staging)?;
        fs::write(staging.join("user file"), "keep")?;
        assert!(copy_verified(&src, &staging, &expected, &job, None).is_err());
        assert_eq!(fs::read(staging.join("user file"))?, b"keep");
        assert_eq!(contents(&src, None, &job)?, expected);
        Ok(())
    }
    #[test]
    fn stats_refuse_links_and_preserve_saves() -> Result<()> {
        let f = Fixture::new()?;
        let p = f.root.join("Sky");
        let j = Job::default();
        fs::create_dir(&p)?;
        fs::write(p.join("file"), [9; 2048])?;
        fs::hard_link(p.join("file"), p.join("copy"))?;
        let s = inspect(&p, &j)?;
        assert_eq!(s.logical, 2048);
        assert!(!s.protected.is_empty());
        fs::remove_file(p.join("copy"))?;
        fs::write(p.join("progress.sl2"), b"test")?;
        let s = inspect(&p, &j)?;
        assert!(s.protected.contains("存档"));
        let copy = f.root.join("clone");
        let hash = contents(&p, Some(&copy), &j)?;
        assert_eq!(hash, contents(&copy, None, &j)?);
        assert!(contents(&p, Some(&copy), &j).is_err());
        Ok(())
    }
}
