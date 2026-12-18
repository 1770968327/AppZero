//! Reading the Windows known-folder table does not scan the directories.
//! Pass only the locations explicitly chosen by the owner to the collector.
use super::*;
use windows::{
    Win32::{System::Com::CoTaskMemFree, UI::Shell::*},
    core::GUID,
};
fn known(sys: &System, id: &GUID, fallback: &str) -> PathBuf {
    if !sys.is_lab()
        && let Ok(p) = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DONT_VERIFY, None) }
    {
        let raw = unsafe { p.to_string() };
        unsafe { CoTaskMemFree(Some(p.0.cast())) }
        if let Ok(path) = raw
            && !path.is_empty()
        {
            return PathBuf::from(path);
        }
    }
    sys.home.join(fallback)
}
pub fn documents(sys: &System) -> PathBuf {
    known(sys, &FOLDERID_Documents, "Documents")
}
pub fn saves(sys: &System) -> PathBuf {
    known(sys, &FOLDERID_SavedGames, "Saved Games")
}
pub fn valid(sys: &System, path: &Path) -> Result<()> {
    catalog::permitted(sys, path)?;
    ensure!(path.try_exists()?, "此位置尚未创建或已移走");
    ensure!(
        path.components().count() >= 3
            && ![&sys.home, &sys.local, &sys.roaming, &sys.shared].iter().any(|x| within(x, path)),
        "请选择已存在的具体资料，不能打包整个用户目录"
    );
    if let Ok(partial) = path.strip_prefix(&sys.home) {
        ensure!(
            !partial.components().any(|n| catalog::sensitive_name(&n.as_os_str().to_string_lossy())),
            "此位置可能包含凭据、密钥或登录状态，请选择其他资料"
        );
    }
    Ok(())
}
pub fn list(sys: &System) -> Value {
    let mut seen = HashSet::new();
    let rows = [
        ("桌面", known(sys, &FOLDERID_Desktop, "Desktop")),
        ("文档", documents(sys)),
        ("保存的游戏", saves(sys)),
        ("图片", known(sys, &FOLDERID_Pictures, "Pictures")),
        ("音乐", known(sys, &FOLDERID_Music, "Music")),
        ("视频", known(sys, &FOLDERID_Videos, "Videos")),
        ("下载", known(sys, &FOLDERID_Downloads, "Downloads")),
    ]
    .into_iter()
    .map(|(name, p)| {
        let check = valid(sys, &p).and_then(|()| {
            ensure!(p.is_dir(), "文件夹不可用");
            ensure!(seen.insert(key(&p)), "已列出相同位置");
            Ok(())
        });
        json!({"name":name,"path":text(&p),"reason":check.err().map(|e|e.to_string()).unwrap_or_default()})
    })
    .collect::<Vec<_>>();
    json!(rows)
}
