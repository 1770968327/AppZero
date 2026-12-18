//! The only network operation is a user-initiated download of a component
//! with a build-time pinned length and digest. No redirects, login or cookies.
use super::*;
use std::ffi::c_void;
use windows_sys::Win32::Networking::WinHttp::*;
struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Result<Self> {
        if h.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Self(h))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn location(url: &str) -> Result<(&str, String)> {
    let (host, path) =
        url.strip_prefix("https://").and_then(|s| s.split_once('/')).context("需要 HTTPS 组件直链")?;
    ensure!(
        !host.is_empty()
            && host.len() <= 253
            && host.contains('.')
            && host.split('.').all(|v| !v.is_empty()
                && v.len() <= 63
                && v.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')),
        "下载域名不正确"
    );
    ensure!(
        !path.is_empty()
            && path.len() < 4096
            && !path.contains(['\\', '#'])
            && !path.chars().any(|s| s.is_control() || s.is_whitespace()),
        "链接格式无效"
    );
    Ok((host, format!("/{path}")))
}
pub fn fetch(url: &str, len: usize, digest: &str, progress: impl Fn(usize) -> Result<()>) -> Result<Vec<u8>> {
    let (host, path) = location(url)?;
    ensure!((1..64 * 1024 * 1024).contains(&len) && digest.len() == 64, "此构建没有绑定服务组件");
    let mut output = Vec::with_capacity(len);
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide("AppZero/Trace").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        ok(WinHttpSetTimeouts(session.0, 7000, 10000, 12000, 15000))?;
        let connection = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            connection.0,
            wide("GET").as_ptr(),
            wide(&path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let disabled = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES;
        ok(WinHttpSetOption(req.0, WINHTTP_OPTION_DISABLE_FEATURE, std::ptr::addr_of!(disabled).cast(), 4))?;
        ok(WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0))?;
        ok(WinHttpReceiveResponse(req.0, null_mut()))?;
        let mut status = 0u32;
        ok(WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_FLAG_NUMBER | WINHTTP_QUERY_STATUS_CODE,
            null(),
            std::ptr::addr_of_mut!(status).cast(),
            &mut 4,
            null_mut(),
        ))?;
        ensure!(status == 200, "下载返回 HTTP {status}，请使用组件直链或离线文件");
        let mut buf = [0u8; 32 * 1024];
        loop {
            progress(output.len())?;
            let mut n = 0u32;
            ok(WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n))?;
            if n == 0 {
                break;
            }
            ensure!(output.len() + n as usize <= len, "组件大小与本版不匹配");
            output.extend_from_slice(&buf[..n as usize]);
        }
    }
    ensure!(
        output.len() == len && format!("{:x}", Sha256::digest(&output)) == digest.to_ascii_lowercase(),
        "文件不完整或组件摘要不匹配"
    );
    Ok(output)
}
#[test]
fn strict_https_only() {
    for s in [
        "file://a/b",
        "https://admin:pass@example.org/a",
        "http://example.org/file",
        "https://abc/",
        "https://example.org/\n",
    ] {
        assert!(location(s).is_err())
    }
    assert!(location("https://example.org/download/AppZeroTrace.exe").is_ok())
}
