//! Read-only NTFS acceleration. No driver, journal creation, or elevation.
//! Index results are hints only. scan::read_video applies the same path, scope,
//! and file-identity checks as directory enumeration before opening any media.
use super::*;
use std::{
    io,
    os::windows::io::{AsRawHandle, FromRawHandle},
};
use windows::Win32::{
    Foundation::{ERROR_HANDLE_EOF, HANDLE},
    Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_DESCRIPTOR, FILE_ID_DESCRIPTOR_0,
        FILE_SHARE_MODE, FileIdType, GetFinalPathNameByHandleW, OpenFileById,
    },
    System::{IO::DeviceIoControl, Ioctl::*},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Stamp {
    pub id: u64,
    pub next: i64,
    pub first: i64,
}

impl Stamp {
    pub fn covers(&self, prior: &Self) -> bool {
        self.id == prior.id && prior.next >= self.first && prior.next <= self.next
    }
}

pub(super) struct Volume {
    file: fs::File,
    anchor: fs::File,
    root: PathBuf,
    parents: HashMap<u64, PathBuf>,
    buffer: Vec<u8>,
}

pub(super) struct Block {
    pub next: u64,
    pub paths: Vec<(PathBuf, bool)>,
    pub examined: usize,
}

// IOCTL results are variable-length and need not be Rust-aligned. Only V2 uses
// the 64-bit identifiers accepted here. Other layouts fall back to a normal walk.
fn number<const N: usize>(b: &[u8], i: usize) -> Result<[u8; N]> {
    Ok(b.get(i..i + N).context("NTFS 记录不完整")?.try_into()?)
}
struct Record<'a> {
    parent: u64,
    reason: u32,
    attrs: u32,
    name: &'a [u8],
}
fn record(b: &[u8]) -> Result<(Record<'_>, &[u8])> {
    let n = u32::from_le_bytes(number(b, 0)?) as usize;
    ensure!(n >= 60 && n <= b.len() && u16::from_le_bytes(number(b, 4)?) == 2, "不支持的文件索引版本");
    let size = u16::from_le_bytes(number(b, 56)?) as usize;
    let off = u16::from_le_bytes(number(b, 58)?) as usize;
    ensure!(off >= 60 && size > 0 && size.is_multiple_of(2) && off + size <= n, "文件索引长度异常");
    Ok((
        Record {
            parent: u64::from_le_bytes(number(b, 16)?),
            reason: u32::from_le_bytes(number(b, 40)?),
            attrs: u32::from_le_bytes(number(b, 52)?),
            name: &b[off..off + size],
        },
        &b[n..],
    ))
}

fn ioctl<T>(file: &fs::File, code: u32, input: Option<&T>, out: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    unsafe {
        DeviceIoControl(
            HANDLE(file.as_raw_handle()),
            code,
            input.map(|v| std::ptr::from_ref(v).cast()),
            input.map_or(0, |_| size_of::<T>() as u32),
            Some(out.as_mut_ptr().cast()),
            out.len() as u32,
            Some(&mut n),
            None,
        )
    }
    .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))?;
    Ok(n as usize)
}

fn directory(file: &fs::File, parent: u64) -> Result<PathBuf> {
    let id = FILE_ID_DESCRIPTOR {
        dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32,
        Type: FileIdType,
        Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: parent as i64 },
    };
    let handle = unsafe {
        OpenFileById(
            HANDLE(file.as_raw_handle()),
            &id,
            0,
            FILE_SHARE_MODE(7),
            None,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
        )?
    };
    let _folder = unsafe { fs::File::from_raw_handle(handle.0) };
    let mut path = vec![0; 512];
    let mut len = unsafe { GetFinalPathNameByHandleW(handle, &mut path, Default::default()) } as usize;
    if len >= path.len() && len < 32768 {
        path.resize(len + 1, 0);
        len = unsafe { GetFinalPathNameByHandleW(handle, &mut path, Default::default()) } as usize;
    }
    ensure!(len > 0 && len < path.len(), "索引目录不可用");
    let name = String::from_utf16(&path[..len])?;
    Ok(PathBuf::from(name.strip_prefix(r"\\?\").context("无效的卷路径")?))
}

impl Volume {
    pub fn open(sys: &System, root: &Path) -> Result<Self> {
        ensure!(!sys.is_lab() && root.parent().is_none() && local_path(root), "仅在本地卷启用文件索引");
        let name = text(root);
        ensure!(name.len() == 3, "无效的磁盘路径");
        ensure!(crate::volume::query(root)?.fs == "NTFS", "其他文件系统使用目录扫描");
        let file = fs::OpenOptions::new().read(true).share_mode(7).open(format!(r"\\.\{}", &name[..2]))?;
        let anchor = fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(7)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(root)?;
        // Ensure ID resolution is actually available before choosing indexed traversal.
        let id = identity(root)?.0;
        let (_, fid) = id.split_once('-').context("卷标无效")?;
        ensure!(key(directory(&anchor, u64::from_str_radix(fid, 16)?)?) == key(root), "无法读取索引目录");
        Ok(Self { file, anchor, root: root.to_owned(), parents: HashMap::new(), buffer: vec![0; 64 * 1024] })
    }
    pub fn stamp(&mut self) -> Result<Stamp> {
        let n = ioctl::<()>(&self.file, FSCTL_QUERY_USN_JOURNAL, None, &mut self.buffer)?;
        let b = &self.buffer[..n];
        Ok(Stamp {
            id: u64::from_le_bytes(number(b, 0)?),
            first: i64::from_le_bytes(number(b, 8)?).max(i64::from_le_bytes(number(b, 24)?)),
            next: i64::from_le_bytes(number(b, 16)?),
        })
    }
    // Each call is bounded. Save the returned position only after consuming the entire block.
    pub fn read(&mut self, pos: u64, changes: Option<&Stamp>) -> Result<Option<Block>> {
        let result = if let Some(stamp) = changes {
            if pos >= stamp.next as u64 {
                return Ok(None);
            }
            let input = READ_USN_JOURNAL_DATA_V0 {
                StartUsn: pos as i64,
                ReasonMask: u32::MAX,
                UsnJournalID: stamp.id,
                ..Default::default()
            };
            ioctl(&self.file, FSCTL_READ_USN_JOURNAL, Some(&input), &mut self.buffer)
        } else {
            let input = MFT_ENUM_DATA_V0 { StartFileReferenceNumber: pos, LowUsn: 0, HighUsn: i64::MAX };
            ioctl(&self.file, FSCTL_ENUM_USN_DATA, Some(&input), &mut self.buffer)
        };
        let n = match result {
            Err(e) if changes.is_none() && e.raw_os_error() == Some(ERROR_HANDLE_EOF.0 as i32) => {
                return Ok(None);
            }
            other => other?,
        };
        self.decode_block(pos, changes, n).map(Some)
    }
    fn decode_block(&mut self, pos: u64, changes: Option<&Stamp>, n: usize) -> Result<Block> {
        let b = &self.buffer[..n];
        let next = u64::from_le_bytes(number(b, 0)?);
        ensure!(next > pos, "文件索引未推进");
        let mut block = Block { next, paths: vec![], examined: 0 };
        let mut tail = &b[8..];
        while !tail.is_empty() {
            let (item, rest) = record(tail)?;
            tail = rest;
            let folder = item.attrs & 0x10 != 0;
            if folder
                && (changes.is_none()
                    || item.reason & (USN_REASON_RENAME_NEW_NAME | USN_REASON_REPARSE_POINT_CHANGE) == 0)
            {
                continue;
            }
            if !folder {
                block.examined += 1
            }
            if item.attrs & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0
                || (changes.is_some()
                    && item.reason & (USN_REASON_FILE_DELETE | USN_REASON_RENAME_OLD_NAME) != 0
                    && item.reason & USN_REASON_RENAME_NEW_NAME == 0)
            {
                continue;
            }
            let name =
                char::decode_utf16(item.name.as_chunks::<2>().0.iter().map(|v| u16::from_le_bytes(*v)))
                    .collect::<std::result::Result<String, _>>();
            let Ok(name) = name else { continue };
            if name.contains(['/', '\\', ':', '\0'])
                || name == "."
                || name == ".."
                || (!folder && !scan::candidate(Path::new(&name)))
            {
                continue;
            }
            if self.parents.len() > 16384 {
                self.parents.clear()
            }
            let parent = if let Some(path) = self.parents.get(&item.parent) {
                path
            } else {
                let path = match directory(&self.anchor, item.parent) {
                    Ok(path) => path,
                    // Unresolvable change records must never advance an incremental cursor.
                    Err(e) if changes.is_some() => return Err(e),
                    Err(_) => continue,
                };
                ensure!(one_drive(&self.root, &path), "卷标变化");
                self.parents.entry(item.parent).or_insert(path)
            };
            block.paths.push((parent.join(name), folder));
        }
        Ok(block)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixture_file_ids_resolve_to_the_exact_folder() -> Result<()> {
        let f = crate::fixtures::Fixture::new()?;
        if crate::volume::query(&f.sys.home)?.fs != "NTFS" {
            return Ok(());
        }
        let anchor = fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(7)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(&f.sys.home)?;
        for folder in [f.sys.local.as_path(), f.sys.roaming.as_path(), f.sys.home.ancestors().last().unwrap()]
        {
            let id = identity(folder)?.0;
            let (_, fid) = id.split_once('-').context("无效目录标识")?;
            assert_eq!(key(directory(&anchor, u64::from_str_radix(fid, 16)?)?), key(folder));
        }
        Ok(())
    }
    #[test]
    fn native_record_for_a_single_test_file() -> Result<()> {
        let f = crate::fixtures::Fixture::on_project_disk()?;
        let root = &f.sys.home;
        if crate::volume::query(root)?.fs != "NTFS" {
            return Ok(());
        }
        let fixture = root.join("测试片段.mp4");
        fs::write(&fixture, b"fixture")?;
        let file = fs::File::open(&fixture)?;
        let mut buffer = vec![0; 4096];
        // Ask the OS for this single file's USN metadata, never a user's volume listing.
        let count = match ioctl::<()>(&file, FSCTL_READ_FILE_USN_DATA, None, &mut buffer[8..]) {
            Ok(count) => count,
            Err(err) if matches!(err.raw_os_error(), Some(5 | 1179 | 1 | 50)) => {
                eprintln!("USN metadata unavailable on test disk: {err}");
                return Ok(());
            }
            Err(err) => return Err(err.into()),
        };
        buffer[..8].copy_from_slice(&43u64.to_le_bytes());
        let anchor = fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(7)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
            .open(root)?;
        let mut v = Volume { file, anchor, root: root.clone(), parents: HashMap::new(), buffer };
        let block = v.decode_block(0, None, 8 + count)?;
        assert_eq!(block.examined, 1);
        assert_eq!(block.paths, vec![(fixture, false)]);
        Ok(())
    }
    #[test]
    fn validates_lengths_versions_and_usn_gaps() {
        let mut raw = [0u8; 64];
        raw[..4].copy_from_slice(&64u32.to_le_bytes());
        raw[4] = 2;
        raw[16] = 42;
        raw[56] = 4;
        raw[58] = 60;
        assert_eq!(record(&raw).unwrap().0.parent, 42);
        for n in 0..64 {
            assert!(record(&raw[..n]).is_err())
        }
        raw[56] = 8;
        assert!(record(&raw).is_err());
        raw[56] = 4;
        raw[4] = 3;
        assert!(record(&raw).is_err());
        let now = Stamp { id: 1, first: 100, next: 300 };
        assert!(now.covers(&Stamp { next: 175, ..now }));
        assert!(!now.covers(&Stamp { next: 99, ..now }));
        assert!(!now.covers(&Stamp { id: 2, ..now }));
    }

    #[test]
    fn index_block_filters_non_video_names_links_and_renames() -> Result<()> {
        let f = crate::fixtures::Fixture::new()?;
        let dir = &f.sys.home;
        let file = fs::OpenOptions::new()
            .access_mode(0)
            .share_mode(7)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0)
            .open(dir)?;
        let mut volume = Volume {
            anchor: file.try_clone()?,
            file,
            root: dir.to_owned(),
            parents: HashMap::from([(42, dir.clone())]),
            buffer: 42u64.to_le_bytes().to_vec(),
        };
        for (name, attrs, reason) in [
            ("视频.mp4", 0u32, USN_REASON_FILE_CREATE),
            ("released.cache", 0, 0),
            ("file.txt", 0, 0),
            ("link.mp4", 0x400, 0),
            ("old.mp4", 0, USN_REASON_RENAME_OLD_NAME),
            ("new", 0x10, USN_REASON_RENAME_NEW_NAME),
            ("..\\unsafe.mp4", 0, 0),
        ] {
            let name = name.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
            let n = 60 + name.len();
            let mut raw = vec![0u8; n];
            raw[..4].copy_from_slice(&(n as u32).to_le_bytes());
            raw[4] = 2;
            raw[16] = 42;
            raw[40..44].copy_from_slice(&reason.to_le_bytes());
            raw[52..56].copy_from_slice(&attrs.to_le_bytes());
            raw[56] = name.len() as u8;
            raw[58] = 60;
            raw[60..].copy_from_slice(&name);
            volume.buffer.extend(raw);
        }
        let n = volume.buffer.len();
        let mft = volume.decode_block(0, None, n)?;
        assert_eq!(mft.next, 42);
        assert_eq!(
            mft.paths,
            vec![
                (dir.join("视频.mp4"), false),
                (dir.join("released.cache"), false),
                (dir.join("old.mp4"), false)
            ]
        );
        let delta = volume.decode_block(10, Some(&Stamp { id: 1, first: 10, next: 42 }), n)?;
        assert_eq!(
            delta.paths,
            vec![(dir.join("视频.mp4"), false), (dir.join("released.cache"), false), (dir.join("new"), true)]
        );
        assert!(volume.decode_block(42, None, n).is_err());
        Ok(())
    }
}
