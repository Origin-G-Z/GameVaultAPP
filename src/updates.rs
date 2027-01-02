//! GitHub Releases integration. The WebView never supplies a download URL, hash or destination.
use super::*;
use std::{
    io::Write,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
};
use url::Url;
use windows_sys::Win32::{Security::Cryptography::*, Storage::FileSystem::*};

mod network;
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
    download_url: String,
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
        download_url: String::new(),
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
            release.download_url = expected;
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
fn check(cancel: &AtomicBool, until: Instant) -> Result<Outcome> {
    let client = network::Client::new(cancel, until)?;
    if let Ok(url) = client.latest()
        && let Ok(tag) = latest_tag(&url)
    {
        let Some(tag) = tag else {
            return Ok(Outcome::NoRelease);
        };
        if version(tag) <= version(CURRENT) {
            return Ok(Outcome::Current);
        }
        return match check_api(&client, &format!("/tags/{tag}"))? {
            Outcome::New(release) if version(&release.version) == version(tag) => {
                Ok(Outcome::New(release))
            }
            _ => bail!("GitHub 发布信息尚未同步，请稍后重试"),
        };
    }
    check_api(&client, "/latest")
}
fn check_api(client: &network::Client<'_>, endpoint: &str) -> Result<Outcome> {
    let (code, body) = client.metadata(endpoint)?;
    match code {
        404 => {
            let (code, listing) = client.metadata("?per_page=1")?;
            ensure!(
                code == 200 && serde_json::from_slice::<Value>(&listing)?.is_array(),
                "无法访问更新仓库"
            );
            Ok(Outcome::NoRelease)
        }
        200 => parse_release(&serde_json::from_slice(&body).context("无法读取 GitHub 发布信息")?)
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
    Progress(u64, network::Progress),
    Interrupted(u64, Vec<u8>, String),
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
    partial: Vec<u8>,
    partial_digest: String,
    received: usize,
    speed: usize,
    attempt: u8,
    started: Option<Instant>,
    last_progress: Option<Instant>,
    pulse: Option<Instant>,
    error: String,
    cancel: Arc<AtomicBool>,
    checked: u64,
}
impl Updater {
    pub fn status(&self) -> String {
        let elapsed = |at: Option<Instant>| at.map_or(0, |t| t.elapsed().as_secs());
        let size = self.release.as_ref().map_or(0, |r| r.size);
        let percent = if self.phase == "ready" {
            100
        } else if size == 0 {
            0
        } else {
            (self.received * 100 / size).min(99)
        };
        json!({"current":CURRENT,"phase":if self.phase.is_empty(){"idle"}else{self.phase},"release":self.release,"percent":percent,
            "received":self.received,"speed":self.speed,"attempt":self.attempt,"elapsed":elapsed(self.started),"idle":elapsed(self.last_progress),
            "resumable":self.phase=="available"&&!self.partial.is_empty(),"error":self.error,"checked":self.checked,"automatic":self.automatic}).to_string()
    }
    fn begin(&mut self) -> Arc<AtomicBool> {
        let now = Instant::now();
        self.cancel = Arc::new(AtomicBool::new(false));
        self.started = Some(now);
        self.last_progress = Some(now);
        self.pulse = Some(now + Duration::from_secs(1));
        self.speed = 0;
        self.attempt = 1;
        self.received = if self.phase == "downloading" {
            self.partial.len()
        } else {
            0
        };
        self.cancel.clone()
    }
    fn finish(&mut self) {
        self.started = None;
        self.last_progress = None;
        self.pulse = None;
        self.speed = 0;
    }
    // The UI also owns a deadline, independent of OS callbacks. A late
    // response from a timed-out worker must never promote an installer.
    pub fn tick(&mut self, now: Instant) -> bool {
        let Some(started) = self.started else {
            return false;
        };
        let checking = self.phase == "checking";
        let timeout = if checking {
            network::CHECK
        } else {
            network::DOWNLOAD
        };
        let stalled = !checking
            && self
                .last_progress
                .is_some_and(|last| now >= last + network::STALL + Duration::from_secs(5));
        if stalled || now >= started + timeout + Duration::from_secs(1) {
            self.cancel.store(true, Ordering::Release);
            self.generation += 1;
            self.finish();
            self.phase = if checking { "failed" } else { "available" };
            self.received = 0;
            self.error = if stalled {
                "更新下载长时间无响应，已停止，请重试"
            } else {
                "网络请求超时，请检查网络后重试"
            }
            .into();
            if self.enabled {
                self.due = Some(now + Duration::from_secs(900));
            }
            return true;
        }
        if self.pulse.is_some_and(|p| p <= now) {
            self.pulse = Some(now + Duration::from_secs(1));
            return true;
        }
        false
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
        self.pulse.or_else(|| {
            self.due.filter(|_| {
                self.enabled && !matches!(self.phase, "ready" | "checking" | "downloading")
            })
        })
    }
    pub fn due_now(&self) -> bool {
        self.started.is_none() && self.wake_at().is_some_and(|t| Instant::now() >= t)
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
        let flag = self.begin();
        let until = Instant::now() + network::CHECK;
        self.release = None;
        let proxy = p.clone();
        thread::spawn(move || {
            let result = check(&flag, until).map_err(|e| e.to_string());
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
        self.phase = "downloading";
        let flag = self.begin();
        let mut bytes = std::mem::take(&mut self.partial);
        let until = Instant::now() + network::DOWNLOAD;
        let serial = self.generation;
        let proxy = p.clone();
        thread::spawn(move || {
            let result = network::download(&release, &flag, until, &mut bytes, |progress| {
                let _ = proxy.send_event(EventMsg::Update(Event::Progress(serial, progress)));
            });
            if flag.load(Ordering::Acquire) {
                return;
            }
            let event = match result {
                Ok(()) => Event::Downloaded(serial, Ok(bytes)),
                Err(e) if !bytes.is_empty() && bytes.len() < release.size => {
                    Event::Interrupted(serial, bytes, e.to_string())
                }
                Err(e) => Event::Downloaded(serial, Err(e.to_string())),
            };
            let _ = proxy.send_event(EventMsg::Update(event));
        });
    }
    pub fn cancel(&mut self) {
        self.generation += 1;
        self.cancel.store(true, Ordering::Relaxed);
        self.bytes = None;
        self.error.clear();
        self.automatic = false;
        self.partial = Vec::new();
        self.partial_digest.clear();
        self.received = 0;
        self.finish();
        self.phase = if self.release.is_some() {
            "available"
        } else {
            "idle"
        }
    }
    pub fn receive(&mut self, event: Event) -> bool {
        match event {
            Event::Checked(n, response) if n == self.generation && self.phase == "checking" => {
                self.finish();
                self.checked = now();
                if let Ok(ref outcome) = response {
                    if matches!(outcome,Outcome::New(r) if r.compatible&&r.digest==self.partial_digest&&self.partial.len()<r.size)
                    {
                        self.received = self.partial.len();
                    } else {
                        self.partial = Vec::new();
                        self.partial_digest.clear();
                    }
                }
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
                self.last_progress = Some(Instant::now());
                self.received = progress.received;
                self.attempt = progress.attempt;
                self.speed = progress.speed;
            }
            Event::Interrupted(n, bytes, error)
                if n == self.generation && self.phase == "downloading" =>
            {
                if let Some(release) = &self.release {
                    self.partial_digest = release.digest.clone();
                }
                self.partial = bytes;
                return self.receive(Event::Downloaded(n, Err(error)));
            }
            Event::Downloaded(n, result) if n == self.generation && self.phase == "downloading" => {
                self.finish();
                match result {
                    Ok(bytes) => {
                        self.bytes = Some(bytes);
                        self.phase = "ready"
                    }
                    Err(e) => {
                        self.phase = "available";
                        self.received = self.partial.len();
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
    fn watchdog_works_without_auto_checks_and_discards_late_events() -> Result<()> {
        for (phase, limit) in [
            ("checking", network::CHECK),
            ("downloading", network::STALL + Duration::from_secs(5)),
        ] {
            let mut up = Updater {
                phase,
                ..Default::default()
            };
            if phase == "downloading" {
                up.release = parse_release(&fixture())?;
            }
            let token = up.begin();
            let t = up.started.unwrap();
            assert!(up.wake_at().is_some() && !up.due_now());
            assert!(up.tick(t + limit + Duration::from_secs(1)));
            assert!(token.load(Ordering::Acquire));
            assert!(up.wake_at().is_none() && !up.error.is_empty());
            assert!(!up.receive(Event::Downloaded(0, Ok(vec![12]))));
            assert!(!up.receive(Event::Checked(0, Ok(Outcome::Current))));
            assert!(!up.should_install() && up.bytes.is_none());
        }
        Ok(())
    }
    #[test]
    fn partial_bytes_are_never_installable_or_reused_for_another_digest() -> Result<()> {
        let release = parse_release(&fixture())?.unwrap();
        let mut up = Updater {
            enabled: true,
            on_exit: true,
            automatic: true,
            phase: "downloading",
            release: Some(release.clone()),
            ..Default::default()
        };
        up.begin();
        assert!(up.receive(Event::Interrupted(0, vec![3; 42], "offline".into())));
        let status: Value = serde_json::from_str(&up.status())?;
        assert_eq!(status["received"], 42);
        assert_eq!(status["resumable"], true);
        assert!(!up.can_install(true) && !up.should_install());
        up.phase = "checking";
        assert!(up.receive(Event::Checked(0, Ok(Outcome::New(release.clone())))));
        assert_eq!(up.partial.len(), 42);
        let mut other = release;
        other.digest = "b".repeat(64);
        up.phase = "checking";
        assert!(up.receive(Event::Checked(0, Ok(Outcome::New(other)))));
        assert!(up.partial.is_empty());
        up.phase = "downloading";
        let token = up.begin();
        up.cancel();
        assert!(token.load(Ordering::Acquire));
        assert!(!up.receive(Event::Interrupted(0, vec![3; 42], "offline".into())));
        assert!(up.partial.is_empty());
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
        let response = check(&AtomicBool::new(false), Instant::now() + network::CHECK)?;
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
