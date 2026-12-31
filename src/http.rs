//! A single HTTPS request. Redirects must be approved by the caller.
use super::*;
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
};
use windows_sys::Win32::Networking::WinHttp::*;
pub struct Response {
    pub code: u32,
    pub redirect: Option<String>,
    pub body: Vec<u8>,
}
struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn handle(p: *mut c_void) -> Result<Handle> {
    ensure!(!p.is_null(), "建立 HTTPS 请求失败");
    Ok(Handle(p))
}

pub fn request(
    host: &str,
    path: &str,
    headers: &str,
    post: &str,
    limit: usize,
    short_timeout: bool,
    progress: impl FnMut(usize) -> bool,
) -> Result<Response> {
    let method = if post.is_empty() { "GET" } else { "POST" };
    request_bytes(
        host,
        path,
        headers,
        (method, post.as_bytes()),
        limit,
        short_timeout,
        progress,
    )
}

pub fn request_bytes(
    host: &str,
    path: &str,
    headers: &str,
    (method, post): (&str, &[u8]),
    limit: usize,
    short_timeout: bool,
    mut progress: impl FnMut(usize) -> bool,
) -> Result<Response> {
    unsafe {
        let session = handle(WinHttpOpen(
            wide(concat!("GameVault/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;

        if short_timeout {
            WinHttpSetTimeouts(session.0, 3000, 4000, 5000, 6500);
        } else {
            WinHttpSetTimeouts(session.0, 8000, 8000, 12000, 20000);
        }
        let conn = handle(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = handle(WinHttpOpenRequest(
            conn.0,
            wide(method).as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        ensure!(
            WinHttpSetOption(
                req.0,
                WINHTTP_OPTION_REDIRECT_POLICY,
                (&policy as *const u32).cast(),
                4
            ) != 0,
            "无法设置网络选项"
        );
        let n = post.len() as u32;
        ensure!(
            WinHttpSendRequest(
                req.0,
                wide(headers).as_ptr(),
                u32::MAX,
                if n > 0 { post.as_ptr().cast() } else { null() },
                n,
                n,
                0
            ) != 0
                && WinHttpReceiveResponse(req.0, null_mut()) != 0,
            "无法连接服务，请检查网络后重试"
        );
        let mut code = 0u32;
        let mut len = 4u32;
        ensure!(
            WinHttpQueryHeaders(
                req.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut code as *mut u32).cast(),
                &mut len,
                null_mut()
            ) != 0,
            "无法读取网络响应"
        );
        let mut out = vec![];
        if !(200..300).contains(&code) && !(host == "login.microsoftonline.com" && code == 400) {
            let mut redirect = None;
            if matches!(code, 301 | 302 | 303 | 307 | 308) {
                let mut value = vec![0u16; 8192];
                let mut len = (value.len() * 2) as u32;
                if WinHttpQueryHeaders(
                    req.0,
                    WINHTTP_QUERY_LOCATION,
                    null(),
                    value.as_mut_ptr().cast(),
                    &mut len,
                    null_mut(),
                ) != 0
                {
                    redirect = Some(
                        String::from_utf16_lossy(&value[..len as usize / 2])
                            .trim_end_matches('\0')
                            .to_owned(),
                    );
                }
            }
            return Ok(Response {
                code,
                redirect,
                body: out,
            });
        }
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0;
            ensure!(
                WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) != 0,
                "网络响应中断"
            );
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            ensure!(out.len() <= limit, "响应超过预定大小");
            ensure!(progress(out.len()), "已停止下载");
        }
        Ok(Response {
            code,
            redirect: None,
            body: out,
        })
    }
}
