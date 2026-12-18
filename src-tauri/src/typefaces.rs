//! Query names and sample glyph coverage only when the user opens the picker.
//! No font files, paths, or personal data leave this process.
use crate::platform::{unwide, wide};
use anyhow::{Result, ensure};
use serde::Serialize;
use std::collections::BTreeMap;
use windows::{
    Win32::{Foundation::LPARAM, Graphics::Gdi::*},
    core::PCWSTR,
};

#[derive(Serialize)]
pub struct Typeface {
    name: String,
    full: String,
    han: bool,
    latin: bool,
}

unsafe extern "system" fn enumerate(
    font: *const LOGFONTW,
    _metrics: *const TEXTMETRICW,
    _kind: u32,
    ctx: LPARAM,
) -> i32 {
    if font.is_null() {
        return 1;
    }
    unsafe {
        let info = &*(font as *const ENUMLOGFONTEXW);
        let name = unwide(&info.elfLogFont.lfFaceName);
        if name.is_empty() || name.starts_with('@') || name.chars().any(char::is_control) {
            return 1;
        }
        let map = &mut *(ctx.0 as *mut BTreeMap<String, (LOGFONTW, String)>);
        map.entry(name).or_insert_with(|| (info.elfLogFont, unwide(&info.elfFullName)));
        i32::from(map.len() < 4096)
    }
}

fn contains(dc: HDC, s: &str) -> bool {
    let chars = wide(s);
    let mut glyphs = vec![0xffff; chars.len() - 1];
    let result = unsafe {
        GetGlyphIndicesW(
            dc,
            PCWSTR(chars.as_ptr()),
            glyphs.len() as i32,
            glyphs.as_mut_ptr(),
            GGI_MARK_NONEXISTING_GLYPHS,
        )
    };
    result as usize == glyphs.len() && glyphs.iter().all(|&v| v != 0xffff && v != 0)
}
pub fn list() -> Result<Vec<Typeface>> {
    let mut fonts = BTreeMap::<String, (LOGFONTW, String)>::new();
    let mut result = vec![];
    let lookup = LOGFONTW { lfCharSet: DEFAULT_CHARSET, ..Default::default() };
    unsafe {
        let dc = GetDC(None);
        ensure!(!dc.is_invalid(), "无法读取 Windows 字体列表");
        EnumFontFamiliesExW(
            dc,
            &lookup,
            Some(enumerate),
            LPARAM((&mut fonts as *mut BTreeMap<String, (LOGFONTW, String)>) as isize),
            0,
        );
        for (name, (spec, full)) in fonts {
            let font = CreateFontIndirectW(&spec);
            if font.is_invalid() {
                continue;
            }
            let old = SelectObject(dc, font.into());
            if !old.is_invalid() {
                let han = contains(dc, "净空中文软件管理恢复设置");
                let latin = contains(dc, "AppZeroQWxb0123456789");
                if han || latin {
                    result.push(Typeface { name, full, han, latin })
                }
                SelectObject(dc, old);
            }
            let _ = DeleteObject(font.into());
        }
        ReleaseDC(None, dc);
    }
    ensure!(!result.is_empty(), "未找到可用的本地字体");
    Ok(result)
}
#[cfg(test)]
mod tests {
    #[test]
    fn local_typeface_coverage() -> anyhow::Result<()> {
        let items = super::list()?;
        assert!(items.iter().any(|x| x.latin));
        assert!(items.iter().all(|x| !x.name.starts_with('@')));
        println!(
            "Readable font families: {}, includes Chinese sample: {}",
            items.len(),
            items.iter().filter(|x| x.han).count()
        );
        Ok(())
    }
}
