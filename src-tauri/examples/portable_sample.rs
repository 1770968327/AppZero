//! Independent writer for the portable format compatibility fixture.
//! No input files, real user names, registry access or host paths in the payload.
use age::{Encryptor, scrypt, secrecy::SecretString};
use anyhow::Result;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;
fn id() -> String {
    Uuid::new_v4().simple().to_string()
}
fn main() -> Result<()> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis() as u64;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("out").join("staging");
    fs::create_dir_all(&path)?;
    let dest = path.join("AppZero-迁移演练.azpack");
    let user = id();
    let editor = id();
    let apps = json!([
        {"id":editor,"name":"浅滩手记（示例）","publisher":"AppZero 示例工作室","version":"1.2.0","kind":"desktop","family":"","arch":"x64","omitted":1},
        {"id":user,"name":"练习资料","kind":"manual","family":"","version":"","arch":"","publisher":""},
        {"id":id(),"name":"潮汐绘图（示例）","kind":"desktop","family":"","version":"2.0.0","arch":"x64","publisher":"AppZero 示例工作室"}
    ]);
    let content = [
        (
            &editor,
            "本地·浅滩手记",
            "settings.ini",
            "应用配置",
            "[Display]\r\nTheme=Indigo\r\nFontSize=16\r\n",
        ),
        (
            &user,
            "自选资料-1",
            r"练习资料\海边日记.txt",
            "个人资料",
            "这是一份净空迁移演练资料。读到这里，说明这份中文文档已经成功还原。\r\n",
        ),
        (
            &user,
            "自选资料-1",
            r"练习资料\旅行进度.sav",
            "游戏存档",
            "AppZero demonstration only. Checkpoint 3. This is not a playable save.\r\n",
        ),
    ];
    let files = content
        .iter()
        .map(|(owner, anchor, relative, kind, body)| {
            json!({
                "id":id(),"owner":owner,"kind":kind,"anchor":anchor,"relative":relative,
                "source":format!(r"E:\旧电脑示例\{relative}"),"size":body.len(),
                "stamp":now*10000+116444736000000000u64,"hash":format!("{:x}",Sha256::digest(body.as_bytes()))
            })
        })
        .collect::<Vec<_>>();
    let manifest = serde_json::to_vec(
        &json!({"version":1,"id":id(),"created":now,"apps":apps,"files":files,"notes":[],"skipped":0}),
    )?;
    let mut recipient = scrypt::Recipient::new(SecretString::from("AppZero-Demo-2026".to_owned()));
    recipient.set_work_factor(17);
    let mut data = Vec::new();
    let enc = Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))?;
    let mut writer = enc.wrap_output(&mut data)?;
    writer.write_all(b"AZBNDL01")?;
    writer.write_all(&(manifest.len() as u32).to_le_bytes())?;
    writer.write_all(&manifest)?;
    for (_, _, _, _, body) in content {
        writer.write_all(body.as_bytes())?
    }
    writer.finish()?;
    let mut out = fs::File::create_new(dest)?;
    out.write_all(&data)?;
    out.sync_all()?;
    println!("Generated portable sample · {} bytes", data.len());
    Ok(())
}
