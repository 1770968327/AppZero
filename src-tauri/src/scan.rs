//! Build immutable, expiring action plans in the native process. A renderer
//! can select IDs but cannot supply a command, registry key or deletion path.
use crate::{
    discover,
    inventory::{self, App},
    platform::*,
    registry,
    task::Job,
    tree,
};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::{collections::HashSet, fs, path::Path};
use winreg::enums::KEY_READ;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: String,
    pub app_id: String,
    pub app_name: String,
    pub kind: String,
    pub path: String,
    pub reason: String,
    pub blocked: String,
    pub bytes: u64,
    pub logical: u64,
    pub files: u64,
    pub private_bytes: u64,
    pub cache_bytes: u64,
    pub can_copy: bool,
    pub nested: bool,
    pub registry: bool,
    pub directory: bool,
    pub browsable: bool,
    pub accounted: u64,
    pub accounted_private: u64,
    pub accounted_cache: u64,
    #[serde(skip)]
    pub hard_links: Vec<(String, u64, u8)>,
    #[serde(skip)]
    pub location_source: String,
    #[serde(skip)]
    pub fingerprint: String,
}
impl Item {
    pub(crate) fn new(a: &App, kind: &str, path: &str, reason: &str) -> Self {
        Self {
            id: uid(),
            app_id: a.id.clone(),
            app_name: a.name.clone(),
            kind: kind.into(),
            path: path.into(),
            reason: reason.into(),
            blocked: String::new(),
            bytes: 0,
            logical: 0,
            files: 0,
            private_bytes: 0,
            cache_bytes: 0,
            accounted: 0,
            accounted_private: 0,
            accounted_cache: 0,
            hard_links: vec![],
            can_copy: false,
            nested: false,
            registry: false,
            directory: false,
            browsable: false,
            location_source: String::new(),
            fingerprint: String::new(),
        }
    }
}

#[derive(Clone, Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    pub created: i64,
    pub mode: String,
    pub apps: Vec<App>,
    pub items: Vec<Item>,
    pub origin: String,
    pub folders: std::collections::HashMap<String, Vec<String>>,
    pub related: Vec<App>,
    pub links: Vec<crate::evidence::Link>,
    pub warnings: Vec<String>,
    pub commands: Vec<String>,
    pub skipped: u64,
    #[serde(skip)]
    pub launch_hashes: std::collections::HashMap<String, String>,
}
impl Plan {
    pub fn expired(&self) -> bool {
        !(0..=30 * 60 * 1000).contains(&now().saturating_sub(self.created))
    }
    pub fn find<'a>(&'a self, selected: &[String], copy: bool) -> Result<Vec<&'a Item>> {
        ensure!(!self.expired(), "预演已超时，请重新扫描");
        ensure!(
            if copy {
                matches!(self.mode.as_str(), "analyse" | "normal")
            } else {
                matches!(
                    self.mode.as_str(),
                    "force" | "entry" | "cache" | "remains" | "reset" | "orphan" | "rules"
                )
            },
            "操作与预演类型不符"
        );
        ensure!(!selected.is_empty(), "请先勾选项目");
        ensure!(selected.len() <= self.items.len(), "预演记录无效");
        let index: std::collections::HashMap<_, _> = self.items.iter().map(|i| (i.id.as_str(), i)).collect();
        let mut out = Vec::with_capacity(selected.len());
        let mut paths = Vec::with_capacity(selected.len());
        for id in selected {
            let item = *index.get(id.as_str()).context("预演记录无效")?;
            ensure!(
                if copy { item.can_copy } else { item.blocked.is_empty() && self.mode != "normal" },
                "受保护或不可操作的项目"
            );
            paths.push((item.registry, format!("{}\\", key(&item.path))));
            out.push(item);
        }
        // Terminate each path at a component boundary. Lexicographic order
        // then places every parent next to its first selected descendant.
        paths.sort_unstable();
        ensure!(
            !paths.windows(2).any(|pair| pair[0].0 == pair[1].0 && pair[1].1.starts_with(&pair[0].1)),
            "勾选内容重叠，请仅选父项或子项"
        );
        out.sort_by_key(|i| (i.kind == "entry", i.registry));
        Ok(out)
    }
}
pub fn normalized(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}
pub fn useful(s: &str) -> bool {
    let n = normalized(s);
    !s.is_empty()
        && s.trim() == s
        && !s.contains(['/', '\\', ':', '*', '?', '|', '<', '>', '"', '\0'])
        && !s.ends_with('.')
        && (n.chars().count() >= 3 || n.chars().filter(|c| !c.is_ascii()).count() >= 2)
        && ![
            "common",
            "files",
            "temp",
            "bin",
            "apps",
            "windows",
            "system",
            "microsoft",
            "software",
            "google",
            "users",
            "shared",
            "programs",
            "games",
            "data",
            "appdata",
            "cache",
            "steamapps",
            "packages",
            "downloads",
            "local",
            "roaming",
            "public",
            "desktop",
            "programdata",
            "classes",
            "wow6432node",
            "registeredapplications",
            "clients",
            "policies",
            "system32",
            "odbc",
            "microsoftnet",
            "currentversion",
            "environment",
            "explorer",
            "appzero",
            "drivers",
            "intel",
            "nvidia",
            "public",
            "security",
            "windowsnt",
            "controlpanel",
            "mozilla",
            "documentsandsettings",
            "工具",
            "软件",
            "游戏",
        ]
        .contains(&n.as_str())
}
pub const CONFIG_FILES: &[&str] = &[
    "keybindings.json",
    "keymap.json",
    "shortcuts.json",
    "appearance.json",
    "ui.json",
    "layout.ini",
    "plugins.json",
    "theme.json",
    "config.ini",
    "settings.ini",
    "settings.json",
    "preferences.json",
    "settings.xml",
    "config.toml",
    "preferences.ini",
    "settings.toml",
    "config.json",
    "config.yaml",
    "settings.yaml",
    "options.ini",
    "settings.cfg",
    "config.cfg",
    "preferences.xml",
];
pub fn has_settings(dir: &Path) -> bool {
    if !dir.is_dir() || plain(dir).is_err() {
        return false;
    }
    CONFIG_FILES.iter().any(|cfg| dir.join(cfg).is_file())
}
fn config_reg(sys: &System, name: &str) -> bool {
    [r"HKCU\SOFTWARE", r"HKLM\SOFTWARE", r"HKCU\SOFTWARE\WOW6432Node", r"HKLM\SOFTWARE\WOW6432Node"]
        .iter()
        .any(|prefix| {
            sys.reg(&format!(r"{prefix}\{name}"), KEY_READ).is_ok_and(|reg| {
                reg.enum_keys().flatten().take(100).any(|sub| {
                    matches!(sub.to_lowercase().as_str(), "options" | "preferences" | "config" | "settings")
                })
            })
        })
}
pub fn aliases(a: &App) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |name: &str| {
        if useful(name) && seen.insert(name.to_lowercase()) {
            out.push(name.to_owned())
        }
    };
    add(&a.name);
    let mut stem = a.name.as_str();
    for sep in [" (", " [", " - Version", " version ", " 版本 ", " x64", " x86", " 64-bit", " 32-bit"] {
        stem = stem.split(sep).next().unwrap_or(stem)
    }
    if let Some((start, end)) = stem.rsplit_once(' ')
        && end.contains('.')
        && end.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        stem = start
    }
    add(stem.trim());
    if let Some(name) = Path::new(&a.location).file_name().and_then(|x| x.to_str()) {
        let n = normalized(name);
        if normalized(&a.name).contains(&n) || n.contains(&normalized(stem)) {
            add(name)
        }
    }
    out
}
pub fn path_dependency(a: &App, p: &Path, all: &[App]) -> Option<String> {
    for other in all {
        if other.id == a.id {
            continue;
        }
        if !other.location.is_empty() && (within(&other.location, p) || within(p, &other.location)) {
            return Some(format!("共享路径 · {} 仍可能依赖此位置", other.name));
        }
        let (icon, _) = inventory::icon_spec(&other.icon);
        if (!icon.is_empty() && within(&icon, p))
            || inventory::split_program(&other.command).is_ok_and(|(exe, _)| within(exe, p))
        {
            return Some(format!("{} 仍引用此位置", other.name));
        }
    }
    None
}
pub fn family_dependency(a: &App, all: &[App]) -> Option<String> {
    let own: HashSet<_> = aliases(a).iter().map(|s| normalized(s)).collect();
    all.iter()
        .find(|b| b.id != a.id && aliases(b).iter().any(|s| own.contains(&normalized(s))))
        .map(|b| format!("与 {} 存在相同的产品名称，保留共用配置", b.name))
}

struct Builder<'a> {
    sys: &'a System,
    all: &'a [App],
    job: &'a Job,
    plan: Plan,
    seen: HashSet<String>,
    locations: Vec<crate::locations::Location>,
}
impl Builder<'_> {
    fn file(&mut self, a: &App, p: &Path, kind: &str, reason: &str, lock: &str, nested: bool) -> Result<()> {
        if !local_path(p) || self.seen.contains(&key(p)) {
            return Ok(());
        }
        match p.try_exists() {
            Ok(false) => return Ok(()),
            Err(_) => {
                self.plan.skipped += 1;
                return Ok(());
            }
            _ => {}
        }
        self.seen.insert(key(p));
        let mut i = Item::new(a, kind, &text(p), reason);
        i.nested = nested;
        let sys = self.sys;
        let mut guarded = sys.guarded(p);
        if kind == "link" && sys.safe_shortcut_path(p) {
            guarded = false
        }
        let shared =
            path_dependency(a, p, self.all).or_else(|| crate::locations::shared(a, p, &self.locations));
        if guarded && a.kind != "store" {
            i.blocked = "系统、公共或用户目录受保护".into();
        } else if let Ok(st) = tree::inspect(p, self.job) {
            i.bytes = st.used;
            i.logical = st.logical;
            i.files = st.files;
            i.fingerprint = st.fingerprint;
            i.private_bytes = st.private;
            i.cache_bytes = st.cache;
            i.hard_links = st.hard_links;
            i.blocked = if a.protected() {
                a.blocked.clone()
            } else if let Some(other) = &shared {
                other.clone()
            } else if guarded {
                "系统应用目录只读".into()
            } else if !lock.is_empty() {
                lock.into()
            } else {
                st.protected
            };
            i.can_copy = !guarded
                && !st.incomplete
                && !st.uncopyable
                && !a.protected()
                && shared.is_none()
                && kind != "hint"
                && lock.is_empty();
            i.directory = p.is_dir();
            i.browsable = i.can_copy
                && i.directory
                && matches!(kind, "install" | "data" | "cache")
                && !tree::private_name(p)
                && (a.kind == "desktop"
                    || a.kind == "store"
                        && matches!(self.plan.mode.as_str(), "normal" | "analyse" | "remains" | "cache"));
            if st.incomplete {
                self.plan.skipped += 1
            }
        } else {
            self.job.check()?;
            self.plan.skipped += 1;
            i.blocked = "无法安全读取，已跳过".into()
        }
        self.plan.items.push(i);
        Ok(())
    }
    fn reg(&mut self, a: &App, path: &str, kind: &str, reason: &str, lock: &str) -> Result<()> {
        if !self.seen.insert(key(path)) || self.sys.reg(path, KEY_READ).is_err() {
            return Ok(());
        }
        let mut item = Item::new(a, kind, path, reason);
        item.registry = true;
        match registry::snapshot(self.sys, path) {
            Ok(t) => {
                item.files = t.count();
                item.fingerprint = digest(serde_json::to_vec(&t)?);
                item.blocked = if a.protected() { a.blocked.clone() } else { lock.into() };
                item.can_copy = !a.protected() && lock.is_empty();
                if kind == "setting"
                    && let Err(e) = crate::reset::check_tree(&t)
                {
                    item.blocked = e.to_string();
                    item.can_copy = false;
                }
            }
            Err(e) => {
                item.blocked = format!("无法完整备份 · {e}");
                self.plan.skipped += 1
            }
        }
        self.plan.items.push(item);
        Ok(())
    }
    fn folder(&mut self, a: &App, p: &Path, kind: &str, reason: &str, lock: &str) -> Result<()> {
        if !local_path(p) || !p.is_dir() || plain(p).is_err() {
            return Ok(());
        }
        let mode = self.plan.mode.clone();
        if mode != "cache" {
            self.file(a, p, kind, reason, lock, false)?
        }
        if self.sys.guarded(p) && a.kind != "store" {
            return Ok(());
        }
        if lock.is_empty() || kind == "data" || a.kind == "store" {
            for suffix in
                ["", "Default", "User Data", "User Data\\Default", "LocalState", "LocalCache", "Roaming"]
            {
                let root = p.join(suffix);
                if !root.is_dir() || plain(&root).is_err() {
                    continue;
                }
                if let Ok(read) = fs::read_dir(&root) {
                    for e in read.flatten().take(900) {
                        let sub = e.path();
                        if !e.file_type().is_ok_and(|t| t.is_dir()) {
                            continue;
                        }
                        if tree::cache_name(&e.file_name().to_string_lossy()) {
                            self.file(
                                a,
                                &sub,
                                "cache",
                                "关联目录内的缓存、日志或临时数据",
                                if a.kind == "store" { "" } else { lock },
                                mode != "cache",
                            )?;
                        } else if mode != "cache" && tree::private_name(&sub) {
                            self.file(
                                a,
                                &sub,
                                "private",
                                "可能含用户数据、存档或模组，默认保留",
                                lock,
                                true,
                            )?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn settings(&mut self, a: &App) -> Result<()> {
        ensure!(a.kind == "desktop", "仅支持已登记的桌面程序");
        let name = &a.name;
        let sys = self.sys;
        if !useful(name) {
            self.plan.warnings.push("产品名称不足以安全判断配置位置。".into());
            return Ok(());
        }
        let vendor = useful(&a.publisher) && normalized(&a.publisher) != normalized(name);
        let mut lock = family_dependency(a, self.all).unwrap_or_default();
        if self.all.iter().any(|b| normalized(&b.publisher) == normalized(name)) {
            lock = "与发布者共用名称，保留配置".into()
        }
        let mut dirs = vec![];
        let mut keys = vec![format!(r"HKCU\SOFTWARE\{name}")];
        for base in [&sys.local, &sys.roaming] {
            dirs.push(base.join(name));
            if vendor {
                dirs.push(base.join(&a.publisher).join(name))
            }
        }
        if vendor {
            keys.push(format!(r"HKCU\SOFTWARE\{}\{name}", a.publisher))
        }
        let mut recognized = false;
        for dir in dirs {
            if !has_settings(&dir) || sys.guarded(&dir) {
                continue;
            }
            for cfg in CONFIG_FILES {
                let p = dir.join(cfg);
                if !p.is_file() {
                    continue;
                }
                recognized = true;
                let label = match *cfg {
                    "keybindings.json" | "keymap.json" | "shortcuts.json" => "快捷键",
                    "appearance.json" | "layout.ini" | "ui.json" | "theme.json" => "界面与布局",
                    "plugins.json" => "插件设置",
                    _ => "应用偏好",
                };
                let reason = format!("{label} · 用户配置目录、产品名和常用设置文件名同时匹配");
                let risk = crate::reset::inspect_config(&p)
                    .err()
                    .map(|e| e.to_string())
                    .unwrap_or_else(|| lock.clone());
                self.file(a, &p, "setting", &reason, &risk, false)?;
            }
        }
        for prefix in keys {
            for sub in ["Options", "Settings", "Preferences"] {
                let path = format!(r"{prefix}\{sub}");
                self.reg(
                    a,
                    &path,
                    "setting",
                    "应用偏好 · 当前用户的产品设置子键",
                    if !recognized { "未找到对应的配置文件，保留注册表" } else { &lock },
                )?;
            }
        }
        Ok(())
    }
    fn single(&mut self, a: &App) -> Result<()> {
        let sys = self.sys;
        let mode = self.plan.mode.clone();
        if mode == "reset" {
            return self.settings(a);
        }
        if mode == "orphan" {
            crate::orphans::recheck(sys, a, self.all)?;
            self.plan.warnings.push(a.issue.clone());
            let dir = Path::new(&a.location);
            for e in fs::read_dir(dir)?.flatten().take(800) {
                if e.file_type().is_ok_and(|t| t.is_dir())
                    && tree::cache_name(&e.file_name().to_string_lossy())
                {
                    self.file(
                        a,
                        &e.path(),
                        "cache",
                        "失效安装路径和软件目录互相印证，仅处理独立缓存",
                        "",
                        false,
                    )?;
                }
            }
            return Ok(());
        }
        let historical = mode == "remains";
        if historical && a.kind != "portable" && inventory::refresh_one(sys, a)?.is_some() {
            self.plan.warnings.push(format!("{} 仍存在或已重装，未作为残留处理", a.name));
            return Ok(());
        }
        if mode == "normal" {
            if a.kind == "store" {
                self.plan.commands.push(format!("Windows · 移除当前用户的软件包 {}", a.package))
            } else {
                let spec = inventory::launch_spec(sys, a)?;
                let (_, hash) = inventory::verified_file(&spec, self.job)?;
                self.plan.launch_hashes.insert(a.id.clone(), hash);
                self.plan.commands.push(format!(r#""{}" {}"#, spec.program.display(), spec.args))
            }
        }
        if !a.registry.is_empty() && !historical && mode != "cache" {
            let lock = if a.msi {
                "MSI 登记由 Windows Installer 管理，请优先使用原厂卸载"
            } else if mode == "entry" && !a.invalid {
                "登记未证实失效，不能仅移除记录"
            } else {
                ""
            };
            self.reg(a, &a.registry, "entry", "Windows 软件列表中的精确卸载记录", lock)?;
        }
        if mode == "entry" {
            return Ok(());
        }
        let family = family_dependency(a, self.all).unwrap_or_default();
        let mut name_set = aliases(a);
        if a.kind == "store" {
            let location = Path::new(&a.location);
            if local_path(location) && mode != "cache" {
                self.file(
                    a,
                    location,
                    "install",
                    "Windows 软件包安装目录",
                    "商店安装目录仅由 Windows 维护",
                    false,
                )?
            }
            if !a.family.is_empty() && useful(&a.family) {
                let root = sys.local.join("Packages").join(&a.family);
                self.folder(a, &root, "data", "当前用户的专属软件包数据", &family)?;
            }
            return Ok(());
        }
        let p = Path::new(&a.location);
        if local_path(p) {
            let leaf = p.file_name().unwrap_or_default().to_string_lossy();
            let dedicated = name_set.iter().any(|n| normalized(n) == normalized(&leaf)) && useful(&leaf);
            let registered = !a.registry.is_empty()
                && sys.reg(&a.registry, KEY_READ).is_ok_and(|k| {
                    key(expand(inventory::value(&k, "InstallLocation").trim_matches('"'))) == key(p)
                });
            let lock = if !dedicated && !registered {
                "从文件位置推断，未确认该目录为软件独占"
            } else if a.kind == "portable" {
                "绿色程序只隔离选中的主程序，整个目录仅供查看"
            } else if !dedicated && registered && p.components().count() < 4 {
                "安装路径过于宽泛，已拦截整目录操作"
            } else {
                ""
            };
            self.folder(
                a,
                p,
                "install",
                if registered {
                    "与安装记录中的位置一致"
                } else {
                    "软件主程序或卸载程序所在目录"
                },
                lock,
            )?;
            if a.kind == "portable" && mode != "cache" && discover::validate_portable(a).is_ok() {
                self.file(
                    a,
                    Path::new(&a.icon),
                    "portable",
                    "在所选目录中识别的主程序，不含旁边其他文件",
                    "",
                    true,
                )?;
            }
        }
        if mode != "entry" && a.kind == "desktop" {
            let places = self
                .locations
                .iter()
                .filter(|loc| loc.app == a.id && crate::locations::product_path(a, &loc.path))
                .cloned()
                .collect::<Vec<_>>();
            for loc in places {
                if self.seen.contains(&key(&loc.path)) || !loc.path.is_dir() {
                    continue;
                }
                if loc.cache && family.is_empty() {
                    let before = self.plan.items.len();
                    self.file(a, &loc.path, "cache", &loc.evidence(), "", false)?;
                    if self.plan.items.len() > before {
                        self.plan.items[before].location_source = loc.source.clone();
                        self.plan.items[before].browsable = false
                    }
                } else if mode != "cache" {
                    self.file(
                        a,
                        &loc.path,
                        "hint",
                        &loc.evidence(),
                        "软件引用的数据目录，无法确认独占，保留原位置",
                        false,
                    )?;
                }
            }
        }
        name_set.truncate(6);
        for name in name_set {
            self.job.check()?;
            let exact = normalized(&name) == normalized(&a.name);
            let vendor = useful(&a.publisher) && normalized(&a.publisher) != normalized(&name);
            let evidence =
                if exact { "与产品登记名称完全一致" } else { "与产品的目录别名一致" };
            let vendor_root = self.all.iter().any(|b| normalized(&b.publisher) == normalized(&name));
            let data_match =
                [&sys.local, &sys.roaming, &sys.shared].iter().any(|d| has_settings(&d.join(&name)));
            let key_match = config_reg(sys, &name);
            let lock = if !family.is_empty() {
                family.as_str()
            } else if a.kind == "portable" {
                "独立程序没有卸载登记，不能仅凭同名判断专属数据"
            } else if !exact && normalized(&name).len() < 5 {
                "名称较短，未能确认归属"
            } else {
                ""
            };
            let root_lock = if vendor_root {
                "与发布者同名，保留可能共用的目录"
            } else if !lock.is_empty() {
                lock
            } else if !exact || !data_match && !key_match {
                "仅名称匹配，缺少设置文件或注册表佐证"
            } else {
                ""
            };
            for root in [&sys.local, &sys.roaming, &sys.shared] {
                if vendor {
                    self.folder(
                        a,
                        &root.join(&a.publisher).join(&name),
                        "data",
                        "发布者和产品目录同时匹配",
                        lock,
                    )?
                }
                let dir = root.join(&name);
                let has_config = has_settings(&dir);
                let confirmed = if has_config {
                    "，含常见设置文件"
                } else if key_match {
                    "，并找到产品配置子键"
                } else {
                    ""
                };
                self.folder(
                    a,
                    &dir,
                    "data",
                    &format!("{evidence}{confirmed}"),
                    if !has_config && !key_match && root_lock.is_empty() {
                        "只有同名目录，保留原状"
                    } else {
                        root_lock
                    },
                )?;
            }
            if mode == "cache" {
                continue;
            }
            for root in [
                r"HKCU\SOFTWARE",
                r"HKLM\SOFTWARE",
                r"HKLM\SOFTWARE\WOW6432Node",
                r"HKCU\SOFTWARE\WOW6432Node",
            ] {
                if vendor {
                    self.reg(
                        a,
                        &format!(r"{}\{}\{}", root, a.publisher, name),
                        "registry",
                        "发布者与产品子键精确匹配",
                        lock,
                    )?
                }
                let key = format!(r"{}\{}", root, name);
                self.reg(
                    a,
                    &key,
                    "registry",
                    if data_match {
                        "产品名称和配置目录同时匹配"
                    } else {
                        "与产品名称匹配的配置键"
                    },
                    if !data_match { "缺少独立配置目录佐证，保留注册表" } else { root_lock },
                )?;
            }
        }
        Ok(())
    }
    fn shortcuts(&mut self, apps: &[App]) -> Result<()> {
        for root in self.sys.menus().into_iter().chain(self.sys.desktops()) {
            if plain(&root).is_err() {
                continue;
            }
            let level = if self.sys.desktops().contains(&root) { 1 } else { 4 };
            for entry in
                walkdir::WalkDir::new(&root).follow_links(false).max_depth(level).into_iter().flatten()
            {
                self.job.check()?;
                let p = entry.path();
                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))
                    && let Ok((file, _)) = shortcut(p)
                    && let Some(a) = apps
                        .iter()
                        .find(|a| a.owns_path(Path::new(&file)) && !self.sys.guarded(Path::new(&a.location)))
                {
                    let dep = path_dependency(a, Path::new(&file), self.all).unwrap_or_default();
                    self.file(a, p, "link", &format!("快捷方式指向 {file}"), &dep, false)?;
                }
            }
        }
        Ok(())
    }
}
/// A path may be both the installation of one app and a child of a shared
/// directory. Count each physical allocation once for the plan total without
/// obscuring the individual sizes shown in the evidence inspector.
fn account(items: &mut [Item]) {
    let roots =
        items.iter().filter(|i| !i.nested && !i.registry).map(|i| key(&i.path)).collect::<HashSet<_>>();
    let mut charged = HashSet::new();
    for item in items.iter_mut().filter(|i| !i.registry) {
        let path = key(&item.path);
        if Path::new(&path).ancestors().skip(1).any(|p| roots.contains(p.to_string_lossy().as_ref())) {
            item.nested = true
        }
        if !item.nested {
            item.accounted = item.bytes;
            item.accounted_cache = item.cache_bytes;
            item.accounted_private = item.private_bytes;
            for (file, bytes, kind) in item.hard_links.drain(..) {
                if !charged.insert(file) {
                    item.accounted = item.accounted.saturating_sub(bytes);
                    if kind == 1 {
                        item.accounted_private = item.accounted_private.saturating_sub(bytes)
                    }
                    if kind == 2 {
                        item.accounted_cache = item.accounted_cache.saturating_sub(bytes)
                    }
                }
            }
        }
        item.hard_links = vec![];
    }
}
pub fn plan(sys: &System, apps: &[App], all: &[App], mode: &str, job: &Job) -> Result<Plan> {
    ensure!(
        matches!(mode, "entry" | "force" | "normal" | "remains" | "cache" | "analyse" | "reset" | "orphan"),
        "找不到此预演模式"
    );
    ensure!(!apps.is_empty() && apps.len() <= 500, "请先选择软件，每批最多 500 款");
    let mut ids = HashSet::new();
    ensure!(apps.iter().all(|a| ids.insert(&a.id)), "预演中有重复的软件");
    ensure!(mode == "analyse" || apps.iter().all(|a| !a.protected()), "系统与受保护组件只能查看");
    ensure!(mode != "force" || apps.iter().all(|a| a.kind != "store"), "商店应用请使用 Windows 卸载");
    ensure!(
        mode != "normal" || apps.iter().all(|a| a.issue.is_empty() && a.kind != "portable"),
        "此软件没有可用的卸载程序"
    );
    ensure!(
        mode != "entry" || apps.iter().all(|a| a.kind == "desktop" && a.invalid && !a.msi),
        "只能处理无效的非 MSI 软件登记"
    );
    ensure!(apps.iter().all(|a| (a.kind == "orphan") == (mode == "orphan")), "孤立缓存只能单独预演");
    ensure!(mode != "reset" || apps.len() == 1 && apps[0].kind == "desktop", "重置配置每次仅限一款桌面程序");
    let plan = Plan {
        id: uid(),
        origin: String::new(),
        folders: Default::default(),
        created: now(),
        mode: mode.into(),
        items: vec![],
        related: vec![],
        links: vec![],
        apps: apps.to_vec(),
        warnings: vec![],
        commands: vec![],
        launch_hashes: Default::default(),
        skipped: 0,
    };
    let locations = if mode == "entry" { vec![] } else { crate::locations::discover(sys, all, job)? };
    let mut b = Builder { sys, job, plan, all, seen: HashSet::new(), locations };
    for (n, a) in apps.iter().enumerate() {
        job.check()?;
        job.report("核对归属与磁盘占用", &a.name, n as u64, apps.len() as u64);
        b.single(a)?;
    }
    if matches!(mode, "force" | "remains" | "normal" | "analyse") {
        b.shortcuts(apps)?;
        let relations = crate::relations::inspect(sys, apps, all, mode != "normal", job)?;
        for hit in relations {
            let mut reference = crate::evidence::Link::new(
                &hit.target,
                &hit.app.id,
                &hit.app.name,
                hit.kind,
                &hit.root,
                "registration",
            );
            reference.item = hit.root.clone();
            b.plan.links.push(reference);
            if hit.kind == "appPath" && hit.app.kind == "desktop" {
                b.reg(hit.app, &hit.root, hit.kind, &hit.detail, &hit.lock)?;
            } else if b.seen.insert(key(&hit.root)) {
                let mut i = Item::new(hit.app, hit.kind, &hit.root, &hit.detail);
                i.registry = true;
                i.blocked = if hit.lock.is_empty() {
                    "未找到软件卸载登记，保留启动路径".into()
                } else {
                    hit.lock
                };
                i.files = 1;
                if matches!(hit.kind, "service" | "driver") {
                    for it in &mut b.plan.items {
                        if it.app_id == hit.app.id
                            && matches!(it.kind.as_str(), "install" | "portable")
                            && it.blocked.is_empty()
                        {
                            it.blocked = "关联服务或驱动仍有登记，保留整目录".into();
                            it.browsable = false
                        }
                    }
                }
                b.plan.items.push(i)
            }
        }
    }
    job.check()?;
    if b.plan.skipped > 0 {
        b.plan.warnings.push(format!("有 {} 个位置未能完整读取，已保护受影响的项目", b.plan.skipped))
    }
    for link in &mut b.plan.links {
        if let Some(it) = b.plan.items.iter().find(|it| it.registry && it.path == link.source) {
            link.item = it.id.clone()
        }
    }
    account(&mut b.plan.items);
    b.plan.created = now();
    Ok(b.plan)
}

/// A child may only be proposed by enumerating an approved parent. Paths
/// from the renderer cannot be used to add arbitrary files to a plan.
pub fn expand_folder(sys: &System, plan: &mut Plan, all: &[App], id: &str, job: &Job) -> Result<()> {
    ensure!(!plan.expired(), "预演已过期");
    if plan.folders.contains_key(id) {
        return Ok(());
    }
    let parent = plan
        .items
        .iter()
        .find(|i| i.id == id && i.browsable && i.directory && !i.registry)
        .cloned()
        .context("不是可展开的目录")?;
    let app = plan.apps.iter().find(|a| a.id == parent.app_id).cloned().context("缺少软件记录")?;
    let dir = Path::new(&parent.path);
    plain(dir)?;
    ensure!(
        !sys.guarded(dir) && !tree::private_name(dir) && dir.is_dir() && parent.location_source.is_empty(),
        "目录已受保护"
    );
    ensure!(path_dependency(&app, dir, all).is_none(), "目录已出现共享引用");
    let validation = tree::inspect(dir, job)?;
    ensure!(
        !validation.incomplete && validation.fingerprint == parent.fingerprint,
        "自预演以来目录已改变，请重新预演"
    );
    let mut children = fs::read_dir(dir)?.take(2001).collect::<std::io::Result<Vec<_>>>()?;
    ensure!(
        children.len() <= 2000 && plan.items.len() + children.len() <= 20_000,
        "内容过多。请缩小目标范围后再检查"
    );
    children.sort_by_cached_key(|d| {
        (!d.file_type().is_ok_and(|t| t.is_dir()), d.file_name().to_string_lossy().to_lowercase())
    });
    let locations = crate::locations::discover(sys, all, job)?;
    ensure!(crate::locations::shared(&app, dir, &locations).is_none(), "目录新增共享引用");
    let mut b = Builder { sys, job, plan: plan.clone(), all, seen: HashSet::new(), locations };
    let existing = plan
        .items
        .iter()
        .filter(|i| !i.registry)
        .map(|i| (key(&i.path), i))
        .collect::<std::collections::HashMap<_, _>>();
    let mut ids = vec![];
    let count = children.len();
    for (n, d) in children.into_iter().enumerate() {
        job.check()?;
        let p = d.path();
        if n % 32 == 0 {
            job.report("正在检查子项", text(&p), n as u64, count as u64)
        }
        if let Some(i) = existing.get(&key(&p)) {
            if i.app_id == app.id {
                ids.push(i.id.clone())
            }
            continue;
        }
        let prior = b.plan.items.len();
        let kind = if tree::private_name(&p) { "private" } else { parent.kind.as_str() };
        b.file(&app, &p, kind, &format!("位于已核对的目录 {} 内，单独选择此项", parent.path), "", true)?;
        if b.plan.items.len() > prior {
            let item = &mut b.plan.items[prior];
            if kind == "private" {
                item.browsable = false;
            }
            item.hard_links.clear();
            ids.push(item.id.clone());
        }
    }
    b.plan.folders.insert(id.into(), ids);
    *plan = b.plan;
    Ok(())
}

/// Reproduce a previously selected child for the separate consent worker
/// or for a later review. Each step is freshly enumerated from a plan root.
pub fn resolve_child(
    sys: &System,
    p: &mut Plan,
    all: &[App],
    app: &str,
    target: &str,
    job: &Job,
) -> Result<()> {
    if target.is_empty() {
        return Ok(());
    }
    let target = Path::new(target);
    plain(target)?;
    for _ in 0..32 {
        if p.items.iter().any(|i| !i.registry && i.app_id == app && key(&i.path) == key(target)) {
            return Ok(());
        }
        let Some(id) = p
            .items
            .iter()
            .filter(|i| {
                i.app_id == app && i.browsable && !p.folders.contains_key(&i.id) && within(target, &i.path)
            })
            .max_by_key(|i| i.path.len())
            .map(|i| i.id.clone())
        else {
            break;
        };
        expand_folder(sys, p, all, &id, job)?;
    }
    anyhow::bail!("复核时未找到相同的子项，请重新预演")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn large_selection_checks_hierarchy_duplicates_and_time() -> Result<()> {
        let f = Fixture::new()?;
        f.register("Test Gallery", "missing")?;
        let apps = inventory::desktop(&f.sys)?;
        let mut p = plan(&f.sys, &apps, &apps, "force", &Job::default())?;
        p.items = (0..10_000)
            .map(|n| Item::new(&apps[0], "data", &format!(r"C:\Lab\Demo-{n}"), "sample"))
            .collect();
        let ids = p.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(p.find(&ids, false)?.len(), ids.len());
        assert!(p.find(&[ids[5].clone(), ids[5].clone()], false).is_err());
        p.items[0].path = "c:/LAB/demo-6/cache".into();
        assert!(p.find(&ids, false).is_err());
        p.items[0].registry = true;
        assert_eq!(p.find(&ids, false)?.len(), ids.len());
        p.items[0].blocked = "protected".into();
        assert!(p.find(&ids, false).is_err());
        p.created = now() + 60_000;
        assert!(p.expired());
        p.created = now() - 31 * 60_000;
        assert!(p.expired());
        Ok(())
    }
    #[test]
    fn review_children_but_never_cross_into_saves() -> Result<()> {
        let f = Fixture::new()?;
        f.seed()?;
        let sys = &f.sys;
        let j = Job::default();
        let db = crate::db::Db::open(sys)?;
        let apps = inventory::desktop(sys)?;
        let a = apps.iter().find(|a| a.name == "Maple Reader").unwrap();
        let make = || plan(sys, std::slice::from_ref(a), &apps, "force", &j);
        let mut p = make()?;
        let parent = p.items.iter().find(|i| i.kind == "install").unwrap().clone();
        assert!(parent.browsable && !parent.blocked.is_empty());
        assert!(expand_folder(sys, &mut p, &apps, "invalid", &j).is_err());
        expand_folder(sys, &mut p, &apps, &parent.id, &j)?;
        let file = p.items.iter().find(|i| i.path.ends_with("main.bin")).unwrap().clone();
        let saved = p.items.iter().find(|i| i.path.ends_with("Saves")).unwrap().clone();
        assert!(file.nested && file.blocked.is_empty());
        assert!(!saved.browsable && !saved.blocked.is_empty());
        assert!(expand_folder(sys, &mut p, &apps, &saved.id, &j).is_err());
        let mut again = make()?;
        resolve_child(sys, &mut again, &apps, &a.id, &file.path, &j)?;
        assert!(again.items.iter().any(|i| i.fingerprint == file.fingerprint));
        let response =
            crate::execute::apply(sys, &db, &p, std::slice::from_ref(&file.id), "isolate", &apps, &j)?;
        assert!(response[0].ok && !Path::new(&file.path).exists());
        assert_eq!(fs::read(Path::new(&a.location).join(r"Saves\profile.sl2"))?, b"preserve");
        let v = crate::vault::Vault { sys, db: &db };
        v.restore(&response[0].record, false, &j)?;
        assert_eq!(fs::read(&file.path)?, b"test-binary");
        Ok(())
    }
    #[test]
    fn multiple_roots_count_hard_links_once() -> Result<()> {
        let f = Fixture::new()?;
        f.register("One Photo", "missing")?;
        f.register("Two Photo", "missing")?;
        let apps = inventory::desktop(&f.sys)?;
        let dirs = apps.iter().map(|a| Path::new(&a.location)).collect::<Vec<_>>();
        let first = dirs[0].join("shared.bin");
        fs::write(&first, [5; 8166])?;
        fs::hard_link(&first, dirs[1].join("shared.bin"))?;
        let plan = plan(&f.sys, &apps, &apps, "analyse", &Job::default())?;
        let rows = plan.items.iter().filter(|i| i.kind == "install").collect::<Vec<_>>();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|i| !i.can_copy && !i.blocked.is_empty()));
        assert_eq!(rows.iter().map(|i| i.bytes - i.accounted).sum::<u64>(), identity(&first)?.2);
        Ok(())
    }
    #[test]
    fn similar_names_never_authorize_vendor_trees() -> Result<()> {
        let f = Fixture::new()?;
        f.register("Studio Tools", "missing")?;
        let sys = &f.sys;
        let a = inventory::desktop(sys)?;
        let candidate = sys.local.join("Studio Tools");
        fs::create_dir_all(candidate.join("Cache"))?;
        fs::write(candidate.join("unclassified.bin"), b"keep")?;
        let p = plan(sys, &a, &a, "force", &Job::default())?;
        assert!(p.items.iter().filter(|i| within(&i.path, &candidate)).all(|i| !i.blocked.is_empty()));
        assert!(!useful("Classes"));
        assert!(!useful("WOW6432Node"));
        Ok(())
    }
}
