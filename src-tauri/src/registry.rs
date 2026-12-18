//! Exact registry trees, including value types, empty keys and unnamed values.
//! Backup precedes mutation. A concurrent change rolls the transaction back.
use crate::platform::System;
use anyhow::{Context, Result, bail, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use winreg::{RegKey, RegValue, enums::*, transaction::Transaction};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct Value {
    pub kind: u32,
    pub bytes: String,
}
impl Value {
    pub fn from_raw(raw: RegValue) -> Self {
        Self { kind: raw.vtype as u32, bytes: STANDARD.encode(raw.bytes) }
    }
    pub fn raw(&self) -> Result<RegValue> {
        let vtype = match self.kind {
            0 => REG_NONE,
            1 => REG_SZ,
            2 => REG_EXPAND_SZ,
            3 => REG_BINARY,
            4 => REG_DWORD,
            5 => REG_DWORD_BIG_ENDIAN,
            7 => REG_MULTI_SZ,
            8 => REG_RESOURCE_LIST,
            9 => REG_FULL_RESOURCE_DESCRIPTOR,
            10 => REG_RESOURCE_REQUIREMENTS_LIST,
            11 => REG_QWORD,
            _ => bail!("不支持无法还原的注册表值或链接"),
        };
        Ok(RegValue { vtype, bytes: STANDARD.decode(&self.bytes)? })
    }
}
#[derive(Default, Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct Tree {
    pub values: BTreeMap<String, Value>,
    pub children: BTreeMap<String, Tree>,
}
impl Tree {
    pub fn count(&self) -> u64 {
        1 + self.values.len() as u64 + self.children.values().map(Tree::count).sum::<u64>()
    }
}
fn open(sys: &System, path: &str, tx: &Transaction) -> Result<RegKey> {
    let (base, sub) = sys.reg_parts(path)?;
    Ok(base.open_subkey_transacted_with_options_flags(
        sub,
        tx,
        REG_OPTION_OPEN_LINK,
        KEY_READ | KEY_WOW64_64KEY,
    )?)
}
fn read(
    sys: &System,
    path: &str,
    tx: &Transaction,
    depth: usize,
    items: &mut usize,
    bytes: &mut usize,
) -> Result<Tree> {
    ensure!(depth <= 32 && *items <= 10000, "注册表项过多，请手动核对");
    let k = open(sys, path, tx)?;
    let mut tree = Tree::default();
    *items += 1;
    for pair in k.enum_values() {
        let (name, value) = pair?;
        ensure!(value.vtype != REG_LINK && !name.eq_ignore_ascii_case("SymbolicLinkValue"), "跳过注册表链接");
        *items += 1;
        *bytes += value.bytes.len();
        ensure!(*items <= 10000 && *bytes <= 16 * 1024 * 1024, "注册表项过大，请手动核对");
        tree.values.insert(name, Value::from_raw(value));
    }
    for entry in k.enum_keys() {
        let sub = entry?;
        let child = read(sys, &format!(r"{}\{}", path, sub), tx, depth + 1, items, bytes)?;
        tree.children.insert(sub, child);
    }
    Ok(tree)
}
pub fn snapshot(sys: &System, path: &str) -> Result<Tree> {
    let tx = Transaction::new()?;
    let t = read(sys, path, &tx, 0, &mut 0, &mut 0)?;
    tx.rollback()?;
    Ok(t)
}
fn erase(sys: &System, path: &str, tx: &Transaction, tree: &Tree) -> Result<()> {
    for sub in tree.children.keys() {
        erase(sys, &format!(r"{}\{}", path, sub), tx, &tree.children[sub])?
    }
    let (base, sub) = sys.reg_parts(path)?;
    base.delete_subkey_transacted_with_flags(sub, tx, KEY_WOW64_64KEY)?;
    Ok(())
}
pub fn remove(sys: &System, path: &str, expected: &Tree) -> Result<()> {
    ensure!(path.split('\\').count() >= 3, "禁止修改注册表根项");
    let tx = Transaction::new()?;
    ensure!(read(sys, path, &tx, 0, &mut 0, &mut 0)? == *expected, "登记内容已变化，请重新预演");
    erase(sys, path, &tx, expected)?;
    tx.commit().context("未能提交注册表事务")
}
fn write(sys: &System, path: &str, tx: &Transaction, tree: &Tree) -> Result<()> {
    let (base, sub) = sys.reg_parts(path)?;
    let (k, disp) =
        base.create_subkey_transacted_with_flags(&sub, tx, KEY_WRITE | KEY_READ | KEY_WOW64_64KEY)?;
    ensure!(disp == REG_CREATED_NEW_KEY, "原位置已有注册表项，已保留现有内容");
    for (name, value) in &tree.values {
        k.set_raw_value(name, &value.raw()?)?
    }
    for (name, t) in &tree.children {
        write(sys, &format!(r"{}\{}", path, name), tx, t)?
    }
    Ok(())
}
pub fn restore(sys: &System, path: &str, tree: &Tree) -> Result<()> {
    let tx = Transaction::new()?;
    write(sys, path, &tx, tree)?;
    ensure!(read(sys, path, &tx, 0, &mut 0, &mut 0)? == *tree, "注册表还原校验失败，已撤销");
    tx.commit()?;
    Ok(())
}
// All entries in one explicitly accepted shell-menu operation change together.
// Existing keys may only be repointed if the entire original tree still matches.
pub fn menus(sys: &System, entries: &[(&str, Tree, Option<Tree>)], enable: bool) -> Result<()> {
    fn update(sys: &System, path: &str, tx: &Transaction, before: &Tree, after: &Tree) -> Result<()> {
        ensure!(
            before.values.keys().eq(after.values.keys()) && before.children.keys().eq(after.children.keys()),
            "菜单结构已变化"
        );
        let (base, sub) = sys.reg_parts(path)?;
        let k = base.open_subkey_transacted_with_flags(sub, tx, KEY_WRITE | KEY_READ | KEY_WOW64_64KEY)?;
        for (name, value) in &after.values {
            k.set_raw_value(name, &value.raw()?)?
        }
        for (id, child) in &after.children {
            update(sys, &format!(r"{path}\{id}"), tx, &before.children[id], child)?
        }
        Ok(())
    }
    let tx = Transaction::new()?;
    for (key, data, prior) in entries {
        ensure!(
            key.starts_with(r"HKCU\Software\Classes\") && key.contains(r"\shell\AppZero."),
            "无效菜单位置"
        );
        if let Some(before) = prior {
            ensure!(read(sys, key, &tx, 0, &mut 0, &mut 0)? == *before, "菜单已变化，停止更新");
            if !enable {
                erase(sys, key, &tx, before)?;
                continue;
            }
            if before != data {
                update(sys, key, &tx, before, data)?
            }
        } else if enable {
            write(sys, key, &tx, data)?
        } else {
            continue;
        }
        ensure!(read(sys, key, &tx, 0, &mut 0, &mut 0)? == *data, "菜单校验失败，已撤销");
    }
    tx.commit()?;
    Ok(())
}
pub fn edit_value(
    sys: &System,
    path: &str,
    name: &str,
    expected: Option<&Value>,
    updated: Option<&Value>,
) -> Result<()> {
    ensure!(!name.is_empty() && !name.contains('\0'), "无效的启动项名称");
    let tx = Transaction::new()?;
    let (base, sub) = sys.reg_parts(path)?;
    {
        let k = if expected.is_none() {
            base.create_subkey_transacted_with_flags(&sub, &tx, KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY)?.0
        } else {
            base.open_subkey_transacted_with_flags(&sub, &tx, KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY)?
        };
        let current = match k.get_raw_value(name) {
            Ok(raw) => Some(Value::from_raw(raw)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        ensure!(current.as_ref() == expected, "记录已改变或原位置有同名项目，请刷新后重试");
        if let Some(v) = updated { k.set_raw_value(name, &v.raw()?)? } else { k.delete_value(name)? }
    }
    tx.commit()?;
    Ok(())
}

/// A read-only view for a known uninstall key or an already reviewed
/// settings subtree. Do not send opaque values or arbitrary settings data to
/// the renderer. The complete raw bytes remain available to the vault only.
#[derive(Serialize)]
pub struct Field {
    key: String,
    name: String,
    kind: String,
    display: String,
    bytes: usize,
}
pub fn fields(tree: &Tree) -> Result<Vec<Field>> {
    fn visit(tree: &Tree, path: &str, out: &mut Vec<Field>) -> Result<()> {
        if !path.is_empty() && tree.values.is_empty() {
            out.push(Field {
                key: path.to_owned(),
                name: "（空项）".into(),
                kind: "KEY".into(),
                display: String::new(),
                bytes: 0,
            })
        }
        for (name, value) in &tree.values {
            let raw = value.raw()?;
            let data = &raw.bytes;
            let known = matches!(
                name.to_ascii_lowercase().as_str(),
                "displayname"
                    | "displayversion"
                    | "version"
                    | "publisher"
                    | "installdate"
                    | "installlocation"
                    | "displayicon"
                    | "uninstallstring"
                    | "quietuninstallstring"
                    | "installsource"
                    | "comments"
                    | "helplink"
                    | "urlinfoabout"
                    | "urlupdateinfo"
                    | "modifypath"
                    | "cachepath"
                    | "cachedir"
                    | "logpath"
                    | "configpath"
                    | "datapath"
                    | "language"
                    | "locale"
            );
            let display = if known && matches!(raw.vtype, REG_SZ | REG_EXPAND_SZ) && data.len() <= 8192 {
                let u = data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|i| u16::from_le_bytes([i[0], i[1]]))
                    .collect::<Vec<_>>();
                String::from_utf16_lossy(&u).trim_end_matches('\0').to_string()
            } else if raw.vtype == REG_DWORD && data.len() == 4 {
                u32::from_le_bytes(data.as_slice().try_into()?).to_string()
            } else if raw.vtype == REG_QWORD && data.len() == 8 {
                u64::from_le_bytes(data.as_slice().try_into()?).to_string()
            } else {
                String::new()
            };
            out.push(Field {
                key: path.to_owned(),
                name: if name.is_empty() { "（默认）".into() } else { name.clone() },
                kind: format!("{:?}", raw.vtype),
                display,
                bytes: data.len(),
            });
        }
        for (child, sub) in &tree.children {
            visit(sub, &if path.is_empty() { child.clone() } else { format!(r"{path}\{child}") }, out)?;
        }
        Ok(())
    }
    let mut result = vec![];
    visit(tree, "", &mut result)?;
    Ok(result)
}
