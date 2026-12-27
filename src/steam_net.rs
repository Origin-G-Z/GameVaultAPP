//! Steam OpenID 2.0 in the default browser, plus a fixed-host HTTPS Web API client.
use super::*;
use std::{
    ffi::c_void,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
};
use url::{Url, form_urlencoded};
use windows_sys::Win32::{
    Foundation::LocalFree, Networking::WinHttp::*, Security::Cryptography::*,
    UI::Shell::ShellExecuteW,
};
const PROVIDER: &str = "https://steamcommunity.com/openid/login";
const NS: &str = "http://specs.openid.net/auth/2.0";
const SELECT: &str = "http://specs.openid.net/auth/2.0/identifier_select";

pub fn open(url: &str) -> Result<()> {
    let rc = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(url).as_ptr(),
            null(),
            null(),
            1,
        )
    };
    ensure!(rc as isize > 32, "无法打开系统浏览器或 Steam 客户端");
    Ok(())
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
    ensure!(!p.is_null(), "建立 Steam 请求失败");
    Ok(Handle(p))
}
pub fn public_search(host: &str, path: &str) -> Result<Vec<u8>> {
    ensure!(
        matches!(
            host,
            "store.steampowered.com" | "so.gamersky.com" | "api.bilibili.com"
        ),
        "不支持的检索站点"
    );
    https(host, path, None, "")
}
fn https(host: &str, path: &str, key: Option<&str>, post: &str) -> Result<Vec<u8>> {
    let mut headers = "Content-Type: application/x-www-form-urlencoded\r\n".to_string();
    if let Some(token) = key {
        ensure!(
            host == "api.steampowered.com"
                && token.len() == 32
                && token.bytes().all(|b| b.is_ascii_hexdigit()),
            "请填写 32 位 Steam Web API Key"
        );
        headers.push_str(&format!("x-webapi-key: {token}\r\n"));
    }
    unsafe {
        let session = handle(WinHttpOpen(
            wide(concat!("GameVault/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        let search = key.is_none() && post.is_empty();
        if search {
            WinHttpSetTimeouts(session.0, 3000, 4000, 5000, 6500);
        } else {
            WinHttpSetTimeouts(session.0, 8000, 8000, 12000, 20000);
        }
        let conn = handle(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = handle(WinHttpOpenRequest(
            conn.0,
            wide(if post.is_empty() { "GET" } else { "POST" }).as_ptr(),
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
            "无法连接 Steam，请检查网络后重试"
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
            "无法读取 Steam 响应"
        );
        if code == 403 || code == 401 {
            bail!("Steam 拒绝访问，请检查密钥和游戏详情权限")
        }
        ensure!(code == 200, "Steam 暂不可用（HTTP {code}）");
        let mut out = vec![];
        let mut buf = [0u8; 16384];
        loop {
            let mut n = 0;
            ensure!(
                WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n) != 0,
                "Steam 响应中断"
            );
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
            ensure!(
                out.len()
                    < if search {
                        2 * 1024 * 1024
                    } else {
                        32 * 1024 * 1024
                    },
                "响应过大"
            );
        }
        Ok(out)
    }
}
pub fn owned(id: u64, key: &str) -> Result<Value> {
    let path = format!(
        "/IPlayerService/GetOwnedGames/v1/?steamid={id}&include_appinfo=1&include_played_free_games=1&format=json"
    );
    let body = https("api.steampowered.com", &path, Some(key), "")?;
    serde_json::from_slice(&body).context("Steam 返回了无法识别的游戏库")
}
// DPAPI binds the optional Web API key to this Windows user. Never put it in library.json.
fn protect(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    ensure!(!bytes.is_empty() && bytes.len() < 8192, "密钥文件无效");
    let src = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut dst = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: null_mut(),
    };
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &src,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
        } else {
            CryptUnprotectData(
                &src,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
        };
        ensure!(
            ok != 0 && !dst.pbData.is_null(),
            "无法存取本机密钥，请重新输入"
        );
        let data = std::slice::from_raw_parts(dst.pbData, dst.cbData as usize).to_vec();
        LocalFree(dst.pbData.cast());
        Ok(data)
    }
}
pub fn store(root: &Path, id: u64, key: &str) -> Result<()> {
    let file = root.join("steam.tmp");
    fs::write(&file, protect(format!("{id}:{key}").as_bytes(), true)?)?;
    fs::rename(file, root.join("steam.bin"))?;
    Ok(())
}
pub fn load(root: &Path, id: u64) -> Result<String> {
    let data = fs::read(root.join("steam.bin")).context("请重新填写 Steam Web API Key")?;
    let plain = String::from_utf8(protect(&data, false)?)?;
    Ok(plain
        .strip_prefix(&format!("{id}:"))
        .context("密钥与当前绑定账号不符")?
        .to_owned())
}
fn verify(
    target: &Url,
    callback: &str,
    check: impl FnOnce(&str) -> Result<Vec<u8>>,
) -> Result<u64> {
    let mut fields = HashMap::new();
    for (k, v) in target.query_pairs() {
        ensure!(
            fields.insert(k.into_owned(), v.into_owned()).is_none(),
            "重复的登录参数"
        );
    }
    let val = |s: &str| fields.get(s).map(String::as_str).unwrap_or_default();
    ensure!(val("openid.mode") != "cancel", "Steam 登录已取消");
    ensure!(
        val("openid.ns") == NS
            && val("openid.mode") == "id_res"
            && val("openid.op_endpoint") == PROVIDER
            && val("openid.return_to") == callback,
        "Steam 登录来源验证失败"
    );
    let signed = val("openid.signed").split(',').collect::<Vec<_>>();
    for name in [
        "op_endpoint",
        "claimed_id",
        "identity",
        "return_to",
        "response_nonce",
        "assoc_handle",
    ] {
        ensure!(
            signed.contains(&name) && !val(&format!("openid.{name}")).is_empty(),
            "Steam 登录信息不完整"
        );
    }
    let claimed = val("openid.claimed_id");
    ensure!(
        claimed == val("openid.identity") && !val("openid.sig").is_empty(),
        "Steam 身份不一致"
    );
    let id = claimed
        .strip_prefix("https://steamcommunity.com/openid/id/")
        .context("无效的 Steam 身份")?
        .parse::<u64>()?;
    ensure!(steam::valid_id(id), "无效的 SteamID");
    let mut form = form_urlencoded::Serializer::new(String::new());
    for (k, v) in fields {
        if k.starts_with("openid.") && k != "openid.mode" {
            form.append_pair(&k, &v);
        }
    }
    form.append_pair("openid.mode", "check_authentication");
    let reply = check(&form.finish())?;
    ensure!(
        String::from_utf8_lossy(&reply)
            .lines()
            .any(|s| s == "is_valid:true"),
        "Steam 签名验证未通过"
    );
    Ok(id)
}
pub fn login(cancel: &AtomicBool) -> Result<u64> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let mut nonce = [0; 24];
    ensure!(
        unsafe {
            BCryptGenRandom(
                null_mut(),
                nonce.as_mut_ptr(),
                24,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        } == 0,
        "初始化登录失败"
    );
    let path = format!(
        "/steam/{}",
        nonce.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
    let host = listener.local_addr()?.to_string();
    let realm = format!("http://{host}/");
    let callback = format!("http://{host}{path}");
    let mut provider = Url::parse(PROVIDER)?;
    provider.query_pairs_mut().extend_pairs([
        ("openid.ns", NS),
        ("openid.mode", "checkid_setup"),
        ("openid.return_to", callback.as_str()),
        ("openid.realm", realm.as_str()),
        ("openid.identity", SELECT),
        ("openid.claimed_id", SELECT),
    ]);
    open(provider.as_str())?;
    let start = Instant::now();
    while start.elapsed().as_secs() < 180 && !cancel.load(Ordering::Relaxed) {
        let (mut client, _) = match listener.accept() {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(120));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        client.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut line = String::new();
        let mut reader = BufReader::new(&client);
        if std::io::Read::take(&mut reader, 16384)
            .read_line(&mut line)
            .is_err()
        {
            continue;
        }
        let Some(raw) = line
            .strip_prefix("GET ")
            .and_then(|s| s.split_once(' '))
            .map(|v| v.0)
        else {
            continue;
        };
        if raw.split('?').next() != Some(&path) {
            let _ = client.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
            continue;
        }
        let target = Url::parse(&format!("http://{host}{raw}"))?;
        let result = verify(&target, &callback, |form| {
            https("steamcommunity.com", "/openid/login", None, form)
        });
        let msg = if result.is_ok() {
            "Steam 身份已确认，请返回 GameVault 查看同步结果。"
        } else {
            "登录未完成，请返回 GameVault 重试。"
        };
        let _ = write!(
            client,
            "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\nReferrer-Policy: no-referrer\r\nContent-Length: {}\r\n\r\n{msg}",
            msg.len()
        );
        return result;
    }
    bail!("登录已取消或超时")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protect_local_secret() -> Result<()> {
        let input = b"gamevault-test-only";
        let encrypted = protect(input, true)?;
        assert_ne!(encrypted, input);
        assert_eq!(protect(&encrypted, false)?, input);
        Ok(())
    }
    #[test]
    fn assertion_checks() -> Result<()> {
        let cb = "http://127.0.0.1:1000/steam/test";
        let id = "https://steamcommunity.com/openid/id/76561198000000001";
        let mut u = Url::parse(cb)?;
        u.query_pairs_mut().extend_pairs([
            ("openid.mode", "id_res"),
            ("openid.ns", NS),
            ("openid.op_endpoint", PROVIDER),
            ("openid.claimed_id", id),
            ("openid.identity", id),
            ("openid.return_to", cb),
            ("openid.response_nonce", "nonce"),
            ("openid.assoc_handle", "handle"),
            (
                "openid.signed",
                "op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle",
            ),
            ("openid.sig", "test"),
        ]);
        assert_eq!(
            verify(&u, cb, |form| {
                assert!(form.contains("check_authentication"));
                Ok(b"is_valid:true\n".to_vec())
            })?,
            76561198000000001
        );
        assert!(verify(&u, cb, |_| Ok(b"is_valid:false\n".to_vec())).is_err());
        assert!(verify(&u, "wrong", |_| panic!()).is_err());
        Ok(())
    }
}
