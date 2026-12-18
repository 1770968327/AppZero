use super::*;
use crate::{locations, registry, reset, scan, tree};
use std::{collections::BTreeMap, os::windows::fs::MetadataExt};
use walkdir::WalkDir;

pub const LIMIT: usize = 100_000;
pub const MAX_REG: u64 = 4 * 1024 * 1024;
pub fn component(s: &str) -> bool {
    let normalized = s.split('.').next().unwrap_or("").trim_end().to_ascii_lowercase();
    if matches!(normalized.as_str(), "con" | "aux" | "prn" | "nul" | "conin$" | "conout$")
        || ["com", "lpt"].iter().any(|prefix| {
            normalized
                .strip_prefix(prefix)
                .is_some_and(|v| v.chars().count() == 1 && v.chars().all(|c| c.is_numeric()))
        })
    {
        return false;
    }
    !s.chars().any(|ch| matches!(ch,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        && !s.is_empty()
        && s.len() <= 720
        && !s.ends_with([' ', '.'])
        && !s.contains([':', '\\', '/', '*', '?', '|', '"', '<', '>'])
        && !s.chars().any(char::is_control)
}
pub fn relative(s: &str) -> bool {
    !s.is_empty() && s.len() <= 4096 && s.split('\\').all(component)
}
pub fn sensitive_name(s: &str) -> bool {
    let name = s.to_lowercase();
    [
        "password",
        "passwd",
        "credential",
        "keychain",
        "secret",
        "login data",
        "auth state",
        "cookies",
        "webappsstore",
        "sessionstore",
        "places.sqlite",
        "formhistory.sqlite",
        "permissions.sqlite",
        "content-prefs.sqlite",
        "storage.sqlite",
        "encrypted_key",
        "local state",
        "web data",
        "session storage",
        "sessions",
        "token",
        "vault",
        "authdata",
        "wallet",
        "privatekey",
        "keyring",
        "activation",
        "license",
        "licence",
        "logins.json",
        "key4.db",
        "account",
        "oauth",
        "auth.json",
        "apikey",
        "api_key",
        "id_rsa",
        "id_ed25519",
        "client.key",
        "ssh_host",
        "密码",
        "密钥",
        "令牌",
        "授权码",
        "激活码",
    ]
    .iter()
    .any(|s| name.contains(s))
        || matches!(
            name.as_str(),
            ".ssh"
                | ".gnupg"
                | ".docker"
                | ".kubeconfig"
                | "history"
                | "history-journal"
                | "local storage"
                | "indexeddb"
                | "service worker"
                | "webstorage"
                | "browsermetrics"
                | "session"
                | "auth"
                | "shared_proto_db"
                | "blob_storage"
                | "sharedstorage"
                | "key3.db"
                | "cert9.db"
                | "security"
                | "default.rdp"
                | ".npmrc"
                | ".pypirc"
                | ".netrc"
                | "_netrc"
                | "ntuser.dat"
                | "usrclass.dat"
                | ".aws"
                | ".azure"
                | ".kube"
                | ".env"
                | ".git"
                | "protect"
                | "crypto"
                | "certificates"
                | "network"
                | "system volume information"
                | "$recycle.bin"
                | ".appzero-vault"
                | "powershell"
                | "windows powershell"
                | "startup"
                | "start menu"
                | "autorun.inf"
                | "desktop.ini"
                | "profile.ps1"
        )
        || name.starts_with(".env.")
}
pub fn classify(s: &str) -> Option<&'static str> {
    if !relative(s) || s.split('\\').any(|v| sensitive_name(v) || tree::cache_name(v)) {
        return None;
    }
    let name = s.to_lowercase();
    let ext = Path::new(&name).extension().and_then(|v| v.to_str()).unwrap_or("");
    match ext {
        "syskey" | "db-wal" | "db-shm" | "sqlite-wal" | "sqlite-shm" | "db-journal" | "sqlite-journal"
        | "exe" | "com" | "cmd" | "bat" | "msi" | "msp" | "ps1" | "psm1" | "pif" | "vbe" | "vbs" | "wsf"
        | "hta" | "scr" | "cpl" | "reg" | "url" | "lnk" | "scf" | "inf" | "sys" | "ocx" | "jar" | "js"
        | "jse" | "ws" | "wsh" | "application" | "appx" | "msix" | "msixbundle" | "appxbundle" | "chm"
        | "msc" | "gadget" | "sh" | "command" | "py" | "pyw" | "php" | "vba" | "xll" | "xlam" | "dotm"
        | "docm" | "xlsm" | "azprev" | "azundo" | "wsb" | "diagpkg" | "library-ms" | "search-ms"
        | "searchconnector-ms" | "theme" | "themepack" | "settingcontent-ms" | "cab" | "diagcfg" | "ahk"
        | "kdb" | "ppk" | "gpg" | "ovpn" | "rdp" | "sfx" | "vbscript" | "pssc" | "appcontent-ms" | "cat"
        | "p7c" | "applicationref" | "mspx" | "azpack" | "azlocal" | "appref-ms" | "sct" | "psd1"
        | "regtrans-ms" | "wsf1" | "cjs" | "mjs" | "shs" | "xbap" | "diagcab" | "appinstaller"
        | "msixupload" | "msu" | "vhd" | "vhdx" | "iso" | "img" | "vxd" | "vb" | "wsc" | "ksh" | "bash"
        | "zsh" | "pl" | "rb" | "ps1xml" | "xltm" | "pptm" | "ppsm" | "potm" | "ppam" | "sldm" | "xlm"
        | "xla" | "p7b" | "jks" | "p8" | "keytab" | "aztmp" | "key" | "pfx" | "kdbx" | "pem" | "p12"
        | "crt" | "cer" | "der" | "tmp" | "bak" | "dmp" | "etl" | "log" | "lock" | "part" | "crdownload" => {
            None
        }
        "dll" | "asi" | "so" | "dylib" | "node" | "class" | "elf" | "xpi" | "vsix" | "crx" | "vst3"
        | "ax" | "plugin" | "lua" | "wasm" | "pyd" => Some("插件附件"),
        "sl2" | "sav" | "save" | "co2" | "es3" | "fos" | "ess" => Some("游戏存档"),
        "me3" => Some("MOD 资源"),
        _ if name.contains("savegame") || name.contains("存档") => Some("游戏存档"),
        _ if ["presets", "templates", "预设", "模板", "themes"].iter().any(|v| name.contains(v)) => {
            Some("模板预设")
        }
        "ini" | "toml" | "json" | "xml" | "yaml" | "cfg" | "yml" | "conf" | "config" | "properties" => {
            Some("应用配置")
        }
        _ if name == "preferences" || name == "bookmarks" => Some("应用配置"),
        _ => Some("个人资料"),
    }
}
pub fn permitted(sys: &System, p: &Path) -> Result<()> {
    plain(p)?;
    #[cfg(any(test, feature = "lab"))]
    if let Some((root, _)) = &sys.sandbox {
        ensure!(within(p, root), "测试环境只允许隔离目录")
    }
    ensure!(
        !within(p, &sys.windows) && !within(p, &sys.data) && !sys.menus().iter().any(|m| within(p, m)),
        "拒绝系统、启动或净空工作目录"
    );
    ensure!(
        !key(p).split('\\').any(|s| matches!(
            s,
            "windows"
                | "windows.old"
                | "windowsapps"
                | "boot"
                | "system32"
                | "syswow64"
                | "microsoft.net"
                | "driverstore"
                | "winsxs"
                | "system volume information"
                | "recovery"
                | "startup"
                | "start menu"
                | ".appzero-vault"
                | "$recycle.bin"
        )),
        "位置受系统保护"
    );
    Ok(())
}
pub fn roots(sys: &System, a: &App, places: &[locations::Location]) -> BTreeMap<String, PathBuf> {
    collect_roots(sys, a, places, &mut Vec::new())
}
fn collect_roots(
    sys: &System,
    a: &App,
    places: &[locations::Location],
    notes: &mut Vec<String>,
) -> BTreeMap<String, PathBuf> {
    let mut out = BTreeMap::new();
    if a.protected() {
        return out;
    }
    if a.kind == "store" {
        if templates::store(sys, a, &mut out) {
            return out;
        }
        if component(&a.family) {
            for leaf in ["LocalState", "RoamingState", "Settings"] {
                out.insert(format!("包数据-{leaf}"), sys.local.join("Packages").join(&a.family).join(leaf));
            }
        }
        return out;
    }
    if templates::product(sys, a, &mut out, notes) {
        return out;
    }
    let docs = personal::documents(sys);
    let saved_games = personal::saves(sys);
    let mut seen = HashSet::new();
    for name in scan::aliases(a) {
        if !component(&name)
            || sensitive_name(&name)
            || ["microsoft", "programs", "packages", "common files"].contains(&name.to_lowercase().as_str())
        {
            continue;
        }
        for (label, parent) in [
            ("本地", sys.local.clone()),
            ("漫游", sys.roaming.clone()),
            ("文档", docs.clone()),
            ("游戏文档", docs.join("My Games")),
            ("存档", saved_games.clone()),
        ] {
            let mut names = vec![name.clone()];
            if component(&a.publisher) && !a.publisher.eq_ignore_ascii_case(&name) {
                names.push(format!("{}\\{}", a.publisher, name));
            }
            for rel in names {
                let path = parent.join(&rel);
                if seen.insert(key(&path)) {
                    out.insert(format!("{label}·{rel}"), path);
                }
            }
        }
    }
    for l in places.iter().filter(|l| l.app == a.id && !l.cache && locations::product_path(a, &l.path)) {
        out.insert(format!("登记·{}", l.source.rsplit('\\').next().unwrap_or("数据")), l.path.clone());
    }
    if !a.location.is_empty() {
        for name in [
            "UserData",
            "Profiles",
            "Save",
            "Saves",
            "SaveGames",
            "Presets",
            "Templates",
            "Settings",
            "Config",
            "Mods",
            "存档",
        ] {
            out.insert(format!("程序资料·{name}"), Path::new(&a.location).join(name));
        }
    }
    out
}
pub fn reg_roots(a: &App) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    if a.kind == "desktop"
        && !a.protected()
        && scan::useful(&a.name)
        && component(&a.name)
        && !sensitive_name(&a.name)
    {
        let mut names = vec![a.name.clone()];
        if component(&a.publisher) && scan::useful(&a.publisher) {
            names.push(format!("{}\\{}", a.publisher, a.name))
        }
        for n in names {
            if ["microsoft", "classes", "windows", "policies", "wow6432node"]
                .contains(&n.split('\\').next().unwrap_or("").to_ascii_lowercase().as_str())
            {
                continue;
            }
            for k in ["Settings", "Options", "Preferences"] {
                result.insert(format!("登记设置·{n}\\{k}"), format!("HKCU\\SOFTWARE\\{n}\\{k}"));
            }
        }
    }
    result
}
pub fn registry_bytes(sys: &System, path: &str) -> Result<Vec<u8>> {
    let tree = registry::snapshot(sys, path)?;
    registry_safe(&tree)?;
    let raw = serde_json::to_vec(&tree)?;
    ensure!(raw.len() as u64 <= MAX_REG, "登记过大");
    Ok(raw)
}
pub fn registry_safe(tree: &registry::Tree) -> Result<()> {
    reset::check_tree(tree)?;
    ensure!(tree.children.is_empty() && tree.values.len() < 1024, "只迁移单层偏好值");
    for (k, v) in &tree.values {
        ensure!(
            matches!(v.kind, 1 | 4 | 11)
                && !sensitive_name(k)
                && !k.contains(['\\', '/', '\0'])
                && ![
                    "run",
                    "cmd",
                    "dll",
                    "load",
                    "path",
                    "autostart",
                    "exec",
                    "plugin",
                    "startup",
                    "shell",
                    "script",
                    "command",
                    "open",
                    "url"
                ]
                .iter()
                .any(|t| k.to_lowercase().contains(t)),
            "包含不适合迁移的登记值"
        );
        let raw = v.raw()?;
        ensure!(raw.bytes.len() < 65536, "登记值过大");
        ensure!(
            match v.kind {
                1 =>
                    raw.bytes.len() >= 2 && raw.bytes.len().is_multiple_of(2) && raw.bytes.ends_with(&[0, 0]),
                4 => raw.bytes.len() == 4,
                11 => raw.bytes.len() == 8,
                _ => false,
            },
            "登记数据长度不规范"
        );
        if v.kind == 1 {
            let value = String::from_utf16(
                &raw.bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect::<Vec<_>>(),
            )?;
            ensure!(
                !value.contains(['\\', '/', ':', '%', ';', '|', '\r', '\n'])
                    && !value.to_lowercase().contains(".exe"),
                "包含路径或命令的值"
            );
        }
    }
    Ok(())
}

pub fn stamp(p: &Path) -> Result<(String, u64, u64)> {
    plain(p)?;
    let info = fs::symlink_metadata(p)?;
    let (id, count, _) = identity(p)?;
    ensure!(info.is_file() && count == 1, "仅支持无其他硬链接的普通文件");
    Ok((id, info.len(), info.last_write_time()))
}
pub fn category(relative: &str, anchor: &str) -> Option<&'static str> {
    let kind = classify(relative)?;
    let lower = relative.to_lowercase();
    if anchor.starts_with("办公模板·") {
        return matches!(
            Path::new(&lower).extension().and_then(|s| s.to_str()),
            Some("dotx" | "xltx" | "potx" | "thmx")
        )
        .then_some("模板预设");
    }
    if anchor == "包数据-Settings"
        || lower.split('\\').any(|s| s == "settings.dat" && anchor.starts_with("包数据-"))
    {
        return None;
    }
    if anchor.starts_with("开发环境·") && !matches!(kind, "插件附件" | "MOD 资源") {
        return Some("开发环境");
    }
    if anchor.starts_with("绘画资源·") && !matches!(kind, "插件附件" | "MOD 资源") {
        return Some("模板预设");
    }
    if anchor.starts_with("单文件·Krita·") {
        return Some("应用配置");
    }
    let save = anchor.starts_with("云存档副本·")
        || anchor.starts_with("存档·")
        || anchor.starts_with("游戏存档·")
        || anchor.starts_with("程序资料·Save")
        || anchor == "程序资料·存档"
        || lower.split('\\').any(|s| {
            matches!(
                s,
                "save"
                    | "saves"
                    | "savegames"
                    | "savegame"
                    | "saved games"
                    | "savedgames"
                    | "存档"
                    | "游戏存档"
            )
        });
    Some(if save && !matches!(kind, "插件附件" | "MOD 资源") { "游戏存档" } else { kind })
}
pub fn text_item(category: &str, relative: &str) -> bool {
    category == "应用配置"
        || matches!(classify(relative), Some("应用配置" | "MOD 资源"))
        || relative.to_lowercase().ends_with(".txt")
}
pub fn check_text(raw: &[u8], is_config: bool) -> Result<String> {
    let decoded;
    let content = if raw.starts_with(&[0xff, 0xfe]) || raw.starts_with(&[0xfe, 0xff]) {
        ensure!(raw.len().is_multiple_of(2), "文本编码不完整");
        let little = raw[0] == 0xff;
        decoded = String::from_utf16(
            &raw[2..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|s| if little { u16::from_le_bytes(*s) } else { u16::from_be_bytes(*s) })
                .collect::<Vec<_>>(),
        )
        .context("无法完整阅读设置文件")?;
        decoded.as_bytes()
    } else {
        raw
    };
    ensure!(!reset::sensitive(content) && !content.contains(&0), "含敏感字段或混合配置，需手动核对");
    let text = String::from_utf8_lossy(content).to_ascii_lowercase();
    ensure!(
        ![
            "accesskeyid",
            "clientsecret",
            "accesstoken",
            "refreshtoken",
            "\"token\"",
            "\"auth\"",
            "\"secret\"",
            "bearer ",
            "\"session\"",
            "\"cookie\"",
            "password=",
            "privatekey",
            "api-key",
            "api_token",
            "authkey",
            "license_key",
            "session_id",
            "access-key",
            "-----begin private"
        ]
        .iter()
        .any(|needle| text.contains(needle)),
        "含账号、授权或登录字段，已排除"
    );
    if is_config {
        let b = text.as_bytes();
        let drive = b.windows(3).enumerate().any(|(i, w)| {
            w[0].is_ascii_alphabetic()
                && w[1] == b':'
                && matches!(w[2], b'\\' | b'/')
                && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
        });
        if drive || text.contains(r"\\") || text.contains("file:///") {
            return Ok("配置中含固定盘符或网络路径，请另存后核对路径。不会自动改写原文。".into());
        }
        if [
            "commandline",
            "command_line",
            "startupcommand",
            "postinstall",
            "autostart",
            "autorun",
            "prelaunchtask",
            "shellcommand",
            ".exe\"",
            ".cmd\"",
            ".bat\"",
            ".ps1\"",
            "<userdefinedcommands",
            "<macros>",
        ]
        .iter()
        .any(|needle| text.contains(needle))
        {
            return Ok("配置中可能包含启动命令或宏，请另存后手动核对。".into());
        }
    }
    Ok(String::new())
}
pub fn file_scan(p: &Path, relative: &str, anchor: &str) -> Result<(&'static str, String, u64, u64, String)> {
    let category = category(relative, anchor).context("排除缓存、敏感文件、安装包或脚本")?;
    let (identity, size, time) = stamp(p)?;
    let mut caution = String::new();
    if text_item(category, relative) {
        ensure!(size <= 32 * 1024 * 1024, "大配置请先手工检查");
        let raw = fs::read(p)?;
        caution = check_text(
            &raw,
            matches!(classify(relative), Some("应用配置" | "MOD 资源")) || category == "应用配置",
        )?;
    }
    Ok((category, identity, size, time, caution))
}
struct Collector<'a> {
    sys: &'a System,
    pack: Bundle,
    seen: HashSet<String>,
    job: &'a Job,
}
impl Collector<'_> {
    fn walk(&mut self, owner: &str, anchor: &str, root: &Path, manual: bool) -> Result<()> {
        if !manual && matches!(root.try_exists(), Ok(false)) {
            return Ok(());
        }
        if let Err(e) = permitted(self.sys, root) {
            self.pack.skip(format!("{} · {e}", text(root)));
            return Ok(());
        }
        let base = if manual || root.is_file() {
            root.parent().context("请选择具体文件或子目录")?
        } else {
            root
        };
        let walk = WalkDir::new(root).follow_links(false).follow_root_links(false).into_iter();
        let mut walk = walk;
        while let Some(entry) = walk.next() {
            self.job.check()?;
            if self.pack.files.len() >= LIMIT {
                bail!("清单超过十万项，请分批备份")
            }
            let e = match entry {
                Ok(v) => v,
                Err(er) => {
                    self.pack.skip(er.to_string());
                    continue;
                }
            };
            let p = e.path();
            let rel = text(p.strip_prefix(base)?);
            if e.file_type().is_dir() {
                let name = e.file_name().to_string_lossy();
                if plain(p).is_err()
                    || sensitive_name(&name)
                    || tree::cache_name(&name)
                    || key(p) == key(&self.sys.data)
                    || name.eq_ignore_ascii_case("node_modules")
                    || name.eq_ignore_ascii_case("extensions")
                    || e.depth() > 80
                {
                    self.pack.skip(format!("{} · 跳过缓存、链接、敏感或过深目录", text(p)));
                    walk.skip_current_dir();
                }
                continue;
            }
            if !self.seen.insert(key(p)) {
                continue;
            }
            let n = self.pack.files.len();
            if n.is_multiple_of(100) {
                self.job.report("识别配置、存档和个人文件", text(p), n as u64, 0)
            }
            let result = permitted(self.sys, p).and_then(|()| file_scan(p, &rel, anchor));
            match result {
                Ok((kind, identity, size, stamp, caution)) => self.pack.files.push(Row {
                    caution,
                    id: uid(),
                    users: Vec::new(),
                    owner: owner.to_owned(),
                    anchor: anchor.to_owned(),
                    relative: rel,
                    source: text(p),
                    kind: kind.into(),
                    size,
                    stamp,
                    identity,
                    hash: String::new(),
                }),
                Err(e) => self.pack.skip(format!("{} · {e}", text(p))),
            }
        }
        Ok(())
    }
}
pub fn draft(sys: &System, apps: &[App], extra: &[String], job: &Job) -> Result<Bundle> {
    ensure!(!apps.is_empty() || !extra.is_empty(), "请先选择软件或自选资料");
    ensure!(apps.len() <= 4000 && extra.len() <= 300, "一次最多选 4000 款软件和 300 个额外位置");
    let places = locations::discover(sys, apps, job)?;
    let mut c = Collector { sys, pack: Bundle::new(), seen: HashSet::new(), job };
    let mut unique = HashSet::new();
    for (i, a) in apps.iter().enumerate() {
        if !unique.insert(&a.id) {
            continue;
        }
        job.check()?;
        job.report("按软件收集资料", &a.name, i as u64, apps.len() as u64);
        let owner = Software::from_app(a);
        let mut notes = vec![];
        let locations = collect_roots(sys, a, &places, &mut notes);
        for note in notes {
            c.pack.skip(note)
        }
        for (anchor, dir) in locations {
            if dir.components().count() < 3 {
                continue;
            }
            c.walk(&owner.id, &anchor, &dir, false)?;
        }
        for (anchor, path) in reg_roots(a) {
            if sys.reg(&path, winreg::enums::KEY_READ).is_err() || !c.seen.insert(key(&path)) {
                continue;
            }
            match registry_bytes(sys, &path) {
                Ok(raw) => c.pack.files.push(Row {
                    caution: String::new(),
                    id: uid(),
                    users: Vec::new(),
                    owner: owner.id.clone(),
                    kind: "登记偏好".into(),
                    anchor,
                    relative: format!("{}.json", path.rsplit('\\').next().unwrap_or("Preferences")),
                    source: path,
                    size: raw.len() as u64,
                    stamp: 0,
                    identity: digest(&raw),
                    hash: String::new(),
                }),
                Err(e) => c.pack.skip(format!("{path} · {e}")),
            }
        }
        c.pack.apps.push(owner)
    }
    for (i, source) in extra.iter().enumerate() {
        let p = Path::new(source);
        personal::valid(sys, p)?;
        let name = text(p.file_name().context("无效资料")?);
        let app = Software {
            omitted: 0,
            failures: vec![],
            id: uid(),
            origin: String::new(),
            product: String::new(),
            name: name.clone(),
            publisher: String::new(),
            arch: String::new(),
            kind: "manual".into(),
            version: String::new(),
            family: String::new(),
        };
        c.walk(&app.id, &format!("自选资料-{}", i + 1), p, true)?;
        c.pack.apps.push(app)
    }
    c.pack.files.sort_by_cached_key(|f| {
        (f.owner.clone(), f.kind.clone(), f.anchor.clone(), f.relative.to_lowercase())
    });
    game::attach(sys, &mut c.pack, job)?;
    Ok(c.pack)
}
