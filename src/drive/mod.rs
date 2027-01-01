//! OneDrive file I/O runs on a separate thread. Only the library worker
//! applies results, against the latest state rather than a stale clone.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use sync::keys;
use updates::sha256;
mod archive;
mod folder;
mod sync;
#[cfg(test)]
mod tests;
pub(crate) mod transfer;

#[derive(Clone, Serialize, Deserialize)]
struct Previous {
    label: String,
    text: String,
    at: u64,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct State {
    folder: Option<folder::Folder>,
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
impl State {
    // v0.9.0 enabled a different backend. Never infer folder consent from it.
    pub fn migrate(&mut self) {
        if self.folder.is_none() {
            self.unlink();
        }
    }
    fn unlink(&mut self) {
        self.enabled = false;
        self.folder = None;
        self.files.clear();
        self.synced = 0;
        self.skipped = 0;
        self.upload_error = None;
    }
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
    Progress(String),
    Done(Result<Outcome>),
}
enum Outcome {
    Synced(sync::Changes),
    Download(archive::Import),
}
impl Task {
    fn report(&self, label: &str) {
        let _ = self.events.send(Message::Progress(label.into()));
    }
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Relaxed), "操作已取消");
        Ok(())
    }
    fn run(&self, db: &Library, cmd: &Value) -> Result<Outcome> {
        self.check()?;
        let folder = db
            .drive
            .folder
            .as_ref()
            .context("请先选择 OneDrive 同步目录")?;
        let api = folder::Local::connect(folder, &self.root)?;
        if cmd["op"] == "download" {
            let id = cmd["id"].as_str().context("请先选择游戏")?;
            let file = db
                .drive
                .files
                .get(id)
                .and_then(|fs| fs.iter().find(|f| cmd["name"] == f.name))
                .context("未找到同步备份，请重新同步")?;
            let (key, _) = archive::File::parse(&file.name).context("同步文件名异常")?;
            ensure!(
                keys(db)?.get(key).is_some_and(|i| i == id),
                "游戏关联已变化，请重新同步"
            );
            let g = db.games.iter().find(|g| g.id == id).context("游戏已移除")?;
            vault::validate(&self.root, &g.save)?;
            self.report("正在读取并校验备份");
            let bytes = api.get(&file.name, archive::LIMIT)?;
            self.check()?;
            folder.verify()?;
            return Ok(Outcome::Download(archive::Import::prepare(
                &self.root, g, key, file, &bytes,
            )?));
        }
        let changes = sync::exchange(&api, self, db)?;
        self.check()?;
        folder.verify()?;
        Ok(Outcome::Synced(changes))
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
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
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
    fn report(&self, message: &str, error: bool) {
        let _ = self.proxy.send_event(EventMsg::Drive(
            json!({"message":message,"error":error,"busy":self.active.is_some()}).to_string(),
        ));
    }
    fn persist(&self, db: &mut Library, next: Library) -> Result<()> {
        next.save(&self.root)?;
        *db = next;
        Ok(())
    }
    fn command(&mut self, db: &mut Library, v: &Value) -> Result<()> {
        let op = v["op"].as_str().unwrap_or("");
        if op == "detect" {
            let _ = self.proxy.send_event(EventMsg::Drive(
                json!({"folders":folder::Folder::detect()}).to_string(),
            ));
            return Ok(());
        }
        if let Some((stop, _)) = &self.active {
            if op == "cancel" {
                stop.store(true, Ordering::Relaxed);
                self.report("正在取消…", false);
            }
            return Ok(());
        }
        let mut next = db.clone();
        let state = &mut next.drive;
        match op {
            "open" => {
                return state
                    .folder
                    .as_ref()
                    .context("未选择 OneDrive 文件夹")?
                    .open();
            }
            "disconnect" => {
                state.unlink();
                self.persist(db, next)?;
                self.report("已解除目录关联，原有文件保留", false);
                return Ok(());
            }
            "forgetNotes" => {
                state.previous.clear();
                self.persist(db, next)?;
                self.report("已清除本机笔记旧稿", false);
                return Ok(());
            }
            "pause" => {
                state.enabled = false;
                self.persist(db, next)?;
                self.report("自动同步已暂停", false);
                return Ok(());
            }
            "enable" | "sync" | "download" => {
                if op == "enable" {
                    let id = v["folder"].as_str().context("请选择 OneDrive 文件夹")?;
                    let selected = folder::Folder::resolve(id)?;
                    ensure!(
                        state.folder.as_ref().is_none_or(|f| f == &selected),
                        "请先解除旧目录关联"
                    );
                    state.folder = Some(selected);
                    if state.device.is_empty() {
                        state.device = device_id()?;
                    }
                    state.enabled = true;
                    self.persist(db, next)?;
                } else {
                    ensure!(state.enabled && state.folder.is_some(), "请先开启云同步");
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
        self.report("正在检查同步目录…", false);
        Ok(())
    }
    pub fn handle(&mut self, db: &mut Library, v: &Value) {
        if let Err(e) = self.command(db, v) {
            self.report(&e.to_string(), true);
        }
    }
    fn finish(&self, db: &mut Library, outcome: Outcome) -> Result<&'static str> {
        let mut next = db.clone();
        let message = match outcome {
            Outcome::Synced(changes) => {
                changes.apply(&mut next)?;
                if next.drive.skipped > 0 {
                    "已更新本机同步目录，部分项目已跳过"
                } else {
                    "本机目录已更新，云端进度请查看 OneDrive"
                }
            }
            Outcome::Download(item) => {
                item.commit(&self.root, &mut next)?;
                "已导入到本地备份，请确认后再恢复"
            }
        };
        self.persist(db, next)?;
        Ok(message)
    }
    pub fn poll(&mut self, db: &mut Library) -> bool {
        let Some((stop, rx)) = &self.active else {
            if db.drive.enabled && db.drive.folder.is_some() && Instant::now() >= self.due {
                self.due = Instant::now() + Duration::from_secs(300);
                self.handle(db, &json!({"op":"sync"}));
            }
            return false;
        };
        let result = match rx.try_recv() {
            Ok(Message::Progress(label)) => {
                if !stop.load(Ordering::Relaxed) {
                    self.report(&label, false);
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
            self.report("已取消，已写入的文件将保留", false);
            return false;
        }
        match result.and_then(|out| self.finish(db, out)) {
            Ok(message) => {
                self.report(message, false);
                true
            }
            Err(e) => {
                self.report(&e.to_string(), true);
                false
            }
        }
    }
}
