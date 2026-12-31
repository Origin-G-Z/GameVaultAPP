//! Microsoft public client. No browser cookies, client secret or local OneDrive dependency.
use super::*;
use url::{Url, form_urlencoded};
const GRAPH: &str = "graph.microsoft.com";
const AUTH: &str = "login.microsoftonline.com";
const SCOPE: &str = "https://graph.microsoft.com/Files.ReadWrite.AppFolder offline_access";
const TOKEN: &str = "/common/oauth2/v2.0/token";
const SMALL: usize = 2 * 1024 * 1024;

pub fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

fn field<'a>(v: &'a Value, k: &str) -> Result<&'a str> {
    v[k].as_str()
        .filter(|s| !s.is_empty() && !s.contains(['\r', '\n', '\0']))
        .context("微软服务返回的数据不完整")
}
fn auth(path: &str, params: &[(&str, &str)]) -> Result<Value> {
    let form = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(params)
        .finish();
    let res = http::request(
        AUTH,
        path,
        "Content-Type: application/x-www-form-urlencoded\r\n",
        &form,
        SMALL,
        false,
        |_| true,
    )?;
    ensure!(
        matches!(res.code, 200 | 400),
        "微软登录暂不可用（HTTP {}）",
        res.code
    );
    let v: Value = serde_json::from_slice(&res.body).context("无法读取微软登录结果")?;
    match v["error"].as_str() {
        None if res.code == 200 => Ok(v),
        Some("authorization_pending" | "slow_down") => Ok(v),
        Some("authorization_declined" | "access_denied") => bail!("授权已拒绝，请重新登录"),
        Some("expired_token") => bail!("登录码已过期，请重新登录"),
        Some("invalid_grant" | "interaction_required") => {
            bail!("授权已失效，请断开并重新登录微软账号")
        }
        Some("invalid_client" | "unauthorized_client") => {
            bail!("请检查应用程序 ID、账号类型及公共客户端设置")
        }
        _ => bail!("微软授权失败，请检查应用注册、权限及账号策略"),
    }
}

#[derive(Serialize, Deserialize)]
pub struct Credential {
    client: String,
    account: String,
    refresh: String,
}
impl Credential {
    pub fn store(&self, root: &Path) -> Result<()> {
        let tmp = root.join("onedrive.tmp");
        let blob = steam_net::protect(&serde_json::to_vec(self)?, true)?;
        fs::write(&tmp, blob)?;
        fs::rename(tmp, root.join("onedrive.bin"))?;
        Ok(())
    }
}

pub struct Graph {
    token: String,
    folder: String,
    cancel: Arc<AtomicBool>,
}
impl Graph {
    fn connect(
        v: Value,
        client: &str,
        previous: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<(Self, Credential)> {
        let refresh = v["refresh_token"].as_str().unwrap_or(previous);
        ensure!(!refresh.is_empty(), "缺少离线授权，请重新登录");
        let mut api = Self {
            token: field(&v, "access_token")?.into(),
            folder: String::new(),
            cancel,
        };
        let folder = api.json("/v1.0/me/drive/special/approot?$select=id,parentReference")?;
        let id = field(&folder, "id")?;
        let drive = field(&folder["parentReference"], "driveId")?;
        let account = sha256(format!("{client}/{drive}/{id}").as_bytes())?;
        api.folder = format!(
            "/v1.0/me/drive/items/{}",
            url::form_urlencoded::byte_serialize(id.as_bytes()).collect::<String>()
        );
        Ok((
            api,
            Credential {
                refresh: refresh.into(),
                client: client.into(),
                account,
            },
        ))
    }
    pub fn login(client: &str, task: &Task) -> Result<String> {
        ensure!(valid_id(client), "请输入正确的应用程序 ID（36 位 GUID）");
        let code = auth(
            "/common/oauth2/v2.0/devicecode",
            &[("client_id", client), ("scope", SCOPE)],
        )?;
        let user = field(&code, "user_code")?;
        ensure!(user.len() <= 32, "微软登录码无效");
        let device = field(&code, "device_code")?;
        let lifetime = code["expires_in"].as_u64().unwrap_or(900).min(1800);
        let mut interval = code["interval"].as_u64().unwrap_or(5).clamp(1, 120);
        task.report("等待微软授权", user);
        let start = Instant::now();
        loop {
            for _ in 0..interval * 5 {
                task.check()?;
                ensure!(start.elapsed().as_secs() < lifetime, "登录码已过期，请重试");
                thread::sleep(Duration::from_millis(200));
            }
            let v = auth(
                TOKEN,
                &[
                    ("client_id", client),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                    ("device_code", device),
                ],
            )?;
            match v["error"].as_str() {
                Some("authorization_pending") => continue,
                Some("slow_down") => interval = (interval + 5).min(120),
                _ => {
                    task.report("正在连接 OneDrive", "");
                    let (_, cred) = Self::connect(v, client, "", task.cancel.clone())?;
                    task.check()?;
                    cred.store(&task.root)?;
                    return Ok(cred.account);
                }
            }
        }
    }
    pub fn resume(state: &State, task: &Task) -> Result<Self> {
        let plain = steam_net::protect(
            &fs::read(task.root.join("onedrive.bin"))
                .context("未找到登录凭据，请断开并重新登录")?,
            false,
        )?;
        let old: Credential = serde_json::from_slice(&plain)?;
        ensure!(
            old.client == state.client && old.account == state.account,
            "账号已变化，请断开并重新登录"
        );
        let v = auth(
            TOKEN,
            &[
                ("client_id", &old.client),
                ("grant_type", "refresh_token"),
                ("refresh_token", &old.refresh),
                ("scope", SCOPE),
            ],
        )?;
        let (graph, cred) = Self::connect(v, &old.client, &old.refresh, task.cancel.clone())?;
        ensure!(
            cred.account == old.account,
            "OneDrive 应用目录已变化，已阻止传输，请重新登录"
        );
        cred.store(&task.root)?;
        Ok(graph)
    }
    fn request(&self, path: &str, method: &str, body: &[u8], limit: usize) -> Result<Vec<u8>> {
        let active = || !self.cancel.load(Ordering::Relaxed);
        ensure!(active(), "操作已取消");
        let headers = format!(
            "Authorization: Bearer {}\r\nContent-Type: application/octet-stream\r\n",
            self.token
        );
        let mut r =
            http::request_bytes(GRAPH, path, &headers, (method, body), limit, false, |_| {
                active()
            })?;
        // /content returns a short-lived download URL. Never forward a Graph bearer.
        if method == "GET" {
            for _ in 0..3 {
                let Some(location) = r.redirect else { break };
                let u = safe_url(&location, false)?;
                r = http::request(
                    u.host_str().unwrap(),
                    &u[url::Position::BeforePath..],
                    "",
                    "",
                    limit,
                    false,
                    |_| active(),
                )?;
            }
        }
        match r.code {
            200 | 201 => Ok(r.body),
            401 | 403 => bail!("OneDrive 拒绝访问，请检查授权或重新登录"),
            429 => bail!("OneDrive 请求过于频繁，请稍后重试"),
            507 => bail!("OneDrive 空间不足"),
            n => bail!("OneDrive 传输失败（HTTP {n}）"),
        }
    }
    fn json(&self, path: &str) -> Result<Value> {
        Ok(serde_json::from_slice(&self.request(
            path,
            "GET",
            &[],
            SMALL,
        )?)?)
    }
    fn path(&self, name: &str) -> Result<String> {
        ensure!(
            name.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.')),
            "云端文件名无效"
        );
        Ok(format!("{}:/{name}:/content", self.folder))
    }
}

fn safe_url(raw: &str, page: bool) -> Result<Url> {
    let u = Url::parse(raw)?;
    let host = u.host_str().context("缺少下载域名")?;
    let cdn = [
        ".1drv.com",
        ".sharepoint.com",
        ".sharepoint-df.com",
        ".sharepointonline.com",
        ".storage.live.com",
        ".onedrive.live.com",
        ".files.live.com",
        ".onedrive.com",
    ];
    ensure!(
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
            && if page {
                host == GRAPH && u.path().starts_with("/v1.0/")
            } else {
                cdn.iter().any(|suffix| host.ends_with(suffix))
            },
        "已拒绝未知的 OneDrive 下载地址"
    );
    Ok(u)
}

impl Storage for Graph {
    fn list(&self) -> Result<Vec<String>> {
        let mut path = format!("{}/children?$select=name,file&$top=200", self.folder);
        let mut names = vec![];
        for _ in 0..100 {
            let v = self.json(&path)?;
            for item in v["value"].as_array().context("云端文件列表无效")? {
                if item["file"].is_object() {
                    names.push(field(item, "name")?.into());
                }
            }
            let Some(next) = v["@odata.nextLink"].as_str() else {
                return Ok(names);
            };
            path = safe_url(next, true)?[url::Position::BeforePath..].to_owned();
        }
        bail!("OneDrive 文件列表过长")
    }
    fn get(&self, name: &str, limit: usize) -> Result<Vec<u8>> {
        self.request(&self.path(name)?, "GET", &[], limit)
    }
    fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        self.request(&self.path(name)?, "PUT", bytes, SMALL)?;
        Ok(())
    }
}

#[test]
fn refresh_credential_is_local_and_encrypted() -> Result<()> {
    let root = std::env::temp_dir().join(format!("gv-credential-test-{}", device_id()?));
    fs::create_dir(&root)?;
    let c = Credential {
        client: device_id()?,
        account: device_id()?,
        refresh: "offline-test-placeholder".into(),
    };
    c.store(&root)?;
    let data = fs::read(root.join("onedrive.bin"))?;
    assert!(
        !data
            .windows(c.refresh.len())
            .any(|b| b == c.refresh.as_bytes())
    );
    let plain: Credential = serde_json::from_slice(&steam_net::protect(&data, false)?)?;
    assert_eq!(plain.refresh, c.refresh);
    assert!(!root.join("onedrive.tmp").exists());
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn urls_and_public_ids() {
    assert!(valid_id("12345678-aaaa-aaaa-aaaa-123456789abc"));
    assert!(!valid_id("secret"));
    assert!(safe_url("https://graph.microsoft.com/v1.0/me/drive/next", true).is_ok());
    assert!(safe_url("https://tenant-my.sharepoint.com/a?b=x", false).is_ok());
    for url in [
        "https://evilsharepoint.com/a",
        "https://graph.microsoft.com.example.org/v1.0/me",
        "http://x.1drv.com/a",
        "https://user@x.1drv.com/a",
        "https://127.0.0.1/a",
    ] {
        assert!(safe_url(url, false).is_err() && safe_url(url, true).is_err());
    }
}
