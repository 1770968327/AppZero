//! Local, user-bound catalogue journal. No network or background service.
use crate::{inventory::App, platform::*};
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    sync::{Mutex, MutexGuard},
};

#[derive(Clone)]
pub struct Db(std::sync::Arc<Mutex<Connection>>);

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Event {
    pub id: String,
    pub time: i64,
    pub kind: String,
    pub title: String,
    pub detail: String,
    pub target: String,
    pub level: String,
}

fn encode<T: Serialize>(item: &T) -> Result<Vec<u8>> {
    crypt(&serde_json::to_vec(item)?, true)
}
fn decode<T: DeserializeOwned>(item: &[u8]) -> Result<T> {
    Ok(serde_json::from_slice(&crypt(item, false)?)?)
}

impl Db {
    pub fn open(sys: &System) -> Result<Self> {
        plain(&sys.data)?;
        fs::create_dir_all(&sys.data)?;
        let db_path = sys.data.join("appzero.sqlite3");
        plain(&db_path)?;
        let c = Connection::open(&db_path)?;
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL; PRAGMA trusted_schema=OFF;
   CREATE TABLE IF NOT EXISTS entry (bucket TEXT NOT NULL, id TEXT NOT NULL, ts INTEGER NOT NULL, data BLOB NOT NULL, PRIMARY KEY (bucket,id));
   CREATE INDEX IF NOT EXISTS entry_recent ON entry(bucket,ts DESC);")?;
        Ok(Self(std::sync::Arc::new(Mutex::new(c))))
    }
    fn conn(&self) -> Result<MutexGuard<'_, Connection>> {
        self.0.lock().map_err(|_| anyhow::anyhow!("数据库繁忙，请重启后重试"))
    }
    fn insert<T: Serialize>(conn: &Connection, bucket: &str, id: &str, record: &T) -> Result<()> {
        conn.execute(
            "INSERT OR REPLACE INTO entry VALUES (?1,?2,?3,?4)",
            params![bucket, id, now(), encode(record)?],
        )?;
        Ok(())
    }
    pub fn save<T: Serialize>(&self, bucket: &str, id: &str, record: &T) -> Result<()> {
        Self::insert(&*self.conn()?, bucket, id, record)
    }
    // Complete a durable in-flight entry and clear its recovery flag together.
    pub fn finish_record<T: Serialize>(
        &self,
        active: &str,
        history: &str,
        id: &str,
        record: &T,
    ) -> Result<()> {
        let mut conn = self.conn()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        Self::insert(&tx, history, id, record)?;
        tx.execute("DELETE FROM entry WHERE bucket=?1 AND id=?2", params![active, id])?;
        tx.commit()?;
        Ok(())
    }
    pub fn erase(&self, bucket: &str, id: &str) -> Result<()> {
        self.conn()?.execute("DELETE FROM entry WHERE bucket=?1 AND id=?2", params![bucket, id])?;
        Ok(())
    }
    pub fn refresh_art(&self) -> Result<()> {
        self.conn()?.execute("DELETE FROM entry WHERE bucket='game-cache' AND id GLOB 'local-*'", [])?;
        Ok(())
    }
    // Disposable artwork is kept apart from user-selected, permanent covers.
    pub fn cache_art<T: Serialize>(&self, id: &str, item: &T) -> Result<()> {
        let conn = self.conn()?;
        Self::insert(&conn, "game-cache", id, item)?;
        conn.execute(
            "DELETE FROM entry WHERE rowid IN (
            SELECT rowid FROM (SELECT rowid, SUM(length(data)) OVER (ORDER BY ts DESC,rowid DESC) AS used,
            ROW_NUMBER() OVER (ORDER BY ts DESC,rowid DESC) AS n FROM entry WHERE bucket='game-cache')
            WHERE used > 201326592 OR n > 2048)",
            [],
        )?;
        Ok(())
    }
    fn bytes(c: &Connection, bucket: &str, id: &str) -> Result<Option<Vec<u8>>> {
        let mut query = c.prepare_cached("SELECT data FROM entry WHERE bucket=?1 AND id=?2")?;
        Ok(query.query_row(params![bucket, id], |r| r.get(0)).optional()?)
    }
    fn read<T: DeserializeOwned>(c: &Connection, bucket: &str, id: &str) -> Result<Option<T>> {
        Self::bytes(c, bucket, id)?.as_deref().map(decode).transpose()
    }
    pub fn get<T: DeserializeOwned>(&self, bucket: &str, id: &str) -> Result<Option<T>> {
        // Release the connection before decoding large covers and snapshots.
        // Transactional reads above keep their original lock until commit.
        let raw = Self::bytes(&*self.conn()?, bucket, id)?;
        raw.as_deref().map(decode).transpose()
    }
    pub fn take<T: DeserializeOwned>(&self, bucket: &str, id: &str) -> Result<Option<T>> {
        let mut conn = self.conn()?;
        let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let item = Self::read(&tx, bucket, id)?;
        tx.execute("DELETE FROM entry WHERE bucket=?1 AND id=?2", params![bucket, id])?;
        tx.commit()?;
        Ok(item)
    }
    pub fn all<T: DeserializeOwned>(&self, bucket: &str, limit: usize) -> Result<Vec<T>> {
        let c = self.conn()?;
        let mut s =
            c.prepare("SELECT data FROM entry WHERE bucket=?1 ORDER BY ts DESC,rowid DESC LIMIT ?2")?;
        let rows = s.query_map(params![bucket, limit as i64], |r| r.get::<_, Vec<u8>>(0))?;
        let mut items = vec![];
        for row in rows {
            items.push(decode(&row?).context("本机历史记录无法解密，请检查当前 Windows 用户")?);
        }
        Ok(items)
    }
    pub fn log(&self, kind: &str, title: &str, detail: &str, target: &str, level: &str) -> Result<()> {
        let e = Event {
            id: uid(),
            time: now(),
            kind: kind.into(),
            title: title.into(),
            detail: detail.into(),
            target: target.into(),
            level: level.into(),
        };
        self.save("events", &e.id, &e)
    }
    pub fn save_trace(
        &self,
        trace: &crate::monitor::Trace,
        link: bool,
        completed: Option<&str>,
    ) -> Result<()> {
        let mut c = self.conn()?;
        let tx = c.transaction()?;
        Self::insert(&tx, "traces", &trace.id, trace)?;
        Self::insert(&tx, "trace_headers", &trace.id, &trace.brief(0))?;
        if let Some(id) = completed {
            tx.execute("DELETE FROM entry WHERE bucket='trace_draft' AND id=?1", [id])?;
        }
        if link {
            for a in &trace.apps {
                if trace.trial && a.id != trace.primary {
                    continue;
                }
                Self::insert(&tx, "traced", &digest(a.stable()), &trace.id)?
            }
        }
        tx.commit()?;
        Ok(())
    }
    pub fn erase_trace(&self, id: &str) -> Result<()> {
        let mut c = self.conn()?;
        let tx = c.transaction()?;
        let trace = Self::read::<crate::monitor::Trace>(&tx, "traces", id)?.context("记录已不存在")?;
        ensure!(trace.id == id && trace.end > 0, "仅可移除已结束的记录");
        for a in trace.apps {
            let fingerprint = digest(a.stable());
            for bucket in ["traced", "removed_trace"] {
                if Self::read::<String>(&tx, bucket, &fingerprint)?.as_deref() == Some(id) {
                    tx.execute("DELETE FROM entry WHERE bucket=?1 AND id=?2", params![bucket, fingerprint])?;
                }
            }
        }
        tx.execute(
            "DELETE FROM entry WHERE bucket IN ('traces','trace_headers','trace_draft') AND id=?1",
            [id],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn sync(&self, kind: &str, apps: &mut [App]) -> Result<()> {
        let mut c = self.conn()?;
        let tx = c.transaction()?;
        let previous: Option<Vec<App>> = Self::read(&tx, "snapshot", kind)?;
        let mut recent: HashMap<String, (String, i64)> = Self::read(&tx, "recent", kind)?.unwrap_or_default();
        let timestamp = now();
        recent.retain(|_, (_, when)| timestamp - *when < 90 * 24 * 3600 * 1000);
        let current: BTreeMap<String, &App> = apps.iter().map(|a| (a.stable(), a)).collect();
        let prev_scan: Option<(i64, HashMap<String, String>)> = Self::read(&tx, "trail_volumes", kind)?;
        let mut volumes = HashMap::<String, String>::new();
        for a in current.values() {
            if let Some(letter) = a.location.get(..2).filter(|s| s.ends_with(':')) {
                volumes
                    .entry(letter.to_ascii_lowercase())
                    .or_insert_with(|| crate::trail::volume(&a.location));
            }
        }
        Self::insert(&tx, "trail_volumes", kind, &(now(), volumes))?;
        if let Some(old) = previous {
            ensure!(!current.is_empty() || old.len() < 5, "扫描结果为空，未替换原有快照");
            let old: BTreeMap<String, App> = old.into_iter().map(|a| (a.stable(), a)).collect();
            let record = |tag: &str, title: &str, a: &App, desc: &str| -> Result<()> {
                let e = Event {
                    id: uid(),
                    time: now(),
                    kind: tag.into(),
                    title: format!("{} · {}", title, a.name),
                    detail: format!("清单比较 · {}", desc),
                    target: a.id.clone(),
                    level: "info".into(),
                };
                Self::insert(&tx, "events", &e.id, &e)
            };
            for (id, a) in &current {
                match old.get(id) {
                    None => {
                        record("install", "新发现", a, &a.version)?;
                        recent.insert(id.clone(), ("新增".into(), now()));
                        tx.execute("DELETE FROM entry WHERE bucket='missing' AND id=?1", [&digest(id)])?;
                    }
                    Some(b) if a.version != b.version || a.location != b.location => {
                        let desc = if a.version != b.version {
                            format!("{} → {}", b.version, a.version)
                        } else {
                            "安装位置改变".into()
                        };
                        record("update", "有变化", a, &desc)?;
                        recent.insert(id.clone(), ("更新".into(), now()));
                    }
                    _ => {}
                }
            }
            for (id, a) in old {
                if !current.contains_key(&id) {
                    record("removed", "登记消失", &a, &a.location)?;
                    // A future installation may reuse this registration. Its previous journal stays in history.
                    let link = digest(&id);
                    if let Some(trace) = Self::read::<String>(&tx, "traced", &link)? {
                        Self::insert(&tx, "removed_trace", &link, &trace)?;
                    } else {
                        tx.execute("DELETE FROM entry WHERE bucket='removed_trace' AND id=?1", [&link])?;
                    }
                    tx.execute("DELETE FROM entry WHERE bucket='traced' AND id=?1", [&link])?;
                    let mut seen = crate::trail::Seen::new(&a, "上次清单中仍存在");
                    if let Some((time, prior)) = &prev_scan {
                        seen.time = *time;
                        if let Some(root) =
                            a.location.get(..2).and_then(|s| prior.get(&s.to_ascii_lowercase()))
                        {
                            seen.volume = root.clone()
                        }
                    } else {
                        seen.time = 0
                    }
                    Self::insert(&tx, "trail_old", &digest(&a.id), &seen)?;
                    Self::insert(&tx, "missing", &digest(id), &a)?;
                }
            }
        } else {
            let e = Event {
                id: uid(),
                time: now(),
                kind: "baseline".into(),
                title: format!("{}清单已建立", if kind == "store" { "商店应用" } else { "桌面程序" }),
                detail: format!("读取 {} 条，后续刷新将记录变化", apps.len()),
                target: String::new(),
                level: "info".into(),
            };
            Self::insert(&tx, "events", &e.id, &e)?;
        }
        Self::insert(&tx, "snapshot", kind, &apps)?;
        Self::insert(&tx, "recent", kind, &recent)?;
        let has_traces: bool =
            tx.query_row("SELECT EXISTS(SELECT 1 FROM entry WHERE bucket='traced')", [], |r| r.get(0))?;
        for a in apps {
            let stable = a.stable();
            if let Some((tag, ts)) = recent.get(&stable) {
                a.changed = tag.clone();
                a.changed_at = *ts
            }
            a.traced = has_traces && Self::read::<String>(&tx, "traced", &digest(stable))?.is_some();
        }
        tx.commit()?;
        Ok(())
    }
}
