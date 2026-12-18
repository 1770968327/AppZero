//! The portable container is a binary age message. Its inner contents are
//! length-framed data, never extraction instructions or absolute destinations.
use super::*;
use age::{Decryptor, Encryptor, scrypt};
use sha2::{Digest, Sha256};
use std::{
    io::{Cursor, Seek},
    os::windows::fs::OpenOptionsExt,
};
const MAGIC: &[u8; 8] = b"AZBNDL01";
const LOCAL: &[u8; 8] = b"AZLOCAL1";
const MAX_META: usize = 64 * 1024 * 1024;
const COST: u8 = if cfg!(test) { 11 } else { 17 };
pub struct Temp {
    path: PathBuf,
    id: String,
    done: bool,
}
impl Temp {
    pub fn create(dir: &Path) -> Result<(Self, fs::File)> {
        let path = dir.join(format!(".appzero-{}.aztmp", uid()));
        plain(&path)?;
        let file = fs::File::create_new(&path)?;
        let id = identity(&path)?.0;
        Ok((Self { path, id, done: false }, file))
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn publish(mut self, target: &Path) -> Result<()> {
        ensure!(identity(&self.path)?.0 == self.id, "暂存副本已变化");
        move_new(&self.path, target)?;
        self.done = true;
        Ok(())
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        if !self.done && plain(&self.path).is_ok() && identity(&self.path).is_ok_and(|i| i.0 == self.id) {
            let _ = fs::remove_file(&self.path);
        }
    }
}
pub fn access(p: &Path) -> Result<fs::File> {
    plain(p)?;
    fs::OpenOptions::new().read(true).share_mode(1).open(p).context("无法只读锁定文件，请退出占用软件")
}
fn block(w: &mut impl Write, bytes: &[u8]) -> Result<()> {
    let len = u32::try_from(bytes.len())?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(bytes)?;
    Ok(())
}
fn take(r: &mut impl Read, limit: usize) -> Result<Vec<u8>> {
    let mut n = [0; 4];
    r.read_exact(&mut n)?;
    let n = u32::from_le_bytes(n) as usize;
    ensure!(n > 0 && n <= limit, "清单长度无效");
    let mut bytes = vec![0; n];
    r.read_exact(&mut bytes)?;
    Ok(bytes)
}
pub fn copy(r: &mut impl Read, w: &mut impl Write, len: u64, job: &Job) -> Result<String> {
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; (len.min(256 * 1024)) as usize];
    let mut remain = len;
    while remain > 0 {
        job.check()?;
        let max = (buf.len() as u64).min(remain) as usize;
        let n = r.read(&mut buf[..max])?;
        ensure!(n > 0, "文件长度不足，源已改变或迁移包不完整");
        hash.update(&buf[..n]);
        w.write_all(&buf[..n])?;
        remain -= n as u64;
    }
    Ok(format!("{:x}", hash.finalize()))
}
pub fn hash(p: &Path, job: &Job) -> Result<String> {
    let mut reader = access(p)?;
    let n = reader.metadata()?.len();
    copy(&mut reader, &mut std::io::sink(), n, job)
}
fn write_source(sys: &System, f: &Row, w: &mut impl Write, job: &Job) -> Result<String> {
    if f.registry() {
        let raw = catalog::registry_bytes(sys, &f.source)?;
        ensure!(f.identity == digest(&raw) && f.size == raw.len() as u64, "登记已发生变化");
        return copy(&mut Cursor::new(raw), w, f.size, job);
    }
    let path = Path::new(&f.source);
    catalog::permitted(sys, path)?;
    let mut reader = access(path)?;
    let (id, size, time) = catalog::stamp(path)?;
    ensure!(f.identity == id && f.size == size && f.stamp == time, "源已变化，请重新扫描");
    let hash = copy(&mut reader, w, size, job)?;
    ensure!(catalog::stamp(path)? == (id, size, time), "源在备份过程中发生变化");
    Ok(hash)
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
}
pub(super) fn validate(pack: &Bundle) -> Result<()> {
    ensure!(pack.version == 1 && hex(&pack.id, 32), "迁移包版本不支持");
    ensure!(
        !pack.apps.is_empty() && pack.apps.len() <= 4300 && pack.files.len() <= catalog::LIMIT,
        "清单项目数量异常"
    );
    let mut seen = HashSet::new();
    let mut count = pack.files.len();
    for a in &pack.apps {
        count = count.saturating_add(a.omitted).saturating_add(a.failures.len());
        ensure!(
            count <= catalog::LIMIT && a.failures.iter().all(|n| n.len() <= 8192),
            "清单统计不完整或超出范围"
        );
        ensure!(
            hex(&a.id, 32)
                && seen.insert(a.id.as_str())
                && matches!(a.kind.as_str(), "desktop" | "store" | "portable" | "manual")
                && a.name.len() <= 2048
                && !a.name.is_empty(),
            "软件清单损坏"
        )
    }
    let mut paths = HashSet::new();
    let mut ids = HashSet::new();
    let mut bytes = 0u64;
    for f in &pack.files {
        ensure!(
            hex(&f.id, 32) && ids.insert(&f.id) && seen.contains(f.owner.as_str()) && hex(&f.hash, 64),
            "文件身份或校验信息不完整"
        );
        ensure!(f.caution.len() <= 512, "配置复核说明异常");
        ensure!(f.users.len() <= 4300 && f.users.iter().all(|n| n.len() <= 2048), "关联软件清单异常");
        ensure!(
            catalog::relative(&f.relative) && catalog::relative(&f.anchor) && f.anchor.len() < 1600,
            "资料路径越界或不规范"
        );
        ensure!(
            paths.insert((&f.owner, f.anchor.to_lowercase(), f.relative.to_lowercase())),
            "同一资料有重复目标"
        );
        if f.registry() {
            ensure!(
                f.anchor.starts_with("登记设置·")
                    && f.size <= catalog::MAX_REG
                    && f.relative.ends_with(".json")
                    && !f.relative.contains('\\'),
                "登记偏好格式不支持"
            )
        } else {
            ensure!(catalog::category(&f.relative, &f.anchor) == Some(f.kind.as_str()), "不允许的资料类型")
        }
        bytes = bytes.checked_add(f.size).context("文件总长度异常")?;
        ensure!(bytes < 1u64 << 54, "包长度异常");
    }
    game::validate(pack)
}
pub fn locked(path: &Path) -> Result<fs::File> {
    let (id, _, _) = catalog::stamp(path)?;
    let f = access(path)?;
    ensure!(identity(path)?.0 == id, "迁移包已更换");
    Ok(f)
}
pub(super) fn unlock<'a>(input: &'a mut fs::File, pass: &str) -> Result<(Bundle, bool, impl Read + 'a)> {
    input.rewind()?;
    let mut sig = [0; 8];
    input.read_exact(&mut sig).context("文件太短，不是完整的迁移包")?;
    let local = &sig == LOCAL;
    let secret = if local {
        let data = take(input, 32768)?;
        SecretString::from(String::from_utf8(
            crypt(&data, false).context("本机保护包只能在原 Windows 用户下打开")?,
        )?)
    } else {
        ensure!(!pass.is_empty(), "请输入迁移密码");
        input.rewind()?;
        SecretString::from(pass.to_owned())
    };
    let mut id = scrypt::Identity::new(secret);
    id.set_max_work_factor(17);
    let decrypt = Decryptor::new(input).context("无法读取迁移包头，请检查文件类型和完整性")?;
    let mut stream =
        decrypt.decrypt(std::iter::once(&id as &dyn age::Identity)).context("密码不正确或迁移包已损坏")?;
    stream.read_exact(&mut sig).context("无法验证迁移包")?;
    ensure!(&sig == MAGIC, "不支持的迁移格式");
    let pack: Bundle =
        serde_json::from_slice(&take(&mut stream, MAX_META)?).context("资料清单损坏或版本不兼容")?;
    validate(&pack)?;
    Ok((pack, local, stream))
}
pub(super) fn verify(input: &mut fs::File, pass: &str, job: &Job) -> Result<(Bundle, bool)> {
    let (pack, local, mut stream) = unlock(input, pass)?;
    for (i, row) in pack.files.iter().enumerate() {
        job.check()?;
        job.report("逐项解密并验证完整性", &row.relative, i as u64, pack.files.len() as u64);
        let hash = if row.registry() {
            let mut bytes = vec![];
            let h = copy(&mut stream, &mut bytes, row.size, job)?;
            let tree = serde_json::from_slice(&bytes)?;
            catalog::registry_safe(&tree)?;
            h
        } else if catalog::text_item(&row.kind, &row.relative) {
            ensure!(row.size <= 32 * 1024 * 1024, "文本配置过大，请另行核对");
            let mut bytes = Vec::with_capacity(row.size as usize);
            let h = copy(&mut stream, &mut bytes, row.size, job)?;
            let flag = catalog::check_text(
                &bytes,
                matches!(catalog::classify(&row.relative), Some("应用配置" | "MOD 资源"))
                    || row.kind == "应用配置",
            )?;
            ensure!(row.caution == flag, "内容与导出风险说明不符，请检查配置 · {}", row.relative);
            h
        } else {
            copy(&mut stream, &mut std::io::sink(), row.size, job)?
        };
        ensure!(hash == row.hash, "校验失败 · {}", row.relative)
    }
    ensure!(stream.read(&mut [0])? == 0, "迁移包含额外内容，已拒绝");
    Ok((pack, local))
}

pub fn require_space(dir: &Path, required: u64) -> Result<()> {
    crate::volume::query(dir)?.check(required, required)
}
pub(super) fn write(
    sys: &System,
    pack: &mut Bundle,
    folder: &Path,
    pass: &str,
    local: bool,
    job: &Job,
) -> Result<(PathBuf, Vec<String>)> {
    let mut failures = vec![];
    if !local {
        catalog::permitted(sys, folder)?;
        ensure!(pass.trim().chars().count() >= 10 && pass.len() <= 1024, "请使用 10 个字符以上的独立密码");
    } else {
        ensure!(folder == sys.data.join("Protection"), "本机保护位置异常");
        plain(folder)?;
        fs::create_dir_all(folder)?;
    }
    ensure!(folder.is_dir(), "目标目录不存在");
    let path = folder.join(format!(
        "AppZero-{}-{}.{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        &pack.id[..8],
        if local { "azlocal" } else { "azpack" }
    ));
    let original_folder = identity(folder)?.0;
    let total = pack.files.len();
    let mut good = vec![];
    let owners = pack.apps.iter().enumerate().map(|(i, a)| (a.id.clone(), i)).collect::<BTreeMap<_, _>>();
    for (i, mut row) in std::mem::take(&mut pack.files).into_iter().enumerate() {
        job.check()?;
        job.report("核对原件", &row.relative, i as u64, total as u64);
        match write_source(sys, &row, &mut std::io::sink(), job) {
            Ok(hash) => {
                row.hash = hash;
                good.push(row)
            }
            Err(e) => {
                job.check()?;
                failures.push(row.id);
                let idx = *owners.get(&row.owner).context("导出项目缺少来源")?;
                let note = format!("{} · {e}", row.source).chars().take(1800).collect::<String>();
                pack.apps[idx].failures.push(note);
                pack.skip(format!("未备份 · {} · {e}", row.source));
            }
        }
    }
    ensure!(total == 0 || !good.is_empty(), "选中的资料均未能读取。请退出占用软件，检查路径后重新扫描。");
    pack.files = good;
    game::retain(pack);
    validate(pack)?;
    let meta = serde_json::to_vec(&pack)?;
    ensure!(meta.len() <= MAX_META, "清单过大，请分批创建备份");
    let need = pack.size().saturating_add(meta.len() as u64);
    require_space(folder, need + need / 1000 + 65536)?;
    job.check()?;
    ensure!(identity(folder)?.0 == original_folder, "备份目录已被替换");
    let (temp, mut out) = Temp::create(folder)?;
    let secret = if local {
        let token = Zeroizing::new(format!("{}{}", uid(), uid()));
        out.write_all(LOCAL)?;
        block(&mut out, &crypt(token.as_bytes(), true)?)?;
        SecretString::from(token.to_string())
    } else {
        SecretString::from(pass.to_owned())
    };
    let mut recipient = scrypt::Recipient::new(secret);
    recipient.set_work_factor(COST);
    let enc = Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))?;
    let mut stream = enc.wrap_output(out)?;
    stream.write_all(MAGIC)?;
    block(&mut stream, &meta)?;
    for (i, row) in pack.files.iter().enumerate() {
        job.report("写入加密资料", &row.relative, i as u64, pack.files.len() as u64);
        job.check()?;
        ensure!(
            write_source(sys, row, &mut stream, job)? == row.hash,
            "加密期间源发生变化，请重新备份 · {}",
            row.source
        );
    }
    let file = stream.finish()?;
    file.sync_all()?;
    drop(file);
    job.report("独立打开新包并校验", text(&path), 0, 0);
    let (read, scope) = verify(&mut locked(temp.path())?, pass, job)?;
    ensure!(scope == local && serde_json::to_vec(&read)? == meta, "回读清单与原件不一致");
    job.check()?;
    ensure!(identity(folder)?.0 == original_folder, "保存位置已改变，未发布备份");
    temp.publish(&path)?;
    Ok((path, failures))
}
