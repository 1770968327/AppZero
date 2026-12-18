//! Exact data roots for products whose user data directories do not follow
//! display names. Single-file templates are matched by leaf on import too.
use super::*;
fn dirs(p: &Path, notes: &mut Vec<String>) -> Vec<String> {
    let mut names = Vec::new();
    if matches!(p.try_exists(), Ok(false)) {
        return names;
    }
    let entries = match plain(p).and_then(|()| Ok(fs::read_dir(p)?)) {
        Ok(entries) => entries,
        Err(e) => {
            notes.push(format!("无法完整列出资料目录 · {} · {e}", text(p)));
            return names;
        }
    };
    let mut missed = 0;
    for (n, entry) in entries.enumerate() {
        if n >= catalog::LIMIT {
            notes.push(format!("资料目录超出十万条，未能完整列出 · {}", text(p)));
            break;
        }
        let Ok(dir) = entry else {
            missed += 1;
            continue;
        };
        let Ok(kind) = dir.file_type() else {
            missed += 1;
            continue;
        };
        if kind.is_symlink() {
            missed += 1;
            continue;
        }
        if !kind.is_dir() {
            continue;
        }
        if let Ok(name) = dir.file_name().into_string()
            && catalog::component(&name)
            && plain(&dir.path()).is_ok()
        {
            names.push(name)
        } else {
            missed += 1
        }
    }
    if missed > 0 {
        notes.push(format!("有 {missed} 个位置为链接或不可读 · {}", text(p)))
    }
    names.sort();
    names
}
fn single(out: &mut BTreeMap<String, PathBuf>, label: &str, root: &Path, file: &str) {
    out.insert(format!("单文件·{label}·{file}"), root.join(file));
}
pub fn store(sys: &System, a: &App, out: &mut BTreeMap<String, PathBuf>) -> bool {
    if matches!(
        a.family.to_lowercase().as_str(),
        "microsoft.windowsterminal_8wekyb3d8bbwe" | "microsoft.windowsterminalpreview_8wekyb3d8bbwe"
    ) {
        single(
            out,
            "终端配置",
            &sys.local.join("Packages").join(&a.family).join("LocalState"),
            "settings.json",
        );
        return true;
    }
    false
}
fn ide_roots(
    roaming: &Path,
    out: &mut BTreeMap<String, PathBuf>,
    name: &str,
    notes: &mut Vec<String>,
) -> bool {
    let products: [(&str, &[&str]); 10] = [
        ("intellij idea", &["IntelliJIdea", "IdeaIC"]),
        ("pycharm", &["PyCharm", "PyCharmCE"]),
        ("webstorm", &["WebStorm"]),
        ("rider", &["Rider"]),
        ("clion", &["CLion"]),
        ("phpstorm", &["PhpStorm"]),
        ("goland", &["GoLand"]),
        ("rustrover", &["RustRover"]),
        ("datagrip", &["DataGrip"]),
        ("rubymine", &["RubyMine"]),
    ];
    let name = name.trim_start_matches("jetbrains ");
    let Some((_, prefixes)) = products.iter().find(|(title, _)| name.starts_with(title)) else {
        return false;
    };
    let root = roaming.join("JetBrains");
    for env in dirs(&root, notes) {
        if !prefixes.iter().any(|p| {
            env.strip_prefix(p)
                .is_some_and(|tail| !tail.is_empty() && tail.chars().all(|c| c.is_ascii_digit() || c == '.'))
        }) {
            continue;
        }
        for section in [
            "keymaps",
            "colors",
            "codestyles",
            "fileTemplates",
            "templates",
            "inspection",
            "inspections",
            "filetypes",
        ] {
            out.insert(format!("开发环境·{env}·{section}"), root.join(&env).join(section));
        }
    }
    true
}
pub fn product(sys: &System, a: &App, out: &mut BTreeMap<String, PathBuf>, notes: &mut Vec<String>) -> bool {
    let name = a.name.trim().to_lowercase();
    let publisher = a.publisher.trim().to_lowercase();
    let verified = |piece: &str| publisher.contains(piece);
    let roaming = &sys.roaming;
    let local = &sys.local;
    if name == "windows terminal" && verified("microsoft") {
        single(out, "终端配置", &local.join(r"Microsoft\Windows Terminal"), "settings.json");
        true
    } else if (name.starts_with("microsoft office")
        || name.starts_with("microsoft 365")
        || name.starts_with("microsoft word")
        || name.starts_with("microsoft powerpoint")
        || name.starts_with("microsoft excel"))
        && verified("microsoft")
    {
        let docs = personal::documents(sys);
        for label in ["Custom Office Templates", "自定义 Office 模板"] {
            out.insert(format!("办公模板·{label}"), docs.join(label));
        }
        out.insert("办公模板·个人模板".into(), roaming.join(r"Microsoft\Templates"));
        true
    } else if verified("jetbrains") && ide_roots(roaming, out, &name, notes) {
        true
    } else if name.starts_with("krita") && (verified("krita") || verified("kde")) {
        for resource in [
            "brushes",
            "paintoppresets",
            "gradients",
            "palettes",
            "patterns",
            "workspaces",
            "templates",
            "bundles",
            "input",
            "shortcuts",
        ] {
            out.insert(format!("绘画资源·{resource}"), roaming.join("krita").join(resource));
        }
        for file in ["kritarc", "kritashortcutsrc"] {
            single(out, "Krita", local, file)
        }
        true
    } else if (name.starts_with("microsoft visual studio code") || name.starts_with("visual studio code"))
        && verified("microsoft")
        || (name == "cursor" || name.starts_with("cursor (")) && verified("anysphere")
    {
        let brand = if name.starts_with("cursor") {
            "Cursor"
        } else if name.contains("insiders") {
            "Code - Insiders"
        } else {
            "Code"
        };
        let user = roaming.join(brand).join("User");
        for f in ["settings.json", "keybindings.json", "locale.json"] {
            single(out, brand, &user, f)
        }
        out.insert(format!("编辑器片段·{brand}"), user.join("snippets"));
        // Named profiles need explicit re-association in a new editor.
        for profile in dirs(&user.join("profiles"), notes) {
            let root = user.join("profiles").join(&profile);
            for f in ["settings.json", "keybindings.json"] {
                single(out, &format!("独立配置·{profile}"), &root, f)
            }
        }
        true
    } else if (name == "google chrome" && verified("google"))
        || (name == "microsoft edge" && verified("microsoft"))
        || (name == "brave" && verified("brave"))
    {
        let vendor = if name.starts_with("google") {
            r"Google\Chrome"
        } else if name == "brave" {
            r"BraveSoftware\Brave-Browser"
        } else {
            r"Microsoft\Edge"
        };
        let data = local.join(vendor).join("User Data");
        for profile in dirs(&data, notes) {
            if profile == "Default"
                || profile.strip_prefix("Profile ").is_some_and(|s| s.parse::<u32>().is_ok())
            {
                single(out, &format!("浏览器书签·{profile}"), &data.join(&profile), "Bookmarks")
            }
        }
        true
    } else if name.starts_with("mozilla firefox") && verified("mozilla") {
        let data = roaming.join(r"Mozilla\Firefox\Profiles");
        for profile in dirs(&data, notes) {
            out.insert(format!("浏览器书签备份·{profile}"), data.join(&profile).join("bookmarkbackups"));
        }
        true
    } else if name.starts_with("obs studio") && verified("obs") {
        let data = roaming.join("obs-studio").join("basic");
        out.insert("直播场景·OBS".into(), data.join("scenes"));
        let profiles = data.join("profiles");
        for profile in dirs(&profiles, notes) {
            single(out, &format!("录制配置·{profile}"), &profiles.join(&profile), "basic.ini")
        }
        true
    } else if name.starts_with("notepad++") && (verified("don ho") || verified("notepad++")) {
        let root = roaming.join("Notepad++");
        for f in ["config.xml", "shortcuts.xml", "stylers.xml", "userDefineLang.xml"] {
            single(out, "Notepad++", &root, f)
        }
        out.insert("编辑器主题·Notepad++".into(), root.join("themes"));
        true
    } else if name == "steam" && verified("valve") && !a.location.is_empty() {
        let data = Path::new(&a.location).join("userdata");
        for account in dirs(&data, notes).into_iter().filter(|s| s.parse::<u64>().is_ok()) {
            let user = data.join(&account);
            for game in
                dirs(&user, notes).into_iter().filter(|s| s.parse::<u64>().is_ok() && s != "7" && s != "760")
            {
                let remote = user.join(&game).join("remote");
                if remote.is_dir() {
                    out.insert(format!("云存档副本·{account}·{game}"), remote);
                }
            }
        }
        true
    } else {
        // These games use stable save folders even when the installation name has a suffix.
        let stable = match name.as_str() {
            "elden ring" | "艾尔登法环" => Some("EldenRing"),
            "dark souls iii" | "dark souls™ iii" => Some("DarkSoulsIII"),
            "elden ring nightreign" => Some("EldenRingNightreign"),
            "sekiro™: shadows die twice" | "sekiro: shadows die twice" => Some("Sekiro"),
            _ => None,
        };
        if let Some(root) = stable {
            out.insert(format!("游戏存档·{root}"), roaming.join(root));
        }
        false
    }
}

pub fn separate(anchor: &str) -> bool {
    [
        "单文件·浏览器书签",
        "单文件·独立配置",
        "浏览器书签备份·",
        "云存档副本·",
        "开发环境·",
        "办公模板·",
        "绘画资源·bundles",
        "单文件·终端配置",
        "单文件·Notepad++·shortcuts.xml",
    ]
    .iter()
    .any(|prefix| anchor.starts_with(prefix))
}
pub fn target(root: &Path, f: &Row) -> Result<PathBuf> {
    if f.anchor.starts_with("单文件·") {
        ensure!(root.file_name().is_some_and(|n| n == std::ffi::OsStr::new(&f.relative)), "单文件名称不匹配");
        Ok(root.to_owned())
    } else {
        Ok(root.join(&f.relative))
    }
}
