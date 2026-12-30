//! Compiled only for unit tests or the opt-in test binary. All keys are
//! redirected under a random HKCU\Software\AppZero.Test subkey.
use crate::{inventory::UNINSTALL_ROOTS, platform::*};
use anyhow::{Result, ensure};
use std::{fs, path::PathBuf};
use winreg::{RegKey, enums::*};

pub struct Fixture {
    pub sys: System,
    pub root: PathBuf,
    pub prefix: String,
}
impl Fixture {
    pub fn new() -> Result<Self> {
        Self::under(std::env::temp_dir())
    }
    #[cfg(test)]
    pub fn on_project_disk() -> Result<Self> {
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
        plain(&base)?;
        fs::create_dir_all(&base)?;
        Self::under(base)
    }
    fn under(parent: PathBuf) -> Result<Self> {
        let id = uid();
        let root = parent.join(format!("AppZeroLab-{id}"));
        let prefix = format!(r"Software\AppZero.Test-{}", id);
        fs::create_dir(&root)?;
        plain(&root)?;
        let home = root.join("User");
        let sys = System {
            local: home.join("Local"),
            roaming: home.join("Roaming"),
            home,
            shared: root.join("Data"),
            windows: root.join("Windows"),
            programs: vec![root.join("Applications")],
            data: root.join("AppZero"),
            sandbox: Some((root.clone(), prefix.clone())),
        };
        let f = Self { sys, root, prefix };
        for path in
            [&f.sys.local, &f.sys.roaming, &f.sys.shared, &f.sys.programs[0], &f.sys.home.join("Desktop")]
        {
            fs::create_dir_all(path)?
        }
        for root in UNINSTALL_ROOTS {
            f.reg(root)?;
        }
        Ok(f)
    }
    pub fn reg(&self, path: &str) -> Result<RegKey> {
        let (hive, sub) = self.sys.reg_parts(path)?;
        Ok(hive.create_subkey(sub)?.0)
    }
    pub fn register(&self, name: &str, cmd: &str) -> Result<String> {
        let location = self.sys.programs[0].join(name);
        fs::create_dir_all(&location)?;
        fs::write(location.join("main.bin"), b"test-binary")?;
        let path = format!(r"{}\{}", UNINSTALL_ROOTS[2], name);
        let k = self.reg(&path)?;
        k.set_value("DisplayName", &name)?;
        k.set_value("InstallLocation", &text(&location))?;
        k.set_value("Publisher", &"AppZero Lab")?;
        k.set_value("DisplayVersion", &"1.1.2")?;
        k.set_value("UninstallString", &cmd)?;
        k.set_value("EstimatedSize", &52556u32)?;
        k.set_value("InstallDate", &chrono::Local::now().format("%Y%m%d").to_string())?;
        Ok(path)
    }
    pub fn seed(&self) -> Result<()> {
        for name in [
            "Orbit Notes",
            "Prism Studio",
            "Nova Audio",
            "Maple Reader",
            "Lake Tools",
            "Orbit Music",
            "Luna Studio",
        ] {
            #[allow(unused_mut)]
            let mut cmd = format!(r#""{}\remove.exe" "#, self.sys.programs[0].join(name).display());
            #[cfg(feature = "lab")]
            if name != "Lake Tools" {
                let folder = self.sys.programs[0].join(name);
                fs::create_dir_all(&folder)?;
                let exe = folder.join("remove.exe");
                fs::copy(std::env::current_exe()?, &exe)?;
                cmd.push_str("--fixture-remove");
            }
            self.register(name, &cmd)?;
            #[cfg(feature = "lab")]
            {
                let (label, size, version, days) = match name {
                    "Orbit Notes" => ("Orbit Works", 194332u32, "3.0.1", 1),
                    "Prism Studio" => ("Spectra Creative", 1556002, "6.7.3", 9),
                    "Nova Audio" => ("Nova Audio Labs", 483008, "2.0.5", 4),
                    "Maple Reader" => ("Maple Press", 201133, "4.5.2", 27),
                    "Lake Tools" => ("Lake Software", 108544, "1.9.0", 43),
                    "Orbit Music" => ("Orbit Works", 746312, "4.19.1", 18),
                    _ => ("Luna Studio", 21722, "1.2.0", 15),
                };
                let k = self.reg(&format!(r"{}\{}", UNINSTALL_ROOTS[2], name))?;
                k.set_value("Publisher", &label)?;
                k.set_value("EstimatedSize", &size)?;
                k.set_value("DisplayVersion", &version)?;
                k.set_value(
                    "InstallDate",
                    &(chrono::Local::now() - chrono::Duration::days(days)).format("%Y%m%d").to_string(),
                )?;
            }
            let cache = self.sys.local.join(name).join("Cache");
            fs::create_dir_all(&cache)?;
            fs::write(cache.join("abc.dat"), vec![6; 16384])?;
            fs::write(self.sys.local.join(name).join("settings.ini"), b"[config]\nmode=2")?;
            self.reg(&format!(r"HKCU\Software\{}\Options", name))?.set_value("Locale", &"中文")?;
        }
        let saved = self.sys.programs[0].join("Maple Reader").join("Saves");
        fs::create_dir_all(&saved)?;
        fs::write(saved.join("profile.sl2"), "preserve")?;
        self.reg(&format!(r"{}\Luna Studio", UNINSTALL_ROOTS[2]))?.set_value("SystemComponent", &1u32)?;
        self.reg(&format!(r"{}\Orbit Music", UNINSTALL_ROOTS[2]))?
            .set_value("InstallLocation", &text(self.sys.programs[0].join("Orbit Notes")))?;
        let start = self.reg(r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run")?;
        start.set_value(
            "Orbit Tray",
            &format!(r#""{}\remove.exe" --tray"#, self.sys.programs[0].join("Orbit Notes").display()),
        )?;
        start.set_value("Stale Item", &format!(r#""{}\gone.exe""#, self.root.display()))?;
        let mods = self.sys.local.join(r"garyttierney\me3\config\profiles");
        fs::create_dir_all(mods.join("Sky"))?;
        fs::write(mods.join(r"Sky\shaders.bin"), "data")?;
        fs::write(mods.join("glow.dll"), "inert mock")?;
        for profile in ["A", "B"] {
            fs::write(
                mods.join(format!("{profile}.me3")),
                format!(
                    "profileVersion = 'v1'\nsavefile='{profile}.sl2'\n[[supports]]\ngame='eldenring'\n[[packages]]\npath='Sky'\n[[natives]]\npath='glow.dll'\n"
                ),
            )?;
            fs::write(mods.join(format!("{profile}.sl2")), "saved-progress")?;
        }
        #[cfg(feature = "lab")]
        {
            for name in ["PixelBoard", "Zinnia Clock"] {
                let dir = self.sys.local.join("Packages").join(name);
                fs::create_dir_all(dir.join("LocalCache"))?;
                fs::write(dir.join("LocalCache").join("mock.bin"), vec![4; 12000])?;
                fs::write(self.root.join(name), b"installed")?;
            }
            let old = self.sys.local.join("Misty Sketch");
            fs::create_dir_all(old.join("Cache"))?;
            fs::write(old.join("Cache").join("log.txt"), "temporary")?;
            fs::write(old.join("saved.sav"), "keep")?;
            self.reg(r"HKCU\Software\Misty Sketch")?
                .set_value("InstallLocation", &text(self.sys.programs[0].join("Misty Sketch")))?;
            let dir = self.root.join("Portable").join("Daisy Paint");
            fs::create_dir_all(&dir)?;
            fs::copy(std::env::current_exe()?, dir.join("Daisy Paint.exe"))?;
            fs::create_dir_all(self.root.join("Games").join("Plugins"))?;
            fs::write(self.root.join("Games").join("Plugins").join("Clouds.dll"), b"placeholder")?;
        }
        Ok(())
    }
}

#[cfg(feature = "lab")]
pub fn setup_spec(
    sys: &System,
    spec: &crate::inventory::Launch,
) -> Result<(crate::inventory::Launch, fs::File)> {
    use std::os::windows::fs::OpenOptionsExt;
    let root = &sys.sandbox.as_ref().unwrap().0;
    ensure!(
        spec.program == root.join(r"Installers\Demo Setup.exe") && spec.args.is_empty(),
        "lab setup only"
    );
    plain(&spec.program)?;
    let file = fs::OpenOptions::new().read(true).share_mode(1).open(&spec.program)?;
    ensure!(fs::read(&spec.program)? == fs::read(std::env::current_exe()?)?, "untrusted test installer");
    Ok((crate::inventory::Launch { program: spec.program.clone(), args: "--fixture-setup".into() }, file))
}
#[cfg(feature = "lab")]
pub fn setup_fixture(child: bool) -> Result<()> {
    use std::{os::windows::process::CommandExt, process::Command, thread::sleep, time::Duration};
    let exe = std::env::current_exe()?;
    let base = exe.parent().unwrap().parent().unwrap();
    ensure!(
        base.parent() == Some(std::env::temp_dir().as_path())
            && exe == base.join(r"Installers\Demo Setup.exe"),
        "not a lab installer"
    );
    plain(base)?;
    let id = base.file_name().unwrap().to_string_lossy();
    let id = id.strip_prefix("AppZeroLab-").unwrap_or("");
    ensure!(id.len() == 32 && id.chars().all(|x| x.is_ascii_hexdigit()), "lab ID rejected");
    let target = base.join(r"Applications\Canvas Pad");
    let reg = format!(r"Software\AppZero.Test-{id}\{}", UNINSTALL_ROOTS[2]);
    let hive = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(&reg, KEY_READ | KEY_WRITE)?;
    if !child {
        fs::create_dir(&target)?;
        let mut sub = Command::new(&exe).arg("--fixture-complete").creation_flags(0x08000000).spawn()?;
        sleep(Duration::from_millis(700));
        let _ = sub.try_wait()?;
        return Ok(());
    }
    sleep(Duration::from_millis(1650));
    plain(&target)?;
    std::io::Write::write_all(&mut fs::File::create_new(target.join("canvas.bin"))?, b"fixture data")?;
    let key = hive.create_subkey("Canvas Pad")?.0;
    key.set_value("InstallLocation", &text(target))?;
    key.set_value("DisplayName", &"Canvas Pad")?;
    key.set_value("DisplayVersion", &"2.4.0")?;
    key.set_value("Publisher", &"Lab Artists")?;
    Ok(())
}

#[cfg(feature = "lab")]
pub fn chain(late: bool) -> Result<()> {
    use std::{os::windows::process::CommandExt, process::Command, thread::sleep, time::Duration};
    if late {
        sleep(Duration::from_millis(5300));
        return mock_uninstall();
    }
    let mut child =
        Command::new(std::env::current_exe()?).arg("--fixture-late").creation_flags(0x08000000).spawn()?;
    sleep(Duration::from_millis(350));
    let _ = child.try_wait()?;
    Ok(())
}

#[cfg(feature = "lab")]
pub fn mock_uninstall() -> Result<()> {
    let exe = std::env::current_exe()?;
    let folder = exe.parent().unwrap();
    let temp = std::env::temp_dir();
    let base = folder.parent().unwrap().parent().unwrap();
    ensure!(
        base.parent() == Some(temp.as_path()) && folder.parent() == Some(base.join("Applications").as_path()),
        "not a lab process"
    );
    let id = base.file_name().unwrap().to_str().unwrap().strip_prefix("AppZeroLab-").unwrap();
    ensure!(id.len() == 32 && id.chars().all(|x| x.is_ascii_hexdigit()), "lab ID rejected");
    let reg = format!(
        r"Software\AppZero.Test-{}\{}\{}",
        id,
        UNINSTALL_ROOTS[2],
        folder.file_name().unwrap().to_string_lossy()
    );
    RegKey::predef(HKEY_CURRENT_USER).delete_subkey(&reg)?;
    Ok(())
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.prefix.starts_with(r"Software\AppZero.Test-") && self.prefix.len() == 54 {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.prefix);
        }
        let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
        let generated = self
            .prefix
            .strip_prefix(r"Software\AppZero.Test-")
            .filter(|v| v.len() == 32 && v.bytes().all(|b| b.is_ascii_hexdigit()));
        if (self.root.parent() == Some(std::env::temp_dir().as_path())
            || cfg!(test) && self.root.parent() == Some(base.as_path()))
            && generated.is_some_and(|s| {
                self.root
                    .file_name()
                    .is_some_and(|name| name == std::ffi::OsStr::new(&format!("AppZeroLab-{s}")))
            })
            && plain(&self.root).is_ok()
        {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        db::{Db, Event},
        inventory::*,
        registry,
    };
    #[test]
    fn registry_roundtrip_and_guard() -> Result<()> {
        let f = Fixture::new()?;
        let path = r"HKCU\Software\已备份";
        let reg = f.reg(path)?;
        reg.set_value("", &"你好")?;
        reg.set_value("Multi", &vec!["甲", "乙"])?;
        reg.create_subkey("Sub")?.0.set_value("N", &42u64)?;
        let copy = registry::snapshot(&f.sys, path)?;
        reg.set_value("Changed", &"new")?;
        ensure!(registry::remove(&f.sys, path, &copy).is_err(), "changed tree should fail");
        reg.delete_value("Changed")?;
        drop(reg);
        registry::remove(&f.sys, path, &copy)?;
        assert!(f.sys.reg(path, KEY_READ).is_err());
        registry::restore(&f.sys, path, &copy)?;
        assert!(registry::restore(&f.sys, path, &copy).is_err());
        assert_eq!(copy, registry::snapshot(&f.sys, path)?);
        Ok(())
    }
    #[test]
    fn history_diff() -> Result<()> {
        let f = Fixture::new()?;
        let db = Db::open(&f.sys)?;
        let mut apps = desktop(&f.sys)?;
        db.sync("desktop", &mut apps)?;
        let path = f.register("Amber", "missing")?;
        let mut apps = desktop(&f.sys)?;
        db.sync("desktop", &mut apps)?;
        assert_eq!(apps[0].changed, "新增");
        assert!(!apps[0].traced);
        let link = crate::platform::digest(apps[0].stable());
        db.save("traced", &link, &"test-journal")?;
        f.reg(&path)?.set_value("DisplayVersion", &"2.0")?;
        let mut updated = desktop(&f.sys)?;
        db.sync("desktop", &mut updated)?;
        assert!(updated[0].traced);
        registry::remove(&f.sys, &path, &registry::snapshot(&f.sys, &path)?)?;
        db.sync("desktop", &mut desktop(&f.sys)?)?;
        assert_eq!(db.all::<App>("missing", 10)?.len(), 1);
        assert!(db.get::<String>("traced", &link)?.is_none());
        assert_eq!(db.get::<String>("removed_trace", &link)?.as_deref(), Some("test-journal"));
        let events = db.all::<Event>("events", 10)?;
        assert_eq!(
            events.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>(),
            ["removed", "update", "install", "baseline"]
        );
        f.register("Amber", "missing")?;
        let mut reinstalled = desktop(&f.sys)?;
        db.sync("desktop", &mut reinstalled)?;
        assert!(!reinstalled[0].traced);
        Ok(())
    }
}

#[cfg(feature = "lab")]
pub fn store_apps(sys: &System) -> Result<Vec<crate::inventory::App>> {
    let root = &sys.sandbox.as_ref().unwrap().0;
    let mut list = vec![];
    for name in ["PixelBoard", "Zinnia Clock"] {
        if root.join(name).is_file() {
            list.push(crate::inventory::App {
                id: format!("store:{name}"),
                name: name.into(),
                family: name.into(),
                kind: "store".into(),
                package: format!("{name}_1.0_x64_lab"),
                version: if name == "PixelBoard" { "3.5.0" } else { "1.0.2" }.into(),
                publisher: if name == "PixelBoard" { "Pixel Labs" } else { "Zinnia" }.into(),
                arch: "x64".into(),
                bytes: if name == "PixelBoard" { 299008000 } else { 28000000 },
                installed: (chrono::Local::now()
                    - chrono::Duration::days(if name == "PixelBoard" { 3 } else { 30 }))
                .format("%Y-%m-%d")
                .to_string(),
                date_source: "installed".into(),
                ..Default::default()
            })
        }
    }
    Ok(list)
}
#[cfg(feature = "lab")]
pub fn remove_store_fixture(sys: &System, app: &crate::inventory::App) -> Result<String> {
    let root = &sys.sandbox.as_ref().unwrap().0;
    ensure!(matches!(app.family.as_str(), "PixelBoard" | "Zinnia Clock"), "lab package only");
    fs::remove_file(root.join(&app.family))?;
    Ok("已移除模拟商店登记".into())
}

/// Private stdin/stdout bridge for this repository's browser integration tests.
/// Only built in debug + lab, no HTTP server, OS dialog or real app operation.
#[cfg(all(feature = "lab", debug_assertions))]
pub fn transport(engine: crate::engine::Engine) -> Result<()> {
    use crate::{engine::Request, task::Job};
    use serde_json::{Value, json};
    use std::io::{self, BufRead, Write};
    let fixture = engine.fixture.as_ref().unwrap();
    let j = Job::default();
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line == "exit" {
            break;
        }
        let call: Value = serde_json::from_str(&line)?;
        let result = (|| -> Result<Value> {
            let r: Request = serde_json::from_value(call["input"].clone())?;
            match r.op.as_str() {
                "labSetup" => {
                    let dir = fixture.root.join("Installers");
                    fs::create_dir(&dir)?;
                    let exe = dir.join("Demo Setup.exe");
                    fs::copy(std::env::current_exe()?, &exe)?;
                    Ok(json!(text(exe)))
                }
                "labInfo" => Ok(
                    json!({"root":text(&fixture.root),"exe":text(fixture.sys.programs[0].join(r"Prism Studio\remove.exe")),"portable":text(fixture.root.join(r"Portable\Daisy Paint\Daisy Paint.exe"))}),
                ),
                "labDropIndex" => {
                    ensure!(fixture.sys.is_lab() && r.id.len() == 32, "invalid lab record");
                    engine.db.erase("vault", &r.id)?;
                    Ok(Value::Null)
                }
                "labDraft" => {
                    let mon = crate::monitor::Monitor::start(&fixture.sys, &engine.db, "", &[], false)?;
                    let id = mon.status().id;
                    fixture.register("In Progress Editor", "missing")?;
                    drop(mon);
                    for _ in 0..80 {
                        if engine.db.get::<Value>("trace_draft", &id)?.is_some() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(25))
                    }
                    Ok(json!(id))
                }
                "labInstall" => {
                    let path = fixture.register("Tiny Planet", "missing")?;
                    fixture.reg(r"HKCU\SOFTWARE\Tiny Planet\Settings")?.set_value("Flag", &42u32)?;
                    fs::write(fixture.sys.local.join("noise.tmp"), b"unrelated")?;
                    Ok(json!(path))
                }
                "labCancel" | "labChain" => {
                    let registry = format!(r"{}\Prism Studio", UNINSTALL_ROOTS[2]);
                    let suffix = if r.op == "labChain" { "chain" } else { "cancel" };
                    let cmd = format!(
                        r#""{}" --fixture-{suffix}"#,
                        fixture.sys.programs[0].join(r"Prism Studio\remove.exe").display()
                    );
                    fixture.reg(&registry)?.set_value("UninstallString", &cmd)?;
                    Ok(Value::Null)
                }
                "labRows" => {
                    for i in 0..180 {
                        let name = format!("Fixture Artist {i:03}");
                        fixture.register(&name, "missing")?;
                    }
                    Ok(json!(180))
                }
                "labUpdate" => {
                    if r.flag {
                        fixture.register("Tiny Companion", "missing")?;
                    }
                    let registry = format!(r"{}\Tiny Planet", UNINSTALL_ROOTS[2]);
                    fixture.reg(&registry)?.set_value("DisplayVersion", &"1.2.0")?;
                    Ok(Value::Null)
                }
                "models" => Ok(json!(["local-test:latest"])),
                "explain" => Ok(json!(if r.extra.is_empty() {
                    "隔离样例 · 软件用途说明"
                } else {
                    "隔离样例 · 残留归属与保护依据"
                })),
                "settings" | "reveal" | "elevated" | "restorePoint" => {
                    anyhow::bail!("system action not permitted during tests")
                }
                "cursorWindow" => Ok(
                    json!({"pid":100,"name":"Prism Studio · Test","path":text(fixture.sys.programs[0].join(r"Prism Studio\remove.exe"))}),
                ),
                "windows" => Ok(
                    json!([{"pid":100,"name":"Prism Studio · Test","path":text(fixture.sys.programs[0].join(r"Prism Studio\remove.exe"))}]),
                ),
                _ => {
                    ensure!(
                        r.paths.iter().all(|p| within(p, &fixture.root))
                            && (r.path.is_empty() || within(&r.path, &fixture.root)),
                        "lab folder only"
                    );
                    engine.handle(r, &j, None)
                }
            }
        })();
        let response = match result {
            Ok(v) => json!({"id":call["id"],"result":v}),
            Err(e) => json!({"id":call["id"],"error":format!("{e:#}")}),
        };
        writeln!(out, "{response}")?;
        out.flush()?;
    }
    Ok(())
}

/// Represent fictional app brands in the isolated screenshot harness only.
#[cfg(feature = "lab")]
pub fn sample_icon(name: &str) -> Option<String> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let (top, bottom, paths) = match name {
        "Lake Tools" => (
            "65dcff",
            "0263db",
            r#"<path d="M5 25 17 9l8 11 5-5 6 10-9-3-9 4-8-3z"/><path d="M7 27q7 7 18 1l8-2q-11 12-26 1" opacity=".72"/>"#,
        ),
        "Maple Reader" => (
            "ff966b",
            "e12f39",
            r##"<path d="M7 9q6 0 12 4v18q-6-4-12-4zM33 9q-6 0-12 4v18q6-4 12-4z"/><path d="M25 15v9l2-2 2 2V14" fill="#f75836"/>"##,
        ),
        "Nova Audio" => (
            "5829ac",
            "18112e",
            r##"<path d="M7 19v4m5-8v11m5-17v22m5-17v11m5-13v15m5-8v4" stroke="#a580ff" stroke-width="3" stroke-linecap="round"/><path d="M17 23v8m5-10v4m5-9v11m5-8v4" stroke="#52ebef" stroke-width="3" stroke-linecap="round"/>"##,
        ),
        "Orbit Music" => (
            "fb6681",
            "d01360",
            r#"<path d="M17 12 31 9v15a4.5 4 0 1 1-2-3.4V15l-10 2v10a4.5 4 0 1 1-2-3.5z"/>"#,
        ),
        "Orbit Notes" => (
            "ffd942",
            "ff9e1c",
            r##"<rect x="8" y="9" width="24" height="22" rx="4"/><path d="M13 16h14m-14 5h10m-10 5h7" stroke="#f5a915" stroke-width="2.3" stroke-linecap="round"/>"##,
        ),
        "PixelBoard" => (
            "2ad1b8",
            "028782",
            r#"<path d="M9 9h10v10H9zm0 12h10v10H9zm12 0h10v10H21z"/><path d="m21 14 6-6 6 6-6 6z" opacity=".68"/>"#,
        ),
        "Prism Studio" => (
            "4387fe",
            "4223cf",
            r##"<path d="m20 5 15 26H5z"/><path fill="#48caff" d="m20 5 4 7-11 19H5z"/><path fill="#9777ff" d="m20 5 15 26H21l4-7z"/>"##,
        ),
        "Zinnia Clock" => (
            "516275",
            "182336",
            r##"<circle cx="20" cy="20" r="13"/><path d="M20 11v9l6 4" stroke="#213451" stroke-width="2.5" stroke-linecap="round" fill="none"/><path d="M20 20 12 25" stroke="#ff5a42" stroke-width="1.5"/>"##,
        ),
        _ => return None,
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40"><defs><linearGradient id="a" x2=".4" y2="1"><stop stop-color="#{top}"/><stop offset="1" stop-color="#{bottom}"/></linearGradient></defs><rect x="1" y="1" width="38" height="38" rx="10" fill="url(#a)"/><g fill="white">{paths}</g></svg>"##
    );
    Some(format!("data:image/svg+xml;base64,{}", STANDARD.encode(svg.as_bytes())))
}
