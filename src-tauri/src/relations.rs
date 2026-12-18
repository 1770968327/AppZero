//! Discover Windows integration points by their executable or module paths.
//! These records have different lifetimes from the uninstall registration.
//! COM, services, drivers and association defaults stay read-only.
use crate::{
    inventory::{self, App},
    platform::*,
    scan::path_dependency,
    task::Job,
};
use anyhow::{Result, ensure};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};
use winreg::{RegKey, enums::*};

pub struct Reference<'a> {
    pub app: &'a App,
    pub kind: &'static str,
    pub root: String,
    pub detail: String,
    pub lock: String,
    pub target: String,
}
const APP_PATHS: &str = r"Microsoft\Windows\CurrentVersion\App Paths";
const SERVICE_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Services";
const PREFIXES: [&str; 4] =
    [r"HKCU\SOFTWARE", r"HKLM\SOFTWARE", r"HKCU\SOFTWARE\WOW6432Node", r"HKLM\SOFTWARE\WOW6432Node"];
const READ: u32 = KEY_READ | KEY_WOW64_64KEY;
struct Catalog<'a> {
    owners: HashMap<String, Vec<&'a App>>,
    sys: &'a System,
    all: &'a [App],
    hits: Vec<Reference<'a>>,
    seen: HashSet<String>,
    job: &'a Job,
}
fn program(raw: &str) -> String {
    let expanded = expand(raw.trim());
    let clean = expanded.trim_matches('"').trim_start_matches(r"\??\");
    if clean.is_empty() {
        return String::new();
    }
    let lower = clean.to_ascii_lowercase();
    if [".dll", ".sys", ".ocx", ".ax", ".exe"].iter().any(|end| lower.ends_with(end)) && !clean.contains('"')
    {
        return clean.to_owned();
    }
    inventory::split_program(&expanded)
        .map(|p| p.0.trim_start_matches(r"\??\").to_owned())
        .unwrap_or_default()
}
fn default_key(k: &RegKey, path: &str) -> Option<String> {
    let v = inventory::value(&k.open_subkey_with_flags(path, READ).ok()?, "");
    (!v.is_empty()).then_some(v)
}
fn dedicated(k: &RegKey, name: &str, target: &str) -> bool {
    let p = Path::new(target);
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name))
        && name.to_ascii_lowercase().ends_with(".exe")
        && k.enum_keys().next().is_none()
        && k.enum_values().all(|v| {
            v.is_ok_and(|(n, _)| {
                matches!(n.to_lowercase().as_str(), "" | "path" | "useurl" | "useurlprotocol")
            })
        })
}
pub fn valid_app_path(name: &str) -> bool {
    name.rsplit_once('\\').is_some_and(|(p, leaf)| {
        leaf.to_ascii_lowercase().ends_with(".exe")
            && !leaf.contains(['/', ':', '*', '?', '"', '<', '>', '|', '\0'])
            && PREFIXES.iter().any(|v| p.eq_ignore_ascii_case(&format!(r"{v}\{APP_PATHS}")))
    })
}
pub fn recheck(sys: &System, app: &App, root: &str, all: &[App]) -> Result<()> {
    ensure!(valid_app_path(root), "启动路径登记类型已改变");
    let k = sys.reg(root, KEY_READ)?;
    let target = program(&inventory::value(&k, ""));
    ensure!(
        dedicated(&k, root.rsplit('\\').next().unwrap_or(""), &target)
            && app.owns_path(Path::new(&target))
            && path_dependency(app, Path::new(&target), all).is_none(),
        "启动路径登记已改变或存在其他引用"
    );
    Ok(())
}
impl<'a> Catalog<'a> {
    fn owners_for(&self, raw: &str) -> Vec<(&'a App, String)> {
        let mut owners = Vec::new();
        let location = program(raw);
        let p = Path::new(&location);
        if !p.is_absolute() {
            return owners;
        }
        let mut l = key(p);
        while let Some(i) = l.rfind('\\') {
            l.truncate(i);
            if let Some(a) = self.owners.get(&l) {
                owners.extend(a.iter().map(|app| (*app, location.clone())));
            }
        }
        owners
    }
    fn add(
        &mut self,
        a: &'a App,
        root: String,
        kind: &'static str,
        description: String,
        lock: &str,
        target: String,
    ) {
        if self.seen.insert(format!("{}|{}|{}", a.id, key(&root), key(&target))) {
            self.hits.push(Reference { app: a, kind, root, detail: description, lock: lock.into(), target })
        }
    }
    fn paths(&mut self, prefix: &str) -> Result<()> {
        let path = format!(r"{prefix}\{APP_PATHS}");
        let Ok(root) = self.sys.reg(&path, KEY_READ) else { return Ok(()) };
        for name in root.enum_keys().flatten() {
            self.job.check()?;
            let Ok(k) = root.open_subkey_with_flags(&name, READ) else { continue };
            let raw = inventory::value(&k, "");
            for (a, exe) in self.owners_for(&raw) {
                let full = format!(r"{path}\{name}");
                let risk = if !dedicated(&k, &name, &exe) || !valid_app_path(&full) {
                    "该启动路径带有附加设置或别名，仅供核对".to_owned()
                } else {
                    path_dependency(a, Path::new(&exe), self.all).unwrap_or_default()
                };
                self.add(a, full, "appPath", format!("应用启动路径直接指向 {exe}"), &risk, exe);
            }
        }
        Ok(())
    }
    fn services(&mut self) -> Result<()> {
        let Ok(root) = self.sys.reg(SERVICE_KEY, KEY_READ) else { return Ok(()) };
        for name in root.enum_keys().flatten() {
            self.job.check()?;
            let Ok(k) = root.open_subkey_with_flags(&name, READ) else { continue };
            let ty = k.get_value::<u32, _>("Type").unwrap_or_default();
            let raw = inventory::value(&k, "ImagePath");
            let param = k
                .open_subkey_with_flags("Parameters", READ)
                .map(|k| inventory::value(&k, "ServiceDll"))
                .unwrap_or_default();
            for (a, exe) in self.owners_for(&raw).into_iter().chain(self.owners_for(&param)) {
                let kind = if ty & 3 != 0 { "driver" } else { "service" };
                self.add(
                    a,
                    format!(r"{SERVICE_KEY}\{name}"),
                    kind,
                    format!("服务或驱动登记指向 {exe}"),
                    "系统级加载项。请使用原厂卸载程序处理",
                    exe,
                );
            }
        }
        Ok(())
    }
    fn classes(&mut self, prefix: &str) -> Result<()> {
        let base = format!(r"{prefix}\Classes");
        let Ok(root) = self.sys.reg(&base, KEY_READ) else { return Ok(()) };
        for branch in ["CLSID", r"WOW6432Node\CLSID"] {
            if let Ok(classes) = root.open_subkey_with_flags(branch, READ) {
                for name in classes.enum_keys().flatten() {
                    self.job.check()?;
                    for server in ["InprocServer32", "LocalServer32"] {
                        let sub = format!(r"{name}\{server}");
                        if let Some(raw) = default_key(&classes, &sub) {
                            for (a, exe) in self.owners_for(&raw) {
                                self.add(
                                    a,
                                    format!(r"{base}\{branch}\{sub}"),
                                    "com",
                                    format!("COM 服务器直接加载 {exe}"),
                                    "COM 可能被其他软件调用，保留注册",
                                    exe,
                                );
                            }
                        }
                    }
                }
            }
        }
        let mut extensions: HashMap<String, Vec<String>> = HashMap::new();
        let mut handlers = vec![];
        for keyname in root.enum_keys().flatten() {
            self.job.check()?;
            if keyname.starts_with('.')
                && let Some(progid) = default_key(&root, &keyname)
            {
                extensions.entry(progid.to_lowercase()).or_default().push(keyname.clone())
            }
            handlers.push(keyname)
        }
        if let Ok(apps) = root.open_subkey_with_flags("Applications", READ) {
            handlers.extend(apps.enum_keys().flatten().map(|k| format!(r"Applications\{k}")))
        }
        for class in handlers {
            self.job.check()?;
            let open = format!(r"{class}\shell\open\command");
            if let Some(raw) = default_key(&root, &open) {
                for (a, exe) in self.owners_for(&raw) {
                    let types = extensions
                        .get(&class.to_lowercase())
                        .map(|v| v.iter().take(12).cloned().collect::<Vec<_>>().join("、"))
                        .unwrap_or_else(|| class.clone());
                    self.add(
                        a,
                        format!(r"{base}\{open}"),
                        "association",
                        format!("{types} 的打开命令指向 {exe}"),
                        "保留文件关联。可在 Windows 默认应用中更改",
                        exe,
                    );
                }
            }
        }
        Ok(())
    }
}
pub fn inspect<'a>(
    sys: &'a System,
    apps: &'a [App],
    all: &'a [App],
    deep: bool,
    job: &'a Job,
) -> Result<Vec<Reference<'a>>> {
    let mut owners = HashMap::new();
    for a in apps.iter().filter(|a| {
        matches!(a.kind.as_str(), "desktop" | "portable")
            && !a.location.is_empty()
            && !sys.guarded(Path::new(&a.location))
    }) {
        owners.entry(key(&a.location)).or_insert_with(Vec::new).push(a);
    }
    if owners.is_empty() {
        return Ok(vec![]);
    }
    let mut c = Catalog { owners, sys, all, hits: vec![], seen: HashSet::new(), job };
    job.report("核对系统关联", "应用启动路径、服务与驱动", 0, 0);
    c.services()?;
    for prefix in PREFIXES {
        c.paths(prefix)?
    }
    if deep {
        job.report("核对系统关联", "文件类型与 COM 注册", 0, 0);
        for prefix in &PREFIXES[..2] {
            c.classes(prefix)?
        }
    }
    Ok(c.hits)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::Db, execute, fixtures::Fixture, scan, vault::Vault};
    #[test]
    fn associations_match_targets_not_names() -> Result<()> {
        let f = Fixture::new()?;
        f.register("Ink Studio", "missing")?;
        let sys = &f.sys;
        let job = Job::default();
        let db = Db::open(sys)?;
        let apps = inventory::desktop(sys)?;
        let home = Path::new(&apps[0].location);
        let exe = text(home.join("ink.exe"));
        let path = format!(r"HKCU\SOFTWARE\{APP_PATHS}\ink.exe");
        f.reg(&path)?.set_value("", &exe)?;
        f.reg(r"HKCU\SOFTWARE\Classes\.draw")?.set_value("", &"Ink.Picture")?;
        f.reg(r"HKCU\SOFTWARE\Classes\Ink.Picture\shell\open\command")?
            .set_value("", &format!(r#""{exe}" "%1""#))?;
        f.reg(r"HKCU\SOFTWARE\Classes\Ink Studio\shell\open\command")?
            .set_value("", &text(f.root.join("unrelated.exe")))?;
        f.reg(r"HKLM\SOFTWARE\Classes\CLSID\{A}\InprocServer32")?
            .set_value("", &text(home.join("server.dll")))?;
        for (name, ty) in [("DemoService", 16u32), ("DemoDriver", 1)] {
            let key = f.reg(&format!(r"{SERVICE_KEY}\{name}"))?;
            key.set_value("Type", &ty)?;
            key.set_value("ImagePath", &exe)?;
        }
        let p = scan::plan(sys, &apps, &apps, "force", &job)?;
        for kind in ["association", "com", "service", "driver", "install"] {
            let items = p.items.iter().filter(|i| i.kind == kind).collect::<Vec<_>>();
            assert_eq!(items.len(), 1, "{}", kind);
            assert!(p.find(&[items[0].id.clone()], false).is_err());
            if kind == "association" {
                assert!(items[0].reason.contains(".draw"))
            }
        }
        let selected = p.items.iter().find(|i| i.kind == "appPath").unwrap().id.clone();
        let results = execute::apply(sys, &db, &p, &[selected], "isolate", &apps, &job)?;
        assert!(results[0].ok, "{}", results[0].message);
        assert!(sys.reg(&path, READ).is_err());
        Vault { sys, db: &db }.restore(&results[0].record, false, &job)?;
        assert_eq!(sys.reg(&path, READ)?.get_value::<String, _>("")?, exe);
        Ok(())
    }
    #[test]
    fn local_registry_scan_read_only() -> Result<()> {
        let sys = System::production()?;
        let apps = inventory::desktop(&sys)?;
        let timer = std::time::Instant::now();
        let job = Job::default();
        let refs = inspect(&sys, &apps, &apps, true, &job)?;
        println!("Readable path references {} in {:?}", refs.len(), timer.elapsed());
        Ok(())
    }
}
