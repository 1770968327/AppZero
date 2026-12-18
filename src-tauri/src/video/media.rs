use super::*;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::{
    io::{Seek, SeekFrom},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Foundation::{PROPERTYKEY, SIZE},
        Graphics::Gdi::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{GUID, Interface, PCWSTR},
};

fn shell(p: &Path) -> Result<IShellItem2> {
    Ok(unsafe { SHCreateItemFromParsingName(PCWSTR(wide(text(p).replace('/', "\\")).as_ptr()), None)? })
}
fn metadata(p: &Path, v: &mut Video) {
    let Ok(item) = shell(p) else { return };
    let media = GUID::from_u128(0x64440490_4c8b_11d1_8b70_080036b11a03);
    let video = GUID::from_u128(0x64440491_4c8b_11d1_8b70_080036b11a03);
    unsafe {
        if v.duration == 0 {
            v.duration = item.GetUInt64(&PROPERTYKEY { fmtid: media, pid: 3 }).unwrap_or(0).div_ceil(10000000)
        }
        if v.width == 0 {
            v.width = item.GetUInt32(&PROPERTYKEY { fmtid: video, pid: 3 }).unwrap_or(0)
        }
        if v.height == 0 {
            v.height = item.GetUInt32(&PROPERTYKEY { fmtid: video, pid: 4 }).unwrap_or(0)
        }
    }
}
fn u32be(b: &[u8]) -> u32 {
    u32::from_be_bytes(b[..4].try_into().unwrap())
}
fn u64be(b: &[u8]) -> u64 {
    u64::from_be_bytes(b[..8].try_into().unwrap())
}
// Parse movie metadata without copying media payloads. A still image in an ISO
// container or an unfinished download is not sufficient proof of a video.
fn mp4(file: &mut fs::File, len: u64, v: &mut Video) -> Result<()> {
    let mut cursor = 0;
    let (mut movie, mut data) = (false, false);
    for _ in 0..32768 {
        if cursor == len {
            break;
        }
        file.seek(SeekFrom::Start(cursor))?;
        let mut b = [0u8; 16];
        file.read_exact(&mut b[..8])?;
        let (n, head) = match u32be(&b) {
            0 => (len - cursor, 8u64),
            1 => {
                file.read_exact(&mut b[8..])?;
                (u64be(&b[8..]), 16)
            }
            n => (n as u64, 8),
        };
        ensure!(n >= head && n <= len - cursor, "box");
        if &b[4..8] == b"mdat" && n > head {
            data = true
        }
        if &b[4..8] == b"moov" {
            let mut a = vec![0; (n - head).min(16 * 1024 * 1024) as usize];
            file.read_exact(&mut a)?;
            if let Some(i) = a.windows(4).position(|t| t == b"mvhd") {
                let t = &a[i + 4..];
                if t.len() >= 32 {
                    let (scale, d) = if t[0] == 1 {
                        (u32be(&t[20..]), u64be(&t[24..]))
                    } else {
                        (u32be(&t[12..]), u32be(&t[16..]) as u64)
                    };
                    if scale > 0 && d < scale as u64 * 86400 * 365 {
                        v.duration = d.div_ceil(scale as u64)
                    }
                }
            }
            movie = a.windows(16).any(|w| &w[..4] == b"hdlr" && &w[12..] == b"vide");
            if let Some(i) = a.windows(4).position(|t| t == b"tkhd") {
                let t = &a[i + 4..];
                let off = if t.first() == Some(&1) { 88 } else { 76 };
                if t.len() >= off + 8 {
                    v.width = u32be(&t[off..]) >> 16;
                    v.height = u32be(&t[off + 4..]) >> 16
                }
            }
        }
        cursor += n;
    }
    ensure!(movie && data && cursor == len, "track");
    Ok(())
}

pub(super) fn inspect(p: &Path, ext: &str, size: u64) -> Result<Video> {
    let mut file = fs::OpenOptions::new().read(true).share_mode(1).open(p)?;
    let mut buf = [0u8; 592];
    let read = file.read(&mut buf)?;
    let b = &buf[..read];
    let mut v = Video::default();
    let iso = b.len() > 12 && matches!(&b[4..8], b"ftyp" | b"moov" | b"mdat" | b"wide");
    v.format = if iso {
        "mp4"
    } else if b.starts_with(b"\x1a\x45\xdf\xa3") {
        "mkv"
    } else if b.starts_with(b"RIFF") && b.get(8..12) == Some(b"AVI ") {
        "avi"
    } else if b.starts_with(b"FLV") {
        "flv"
    } else if b.starts_with(b"\x30\x26\xb2\x75\x8e\x66\xcf\x11") {
        "wmv"
    } else if b.starts_with(b".RMF") {
        "rm"
    } else if b.starts_with(b"\0\0\x01\xba") || b.starts_with(b"\0\0\x01\xb3") {
        "mpg"
    } else if b.starts_with(b"OggS") {
        "ogv"
    } else if (b.first() == Some(&0x47) && b.get(188) == Some(&0x47) && b.get(376) == Some(&0x47))
        || (b.get(4) == Some(&0x47) && b.get(196) == Some(&0x47) && b.get(388) == Some(&0x47))
    {
        "ts"
    } else {
        ""
    }
    .into();
    if v.format.is_empty() || size < 128 || (iso && mp4(&mut file, size, &mut v).is_err()) {
        v.warning = "没有完整视频轨道、文件未写完或格式不支持".into();
    } else {
        if scan::video_ext(ext) && (v.width == 0 || v.duration == 0) {
            metadata(p, &mut v)
        }
        if !iso && (v.width == 0 || v.duration == 0) {
            v.warning = "未能确认时长或画面，建议检查".into()
        }
    }
    Ok(v)
}

fn shell_cover(p: &Path, side: i32) -> Result<(String, u64)> {
    let item: IShellItemImageFactory = shell(p).context("path")?.cast().context("factory")?;
    let bmp = unsafe {
        item.GetImage(SIZE { cx: side, cy: side }, SIIGBF_THUMBNAILONLY).context("Windows 视频缩略图")?
    };
    let result = (|| -> Result<_> {
        let mut b = BITMAP::default();
        let len = std::mem::size_of::<BITMAP>() as i32;
        ensure!(
            unsafe { GetObjectW(HGDIOBJ(bmp.0), len, Some((&mut b as *mut BITMAP).cast())) } == len,
            "读取封面失败"
        );
        let (w, h) = (b.bmWidth, b.bmHeight);
        ensure!((2..=2048).contains(&w) && (2..=2048).contains(&h), "封面尺寸异常");
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        unsafe {
            let dc = CreateCompatibleDC(None);
            let n =
                GetDIBits(dc, bmp, 0, h as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
            let _ = DeleteDC(dc);
            ensure!(n == h, "封面不可用")
        }
        for rgb in pixels.as_chunks_mut::<4>().0 {
            rgb.swap(0, 2);
            rgb[3] = 255
        }
        encode(&pixels, w, h)
    })();
    unsafe {
        let _ = DeleteObject(HGDIOBJ(bmp.0));
    }
    result
}
fn encode(pixels: &[u8], w: i32, h: i32) -> Result<(String, u64)> {
    let mut sig = 0u64;
    for y in 0..8 {
        let lum = |x: i32| {
            let offset = ((h * (y * 2 + 1) / 16 * w + w * (x * 2 + 1) / 18) * 4) as usize;
            pixels[offset] as i32 * 3 + pixels[offset + 1] as i32 * 6 + pixels[offset + 2] as i32
        };
        for x in 0..8 {
            sig = (sig << 1) | u64::from(lum(x) > lum(x + 1))
        }
    }
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(pixels)?
    }
    Ok((format!("data:image/png;base64,{}", STANDARD.encode(out)), sig))
}
const LOCAL_FFMPEG: &str = "407dcfd3db4790cd82fa3b644db274c2aecb62753f73c236b673451e59e468db";
pub(super) fn bundled() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.parent()?.join("Components").join("ffmpeg.exe");
    (p.is_file() && plain(&p).is_ok()).then_some(p)
}
fn trusted(exe: &Path, pin: &str, job: &Job) -> Result<fs::File> {
    use std::sync::OnceLock;
    static VALID: OnceLock<Mutex<Option<(String, String)>>> = OnceLock::new();
    plain(exe)?;
    let lock = fs::OpenOptions::new().read(true).share_mode(1).open(exe)?;
    let id = scan::version(exe)?.0;
    let mut valid = VALID.get_or_init(Default::default).lock().unwrap();
    if !valid.as_ref().is_some_and(|v| v.0 == id && v.1 == pin) {
        ensure!(!pin.is_empty() && organize::hash(exe, job)? == pin, "组件发生变化，请重新核对");
        *valid = Some((id, pin.to_owned()));
    }
    Ok(lock)
}
pub(super) fn cover(rt: &Runtime, p: &Path, side: i32) -> Result<(String, u64)> {
    if scan::video_ext(&scan::extension(p))
        && let Ok(frame) = shell_cover(p, side)
    {
        return Ok(frame);
    }
    let exe = Path::new(&rt.ffmpeg);
    let _lock = trusted(exe, &rt.pin, &Job::default())?;
    let w = side;
    let h = (side * 9 / 16).max(2);
    let mut cmd = Command::new(exe);
    cmd.creation_flags(0x08000000)
        .current_dir(exe.parent().context("组件目录不存在")?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .args([
            "-v",
            "error",
            "-nostdin",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm,avi,flv,asf,rm,mpeg,mpegts,ogg,3gp,mp4,m4a,3g2,mj2",
            "-threads",
            "1",
            "-i",
        ])
        .arg(p)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-frames:v",
            "1",
            "-vf",
            &format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"),
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-",
        ]);
    let mut child = cmd.spawn()?;
    let stdout = child.stdout.take().context("无法读取画面")?;
    let bytes = (w * h * 4) as usize;
    let output = std::thread::spawn(move || {
        let mut buf = vec![0; bytes];
        stdout.take(bytes as u64).read_exact(&mut buf).map(|_| buf)
    });
    let start = Instant::now();
    while child.try_wait()?.is_none() {
        if start.elapsed() > Duration::from_secs(12) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("等待封面超时")
        }
        std::thread::sleep(Duration::from_millis(20))
    }
    let pixels = output.join().map_err(|_| anyhow::anyhow!("读取帧失败"))??;
    encode(&pixels, w, h)
}
pub(super) fn thumbnail(sys: &System, rt: &Runtime, v: &Video, r: &Request) -> Result<Value> {
    if rt.config.privacy || !v.warning.is_empty() {
        return Ok(Value::Null);
    }
    scan::current(sys, v)?;
    let _apt = Apartment::init();
    Ok(json!(cover(rt, Path::new(&v.path), if r.flag { 480 } else { 148 }).ok().map(|v| v.0)))
}
fn open(sys: &System, path: &str) -> Result<Value> {
    if sys.is_lab() {
        return Ok(json!(true));
    }
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(wide("open").as_ptr()),
            PCWSTR(wide(path).as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    ensure!((result.0 as usize) > 32, "请先设置默认视频播放器");
    Ok(json!(true))
}
pub(super) fn play(sys: &System, v: &Video) -> Result<Value> {
    let ext = scan::extension(Path::new(&v.path));
    ensure!(
        v.warning.is_empty() && scan::video_ext(&ext) && ext != "ts",
        "该格式不能直接打开，请先收纳为标准格式或从文件夹中选择播放器"
    );
    open(sys, &v.path)
}

pub(super) fn tools(sys: &System, db: &Db, rt: &mut Runtime, r: &Request) -> Result<Value> {
    match r.mode.as_str() {
        "bundled" => {
            let exe = bundled().context("未找到随附组件")?;
            let _lock = trusted(&exe, LOCAL_FFMPEG, &Job::default())?;
            rt.pin = LOCAL_FFMPEG.into();
            rt.ffmpeg = text(&exe);
            rt.ffprobe.clear();
            rt.probe_pin.clear();
        }
        "download" => return open(sys, "https://ffmpeg.org/download.html#build-windows"),
        "disconnect" => {
            rt.ffmpeg.clear();
            rt.pin.clear();
            rt.ffprobe.clear();
            rt.probe_pin.clear()
        }
        "inspect" | "install" => {
            let exe = Path::new(&r.path);
            plain(exe)?;
            ensure!(
                exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case("ffmpeg.exe"))
                    && exe.is_file()
                    && !sys.is_lab(),
                "请选取可信的 ffmpeg.exe"
            );
            let pin = organize::hash(exe, &Job::default())?;
            let probe = exe.with_file_name("ffprobe.exe");
            let second = if probe.is_file() {
                plain(&probe)?;
                organize::hash(&probe, &Job::default())?
            } else {
                String::new()
            };
            if r.mode == "inspect" {
                return Ok(json!({"pin":pin,"probe":second}));
            }
            ensure!(r.flag && pin == r.id && second == r.extra, "组件发生变化，请重新核对");
            rt.ffmpeg = text(exe);
            rt.pin = pin;
            rt.ffprobe = if second.is_empty() { String::new() } else { text(&probe) };
            rt.probe_pin = second;
        }
        _ => bail!("请选择组件操作"),
    }
    db.save(BUCKET, "settings", rt)?;
    Ok(json!(true))
}
fn execute(rt: &Runtime, v: &Video, probe: bool, job: &Job) -> Result<()> {
    let (exe, pin) = if probe { (&rt.ffprobe, &rt.probe_pin) } else { (&rt.ffmpeg, &rt.pin) };
    let exe = Path::new(exe);
    plain(exe)?;
    let _lock = trusted(exe, pin, job)?;
    let mut cmd = Command::new(exe);
    cmd.creation_flags(0x08000000)
        .current_dir(exe.parent().context("找不到组件目录")?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm,avi,flv,asf,rm,mpeg,mpegts,ogg,3gp,mp4,m4a,3g2,mj2",
        ]);
    if probe {
        cmd.args(["-select_streams", "v:0", "-show_entries", "stream=width,height", "-i", &v.path]);
    } else {
        cmd.args(["-nostdin", "-xerror", "-i", &v.path, "-map", "0:v:0", "-an", "-f", "null", "-"]);
    }
    let mut child = cmd.spawn()?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "解码失败");
            break;
        }
        if job.canceled() || start.elapsed() > Duration::from_secs(if probe { 15 } else { 600 }) {
            let _ = child.kill();
            let _ = child.wait();
            bail!("检查已停止")
        }
        std::thread::sleep(Duration::from_millis(80))
    }
    Ok(())
}
pub(super) fn verify(rt: &Runtime, v: &Video, job: &Job) -> Result<()> {
    if !rt.ffprobe.is_empty() {
        execute(rt, v, true, job)?
    }
    execute(rt, v, false, job)
}
