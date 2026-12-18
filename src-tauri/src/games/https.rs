//! Narrow, synchronous HTTPS transport used only by the artwork providers.
//! Keep cookies, redirects and Windows sign-in disabled. No webview network access.
use super::*;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(raw: *mut c_void) -> Result<Self> {
        ensure!(!raw.is_null(), "无法连接到图库");
        Ok(Self(raw))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

pub(super) fn fetch(
    host: &str,
    path: &str,
    headers: &str,
    body: Option<&str>,
    limit: usize,
    job: &Job,
) -> Result<Vec<u8>> {
    job.check()?;
    ensure!(
        matches!(
            host,
            "store.steampowered.com"
                | "api.steampowered.com"
                | "shared.steamstatic.com"
                | "shared.akamai.steamstatic.com"
                | "www.steamgriddb.com"
                | "cdn2.steamgriddb.com"
                | "cdn.steamgriddb.com"
                | "api.igdb.com"
                | "images.igdb.com"
        ),
        "未知图库"
    );
    ensure!(
        path.starts_with('/')
            && !path.starts_with("//")
            && path.len() <= 4096
            && path.bytes().all(|b| b.is_ascii_graphic() && b != b'\\'),
        "无效的图片地址"
    );
    ensure!(headers.is_empty() || matches!(host, "www.steamgriddb.com" | "api.igdb.com"), "无效的图库凭据");
    let start = Instant::now();
    let method = wide(if body.is_some() { "POST" } else { "GET" });
    let payload = body.unwrap_or("").as_bytes();
    let header = wide(headers);
    let fail = "图库暂时无法连接，请检查网络或稍后重试";
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide(concat!("AppZero/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        ensure!(WinHttpSetTimeouts(session.0, 3500, 4000, 5000, 7000) != 0, fail);
        let connection = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            method.as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let flags: u32 = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION | WINHTTP_DISABLE_COOKIES;
        ensure!(
            WinHttpSetOption(request.0, WINHTTP_OPTION_DISABLE_FEATURE, std::ptr::addr_of!(flags).cast(), 4)
                != 0,
            fail
        );
        ensure!(
            WinHttpSendRequest(
                request.0,
                header.as_ptr(),
                (header.len() - 1) as u32,
                if payload.is_empty() { null() } else { payload.as_ptr().cast() },
                payload.len() as u32,
                payload.len() as u32,
                0
            ) != 0,
            fail
        );
        ensure!(WinHttpReceiveResponse(request.0, null_mut()) != 0, fail);
        let mut status = 0u32;
        let mut len = 4u32;
        ensure!(
            WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                std::ptr::addr_of_mut!(status).cast(),
                &mut len,
                null_mut()
            ) != 0,
            fail
        );
        match status {
            200 => {}
            401 | 403 => bail!("图库拒绝访问，请检查访问凭据和网络"),
            429 => bail!("图库请求过于频繁，请稍后重试"),
            _ => bail!("图库未提供可用内容（HTTP {status}）"),
        }
        let mut data = Vec::new();
        let mut buf = vec![0u8; 32768];
        loop {
            job.check()?;
            ensure!(start.elapsed() < Duration::from_secs(18), "读取图库超时");
            let mut n = 0;
            ensure!(WinHttpReadData(request.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) != 0, fail);
            if n == 0 {
                break;
            }
            ensure!(data.len() + n as usize <= limit, "图库响应过大");
            data.extend_from_slice(&buf[..n as usize]);
        }
        Ok(data)
    }
}
