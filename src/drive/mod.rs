//! OneDrive jobs use a dedicated network thread. Only the library worker
//! applies results, against the latest state rather than a stale clone.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use sync::keys;
use updates::sha256;
mod archive;
mod graph;
mod sync;
#[cfg(test)]
mod tests;

#[derive(Clone, Serialize, Deserialize)]
struct Previous {
    label: String,
    text: String,
    at: u64,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct State {
    client: String,
    account: String,
    device: String,
    enabled: bool,
    synced: u64,
    skipped: usize,
    upload_error: Option<String>,
    files: HashMap<String, Vec<archive::File>>,
    previous: Vec<Previous>,
    pub global_rev: u64,
    pub ignore_before: u64,
}
pub fn default_client() -> &'static str {
    option_env!("GAMEVAULT_ONEDRIVE_CLIENT_ID")
        .filter(|s| graph::valid_id(s))
        .unwrap_or("")
}
fn device_id() -> Result<String> {
    use windows_sys::Win32::Security::Cryptography::*;
    let mut bytes = [0u8; 16];
    ensure!(
        unsafe {
            BCryptGenRandom(
                std::ptr::null_mut(),
                bytes.as_mut_ptr(),
                16,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        } == 0,
        "无法创建设备标识"
    );
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn hex(text: &str, n: usize) -> bool {
    text.len() == n && text.bytes().all(|b| b.is_ascii_hexdigit())
}
trait Storage {
    fn list(&self) -> Result<Vec<String>>;
    fn get(&self, name: &str, limit: usize) -> Result<Vec<u8>>;
    fn put(&self, name: &str, bytes: &[u8]) -> Result<()>;
}
struct Task {
    root: PathBuf,
    cancel: Arc<AtomicBool>,
    events: mpsc::Sender<Message>,
}
enum Message {
    Progress(String, String),
    Done(Result<Outcome>),
}
enum Outcome {
    Connected(String, String),
    Synced(sync::Changes),
    Download(archive::Import),
}
impl Task {
    fn report(&self, label: &str, code: &str) {
        let _ = self
            .events
            .send(Message::Progress(label.into(), code.into()));
    }
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "操作已取消");
        Ok(())
    }
    fn run(&self, db: &Library, cmd: &Value) -> Result<Outcome> {
        if cmd["op"] == "login" {
            let client = cmd["client"]
                .as_str()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let account = graph::Graph::login(&client, self)?;
            return Ok(Outcome::Connected(client, account));
        }
        let api = graph::Graph::resume(&db.drive, self)?;
        if cmd["op"] == "download" {
            let id = cmd["id"].as_str().context("请先选择游戏")?;
            let file = db
                .drive
                .files
                .get(id)
                .and_then(|fs| fs.iter().find(|f| cmd["name"] == f.name))
                .context("未找到云端备份，请重新同步")?;
            let (key, _) = archive::File::parse(&file.name).context("云端文件名异常")?;
            ensure!(
                keys(db)?.get(key).is_some_and(|i| i == id),
                "游戏关联已变化，请重新同步"
            );
            let g = db.games.iter().find(|g| g.id == id).context("游戏已移除")?;
            vault::validate(&self.root, &g.save)?;
            self.report("正在下载并校验备份", "");
            let bytes = api.get(&file.name, archive::LIMIT)?;
            self.check()?;
            return Ok(Outcome::Download(archive::Import::prepare(
                &self.root, g, key, file, &bytes,
            )?));
        }
        Ok(Outcome::Synced(sync::exchange(&api, self, db)?))
    }
}

pub struct Service {
    root: PathBuf,
    proxy: Proxy,
    active: Option<(Arc<AtomicBool>, mpsc::Receiver<Message>)>,
    due: Instant,
}
impl Drop for Service {
    fn drop(&mut self) {
        if let Some((flag, _)) = &self.active {
            flag.store(true, Ordering::Relaxed);
        }
    }
}
impl Service {
    pub fn new(root: &Path, proxy: &Proxy) -> Self {
        Self {
            root: root.into(),
            proxy: proxy.clone(),
            active: None,
            due: Instant::now() + Duration::from_secs(4),
        }
    }
    pub fn changed(&mut self) {
        self.due = self.due.min(Instant::now() + Duration::from_secs(8));
    }
    fn report(&self, message: &str, code: &str, error: bool) {
        let _ = self.proxy.send_event(EventMsg::Drive(
            json!({"message":message,"code":code,"error":error,"busy":self.active.is_some()})
                .to_string(),
        ));
    }
    fn persist(&self, db: &mut Library, next: Library) -> Result<()> {
        next.save(&self.root)?;
        *db = next;
        Ok(())
    }
    fn command(&mut self, db: &mut Library, v: &Value) -> Result<()> {
        let op = v["op"].as_str().unwrap_or("");
        if let Some((stop, _)) = &self.active {
            if op == "cancel" {
                stop.store(true, Ordering::Relaxed);
                self.report("正在取消…", "", false);
            }
            return Ok(());
        }
        let mut next = db.clone();
        let state = &mut next.drive;
        match op {
            "login" => ensure!(state.account.is_empty(), "请先断开当前账号"),
            "disconnect" => {
                state.enabled = false;
                state.account.clear();
                state.files.clear();
                state.synced = 0;
                state.skipped = 0;
                state.upload_error = None;
                self.persist(db, next)?;
                for n in ["onedrive.bin", "onedrive.tmp"] {
                    if let Err(e) = fs::remove_file(self.root.join(n))
                        && e.kind() != std::io::ErrorKind::NotFound
                    {
                        bail!("同步已停止，无法删除本机加密凭据，请检查文件权限")
                    }
                }
                self.report("已断开账号，本机与云端数据均保留", "", false);
                return Ok(());
            }
            "forgetNotes" => {
                state.previous.clear();
                self.persist(db, next)?;
                self.report("已清除本机笔记旧稿", "", false);
                return Ok(());
            }
            "pause" => {
                state.enabled = false;
                self.persist(db, next)?;
                self.report("自动同步已暂停", "", false);
                return Ok(());
            }
            "enable" | "sync" | "download" => {
                ensure!(!state.account.is_empty(), "请先连接微软账号");
                if op == "enable" {
                    if state.device.is_empty() {
                        state.device = device_id()?;
                    }
                    state.enabled = true;
                    self.persist(db, next)?;
                } else {
                    ensure!(state.enabled, "请先开启云同步");
                }
            }
            _ => bail!("未知云同步操作"),
        }
        let (events, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let task = Task {
            root: self.root.clone(),
            events,
            cancel: cancel.clone(),
        };
        let snapshot = db.clone();
        let cmd = v.clone();
        thread::Builder::new()
            .name("onedrive".into())
            .spawn(move || {
                let result = task.run(&snapshot, &cmd);
                let _ = task.events.send(Message::Done(result));
            })?;
        self.active = Some((cancel, rx));
        if op != "download" {
            self.due = Instant::now() + Duration::from_secs(300);
        }
        self.report("正在连接微软服务…", "", false);
        Ok(())
    }
    pub fn handle(&mut self, db: &mut Library, v: &Value) {
        if let Err(e) = self.command(db, v) {
            self.report(&e.to_string(), "", true);
        }
    }
    fn finish(&self, db: &mut Library, outcome: Outcome) -> Result<&'static str> {
        let mut next = db.clone();
        let message = match outcome {
            Outcome::Connected(client, account) => {
                next.drive.client = client;
                next.drive.account = account;
                next.drive.enabled = false;
                "已登录，确认同步范围后即可开启"
            }
            Outcome::Synced(changes) => {
                changes.apply(&mut next)?;
                if next.drive.skipped > 0 {
                    "同步完成，部分项目已跳过"
                } else {
                    "同步完成"
                }
            }
            Outcome::Download(item) => {
                item.commit(&self.root, &mut next)?;
                "已下载到本地备份，请确认后再恢复"
            }
        };
        self.persist(db, next)?;
        Ok(message)
    }
    pub fn poll(&mut self, db: &mut Library) -> bool {
        let Some((stop, rx)) = &self.active else {
            if db.drive.enabled && !db.drive.account.is_empty() && Instant::now() >= self.due {
                self.due = Instant::now() + Duration::from_secs(300);
                self.handle(db, &json!({"op":"sync"}));
            }
            return false;
        };
        let result = match rx.try_recv() {
            Ok(Message::Progress(label, code)) => {
                if !stop.load(Ordering::Relaxed) {
                    self.report(&label, &code, false);
                }
                return false;
            }
            Ok(Message::Done(r)) => r,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(_) => Err(anyhow::anyhow!("云同步任务中断，请重试")),
        };
        let cancelled = stop.load(Ordering::Relaxed);
        self.active = None;
        if cancelled {
            if db.drive.account.is_empty() {
                let _ = fs::remove_file(self.root.join("onedrive.bin"));
            }
            self.report("已取消，已传输的云端文件将保留", "", false);
            return false;
        }
        match result.and_then(|out| self.finish(db, out)) {
            Ok(message) => {
                self.report(message, "", false);
                true
            }
            Err(e) => {
                self.report(&e.to_string(), "", true);
                false
            }
        }
    }
}
