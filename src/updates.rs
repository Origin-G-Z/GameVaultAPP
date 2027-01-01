//! GitHub Releases integration. The WebView never supplies a download URL, hash or destination.
use super::*;
use std::{
    io::Write,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
};
use url::Url;
use windows_sys::Win32::{Security::Cryptography::*, Storage::FileSystem::*};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
pub const RELEASES: &str = "https://github.com/Origin-G-Z/GameVaultAPP/releases";
const API: &str = "/repos/Origin-G-Z/GameVaultAPP/releases";
const LIMIT: usize = 96 * 1024 * 1024;
type Version = [u16; 3];

fn version(tag: &str) -> Option<Version> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let part = parts.next()?;
        if (part.len() > 1 && part.starts_with('0')) || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *n = part.parse().ok()?;
    }
    parts.next().is_none().then_some(numbers)
}

#[derive(Debug, Clone, Serialize)]
pub struct Release {
    version: String,
    notes: String,
    size: usize,
    #[serde(skip)]
    asset: u64,
    #[serde(skip)]
    digest: String,
    compatible: bool,
}
fn parse_release(v: &Value) -> Result<Option<Release>> {
    if v["draft"] == true || v["prerelease"] == true {
        return Ok(None);
    }
    let tag = v["tag_name"].as_str().context("发布信息缺少版本号")?;
    let ver = version(tag).context("无法识别发布版本号")?;
    if ver <= version(CURRENT).unwrap() {
        return Ok(None);
    }
    let name = tag.trim_start_matches('v').to_string();
    let mut release = Release {
        version: name.clone(),
        notes: v["body"]
            .as_str()
            .unwrap_or("")
            .chars()
            .take(4000)
            .collect(),
        asset: 0,
        size: 0,
        digest: String::new(),
        compatible: false,
    };
    let filenames = [
        format!("GameVault-{name}-x64.exe"),
        format!("GameVault-v{name}-x64.exe"),
        "GameVault.exe".to_string(),
    ];
    if let Some(assets) = v["assets"].as_array() {
        for file in filenames {
            let Some(a) = assets
                .iter()
                .find(|a| a["name"] == file && a["state"] == "uploaded")
            else {
                continue;
            };
            let hash = a["digest"]
                .as_str()
                .and_then(|s| s.strip_prefix("sha256:"))
                .unwrap_or_default();
            let size = a["size"].as_u64().unwrap_or_default();
            let id = a["id"].as_u64().unwrap_or_default();
            let expected = format!("{RELEASES}/download/{tag}/{file}");
            if hash.len() != 64
                || !hash.bytes().all(|b| b.is_ascii_hexdigit())
                || size == 0
                || size > LIMIT as u64
                || id == 0
                || a["browser_download_url"] != expected
            {
                continue;
            }
            release.asset = id;
            release.size = size as usize;
            release.digest = hash.to_ascii_lowercase();
            release.compatible = true;
            break;
        }
    }
    Ok(Some(release))
}
#[derive(Debug)]
pub enum Outcome {
    NoRelease,
    Current,
    New(Release),
}
fn latest_tag(location: &str) -> Result<Option<&str>> {
    if location.trim_end_matches('/') == RELEASES {
        return Ok(None);
    }
    let tag = location
        .strip_prefix(RELEASES)
        .and_then(|s| s.strip_prefix("/tag/"))
        .context("无法识别 GitHub 发布页")?;
    ensure!(version(tag).is_some(), "发布标签不是正式版本");
    Ok(Some(tag))
}
// The public latest-release route is enough on most launches. Only request
// asset metadata for a newer version or when the public route is unavailable.
fn check() -> Result<Outcome> {
    let page = crate::http::request(
        "github.com",
        "/Origin-G-Z/GameVaultAPP/releases/latest",
        "Accept: text/html\r\n",
        "",
        2 * 1024 * 1024,
        true,
        |_| true,
    );
    if let Ok(page) = page
        && let Some(url) = page.redirect
        && let Ok(tag) = latest_tag(&url)
    {
        let Some(tag) = tag else {
            return Ok(Outcome::NoRelease);
        };
        if version(tag) <= version(CURRENT) {
            return Ok(Outcome::Current);
        }
        return match check_api(&format!("/tags/{tag}")) {
            Ok(Outcome::New(release)) if version(&release.version) == version(tag) => {
                Ok(Outcome::New(release))
            }
            _ => Ok(Outcome::New(Release {
                version: tag.trim_start_matches('v').into(),
                asset: 0,
                size: 0,
                digest: String::new(),
                compatible: false,
                notes: "暂时无法验证更新文件。请稍后重新检查或查看 GitHub 发布页。".into(),
            })),
        };
    }
    check_api("/latest")
}
fn check_api(endpoint: &str) -> Result<Outcome> {
    let request = |relative: &str| {
        crate::http::request(
            "api.github.com",
            &format!("{API}{relative}"),
            "Accept: application/vnd.github+json\r\n",
            "",
            2 * 1024 * 1024,
            false,
            |_| true,
        )
    };
    let response = request(endpoint)?;
    match response.code {
        404 => {
            let listing = request("?per_page=1")?;
            ensure!(
                listing.code == 200 && serde_json::from_slice::<Value>(&listing.body)?.is_array(),
                "无法访问更新仓库"
            );
            Ok(Outcome::NoRelease)
        }
        200 => parse_release(
            &serde_json::from_slice(&response.body).context("无法读取 GitHub 发布信息")?,
        )
        .map(|release| release.map(Outcome::New).unwrap_or(Outcome::Current)),
        403 | 429 => bail!("GitHub 暂时限制了请求，请稍后重试"),
        code => bail!("GitHub 检查失败（HTTP {code}）"),
    }
}

fn redirect_target(location: &str) -> Result<(String, String)> {
    let url = Url::parse(location).context("无效的下载地址")?;
    let host = url.host_str().context("下载地址缺少主机名")?;
    ensure!(
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url.fragment().is_none()
            && matches!(
                host,
                "release-assets.githubusercontent.com"
                    | "objects.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            ),
        "更新下载地址未通过验证"
    );
    Ok((
        host.to_string(),
        url[url::Position::BeforePath..].to_owned(),
    ))
}

fn download(
    release: &Release,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u8),
) -> Result<Vec<u8>> {
    ensure!(
        release.compatible && release.size <= LIMIT,
        "该版本没有兼容的更新文件"
    );
    let mut host = "api.github.com".to_string();
    let mut path = format!("{API}/assets/{}", release.asset);
    let mut last = 0;
    for _ in 0..4 {
        ensure!(!cancel.load(Ordering::Relaxed), "下载已取消");
        let response = crate::http::request(
            &host,
            &path,
            "Accept: application/octet-stream\r\n",
            "",
            release.size,
            false,
            |size| {
                let percent = (size * 100 / release.size) as u8;
                if percent > last {
                    last = percent;
                    progress(percent)
                }
                !cancel.load(Ordering::Relaxed)
            },
        )?;
        if let Some(target) = response.redirect {
            (host, path) = redirect_target(&target)?;
            continue;
        }
        ensure!(
            response.code == 200,
            "下载更新失败（HTTP {}）",
            response.code
        );
        verify_bytes(release, &response.body)?;
        return Ok(response.body);
    }
    bail!("下载重定向过多")
}
pub(crate) fn sha256(bytes: &[u8]) -> Result<String> {
    let mut output = [0u8; 32];
    unsafe {
        let mut alg = null_mut();
        ensure!(
            BCryptOpenAlgorithmProvider(&mut alg, BCRYPT_SHA256_ALGORITHM, null(), 0) >= 0,
            "无法初始化 SHA-256"
        );
        let rc = BCryptHash(
            alg,
            null(),
            0,
            bytes.as_ptr(),
            bytes.len() as u32,
            output.as_mut_ptr(),
            32,
        );
        BCryptCloseAlgorithmProvider(alg, 0);
        ensure!(rc >= 0, "无法校验文件");
    }
    Ok(output.iter().map(|b| format!("{b:02x}")).collect())
}
fn verify_bytes(release: &Release, bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.len() == release.size && bytes.len() <= LIMIT,
        "下载文件大小不符"
    );
    ensure!(
        sha256(bytes)? == release.digest,
        "SHA-256 校验失败，已放弃更新"
    );
    ensure!(
        bytes.starts_with(b"MZ") && bytes.len() >= 64,
        "不是有效的 Windows 程序"
    );
    let offset = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
    ensure!(
        bytes.get(offset..offset + 6) == Some(b"PE\0\0\x64\x86"),
        "更新文件不是 Windows x64 程序"
    );
    Ok(())
}
fn verify_product(path: &Path, expected: Version) -> Result<()> {
    let name = wide(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), null_mut());
        ensure!((1..=1024 * 1024).contains(&size), "无法识别程序版本资源");
        let mut data = vec![0u8; size as usize];
        ensure!(
            GetFileVersionInfoW(name.as_ptr(), 0, size, data.as_mut_ptr().cast()) != 0,
            "读取程序版本失败"
        );
        let mut ptr = null_mut();
        let mut len = 0;
        ensure!(
            VerQueryValueW(
                data.as_ptr().cast(),
                wide(r"\").as_ptr(),
                &mut ptr,
                &mut len
            ) != 0
                && len as usize >= std::mem::size_of::<VS_FIXEDFILEINFO>()
                && !ptr.is_null(),
            "缺少程序版本"
        );
        let info = std::ptr::read_unaligned(ptr.cast::<VS_FIXEDFILEINFO>());
        let [a, b, c] = expected;
        ensure!(
            info.dwFileVersionMS == ((a as u32) << 16 | b as u32)
                && info.dwFileVersionLS == (c as u32) << 16,
            "程序版本与发布标签不一致"
        );
        ensure!(
            VerQueryValueW(
                data.as_ptr().cast(),
                wide(r"\StringFileInfo\040904B0\ProductName").as_ptr(),
                &mut ptr,
                &mut len
            ) != 0
                && !ptr.is_null()
                && len > 0
                && len < 256,
            "无法确认产品名称"
        );
        let text =
            String::from_utf16_lossy(std::slice::from_raw_parts(ptr.cast::<u16>(), len as usize));
        ensure!(
            text.trim_end_matches('\0') == "GameVault",
            "更新文件不属于 GameVault"
        );
    }
    Ok(())
}
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    let (from, to) = (wide(from), wide(to));
    let start = Instant::now();
    loop {
        if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) } != 0 {
            return Ok(());
        }
        let e = std::io::Error::last_os_error();
        if start.elapsed() >= Duration::from_millis(800) || e.raw_os_error() != Some(32) {
            return Err(e);
        }
        thread::sleep(Duration::from_millis(100))
    }
}
// Use sibling paths to keep all renames on the same volume. Never overwrite a
// preexisting backup, and restore the old path if promotion or startup fails.
fn replace(
    current: &Path,
    staged: &Path,
    backup: &Path,
    start: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    move_new(current, backup).context("原程序被占用或目录不可写")?;
    if let Err(e) = move_new(staged, current) {
        move_new(backup, current).with_context(|| format!("请从 {} 恢复旧版", backup.display()))?;
        bail!("无法替换程序，已还原旧版：{e}")
    }
    if let Err(e) = start(current) {
        move_new(current, staged)
            .and_then(|_| move_new(backup, current))
            .with_context(|| format!("请从 {} 恢复旧版", backup.display()))?;
        bail!("启动更新失败，已还原旧版：{e}")
    }
    Ok(())
}
fn install(release: &Release, bytes: &[u8], restart: bool) -> Result<()> {
    let current = std::env::current_exe()?;
    verify_product(&current, version(CURRENT).unwrap())
        .context("当前程序文件已变更，请重新启动后检查")?;
    let dir = current.parent().context("无法识别安装目录")?;
    let tag = version(&release.version).context("版本号无效")?;
    ensure!(tag > version(CURRENT).unwrap(), "此版本无需更新");
    let stamp = millis();
    let staged = dir.join(format!(".GameVault-{stamp}.new.exe"));
    let backup = dir.join(format!("GameVault-{CURRENT}-{stamp}.previous.exe"));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&staged)
        .context("无法写入程序目录，可从发布页手动更新")?;
    let res = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        verify_bytes(release, &fs::read(&staged)?)?;
        verify_product(&staged, tag)?;
        replace(&current, &staged, &backup, |path| {
            if !restart {
                return Ok(());
            }
            Command::new(path)
                .arg("--after-update")
                .current_dir(dir)
                .spawn()?;
            Ok(())
        })
    })();
    if res.is_err() {
        let _ = fs::remove_file(&staged);
    }
    res
}
#[derive(Debug)]
pub enum Event {
    Checked(u64, Result<Outcome, String>),
    Progress(u64, u8),
    Downloaded(u64, Result<Vec<u8>, String>),
}
#[derive(Default)]
pub struct Updater {
    pub enabled: bool,
    pub on_exit: bool,
    due: Option<Instant>,
    pub automatic: bool,
    generation: u64,
    phase: &'static str,
    release: Option<Release>,
    bytes: Option<Vec<u8>>,
    percent: u8,
    error: String,
    cancel: Arc<AtomicBool>,
    checked: u64,
}
impl Updater {
    pub fn status(&self) -> String {
        json!({"current":CURRENT,"phase":if self.phase.is_empty(){"idle"}else{self.phase},"release":self.release,"percent":self.percent,
            "error":self.error,"checked":self.checked,"automatic":self.automatic}).to_string()
    }
    pub fn configure(&mut self, enabled: bool, install: bool, p: &Proxy) {
        let initial = enabled && !self.enabled;
        let was_install = self.on_exit;
        self.enabled = enabled;
        self.on_exit = enabled && install;
        if !enabled {
            self.due = None;
        }
        if self.automatic
            && (!enabled
                || (!self.on_exit && was_install && matches!(self.phase, "downloading" | "ready")))
        {
            self.cancel();
        }
        if initial {
            self.check(true, p);
        }
        if self.on_exit && !was_install && self.phase == "available" {
            self.start_download(true, p);
        }
    }
    pub fn wake_at(&self) -> Option<Instant> {
        self.due
            .filter(|_| self.enabled && !matches!(self.phase, "ready" | "checking" | "downloading"))
    }
    pub fn due_now(&self) -> bool {
        self.wake_at().is_some_and(|t| Instant::now() >= t)
    }
    pub fn should_install(&self) -> bool {
        self.enabled
            && self.on_exit
            && self.automatic
            && self.phase == "ready"
            && self.bytes.is_some()
    }
    pub fn after_check(&mut self, p: &Proxy) {
        if self.on_exit && self.automatic && self.phase == "available" && self.error.is_empty() {
            self.start_download(true, p);
        }
    }
    pub fn check(&mut self, auto: bool, p: &Proxy) {
        if (auto && !self.enabled) || matches!(self.phase, "checking" | "downloading" | "ready") {
            return;
        }
        self.automatic = auto;
        self.due = self
            .enabled
            .then(|| Instant::now() + Duration::from_secs(6 * 3600));
        self.generation += 1;
        let serial = self.generation;
        self.error.clear();
        self.phase = "checking";
        self.percent = 0;
        self.release = None;
        let proxy = p.clone();
        thread::spawn(move || {
            let result = check().map_err(|e| e.to_string());
            let _ = proxy.send_event(EventMsg::Update(Event::Checked(serial, result)));
        });
    }
    pub fn download(&mut self, p: &Proxy) {
        self.start_download(false, p)
    }
    fn start_download(&mut self, automatic: bool, p: &Proxy) {
        if self.phase != "available" {
            return;
        }
        let Some(release) = self.release.clone().filter(|r| r.compatible) else {
            return;
        };
        self.generation += 1;
        self.automatic = automatic;
        self.error.clear();
        self.percent = 0;
        self.phase = "downloading";
        self.cancel = Arc::new(AtomicBool::new(false));
        let flag = self.cancel.clone();
        let serial = self.generation;
        let proxy = p.clone();
        thread::spawn(move || {
            let result = download(&release, &flag, |percent| {
                let _ = proxy.send_event(EventMsg::Update(Event::Progress(serial, percent)));
            })
            .map_err(|e| e.to_string());
            let _ = proxy.send_event(EventMsg::Update(Event::Downloaded(serial, result)));
        });
    }
    pub fn cancel(&mut self) {
        self.generation += 1;
        self.cancel.store(true, Ordering::Relaxed);
        self.bytes = None;
        self.error.clear();
        self.automatic = false;
        self.percent = 0;
        self.phase = if self.release.is_some() {
            "available"
        } else {
            "idle"
        }
    }
    pub fn receive(&mut self, event: Event) -> bool {
        match event {
            Event::Checked(n, response) if n == self.generation && self.phase == "checking" => {
                self.checked = now();
                match response {
                    Ok(Outcome::New(release)) => {
                        self.release = Some(release);
                        self.phase = "available"
                    }
                    Ok(Outcome::Current) => self.phase = "current",
                    Ok(Outcome::NoRelease) => self.phase = "empty",
                    Err(error) => {
                        if self.enabled {
                            self.due = Some(Instant::now() + Duration::from_secs(15 * 60));
                        }
                        self.error = error;
                        self.phase = "failed"
                    }
                }
            }
            Event::Progress(n, progress) if n == self.generation && self.phase == "downloading" => {
                self.percent = progress
            }
            Event::Downloaded(n, result) if n == self.generation && self.phase == "downloading" => {
                match result {
                    Ok(bytes) => {
                        self.bytes = Some(bytes);
                        self.phase = "ready"
                    }
                    Err(e) => {
                        self.phase = "available";
                        self.error = e;
                        if self.enabled {
                            self.due = Some(Instant::now() + Duration::from_secs(15 * 60));
                        }
                    }
                }
            }
            _ => return false,
        }
        true
    }
    pub fn can_install(&mut self, can_restart: bool) -> bool {
        if self.phase != "ready" {
            return false;
        }
        if !can_restart {
            self.error = "请先保存助手笔记、退出正在计时的游戏并等待其他操作完成。".into();
            return false;
        }
        self.bytes.is_some() && self.release.is_some()
    }
    pub fn install(&mut self, restart: bool) -> bool {
        if self.phase == "ready"
            && let (Some(release), Some(bytes)) = (&self.release, &self.bytes)
        {
            match install(release, bytes, restart) {
                Ok(()) => return true,
                Err(e) => {
                    // A failed unattended install must not prevent subsequent exits.
                    self.automatic = false;
                    self.error = e.to_string()
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> Value {
        json!({"draft":false,"prerelease":false,"tag_name":"v12.0.1","body":"<test>",
        "assets":[{"id":17,"name":"GameVault.exe","state":"uploaded","size":1024,"digest":format!("sha256:{}","a".repeat(64)),
        "browser_download_url":format!("{RELEASES}/download/v12.0.1/GameVault.exe")}]})
    }
    #[test]
    fn opt_in_is_persistent() -> Result<()> {
        let mut old: Library = serde_json::from_value(json!({"player":"原设置"}))?;
        assert!(!Library::default().auto_update && !old.auto_update && !Updater::default().enabled);
        old.apply(
            Path::new("."),
            &json!({"action":"autoUpdate","on":true}),
            None,
        )?;
        let mut saved: Library = serde_json::from_slice(&serde_json::to_vec(&old)?)?;
        assert!(saved.auto_update);
        assert!(!saved.auto_install);
        saved.apply(
            Path::new("."),
            &json!({"action":"autoInstall","on":true}),
            None,
        )?;
        assert!(saved.auto_install);
        assert_eq!(saved.player, "原设置");
        saved.apply(
            Path::new("."),
            &json!({"action":"autoUpdate","on":false}),
            None,
        )?;
        assert!(!saved.auto_update && !saved.auto_install);
        assert!(
            saved
                .apply(
                    Path::new("."),
                    &json!({"action":"autoInstall","on":true}),
                    None
                )
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn schedule_and_automatic_promotion_require_opt_in_and_idle() -> Result<()> {
        let mut up = Updater {
            phase: "checking",
            automatic: true,
            enabled: true,
            due: Some(Instant::now()),
            ..Default::default()
        };
        assert!(!up.due_now());
        assert!(up.receive(Event::Checked(0, Err("offline".into()))));
        let due = up.wake_at().unwrap();
        assert!(due > Instant::now() + Duration::from_secs(14 * 60));
        assert!(!up.due_now());
        up.due = Some(Instant::now());
        assert!(up.due_now());
        up.phase = "checking";
        let release = parse_release(&fixture())?.unwrap();
        assert!(up.receive(Event::Checked(0, Ok(Outcome::New(release)))));
        assert!(!up.receive(Event::Downloaded(0, Ok(vec![1]))));
        up.phase = "downloading";
        assert!(up.receive(Event::Downloaded(0, Ok(vec![1]))));
        assert!(!up.should_install());
        up.on_exit = true;
        assert!(up.should_install() && !up.can_install(false));
        assert!(up.can_install(true) && up.wake_at().is_none());
        up.automatic = false;
        assert!(!up.should_install());
        up.cancel();
        assert!(!up.should_install());
        Ok(())
    }
    #[test]
    fn version_policy() -> Result<()> {
        assert!(latest_tag(RELEASES)?.is_none());
        assert_eq!(
            latest_tag(&format!("{RELEASES}/tag/v2.0.0"))?,
            Some("v2.0.0")
        );
        assert!(latest_tag("https://github.com/other/repo/releases/tag/v2.0.0").is_err());
        assert!(latest_tag(&format!("{RELEASES}/tag/v1.0.0-beta")).is_err());
        assert!(version("v1.10.0") > version("1.9.9"));
        for tag in ["v1.2.3-rc.1", "v1.02.3", "0.4", "../other", "v1.0.0.exe"] {
            assert!(version(tag).is_none())
        }
        let mut f = fixture();
        let valid = parse_release(&f)?.unwrap();
        assert!(valid.compatible);
        assert_eq!(valid.size, 1024);
        f["draft"] = json!(true);
        assert!(parse_release(&f)?.is_none());
        f["draft"] = json!(false);
        f["prerelease"] = json!(true);
        assert!(parse_release(&f)?.is_none());
        f["prerelease"] = json!(false);
        for t in [CURRENT, "v0.0.1"] {
            f["tag_name"] = json!(t);
            assert!(parse_release(&f)?.is_none())
        }
        Ok(())
    }
    #[test]
    fn rejects_unknown_assets_and_redirects() -> Result<()> {
        for (k, value) in [
            (
                "browser_download_url",
                json!("https://example.org/file.exe"),
            ),
            ("name", json!("unexpected.exe")),
            ("digest", Value::Null),
            ("size", json!(LIMIT + 1)),
            ("state", json!("new")),
        ] {
            let mut f = fixture();
            f["assets"][0][k] = value;
            assert!(!parse_release(&f)?.unwrap().compatible);
        }
        for link in [
            "https://release-assets.githubusercontent.com.invalid/file",
            "http://objects.githubusercontent.com/f",
            "https://identity@objects.githubusercontent.com/f",
            "file:///C:/file.exe",
        ] {
            assert!(redirect_target(link).is_err())
        }
        assert_eq!(
            redirect_target("https://release-assets.githubusercontent.com/path?s=test%2F")?.1,
            "/path?s=test%2F"
        );
        Ok(())
    }
    #[test]
    fn validates_binary_and_version() -> Result<()> {
        let exe = std::env::current_exe()?;
        let mut body = fs::read(&exe)?;
        let mut release = parse_release(&fixture())?.unwrap();
        release.size = body.len();
        release.digest = sha256(&body)?;
        verify_bytes(&release, &body)?;
        verify_product(&exe, version(CURRENT).unwrap())?;
        assert!(verify_product(&exe, [99, 99, 99]).is_err());
        body[10] ^= 1;
        assert!(verify_bytes(&release, &body).is_err());
        assert!(verify_bytes(&release, &body[..100]).is_err());
        Ok(())
    }
    #[test]
    fn safe_replacement_and_rollback() -> Result<()> {
        let root =
            std::env::temp_dir().join(format!("gv-swap-{}-{}", std::process::id(), millis()));
        fs::create_dir(&root)?;
        let file = root.join("GameVault.exe");
        let tmp = root.join("stage.exe");
        let backup = root.join("previous.exe");
        fs::write(&file, b"old")?;
        assert!(replace(&file, &tmp, &backup, |_| panic!()).is_err());
        assert_eq!(fs::read(&file)?, b"old");
        fs::write(&tmp, b"new")?;
        assert!(replace(&file, &tmp, &backup, |_| bail!("test failure")).is_err());
        assert_eq!(fs::read(&file)?, b"old");
        replace(&file, &tmp, &backup, |p| {
            assert_eq!(fs::read(p)?, b"new");
            Ok(())
        })?;
        assert_eq!(fs::read(&backup)?, b"old");
        assert_eq!(fs::read(&file)?, b"new");
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn running_windows_image_can_be_replaced() -> Result<()> {
        use std::process::Stdio;
        if std::env::var_os("GV_HOLD_TEST_IMAGE").is_some() {
            std::io::stdin().read_line(&mut String::new())?;
            return Ok(());
        }
        let root =
            std::env::temp_dir().join(format!("gv-test-live-{}-{}", std::process::id(), millis()));
        fs::create_dir(&root)?;
        let file = root.join("GameVault.exe");
        let staged = root.join("next.exe");
        let backup = root.join("previous.exe");
        fs::copy(std::env::current_exe()?, &file)?;
        fs::copy(&file, &staged)?;
        let mut running = Command::new(&file)
            .args([
                "--exact",
                "updates::tests::running_windows_image_can_be_replaced",
            ])
            .env("GV_HOLD_TEST_IMAGE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()?;
        ensure!(
            running.try_wait()?.is_none(),
            "test image exited before replacement"
        );
        let swapped = replace(&file, &staged, &backup, |exe| {
            verify_product(exe, version(CURRENT).unwrap())?;
            let status = Command::new(exe)
                .arg("--list")
                .stdout(Stdio::null())
                .status()?;
            ensure!(status.success(), "replacement did not start");
            Ok(())
        });
        drop(running.stdin.take());
        ensure!(running.wait()?.success(), "previous process failed to exit");
        swapped?;
        assert!(backup.is_file() && file.is_file() && !staged.exists());
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn cancelled_response_cannot_trigger_update() -> Result<()> {
        let mut state = Updater {
            phase: "checking",
            ..Updater::default()
        };
        let release = parse_release(&fixture())?.unwrap();
        assert!(state.receive(Event::Checked(0, Ok(Outcome::New(release)))));
        state.phase = "downloading";
        assert!(state.receive(Event::Downloaded(0, Ok(vec![1]))));
        assert!(!state.can_install(false));
        assert!(state.error.contains("笔记"));
        state.cancel();
        assert!(!state.receive(Event::Downloaded(0, Ok(vec![1]))));
        assert!(state.bytes.is_none());
        Ok(())
    }
    #[test]
    #[ignore = "live GitHub public release metadata"]
    fn github_live() -> Result<()> {
        let response = check()?;
        println!(
            "GitHub: {}",
            match response {
                Outcome::NoRelease => "no release",
                Outcome::New(_) => "new version",
                Outcome::Current => "up to date",
            }
        );
        Ok(())
    }
}
