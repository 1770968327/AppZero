//! Write-ahead vault. Nothing is purged during quarantine. A move never
//! crosses a volume, and a restore never silently replaces existing data.
use crate::{
    db::Db,
    platform::*,
    registry::{self, Tree, Value},
    task::Job,
    tree,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub batch: String,
    pub app: String,
    pub kind: String,
    pub source: String,
    pub time: i64,
    pub bytes: u64,
    pub files: u64,
    pub action: String,
    pub status: String,
    pub storage: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Backup {
    pub info: Summary,
    pub hash: String,
    pub tree: Option<Tree>,
    pub value: Option<Value>,
    pub value_name: String,
    pub command: String,
}
pub struct Change<'a> {
    pub batch: &'a str,
    pub app: &'a str,
    pub kind: &'a str,
    pub source: &'a str,
    pub action: &'a str,
}
impl Change<'_> {
    fn new_record(&self) -> Backup {
        Backup {
            info: Summary {
                id: uid(),
                batch: self.batch.into(),
                app: self.app.into(),
                kind: self.kind.into(),
                source: self.source.into(),
                time: now(),
                bytes: 0,
                files: 0,
                action: self.action.into(),
                status: "pending".into(),
                storage: String::new(),
            },
            hash: String::new(),
            tree: None,
            value: None,
            value_name: String::new(),
            command: String::new(),
        }
    }
}
pub struct Vault<'a> {
    pub sys: &'a System,
    pub db: &'a Db,
}

impl Vault<'_> {
    fn folder(&self, r: &Backup) -> Result<PathBuf> {
        let id = &r.info.id;
        ensure!(id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit()), "恢复记录编号损坏");
        let src = Path::new(&r.info.source);
        if r.tree.is_some() || r.value.is_some() || r.info.action == "copy" || one_drive(src, &self.sys.data)
        {
            Ok(self.sys.data.join("Vault").join(id))
        } else {
            let parent = src.parent().context("没有隔离目录")?;
            ensure!(local_path(src), "原始位置无效");
            Ok(parent.join(".AppZero-Vault").join(id))
        }
    }
    fn begin(&self, r: &mut Backup) -> Result<PathBuf> {
        let dir = self.folder(r)?;
        plain(&dir)?;
        fs::create_dir_all(dir.parent().unwrap())?;
        fs::create_dir(&dir)?;
        let src = Path::new(&r.info.source);
        if r.tree.is_none() && r.value.is_none() {
            ensure!(!within(&dir, src), "隔离区包含在目标目录中")
        }
        r.info.storage = text(&dir);
        let sealed = crypt(&serde_json::to_vec(r)?, true)?;
        let mut f = fs::File::create_new(dir.join("recovery.az"))?;
        f.write_all(&sealed)?;
        f.sync_all()?;
        ensure!(
            crypt(&fs::read(dir.join("recovery.az"))?, false)? == serde_json::to_vec(r)?,
            "备份记录校验失败"
        );
        self.db.save("vault", &r.info.id, r)?;
        Ok(dir.join("content"))
    }
    fn finish(&self, mut r: Backup) -> Result<Summary> {
        r.info.status = "ready".into();
        self.db.save("vault", &r.info.id, &r)?;
        let desc = match r.info.action.as_str() {
            "copy" => "已备份",
            "disable" => "已禁用启动项",
            _ => "已隔离",
        };
        let _ = self.db.log("vault", &format!("{} · {}", desc, r.info.app), &r.info.source, &r.info.id, "ok");
        Ok(r.info)
    }
    fn abort(&self, r: &Backup) {
        // A failed move or a rolled-back registry transaction leaves the source
        // untouched. Only discard the metadata when there is no payload to keep.
        if let Ok(dir) = self.folder(r)
            && !dir.join("content").try_exists().unwrap_or(true)
        {
            let _ = self.db.erase("vault", &r.info.id);
            let _ = fs::remove_file(dir.join("recovery.az"));
            let _ = fs::remove_dir(dir);
        }
    }
    pub fn file(&self, change: Change<'_>, expected: &str, job: &Job) -> Result<Summary> {
        self.file_with_command(change, expected, job, "")
    }
    pub fn file_with_command(
        &self,
        change: Change<'_>,
        expected: &str,
        job: &Job,
        command: &str,
    ) -> Result<Summary> {
        let src = Path::new(change.source);
        let copy = change.action == "copy";
        ensure!(copy || change.action == "isolate" || change.action == "disable", "无效操作");
        ensure!(
            !self.sys.guarded(src)
                || change.kind == "link" && self.sys.safe_shortcut_path(src) && src.is_file(),
            "此目录受保护，隔离已取消"
        );
        let st = tree::inspect(src, job)?;
        ensure!(!st.incomplete && st.fingerprint == expected, "文件发生变化或无法完全读取，请重新预演");
        ensure!(!st.uncopyable && (copy || st.protected.is_empty()), "{}", st.protected);
        let mut r = change.new_record();
        r.info.bytes = st.used;
        r.info.files = st.files;
        r.command = command.to_owned();
        r.hash = tree::contents(src, None, job)?;
        let to = self.begin(&mut r)?;
        let outcome = (|| -> Result<()> {
            job.check()?;
            if copy {
                tree::copy_verified(src, &to, &r.hash, job, None)?;
            } else {
                ensure!(tree::inspect(src, job)?.fingerprint == expected, "隔离前文件发生变化");
                move_new(src, &to)?;
            }
            Ok(())
        })();
        if let Err(e) = outcome {
            self.abort(&r);
            return Err(e);
        }
        self.finish(r)
    }
    pub fn registry(&self, change: Change<'_>, expected: &str) -> Result<Summary> {
        let path = change.source;
        let data = registry::snapshot(self.sys, path)?;
        let mut rec = change.new_record();
        rec.hash = digest(serde_json::to_vec(&data)?);
        ensure!(rec.hash == expected, "登记或配置已改变，请重新扫描");
        rec.info.files = data.count();
        rec.tree = Some(data);
        self.begin(&mut rec)?;
        if change.action != "copy"
            && let Err(e) = registry::remove(self.sys, path, rec.tree.as_ref().unwrap())
        {
            self.abort(&rec);
            return Err(e);
        }
        self.finish(rec)
    }
    pub fn startup(&self, change: Change<'_>, name: &str, command: &str, v: Value) -> Result<Summary> {
        let mut r = change.new_record();
        r.value = Some(v);
        r.value_name = name.into();
        r.command = command.into();
        r.info.files = 1;
        self.begin(&mut r)?;
        if let Err(e) = registry::edit_value(self.sys, change.source, name, r.value.as_ref(), None) {
            self.abort(&r);
            return Err(e);
        }
        self.finish(r)
    }
    pub fn records(&self) -> Result<Vec<Backup>> {
        self.db.all("vault", i32::MAX as usize)
    }
    fn read_manifest(&self, dir: &Path) -> Result<Backup> {
        let file = dir.join("recovery.az");
        plain(&file)?;
        ensure!(fs::metadata(&file).context("备份介质不可用")?.len() <= 32 * 1024 * 1024, "备份记录过大");
        let record: Backup = serde_json::from_slice(&crypt(&fs::read(file)?, false)?)?;
        ensure!(
            dir == self.folder(&record)? && dir == Path::new(&record.info.storage),
            "清单与所在的备份目录不匹配"
        );
        ensure!(matches!(record.info.action.as_str(), "copy" | "isolate" | "disable"), "未知的备份类型");
        ensure!(!(record.tree.is_some() && record.value.is_some()), "不能同时包含启动值与注册表树");
        if record.value.is_some() {
            ensure!(
                crate::startup::valid_source(&record.info.source) && record.info.kind == "startup",
                "不是有效的启动项备份"
            )
        }
        if record.tree.is_some() {
            let s = &record.info.source;
            ensure!(
                (s.starts_with(r"HKCU\SOFTWARE\") || s.starts_with(r"HKLM\SOFTWARE\"))
                    && !s.contains(['\0', '/'])
                    && !s.ends_with('\\')
                    && s.split('\\').all(|v| !v.is_empty() && v != "." && v != ".."),
                "不是软件注册表分支"
            );
        }
        Ok(record)
    }
    /// Revive only missing or unreadable index entries. Foreign media, moved
    /// payloads and mismatched encrypted manifests are ignored.
    pub fn rebuild(&self, extra: &str, job: &Job) -> Result<(usize, usize, usize)> {
        let folder = if extra.is_empty() {
            self.sys.data.join("Vault")
        } else {
            let dir = Path::new(extra);
            plain(dir)?;
            ensure!(
                dir.file_name().is_some_and(|v| v.eq_ignore_ascii_case(".AppZero-Vault")),
                "请选择净空创建的 .AppZero-Vault 文件夹"
            );
            ensure!(!self.sys.is_lab() || within(dir, self.sys.home.parent().unwrap()), "测试范围外的文件夹");
            dir.to_owned()
        };
        plain(&folder)?;
        if !folder.try_exists()? {
            return Ok((0, 0, 0));
        }
        let mut restored = 0;
        let mut existing = 0;
        let mut bad = 0;
        for entry in fs::read_dir(&folder)? {
            job.check()?;
            let dir = entry?.path();
            let Some(id) = dir.file_name().and_then(|s| s.to_str()) else { continue };
            if id.len() != 32 || !id.chars().all(|v| v.is_ascii_hexdigit()) {
                continue;
            }
            job.report("查找本机可用备份", text(&dir), (existing + restored + bad) as u64, 0);
            if self.get(id).is_ok() {
                existing += 1;
                continue;
            }
            let result = (|| -> Result<()> {
                let mut r = self.read_manifest(&dir)?;
                ensure!(r.info.id == id, "目录编号不匹配");
                self.verify(&r, job)?;
                r.info.status = "ready".into();
                self.db.save("vault", id, &r)?;
                Ok(())
            })();
            match result {
                Ok(()) => restored += 1,
                Err(_) => {
                    job.check()?;
                    bad += 1
                }
            }
        }
        self.db.log(
            "vault",
            "已检查恢复索引",
            &format!("重建 {restored} 条 · 已有 {existing} 条 · 跳过 {bad} 条"),
            "",
            if bad > 0 { "warn" } else { "ok" },
        )?;
        Ok((restored, existing, bad))
    }
    pub fn get(&self, id: &str) -> Result<Backup> {
        let r: Backup = self.db.get("vault", id)?.context("找不到恢复记录，请刷新")?;
        ensure!(r.info.id == id, "恢复记录不匹配");
        let dir = self.folder(&r)?;
        ensure!(dir == Path::new(&r.info.storage), "恢复目录不匹配");
        plain(&dir)?;
        let check = self.read_manifest(&dir)?;
        ensure!(
            check.info.id == id
                && check.info.source == r.info.source
                && check.hash == r.hash
                && check.tree == r.tree
                && check.value == r.value
                && check.info.kind == r.info.kind
                && check.info.batch == r.info.batch
                && check.info.app == r.info.app
                && check.command == r.command
                && check.value_name == r.value_name
                && (check.info.action == r.info.action
                    || check.info.action == "disable" && r.info.action == "isolate"),
            "恢复清单校验失败"
        );
        Ok(r)
    }
    pub fn verify(&self, r: &Backup, job: &Job) -> Result<()> {
        if let Some(t) = &r.tree {
            ensure!(digest(serde_json::to_vec(t)?) == r.hash, "注册表备份不完整")
        } else if r.value.is_none() {
            let path = self.folder(r)?.join("content");
            ensure!(tree::contents(&path, None, job)? == r.hash, "备份被改变，校验未通过")
        }
        Ok(())
    }
    pub fn restore(&self, id: &str, alternate: bool, job: &Job) -> Result<String> {
        let r = self.get(id)?;
        let dir = self.folder(&r)?;
        self.verify(&r, job)?;
        let mut original = r.info.source.clone();
        if let Some(tree) = &r.tree {
            ensure!(!alternate, "注册表只能还原到原址");
            registry::restore(self.sys, &original, tree)?
        } else if let Some(value) = &r.value {
            ensure!(!alternate, "启动项只能还原到原址");
            registry::edit_value(self.sys, &original, &r.value_name, None, Some(value))?;
        } else {
            if alternate {
                let source = Path::new(&original);
                original = if r.info.kind == "link" {
                    let name = source.file_stem().context("快捷方式名称不可用")?.to_string_lossy();
                    text(source.with_file_name(format!("{}.净空恢复-{}.lnk", name, &id[..6])))
                } else {
                    format!("{}.净空恢复-{}", original, &id[..6])
                };
            }
            let target = Path::new(&original);
            ensure!(
                !self.sys.guarded(target) || r.info.kind == "link" && self.sys.safe_shortcut_path(target),
                "目标路径受保护"
            );
            plain(target)?;
            ensure!(!target.try_exists()?, "原位置已存在同名内容，已保留。可选择还原为副本");
            let parent = target.parent().context("目标没有上级目录")?;
            fs::create_dir_all(parent)?;
            let payload = dir.join("content");
            if r.info.action == "copy" {
                let temp = parent.join(format!(".az-restore-{}", uid()));
                tree::copy_verified(&payload, &temp, &r.hash, job, Some(target))?;
            } else {
                move_new(&payload, target)?
            }
        }
        if r.info.action != "copy" {
            self.db.erase("vault", id)?;
            Self::release(&dir);
        }
        let _ = self.db.log("restore", &format!("已还原 · {}", r.info.app), &original, id, "ok");
        Ok(original)
    }
    pub fn forget_disabled(&self, id: &str) -> Result<()> {
        let mut r = self.get(id)?;
        ensure!(r.info.action == "disable", "该记录不是禁用项");
        r.info.action = "isolate".into();
        self.db.save("vault", id, &r)?;
        Ok(())
    }
    fn release(dir: &Path) {
        let _ = fs::remove_file(dir.join("recovery.az"));
        let _ = fs::remove_dir(dir);
        if let Some(parent) = dir.parent()
            && parent.ends_with(".AppZero-Vault")
        {
            let _ = fs::remove_dir(parent);
        }
    }
    pub fn purge(&self, id: &str, job: &Job) -> Result<u64> {
        let r = self.get(id)?;
        let dir = self.folder(&r)?;
        ensure!(r.info.action != "disable", "请先从启动项管理中移除这条记录");
        self.verify(&r, job)?;
        if r.tree.is_none() && r.value.is_none() {
            let payload = dir.join("content");
            plain(&payload)?;
            ensure!(
                payload.parent() == Some(dir.as_path()) && dir.file_name().unwrap() == id,
                "禁止删除隔离区外的文件"
            );
            if payload.is_file() { fs::remove_file(payload)? } else { fs::remove_dir_all(payload)? }
        }
        self.db.erase("vault", id)?;
        Self::release(&dir);
        let _ = self.db.log("purge", &format!("永久清除 · {}", r.info.app), &r.info.source, id, "warn");
        Ok(r.info.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::Fixture;
    #[test]
    fn quarantine_backup_restore_and_purge() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let job = Job::default();
        let db = Db::open(sys)?;
        let v = Vault { sys, db: &db };
        let p = f.root.join("Cache");
        fs::create_dir(&p)?;
        fs::write(p.join("tmp"), b"original")?;
        let source = text(&p);
        let change = |action| Change { batch: "test", app: "Test", kind: "cache", source: &source, action };
        let item = v.file(change("isolate"), &tree::inspect(&p, &job)?.fingerprint, &job)?;
        assert!(!p.exists());
        fs::create_dir(&p)?;
        assert!(v.restore(&item.id, false, &job).is_err());
        fs::remove_dir(&p)?;
        v.restore(&item.id, false, &job)?;
        assert_eq!(fs::read(p.join("tmp"))?, b"original");
        let item = v.file(change("copy"), &tree::inspect(&p, &job)?.fingerprint, &job)?;
        fs::write(p.join("tmp"), b"new")?;
        let copy = v.restore(&item.id, true, &job)?;
        assert_eq!(fs::read(PathBuf::from(copy).join("tmp"))?, b"original");
        v.purge(&item.id, &job)?;
        assert!(v.records()?.is_empty());
        assert_eq!(fs::read(p.join("tmp"))?, b"new");
        Ok(())
    }
    #[test]
    fn recover_missing_index_and_reject_changed_media() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let v = Vault { sys, db: &db };
        let j = Job::default();
        let p = f.root.join("original.txt");
        fs::write(&p, b"content")?;
        let r = v.file(
            Change { batch: "test", app: "Test", kind: "data", source: &text(&p), action: "isolate" },
            &tree::inspect(&p, &j)?.fingerprint,
            &j,
        )?;
        db.erase("vault", &r.id)?;
        assert!(v.get(&r.id).is_err());
        assert_eq!(v.rebuild("", &j)?, (1, 0, 0));
        assert_eq!(v.rebuild("", &j)?, (0, 1, 0));
        let content = Path::new(&r.storage).join("content");
        fs::write(&content, b"tampered")?;
        assert!(v.restore(&r.id, false, &j).is_err());
        assert!(v.purge(&r.id, &j).is_err());
        assert!(!p.exists());
        db.erase("vault", &r.id)?;
        assert_eq!(v.rebuild("", &j)?, (0, 0, 1));
        fs::write(content, b"content")?;
        assert_eq!(v.rebuild("", &j)?, (1, 0, 0));
        v.restore(&r.id, false, &j)?;
        assert_eq!(fs::read(&p)?, b"content");
        Ok(())
    }
    #[test]
    fn changed_record_blocked() -> Result<()> {
        let f = Fixture::new()?;
        let sys = &f.sys;
        let db = Db::open(sys)?;
        let v = Vault { sys, db: &db };
        let j = Job::default();
        let p = f.root.join("log.txt");
        fs::write(&p, b"before")?;
        let fingerprint = tree::inspect(&p, &j)?.fingerprint;
        fs::write(&p, b"after change")?;
        assert!(
            v.file(
                Change { batch: "sample", app: "Test", kind: "cache", source: &text(&p), action: "isolate" },
                &fingerprint,
                &j
            )
            .is_err()
        );
        assert!(p.is_file());
        Ok(())
    }
}
