#![cfg_attr(not(test), windows_subsystem = "windows")]
mod appearance;
mod catalog;
mod desktop;
mod drive;
mod guides;
mod hardware;
mod http;
mod saves;
mod scan;
mod steam;
mod steam_cache;
mod steam_net;
mod storage;
mod system;
mod translate;
mod tray;
mod updates;
mod vault;
use anyhow::{Context, Result, bail, ensure};
use rfd::FileDialog;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    os::windows::{ffi::OsStrExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tao::event_loop::EventLoopProxy;
use walkdir::WalkDir;

fn millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
fn now() -> u64 {
    millis() / 1000
}
fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(Some(0)).collect()
}
fn id_for(p: &Path) -> String {
    let mut h = 14695981039346656037u64;
    for b in p.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ b as u64).wrapping_mul(1099511628211);
    }
    format!("local{h:x}")
}
fn valid_exe(p: &Path) -> bool {
    p.is_file() && p.extension().is_some_and(|s| s.eq_ignore_ascii_case("exe"))
}
fn picture(p: &Path) -> bool {
    matches!(
        p.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpeg" | "jpg" | "webp" | "bmp" | "gif" | "avif"
    )
}
fn data_dir() -> Result<PathBuf> {
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("未找到用户数据目录")?)
        .join("GameVault");
    fs::create_dir_all(&root)?;
    Ok(root)
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Game {
    id: String,
    name: String,
    platform: String,
    dir: PathBuf,
    exe: PathBuf,
    watch: PathBuf,
    cover: PathBuf,
    banner: PathBuf,
    custom: PathBuf,
    favorite: bool,
    status: String,
    metadata: catalog::Metadata,
    favorite_rev: u64,
    note_rev: u64,
    hidden: bool,
    args: String,
    last: u64,
    seconds: u64,
    in_library: bool,
    steam_minutes: Option<u64>,
    // Steam history not already covered by this machine's session counter.
    steam_offset: u64,
    steam_last: u64,
    note: String,
    save: PathBuf,
    save_auto: bool,
    #[serde(skip_deserializing)]
    save_choices: usize,
    backups: Vec<vault::Backup>,
    album: PathBuf,
    shots: Vec<PathBuf>,
    #[serde(skip_deserializing)]
    running: String,
}
impl Game {
    fn new(id: String, name: &str, platform: &str, dir: PathBuf) -> Self {
        Self {
            id,
            name: name.into(),
            platform: platform.into(),
            dir,
            ..Self::default()
        }
    }
    fn launch_command(&self) -> Result<Command> {
        ensure!(self.running.is_empty(), "游戏正在运行");
        let mut cmd = if let Some(id) = self.id.strip_prefix("steam") {
            let mut c = Command::new(
                scan::steam_dir()
                    .context("未找到 Steam 客户端")?
                    .join("steam.exe"),
            );
            c.arg("-applaunch").arg(id.parse::<u32>()?.to_string());
            c
        } else {
            ensure!(valid_exe(&self.exe), "启动文件已移动或不存在");
            let mut c = Command::new(&self.exe);
            c.current_dir(self.exe.parent().unwrap());
            c
        };
        if !self.args.trim().is_empty() {
            cmd.raw_arg(&self.args);
        }
        Ok(cmd)
    }
    fn launch(&self) -> Result<()> {
        self.launch_command()?.spawn().context("启动失败")?;
        Ok(())
    }
    fn art(&self) -> &Path {
        if self.custom.as_os_str().is_empty() {
            &self.cover
        } else {
            &self.custom
        }
    }
    fn refresh_album(&mut self) -> Result<()> {
        ensure!(self.album.is_dir(), "截图目录不存在");
        let mut shots = vec![];
        for e in WalkDir::new(&self.album).max_depth(6).into_iter().flatten() {
            if e.file_type().is_file() && picture(e.path()) {
                shots.push((e.metadata()?.modified()?, e.into_path()))
            }
        }
        shots.sort_by_key(|p| std::cmp::Reverse(p.0));
        self.shots = shots.into_iter().map(|p| p.1).collect();
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Session {
    #[serde(default)]
    remote: String,
    id: String,
    process: String,
    start: u64,
    seconds: u64,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    drive: drive::State,
    steam: steam::Account,
    player: String,
    track: bool,
    background: bool,
    auto_guides: bool,
    auto_update: bool,
    auto_install: bool,
    wall: PathBuf,
    appearance: appearance::Appearance,
    gallery: appearance::Gallery,
    accent: String,
    motion: bool,
    scene: String,
    alarm: u64,
    alarm_length: u64,
    alarm_paused: u64,
    global_note: String,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            drive: Default::default(),
            player: "玩家".into(),
            steam: steam::Account::default(),
            track: false,
            background: true,
            auto_guides: true,
            auto_update: false,
            auto_install: false,
            wall: PathBuf::new(),
            appearance: Default::default(),
            gallery: Default::default(),
            accent: "#ffe52b".into(),
            motion: true,
            scene: "day".into(),
            alarm: 0,
            alarm_length: 0,
            alarm_paused: 0,
            global_note: String::new(),
        }
    }
}
// Keep the WebView and legacy JSON wire format flat. Persist preferences
// separately so an ordinary settings write never serializes the session list.
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Library {
    #[serde(flatten)]
    prefs: Preferences,
    games: Vec<Game>,
    sessions: Vec<Session>,
}
impl std::ops::Deref for Library {
    type Target = Preferences;
    fn deref(&self) -> &Preferences {
        &self.prefs
    }
}
impl std::ops::DerefMut for Library {
    fn deref_mut(&mut self) -> &mut Preferences {
        &mut self.prefs
    }
}
impl Library {
    fn background_enabled(&self) -> bool {
        self.track && self.background
    }
    fn change_timer(&mut self, op: &str, seconds: u64, at: u64) -> Result<()> {
        match op {
            "start" => {
                ensure!((60..=43200).contains(&seconds), "请输入 1 至 720 分钟");
                self.alarm_length = seconds;
                self.alarm_paused = 0;
                self.alarm = at + seconds;
            }
            "pause" => {
                ensure!(self.alarm > at, "倒计时已经结束");
                self.alarm_paused = self.alarm - at;
                self.alarm_length = self.alarm_length.max(self.alarm_paused);
                self.alarm = 0;
            }
            "resume" => {
                ensure!(self.alarm_paused > 0, "没有暂停的倒计时");
                self.alarm = at + self.alarm_paused;
                self.alarm_paused = 0;
            }
            "reset" => {
                self.alarm = 0;
                self.alarm_paused = 0;
                self.alarm_length = 0;
            }
            _ => bail!("未知计时操作"),
        }
        Ok(())
    }
    fn load(root: &Path) -> Result<Self> {
        storage::load(root)
    }
    fn prepare(mut db: Self) -> Result<Self> {
        db.migrate_wall();
        if !db.auto_update {
            db.auto_install = false;
        }
        db.drive.migrate();
        for g in &mut db.games {
            g.reconcile_time();
        }
        ensure!(
            db.games
                .iter()
                .all(|g| !g.id.is_empty() && g.id.bytes().all(|x| x.is_ascii_alphanumeric())),
            "游戏标识异常"
        );
        Ok(db)
    }
    fn save(&self, root: &Path) -> Result<()> {
        storage::save(root, self)
    }
    fn merge(&mut self, games: Vec<Game>) -> usize {
        let before = self.games.len();
        let mut positions: HashMap<_, _> = self
            .games
            .iter()
            .enumerate()
            .map(|(i, g)| (g.id.clone(), i))
            .collect();
        for new in games {
            if let Some(&index) = positions.get(&new.id) {
                let old = &mut self.games[index];
                old.dir = new.dir;
                old.exe = new.exe;
                old.cover = new.cover;
                old.banner = new.banner;
                old.last = old.last.max(new.last);
            } else {
                positions.insert(new.id.clone(), self.games.len());
                self.games.push(new)
            }
        }
        self.games.len() - before
    }
    fn game(&mut self, id: &str) -> Result<&mut Game> {
        self.games
            .iter_mut()
            .find(|g| g.id == id)
            .context("请先选择游戏")
    }
    fn scan_saves(&mut self, root: &Path) -> (usize, usize) {
        let scan = saves::Scan::new(
            self.games.iter().filter(|g| {
                !g.hidden && g.save.as_os_str().is_empty() && !g.dir.as_os_str().is_empty()
            }),
            self.steam.uid(),
        );
        let (mut linked, mut choices) = (0, 0);
        for g in &mut self.games {
            if g.hidden || !g.save.as_os_str().is_empty() || !g.dir.is_dir() {
                continue;
            }
            match scan.resolve(root, g).len() {
                0 => {}
                1 => linked += 1,
                _ => choices += 1,
            }
        }
        (linked, choices)
    }
    fn apply(&mut self, root: &Path, v: &Value, chosen: Option<PathBuf>) -> Result<String> {
        let get = |k: &str| v[k].as_str().unwrap_or("");
        let id = get("id");
        let action = get("action");
        let path = || chosen.clone().context("请选择文件");
        match action {
            "#snapshot" => {
                let snapshot: steam::Snapshot = serde_json::from_value(v["snapshot"].clone())?;
                let msg = steam::merge(self, snapshot);
                return Ok(if v["silent"] == true {
                    String::new()
                } else {
                    msg
                });
            }
            "unlinkSteam" => {
                steam::unlink(self, root)?;
                return Ok("已解除绑定，本机安装和游玩记录已保留".into());
            }
            "steamInstall" => {
                let g = self.game(id)?;
                ensure!(
                    g.in_library && g.dir.as_os_str().is_empty(),
                    "请选择尚未安装的 Steam 游戏"
                );
                let app =
                    g.id.strip_prefix("steam")
                        .context("非 Steam 游戏")?
                        .parse::<u32>()?;
                steam_net::open(&format!("steam://install/{app}"))?;
                return Ok("已转到 Steam，安装后请重新扫描".into());
            }
            "adoptSave" | "showSave" => {
                let uid = self.steam.uid();
                let g = self.game(id)?;
                let c = saves::discover(g, uid)
                    .into_iter()
                    .find(|c| c.token == get("token"))
                    .context("目录已变化，请重新查找")?;
                vault::validate(root, &c.path)?;
                if action == "showSave" {
                    Command::new("explorer.exe").arg(c.path).spawn()?;
                    return Ok(String::new());
                }
                g.save = c.path;
                g.save_auto = false;
                g.save_choices = 0;
                return Ok("已关联存档目录，可在退出游戏后备份".into());
            }
            "scan" | "init" => {
                let games = scan::discover();
                for g in &mut self.games {
                    if g.in_library && g.platform == "Steam" && !g.dir.is_dir() {
                        g.dir.clear()
                    }
                }
                let found = games.len();
                let count = self.merge(games);
                let (linked, choices) = self.scan_saves(root);
                if action == "scan" {
                    let mut msg =
                        format!("识别到 {found} 项，新增 {count} 项，自动关联 {linked} 个存档目录");
                    if choices > 0 {
                        msg.push_str(&format!("。另有 {choices} 款游戏需在存档管理中选择目录"));
                    }
                    return Ok(msg);
                }
                return Ok(String::new());
            }
            "add" => {
                let p = path()?;
                ensure!(valid_exe(&p), "请选择 EXE 文件");
                let key = id_for(&p);
                if let Some(g) = self.games.iter_mut().find(|g| {
                    g.exe == p
                        || g.id == key
                        || (g.platform == "Steam"
                            && !g.dir.as_os_str().is_empty()
                            && p.starts_with(&g.dir))
                }) {
                    if g.hidden {
                        g.hidden = false;
                        return Ok("已恢复到游戏库".into());
                    }
                    bail!("{} 已在库中", g.name)
                }
                let mut g = Game::new(
                    key,
                    &p.file_stem().unwrap().to_string_lossy(),
                    "本地",
                    p.parent().unwrap().into(),
                );
                g.exe = p;
                self.games.insert(0, g);
            }
            "autoUpdate" => {
                self.auto_update = v["on"] == true;
                if !self.auto_update {
                    self.auto_install = false;
                }
                return Ok(if self.auto_update {
                    "已开启启动时检查更新"
                } else {
                    "已关闭启动时检查更新"
                }
                .into());
            }
            "autoInstall" => {
                ensure!(self.auto_update, "请先开启自动检查更新");
                self.auto_install = v["on"] == true;
                return Ok(if self.auto_install {
                    "已开启自动下载和退出时安装"
                } else {
                    "已恢复手动安装"
                }
                .into());
            }
            "autoGuides" => {
                self.auto_guides = v["on"] == true;
                return Ok(if self.auto_guides {
                    "已开启自动搜索攻略"
                } else {
                    "已关闭自动搜索攻略"
                }
                .into());
            }
            "tracking" => {
                self.track = v["on"] == true;
                for g in &mut self.games {
                    g.running.clear()
                }
                return Ok(if self.track {
                    "已授权，仅在软件运行时记录"
                } else {
                    "已停止记录游戏进程"
                }
                .into());
            }
            "background" => {
                self.background = v["on"] == true;
                return Ok(if self.background {
                    "已开启关闭窗口后继续计时"
                } else {
                    "关闭主窗口将退出程序"
                }
                .into());
            }
            "clearHistory" => {
                self.drive.ignore_before = now();
                self.sessions.clear();
                for g in &mut self.games {
                    g.seconds = 0;
                    g.steam_offset = 0;
                    g.reconcile_time();
                    g.running.clear()
                }
            }
            "profile" => {
                self.apply_appearance(v)?;
                self.player = get("player").trim().chars().take(15).collect();
                if self.player.is_empty() {
                    self.player = "玩家".into()
                }
                if ["#ffe52b", "#6affd5", "#ffa268", "#8fc6ff"].contains(&get("accent")) {
                    self.accent = get("accent").into()
                }
                ensure!(
                    matches!(get("scene"), "day" | "night" | "dusk"),
                    "未知场景光线"
                );
                self.scene = get("scene").into();
                self.motion = v["motion"] == true;
            }
            "#gallery" => return self.import_pictures(serde_json::from_value(v["paths"].clone())?),
            "alarm" => {
                self.change_timer(get("op"), v["seconds"].as_u64().unwrap_or_default(), now())?;
                return Ok(String::new());
            }
            "status" => {
                let status = get("status");
                ensure!(
                    matches!(
                        status,
                        "" | "planned" | "playing" | "paused" | "done" | "perfect" | "dropped"
                    ),
                    "无效游戏状态"
                );
                self.game(id)?.status = status.into();
                return Ok("已更新游戏状态".into());
            }
            "metadata" => {
                let info = catalog::Metadata::from_input(id, &v["metadata"])?;
                self.game(id)?.metadata = info;
                return Ok("已保存游戏资料".into());
            }
            "favorite" => {
                let g = self.game(id)?;
                g.favorite = !g.favorite;
                g.favorite_rev = millis().max(g.favorite_rev.saturating_add(1));
                return Ok(if g.favorite {
                    "已加入收藏"
                } else {
                    "已取消收藏"
                }
                .into());
            }
            "hide" => {
                let g = self.game(id)?;
                g.hidden = !g.hidden;
                g.running.clear();
                return Ok(if g.hidden {
                    "已隐藏，可在设置中恢复"
                } else {
                    "已恢复到游戏库"
                }
                .into());
            }
            "note" => {
                if id.is_empty() {
                    self.drive.global_rev = millis().max(self.drive.global_rev.saturating_add(1));
                    self.global_note = get("text").into()
                } else {
                    let g = self.game(id)?;
                    g.note_rev = millis().max(g.note_rev.saturating_add(1));
                    g.note = get("text").into()
                }
            }
            "launch" => {
                let g = self.game(id)?;
                ensure!(
                    g.platform != "Steam" || g.dir.is_dir(),
                    "尚未安装，请先在 Steam 安装"
                );
                g.launch()?;
                g.last = now();
                return Ok(format!("正在启动 {}", g.name));
            }
            "edit" => {
                let g = self.game(id)?;
                ensure!(!get("name").trim().is_empty(), "请输入游戏名");
                g.name = get("name").trim().into();
                g.args = get("args").into()
            }
            "watch" => {
                let p = path()?;
                ensure!(valid_exe(&p), "无效进程文件");
                self.game(id)?.watch = p
            }
            "resetWatch" => self.game(id)?.watch = PathBuf::new(),
            "cover" => self.game(id)?.custom = path()?,
            "resetCover" => self.game(id)?.custom = PathBuf::new(),
            "saveDir" => {
                let p = path()?;
                vault::validate(root, &p)?;
                let g = self.game(id)?;
                g.save = p;
                g.save_auto = false;
                g.save_choices = 0;
            }
            "album" => {
                let g = self.game(id)?;
                g.album = path()?;
                g.refresh_album()?
            }
            "refresh" => self.game(id)?.refresh_album()?,
            "backup" | "restore" => {
                let g = self.game(id)?;
                ensure!(g.running.is_empty(), "请退出游戏再操作存档");
                let restore = action == "restore";
                let b = vault::backup(root, g, restore)?;
                self.game(id)?.backups.insert(0, b);
                self.save(root)?;
                if restore {
                    vault::restore(
                        root,
                        self.game(id)?,
                        v["stamp"].as_u64().context("未选择备份")?,
                    )?;
                    return Ok("已恢复，操作前的存档已单独备份".into());
                }
                return Ok("备份完成".into());
            }
            "open" => {
                let p = match get("kind") {
                    "root" => root.to_owned(),
                    "backup" => root.join("backups").join(&self.game(id)?.id),
                    "save" => self.game(id)?.save.clone(),
                    "album" => self.game(id)?.album.clone(),
                    _ => self.game(id)?.dir.clone(),
                };
                ensure!(p.is_dir(), "目录不存在");
                Command::new("explorer.exe").arg(p).spawn()?;
                return Ok(String::new());
            }
            _ => bail!("未知操作"),
        }
        Ok("已保存".into())
    }

    fn tick(
        &mut self,
        elapsed: u64,
        active: &mut HashMap<String, usize>,
        processes: impl FnOnce() -> Vec<PathBuf>,
    ) -> bool {
        if !self.track {
            active.clear();
            return false;
        }
        if active.is_empty()
            && !self.games.iter().any(|g| {
                !g.hidden
                    && (!g.dir.as_os_str().is_empty()
                        || !g.watch.as_os_str().is_empty()
                        || !g.exe.as_os_str().is_empty())
            })
        {
            return false;
        }
        let paths = system::ProcessIndex::new(processes());
        let mut changed = false;
        for g in &mut self.games {
            let p = if g.hidden {
                None
            } else {
                paths.game_process(g)
            };
            // Attribute the interval since the previous positive observation,
            // including the final interval when a game disappears.
            if !g.running.is_empty()
                && let Some(&index) = active.get(&g.id)
                && elapsed < 10
            {
                self.sessions[index].seconds = self.sessions[index].seconds.saturating_add(elapsed);
                g.seconds = g.seconds.saturating_add(elapsed);
            }
            if let Some(p) = p {
                let proc = p.file_name().unwrap().to_string_lossy().into_owned();
                if g.running.is_empty() || !active.contains_key(&g.id) {
                    g.last = now();
                    g.running = proc.clone();
                    active.insert(g.id.clone(), self.sessions.len());
                    self.sessions.push(Session {
                        remote: String::new(),
                        id: g.id.clone(),
                        start: g.last,
                        seconds: 0,
                        process: proc,
                    });
                } else if g.running != proc {
                    // Some titles hand off from a bootstrap process to the game.
                    self.sessions[active[&g.id]].process = proc.clone();
                    g.running = proc;
                }
                changed = true;
            } else if !g.running.is_empty() || active.contains_key(&g.id) {
                g.running.clear();
                active.remove(&g.id);
                changed = true;
            }
        }
        changed
    }
}
#[derive(Debug)]
enum EventMsg {
    Hardware(String),
    Translation(bool, u64, String, Result<String, String>),
    Catalog(u64, Result<catalog::Metadata, String>),
    Drive(String),
    Update(updates::Event),
    Tray(tray::Action),
    GameStarted(String, String, bool),
    GuideResults(u64, String, Vec<guides::Guide>),
    Steam(u64, Result<steam::Snapshot, String>),
    Candidates(String, u64, String, String),
    Command(bool, Value),
    State(String),
    Tick(String),
    Warning(String),
    Flushed(Result<bool, String>, mpsc::Sender<bool>),
    Toast(bool, String),
    Toggle,
    HotkeyFailed,
    Alarm,
    Pad(u16),
}
type Proxy = EventLoopProxy<EventMsg>;
type Shared = Arc<Mutex<Library>>;
type Job = (bool, Value, Option<PathBuf>);
// Session indices are stable until history is cleared. Structural changes
// always broadcast a full snapshot before we resume sending absolute counters.
fn counter_patch(
    db: &Library,
    mirror: &mut Library,
    active: &HashMap<String, usize>,
) -> Option<String> {
    let mut changes = Vec::with_capacity(active.len());
    for (i, g) in db.games.iter().enumerate() {
        let Some(&seq) = active.get(&g.id) else {
            continue;
        };
        let target = mirror.games.get_mut(i)?;
        let old = mirror.sessions.get_mut(seq)?;
        let session = db.sessions.get(seq)?;
        if target.id != g.id
            || old.id != session.id
            || target.running != g.running
            || old.process != session.process
        {
            return None;
        }
        target.seconds = g.seconds;
        old.seconds = session.seconds;
        changes.push((i, seq, &g.id, g.seconds, session.seconds));
    }
    serde_json::to_string(&changes).ok()
}
fn worker(root: PathBuf, shared: Shared, rx: mpsc::Receiver<Job>, proxy: Proxy) {
    let mut db = shared.lock().unwrap().clone();
    let mut active = HashMap::new();
    let mut last = Instant::now();
    let mut flush = last;
    let mut drive = drive::Service::new(&root, &proxy);
    let mut transfer = drive::transfer::Service::default();
    let mut retry_at = None;
    let mut next_backup = Instant::now() + Duration::from_secs(3);
    loop {
        let mut push = false;
        let mut counters = false;
        match rx.recv_timeout(Duration::from_millis(350)) {
            Ok((false, v, _)) if v["action"] == "#flushExit" => {
                // Stop ticking during the final commit and program replacement.
                let result = db
                    .save(&root)
                    .map(|_| !drive.busy() && active.is_empty())
                    .map_err(|e| format!("{e:#}"));
                let (reply, answer) = mpsc::channel();
                let _ = proxy.send_event(EventMsg::Flushed(result, reply));
                if answer.recv().unwrap_or(true) {
                    return;
                }
                continue;
            }
            Ok((false, v, _)) if v["action"] == "backupLibrary" => {
                let result = db.save(&root).and_then(|_| storage::backup(&root, true));
                let message = match result {
                    Ok(()) => "已生成并校验 library.manual.sqlite3，可在数据目录查看".into(),
                    Err(e) => format!("数据库备份失败 · {e:#}"),
                };
                let _ = proxy.send_event(EventMsg::Toast(false, message));
            }
            Ok((false, v, path))
                if v["action"] == "exportLibrary" || v["action"] == "importLibrary" =>
            {
                if let Err(e) = transfer.start(&root, path, v["action"] == "exportLibrary", &mut db)
                {
                    let _ = proxy.send_event(EventMsg::Toast(false, format!("迁移失败 · {e:#}")));
                }
            }
            Ok((false, v, _)) if v["action"] == "drive" => {
                drive.handle(&mut db, &v);
                push = true;
            }
            Ok((false, v, _)) if v["action"] == "findSaves" => {
                let id = v["id"].as_str().unwrap_or_default();
                let request = v["request"].as_u64().unwrap_or_default();
                let uid = db.steam.uid();
                let mut error = String::new();
                let mut items = Vec::new();
                if let Some(index) = db.games.iter().position(|g| g.id == id && !g.hidden) {
                    // Serialize discovery with manual directory changes. Never let an
                    // older lookup overwrite a newer selection or save on an error.
                    let mut next = db.games[index].clone();
                    items = saves::Scan::new([&next], uid).resolve(&root, &mut next);
                    if next.save != db.games[index].save {
                        let previous = std::mem::replace(&mut db.games[index], next);
                        if let Err(e) = db.save(&root) {
                            db.games[index] = previous;
                            error = format!("无法保存自动关联的目录：{e}");
                        } else {
                            push = true;
                        }
                    } else if next.save_choices != db.games[index].save_choices {
                        db.games[index].save_choices = next.save_choices;
                        push = true;
                    }
                }
                let _ = proxy.send_event(EventMsg::Candidates(
                    id.to_owned(),
                    request,
                    serde_json::to_string(&items).unwrap(),
                    error,
                ));
            }
            Ok((mini, v, path)) => {
                let action = v["action"].as_str().unwrap_or("");
                let mut next = db.clone();
                match next.apply(&root, &v, path).and_then(|m| {
                    if retry_at.is_some() {
                        next.save(&root)?;
                        retry_at = None;
                    } else if !matches!(action, "backup" | "restore") {
                        storage::save_change(
                            &root,
                            &next,
                            action,
                            v["id"].as_str().unwrap_or(""),
                            &active,
                        )?;
                    }
                    Ok(m)
                }) {
                    Ok(msg) => {
                        if matches!(action, "tracking" | "clearHistory") {
                            active.clear();
                            last = Instant::now()
                        }
                        db = next;
                        if matches!(
                            action,
                            "backup"
                                | "restore"
                                | "favorite"
                                | "note"
                                | "scan"
                                | "add"
                                | "edit"
                                | "clearHistory"
                                | "#snapshot"
                        ) {
                            drive.changed();
                        }
                        push = true;
                        if action == "launch"
                            && let Some(g) = db.games.iter().find(|g| g.id == v["id"])
                        {
                            let _ = proxy.send_event(EventMsg::GameStarted(
                                g.id.clone(),
                                g.name.clone(),
                                db.auto_guides,
                            ));
                        }
                        let _ = proxy.send_event(EventMsg::Toast(mini, msg));
                    }
                    Err(e) => {
                        if action == "restore"
                            && let Ok(saved) = Library::load(&root)
                            && let Some(game) = db.games.iter_mut().find(|g| g.id == v["id"])
                            && let Some(saved_game) =
                                saved.games.into_iter().find(|g| g.id == game.id)
                        {
                            // A failed copy can still have committed a safety backup.
                            // Reload only that list, keeping other live timers intact.
                            game.backups = saved_game.backups;
                            push = true;
                        }
                        let _ =
                            proxy.send_event(EventMsg::Toast(mini, format!("操作失败 · {e:#}")));
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
        if last.elapsed() >= Duration::from_secs(1) {
            let elapsed = last.elapsed().as_secs();
            last += Duration::from_secs(elapsed);
            let previous = active.clone();
            if db.tick(elapsed, &mut active, system::processes) {
                counters = true;
                if previous != active {
                    push = true;
                    drive.changed();
                    for g in &db.games {
                        if active.contains_key(&g.id) && !previous.contains_key(&g.id) {
                            let _ = proxy.send_event(EventMsg::GameStarted(
                                g.id.clone(),
                                g.name.clone(),
                                db.auto_guides,
                            ));
                        }
                    }
                }
                if retry_at.is_none() && (previous != active || flush.elapsed().as_secs() >= 15) {
                    let mut changed = previous;
                    changed.extend(active.clone());
                    if let Err(e) = storage::checkpoint(&root, &db, &changed) {
                        retry_at = Some(Instant::now() + Duration::from_secs(5));
                        let _ = proxy.send_event(EventMsg::Warning(format!(
                            "计时写入失败，将自动重试 · {e:#}"
                        )));
                    }
                    flush = Instant::now()
                }
            }
        }
        push |= drive.poll(&mut db);
        if let Some((changed, result)) = transfer.poll(&mut db, &root) {
            if changed {
                drive.changed();
                push = true
            }
            let _ = proxy.send_event(EventMsg::Toast(
                false,
                result.unwrap_or_else(|e| format!("迁移失败 · {e:#}")),
            ));
        }
        if Instant::now() >= next_backup {
            if let Err(e) = storage::backup(&root, false) {
                let _ = proxy.send_event(EventMsg::Warning(format!("数据库自动备份失败 · {e:#}")));
            }
            next_backup = Instant::now() + Duration::from_secs(3600);
        }
        if db.alarm > 0 && now() >= db.alarm {
            db.alarm = 0;
            db.alarm_length = 0;
            db.alarm_paused = 0;
            if let Err(e) = db.save(&root) {
                retry_at = Some(Instant::now() + Duration::from_secs(5));
                let _ = proxy.send_event(EventMsg::Warning(format!(
                    "计时器保存失败，将自动重试 · {e:#}"
                )));
            }
            push = true;
            let _ = proxy.send_event(EventMsg::Alarm);
        }
        if retry_at.is_some_and(|t| Instant::now() >= t) {
            if db.save(&root).is_ok() {
                retry_at = None;
                let _ = proxy.send_event(EventMsg::Warning("已恢复数据库写入".into()));
            } else {
                retry_at = Some(Instant::now() + Duration::from_secs(30));
            }
        }
        if counters && !push {
            if let Some(diff) = counter_patch(&db, &mut shared.lock().unwrap(), &active) {
                let _ = proxy.send_event(EventMsg::Tick(diff));
            } else {
                push = true
            }
        }
        if push {
            *shared.lock().unwrap() = db.clone();
            match serde_json::to_string(&db) {
                Ok(data) => {
                    let _ = proxy.send_event(EventMsg::State(data));
                }
                Err(e) => {
                    let _ = proxy.send_event(EventMsg::Warning(format!("界面数据生成失败 · {e}")));
                }
            }
        }
    }
    let _ = db.save(&root);
}
fn pick(action: &str) -> Option<PathBuf> {
    let dialog = FileDialog::new();
    match action {
        "add" | "watch" => dialog.add_filter("游戏程序", &["exe"]).pick_file(),
        "cover" => dialog
            .add_filter(
                "图片",
                &["png", "jpg", "jpeg", "webp", "bmp", "gif", "avif"],
            )
            .pick_file(),
        _ => dialog.pick_folder(),
    }
}
fn main() {
    if let Err(e) = desktop::run() {
        rfd::MessageDialog::new()
            .set_title("GameVault")
            .set_description(format!("{e:#}"))
            .show();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closing_window_preserves_authorized_monitor_only() -> Result<()> {
        let mut db: Library = serde_json::from_value(json!({"track":true}))?;
        assert!(db.background_enabled());
        db.apply(
            Path::new("."),
            &json!({"action":"background","on":false}),
            None,
        )?;
        assert!(!db.background_enabled());
        assert!(db.track);
        db.background = true;
        db.track = false;
        assert!(!db.background_enabled());
        Ok(())
    }
    #[test]
    fn steam_child_handoff_is_one_session() {
        let mut db = Library::default();
        db.track = true;
        db.games.push(Game::new(
            "steam42".into(),
            "Fixture",
            "Steam",
            r"d:/steam\steamapps\common\Example".into(),
        ));
        let mut active = HashMap::new();
        let bootstrap = PathBuf::from(r"D:\Steam\steamapps\common\Example\Game.exe");
        let child = PathBuf::from(
            r"D:\Steam\steamapps\common\Example\Game\Binaries\Win64\Game-Win64-Shipping.exe",
        );
        db.tick(1, &mut active, || vec![bootstrap.clone()]);
        db.tick(1, &mut active, || vec![bootstrap, child.clone()]);
        assert_eq!(db.games[0].running, "Game-Win64-Shipping.exe");
        db.tick(3, &mut active, || vec![child]);
        db.tick(1, &mut active, || {
            vec![r"D:\Steam\steamapps\common\Example\UnityCrashHandler64.exe".into()]
        });
        assert_eq!(db.sessions.len(), 1);
        assert_eq!(db.sessions[0].seconds, 5);
        assert!(active.is_empty());
    }
    #[test]
    fn timer_pause_survives_restart_and_resume_keeps_remainder() -> Result<()> {
        let mut db = Library::default();
        assert!(db.change_timer("start", 0, 100).is_err());
        db.change_timer("start", 1500, 100)?;
        db.change_timer("pause", 0, 142)?;
        assert_eq!(db.alarm, 0);
        assert_eq!(db.alarm_paused, 1458);
        let mut db: Library = serde_json::from_slice(&serde_json::to_vec(&db)?)?;
        db.change_timer("resume", 0, 2000)?;
        assert_eq!(db.alarm, 3458);
        assert_eq!(db.alarm_length, 1500);
        assert_eq!(db.alarm_paused, 0);
        db.change_timer("reset", 0, 2001)?;
        assert_eq!((db.alarm, db.alarm_length, db.alarm_paused), (0, 0, 0));
        assert!(db.change_timer("resume", 0, 2002).is_err());
        Ok(())
    }
    #[test]
    fn native_process_is_detected_and_timed() -> Result<()> {
        let mut db = Library::default();
        let path = std::env::current_exe()?;
        let mut game = Game::new(
            "test".into(),
            "测试进程",
            "本地",
            path.parent().unwrap().into(),
        );
        game.exe = path;
        db.games.push(game);
        db.track = true;
        let mut active = HashMap::new();
        assert!(db.tick(1, &mut active, system::processes));
        assert!(db.tick(1, &mut active, system::processes));
        assert!(db.tick(1, &mut active, Vec::new));
        assert_eq!(db.sessions.len(), 1);
        assert_eq!(db.games[0].seconds, 2);
        assert_eq!(db.sessions[0].seconds, 2);
        Ok(())
    }
    #[test]
    fn local_launch_arguments() -> Result<()> {
        let mut g = Game::new("localtest".into(), "fixture", "本地", PathBuf::new());
        g.exe = std::env::current_exe()?;
        g.args = r#"--list --exact "tests::local_launch_arguments""#.into();
        let output = g.launch_command()?.output()?;
        assert!(output.status.success());
        let names = String::from_utf8(output.stdout)?;
        assert!(names.contains("tests::local_launch_arguments"));
        assert!(!names.contains("tests::discovery"));
        Ok(())
    }
    #[test]
    fn discovery() {
        let items = scan::discover();
        println!(
            "Detected {} entries, {} covers",
            items.len(),
            items.iter().filter(|g| g.cover.is_file()).count()
        );
        for g in &items {
            assert!(g.dir.is_dir())
        }
    }
    #[test]
    fn state() {
        let mut db = Library::default();
        assert!(!db.track);
        let g = Game::new("a".into(), "test", "本地", ".".into());
        assert_eq!(db.merge(vec![g.clone(), g]), 1);
        db.games[0].running = "old".into();
        let mut active = HashMap::new();
        assert!(!db.tick(5, &mut active, || panic!("记录关闭时不应查看进程")));
        let loaded: Library = serde_json::from_str(&serde_json::to_string(&db).unwrap()).unwrap();
        assert!(loaded.games[0].running.is_empty());
    }
    #[test]
    fn recording_is_opt_in() -> Result<()> {
        let mut db = Library::default();
        db.games
            .push(Game::new("test".into(), "测试", "Steam", r"D:\game".into()));
        let mut active = HashMap::new();
        let root = Path::new(".");
        let sample = || {
            vec![
                r"D:\game\launcher.exe".into(),
                r"D:\game\bin\actual.exe".into(),
                r"D:\unrelated.exe".into(),
            ]
        };
        db.apply(root, &json!({"action":"tracking","on":true}), None)?;
        assert!(db.tick(2, &mut active, sample));
        assert!(db.tick(2, &mut active, sample));
        db.tick(300, &mut active, sample);
        db.tick(2, &mut active, Vec::new);
        assert_eq!(db.sessions.len(), 1);
        assert_eq!(db.sessions[0].process, "actual.exe");
        assert_eq!(db.games[0].seconds, 4);
        assert!(db.games[0].running.is_empty());
        db.tick(2, &mut active, sample);
        assert_eq!(db.sessions.len(), 2);
        db.apply(root, &json!({"action":"tracking","on":false}), None)?;
        assert!(!db.tick(2, &mut active, || panic!("revoked")));
        assert!(db.games[0].running.is_empty());
        db.apply(root, &json!({"action":"clearHistory"}), None)?;
        assert!(db.sessions.is_empty());
        assert_eq!(db.games[0].seconds, 0);
        Ok(())
    }
    #[test]
    fn album_and_preferences_persist() -> Result<()> {
        let root = std::env::temp_dir().join(format!("gv-album-{}", millis()));
        let album = root.join("相册");
        fs::create_dir_all(album.join("sub"))?;
        fs::write(album.join("sub/image.PNG"), b"png")?;
        fs::write(album.join("other.txt"), b"skip")?;
        let mut db = Library::default();
        db.games
            .push(Game::new("test".into(), "测试", "本地", root.clone()));
        db.apply(
            &root,
            &json!({"action":"album","id":"test"}),
            Some(album.clone()),
        )?;
        db.apply(
            &root,
            &json!({"action":"edit","id":"test","name":"测试 2","args":"-windowed"}),
            None,
        )?;
        db.save(&root)?;
        let mut db = Library::load(&root)?;
        assert_eq!(db.games[0].shots, vec![album.join("sub/image.PNG")]);
        assert_eq!(db.games[0].args, "-windowed");
        db.apply(
            &root,
            &json!({"action":"note","id":"test","text":"任务"}),
            None,
        )?;
        db.save(&root)?;
        assert_eq!(Library::load(&root)?.games[0].note, "任务");
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
