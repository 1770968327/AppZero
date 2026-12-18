//! Read icon resources as data. Do not load executable code into this process.
use crate::{
    inventory::{App, icon_spec, split_program},
    platform::*,
};
use anyhow::{Result, ensure};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{
    Foundation::Size,
    Management::Deployment::PackageManager,
    Storage::Streams::DataReader,
    Win32::{
        Graphics::Gdi::*,
        Storage::FileSystem::*,
        UI::{Shell::ExtractIconExW, WindowsAndMessaging::*},
    },
    core::{HSTRING, PCWSTR},
};

fn png_data(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", STANDARD.encode(bytes))
}
pub(crate) fn extract(path: &Path, index: i32) -> Result<String> {
    ensure!(local_path(path) && path.is_file(), "图标资源不可用");
    let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    ensure!(["exe", "dll", "ico", "icl"].contains(&ext.as_str()), "不支持的图标资源");
    let mut icon = HICON::default();
    unsafe {
        ensure!(
            ExtractIconExW(PCWSTR(wide(path).as_ptr()), index, Some(&mut icon), None, 1) == 1
                && !icon.is_invalid(),
            "图标不可用"
        );
    }
    render(icon, 32)
}

fn render(icon: HICON, size: i32) -> Result<String> {
    unsafe {
        let dc = CreateCompatibleDC(None);
        let mut ptr = std::ptr::null_mut();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let bmp = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut ptr, None, 0);
        let result = (|| -> Result<Vec<u8>> {
            let bmp = bmp?;
            let old = SelectObject(dc, HGDIOBJ(bmp.0));
            let draw = DrawIconEx(dc, 0, 0, icon, size, size, 0, None, DI_NORMAL);
            let _ = GdiFlush();
            let mut pixels =
                std::slice::from_raw_parts(ptr as *const u8, (size * size * 4) as usize).to_vec();
            let _ = SelectObject(dc, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            draw?;
            let use_alpha = pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
            for p in pixels.as_chunks_mut::<4>().0 {
                p.swap(0, 2);
                if !use_alpha {
                    p[3] = 255
                } else if (1..255).contains(&p[3]) {
                    let a = p[3] as u16;
                    for c in &mut p[0..3] {
                        *c = ((*c as u16 * 255) / a).min(255) as u8
                    }
                }
            }
            Ok(pixels)
        })();
        let _ = DeleteDC(dc);
        let _ = DestroyIcon(icon);
        let data = result?;
        let mut bytes = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut bytes, size as u32, size as u32);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header()?.write_image_data(&data)?;
        }
        Ok(png_data(&bytes))
    }
}

// A shell "large icon" is usually only 32 px. Inspect the first icon group's
// directory so a real 32 px frame never masquerades as a 256 px one.
pub(crate) fn game_icon(path: &Path) -> Option<(String, u32)> {
    use windows::Win32::{
        Foundation::{FreeLibrary, HMODULE},
        System::LibraryLoader::*,
    };
    if !local_path(path) || !path.is_file() {
        return None;
    }
    fn resource(module: HMODULE, kind: PCWSTR, name: PCWSTR) -> Option<Vec<u8>> {
        unsafe {
            let id = FindResourceW(Some(module), name, kind);
            if id.0.is_null() {
                return None;
            }
            let len = SizeofResource(Some(module), id) as usize;
            if !(1..=2_097_152).contains(&len) {
                return None;
            }
            let bytes = LockResource(LoadResource(Some(module), id).ok()?);
            if bytes.is_null() {
                return None;
            }
            Some(std::slice::from_raw_parts(bytes.cast::<u8>(), len).to_vec())
        }
    }
    unsafe extern "system" fn first(
        module: HMODULE,
        kind: PCWSTR,
        name: PCWSTR,
        out: isize,
    ) -> windows::core::BOOL {
        unsafe {
            *(out as *mut Option<Vec<u8>>) = resource(module, kind, name);
        }
        false.into()
    }
    struct Mapping(HMODULE);
    impl Drop for Mapping {
        fn drop(&mut self) {
            unsafe {
                let _ = FreeLibrary(self.0);
            }
        }
    }
    let mut module = None;
    let dir = if path.extension()?.eq_ignore_ascii_case("ico") {
        use std::io::Read;
        let mut b = Vec::new();
        fs::File::open(path).ok()?.take(4_194_305).read_to_end(&mut b).ok()?;
        if b.len() > 4_194_304 {
            return None;
        }
        b
    } else {
        if !path.extension()?.eq_ignore_ascii_case("exe") {
            return None;
        }
        let mut group: Option<Vec<u8>> = None;
        // Resource-only mapping, no entry point or imported DLLs.
        unsafe {
            let h = LoadLibraryExW(
                PCWSTR(wide(path).as_ptr()),
                None,
                LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
            )
            .ok()?;
            module = Some(Mapping(h));
            let _ = EnumResourceNamesW(
                Some(h),
                RT_GROUP_ICON,
                Some(first),
                std::ptr::addr_of_mut!(group) as isize,
            );
        }
        group?
    };
    if dir.get(..4)? != [0, 0, 1, 0] {
        return None;
    }
    let count = u16::from_le_bytes(dir.get(4..6)?.try_into().ok()?) as usize;
    if !(1..=128).contains(&count) {
        return None;
    }
    let stride = if module.is_some() { 14 } else { 16 };
    let mut frames: Vec<_> = dir
        .get(6..6 + count * stride)?
        .chunks_exact(stride)
        .filter(|b| b[0] == b[1])
        .map(|b| (if b[0] == 0 { 256 } else { u32::from(b[0]) }, b[6], b))
        .collect();
    frames.sort_unstable_by_key(|(s, b, _)| std::cmp::Reverse((*s, *b)));
    for (size, _, f) in frames {
        let data;
        let frame = if let Some(m) = &module {
            let id = u16::from_le_bytes([f[12], f[13]]);
            let Some(raw) = resource(m.0, RT_ICON, PCWSTR(id as usize as _)) else { continue };
            data = raw;
            data.as_slice()
        } else {
            let at = u32::from_le_bytes(f[12..16].try_into().ok()?) as usize;
            let len = u32::from_le_bytes(f[8..12].try_into().ok()?) as usize;
            let Some(raw) = dir.get(at..at.checked_add(len)?) else { continue };
            raw
        };
        if frame.len() < 24 || frame.len() > 2_097_152 {
            continue;
        }
        if frame.starts_with(b"\x89PNG\r\n\x1a\n") {
            if frame[12..16] == *b"IHDR"
                && frame[16..20] == size.to_be_bytes()
                && frame[20..24] == size.to_be_bytes()
            {
                return Some((png_data(frame), size));
            }
            continue;
        }
        if frame.len() < 40 || frame[4..8] != size.to_le_bytes() || frame[8..12] != (size * 2).to_le_bytes() {
            continue;
        }
        if let Ok(handle) = unsafe {
            CreateIconFromResourceEx(frame, true, 0x30000, size as i32, size as i32, LR_DEFAULTCOLOR)
        } && let Ok(src) = render(handle, size as i32)
        {
            return Some((src, size));
        }
    }
    None
}

fn package_icon(a: &App) -> Result<String> {
    let _apt = Apartment::init();
    let pkg = PackageManager::new()?
        .FindPackageByUserSecurityIdPackageFullName(&HSTRING::new(), &HSTRING::from(&a.package))?;
    let stream = pkg
        .GetLogoAsRandomAccessStreamReference(Size { Width: 64., Height: 64. })?
        .OpenReadAsync()?
        .join()?;
    let size = stream.Size()?;
    ensure!((1..524288).contains(&size), "图标大小异常");
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let len = reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0u8; len as usize];
    reader.ReadBytes(&mut bytes)?;
    ensure!(bytes.starts_with(b"\x89PNG"), "图标不是 PNG");
    Ok(png_data(&bytes))
}

pub fn app_icon(a: &App) -> Option<String> {
    #[cfg(feature = "lab")]
    if let Some(icon) = crate::fixtures::sample_icon(&a.name) {
        return Some(icon);
    }
    if a.kind == "store" {
        return package_icon(a).ok();
    }
    let (file, index) = icon_spec(&a.icon);
    if let Ok(s) = extract(Path::new(&file), index) {
        return Some(s);
    }
    let location = PathBuf::from(&a.location);
    if local_path(&location)
        && location.parent().is_some()
        && let Ok(dir) = fs::read_dir(&location)
    {
        let mut candidates = dir
            .flatten()
            .take(250)
            .filter_map(|e| {
                let p = e.path();
                if !p.extension()?.eq_ignore_ascii_case("exe") {
                    return None;
                }
                let stem = p.file_stem()?.to_string_lossy().to_lowercase();
                let n = a.name.to_lowercase();
                let rank = if n == stem {
                    0
                } else if n.contains(&stem) {
                    1
                } else if stem.contains("unins")
                    || stem.contains("uninst")
                    || stem.contains("crash")
                    || stem.contains("helper")
                    || stem.contains("update")
                {
                    4
                } else {
                    2
                };
                Some((rank, p))
            })
            .collect::<Vec<_>>();
        candidates.sort();
        for (_, p) in candidates.into_iter().take(3) {
            if let Ok(s) = extract(&p, 0) {
                return Some(s);
            }
        }
    }
    let (exe, _) = split_program(&a.command).ok()?;
    extract(Path::new(&exe), 0).ok()
}

pub fn file_details(path: &Path) -> (String, String, String) {
    if !local_path(path) {
        return Default::default();
    }
    let path = wide(path);
    let file = PCWSTR(path.as_ptr());
    unsafe {
        let len = GetFileVersionInfoSizeW(file, None);
        if len == 0 || len > 4 * 1024 * 1024 {
            return Default::default();
        }
        let mut block = vec![0u32; (len as usize).div_ceil(4)];
        let ptr = block.as_mut_ptr().cast();
        if GetFileVersionInfoW(file, None, len, ptr).is_err() {
            return Default::default();
        }
        let query = |s: &str| {
            let mut value = std::ptr::null_mut();
            let mut size = 0;
            let ok = VerQueryValueW(ptr, PCWSTR(wide(s).as_ptr()), &mut value, &mut size).as_bool();
            let pos = (value as usize).saturating_sub(ptr as usize);
            if !ok || pos >= len as usize || !pos.is_multiple_of(2) {
                return vec![];
            }
            std::slice::from_raw_parts(value as *const u16, (size as usize).min((len as usize - pos) / 2))
                .to_vec()
        };
        let codes = query(r"\VarFileInfo\Translation");
        let lang = if codes.len() >= 2 {
            format!("{:04x}{:04x}", codes[0], codes[1])
        } else {
            "040904b0".to_string()
        };
        let get =
            |field: &str| unwide(&query(&format!(r"\StringFileInfo\{}\{}", lang, field))).trim().to_owned();
        let mut name = get("ProductName");
        if name.is_empty() {
            name = get("FileDescription")
        }
        (name, get("CompanyName"), get("ProductVersion"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires a local icon sample supplied by the tester"]
    fn inspect_game_icon() {
        let sample = std::env::var_os("APPZERO_ICON_SAMPLE").unwrap();
        let (src, size) = game_icon(Path::new(&sample)).expect("missing native frame");
        println!("Native game icon: {size}px, {} bytes of image URL", src.len());
        assert!(src.starts_with("data:image/png;base64,"));
        assert_eq!(size, 256);
    }
    #[test]
    fn extract_local_icon() {
        let s = System::production().unwrap();
        let exe = s.windows.join("explorer.exe");
        assert!(extract(&exe, 0).unwrap().starts_with("data:image/png;base64,"));
        assert!(!file_details(&exe).0.is_empty());
    }
}
