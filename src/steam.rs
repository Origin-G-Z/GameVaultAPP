use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};
const BASE: u64 = 76561197960265728;
pub fn valid_id(id: u64) -> bool {
    id > BASE && id <= BASE + u32::MAX as u64
}
pub fn active() -> Option<u64> {
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Valve\Steam\ActiveProcess")
        .ok()?;
    let id: u32 = key.get_value("ActiveUser").ok()?;
    let pid: u32 = key.get_value("pid").ok()?;
    (id > 0 && pid > 0).then_some(BASE + id as u64)
}
fn nickname(root: &Path, id: u64) -> String {
    let mut name = String::new();
    if let Ok(text) = fs::read_to_string(root.join("config/loginusers.vdf")) {
        steam_cache::visit(&text, |path, k, v| {
            if k == "PersonaName" && path.len() == 2 && path[1].parse::<u64>() == Ok(id) {
                name = v.chars().take(40).collect()
            }
        });
    }
    name
}
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
#[serde(default)]
pub struct Account {
    pub id: String,
    pub nickname: String,
    pub verified: bool,
    pub web: bool,
    pub synced: u64,
    pub count: usize,
}
impl Account {
    pub fn uid(&self) -> Option<u64> {
        self.id.parse::<u64>().ok().filter(|&n| valid_id(n))
    }
}
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Title {
    name: String,
    minutes: Option<u64>,
    last: u64,
}
#[derive(Serialize, Deserialize, Debug)]
pub struct Snapshot {
    pub account: Account,
    titles: HashMap<u32, Title>,
}
fn owned(response: Value) -> Result<HashMap<u32, Title>> {
    let r = &response["response"];
    let list = r["games"]
        .as_array()
        .context("Steam 未返回可见的游戏列表，请检查游戏详情隐私设置或密钥所属账号")?;
    ensure!(!list.is_empty(), "没有可同步的游戏，已保留上一次的资料");
    let mut games = HashMap::new();
    for app in list {
        let Some(id) = app["appid"]
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > 0)
        else {
            continue;
        };
        let name = app["name"].as_str().unwrap_or_default().to_string();
        if !name.is_empty() {
            games.insert(
                id,
                Title {
                    name,
                    minutes: app["playtime_forever"].as_u64(),
                    last: app["rtime_last_played"].as_u64().unwrap_or_default(),
                },
            );
        }
    }
    ensure!(
        !games.is_empty(),
        "Steam 未返回游戏名称，已保留上一次的资料"
    );
    Ok(games)
}
fn times(vdf: &str) -> HashMap<u32, Title> {
    let mut map = HashMap::<u32, Title>::new();
    steam_cache::visit(vdf, |p, k, v| {
        if p.len() < 5
            || !p[p.len() - 2].eq_ignore_ascii_case("apps")
            || !p[p.len() - 3].eq_ignore_ascii_case("steam")
            || !p[p.len() - 4].eq_ignore_ascii_case("valve")
        {
            return;
        }
        let Some(id) = p.last().and_then(|x| x.parse::<u32>().ok()) else {
            return;
        };
        if k.eq_ignore_ascii_case("Playtime") {
            map.entry(id).or_default().minutes = v.parse().ok()
        }
        if k.eq_ignore_ascii_case("LastPlayed") {
            map.entry(id).or_default().last = v.parse().unwrap_or_default()
        }
    });
    map
}
fn cached(root: &Path, id: u64) -> Result<HashMap<u32, Title>> {
    let cfg = root
        .join("userdata")
        .join((id as u32).to_string())
        .join("config/localconfig.vdf");
    let mut games = times(&fs::read_to_string(cfg).context("未找到该账号的 Steam 本地游戏记录")?);
    let info = steam_cache::metadata(root, games.keys().copied());
    games.retain(|id, g| {
        if let Some(meta) = info.get(id) {
            if !meta.is_game() {
                return false;
            }
            g.name = meta.name.clone()
        }
        !matches!(id, 7 | 760 | 228980 | 431960 | 365670 | 250820)
            && (g.minutes.is_some() || g.last > 0)
    });
    Ok(games)
}
pub fn fetch(
    root: &Path,
    old: Account,
    method: &str,
    token: &str,
    cancel: &AtomicBool,
) -> Result<Snapshot> {
    let mut account = match method {
        "client" => Account {
            id: active()
                .context("未检测到已登录的 Steam。请先登录桌面客户端，或选择网页登录")?
                .to_string(),
            ..Default::default()
        },
        "browser" => Account {
            id: steam_net::login(cancel)?.to_string(),
            verified: true,
            ..Default::default()
        },
        "sync" | "key" => old,
        _ => bail!("未知同步模式"),
    };
    let id = account.uid().context("请先绑定 Steam")?;
    let steam = scan::steam_dir();
    if let Some(dir) = &steam {
        account.nickname = nickname(dir, id)
    }
    let games = if method == "key" || account.web {
        let key = if method == "key" {
            token.trim().to_string()
        } else {
            steam_net::load(root, id)?
        };
        let result = owned(steam_net::owned(id, &key)?)?;
        ensure!(!cancel.load(Ordering::Relaxed), "已取消同步");
        if method == "key" {
            steam_net::store(root, id, &key)?
        }
        account.web = true;
        result
    } else {
        let result = steam.as_ref().map(|r| cached(r, id)).transpose();
        match result {
            Ok(Some(games)) if !games.is_empty() => games,
            _ if method == "browser" || method == "client" => HashMap::new(),
            _ => bail!("没有找到该账号的本机游戏记录，请登录 Steam 客户端或配置 Web API Key"),
        }
    };
    account.count = games.len();
    account.synced = if games.is_empty() { 0 } else { now() };
    Ok(Snapshot {
        account,
        titles: games,
    })
}
impl Game {
    pub(super) fn reconcile_time(&mut self) {
        if let Some(minutes) = self.steam_minutes {
            let external = minutes.saturating_mul(60).saturating_sub(self.seconds);
            self.steam_offset = self.steam_offset.max(external);
        } else {
            self.steam_offset = 0
        }
    }
}
fn detach(db: &mut Library) {
    for g in &mut db.games {
        g.steam_minutes = None;
        g.steam_offset = 0;
        g.steam_last = 0;
        g.in_library = false;
    }
    db.steam = Account::default();
}
fn discard_unused(db: &mut Library) {
    db.games.retain(|g| {
        g.platform != "Steam"
            || g.in_library
            || !g.dir.as_os_str().is_empty()
            || g.hidden
            || g.favorite
            || !g.note.is_empty()
            || !g.status.is_empty()
            || g.metadata.has_data()
            || !g.args.is_empty()
            || !g.save.as_os_str().is_empty()
            || !g.album.as_os_str().is_empty()
            || !g.custom.as_os_str().is_empty()
            || !g.watch.as_os_str().is_empty()
            || !g.backups.is_empty()
            || g.seconds > 0
            || g.last > 0
    });
}
pub fn unlink(db: &mut Library, root: &Path) -> Result<()> {
    let p = root.join("steam.bin");
    if p.exists() {
        fs::remove_file(p)?
    }
    detach(db);
    discard_unused(db);
    Ok(())
}
pub fn merge(db: &mut Library, mut snapshot: Snapshot) -> String {
    let dir = scan::steam_dir();
    if db.steam.id != snapshot.account.id {
        detach(db);
    }
    let mut count = 0;
    for g in &mut db.games {
        let Some(id) = g.id.strip_prefix("steam").and_then(|s| s.parse().ok()) else {
            continue;
        };
        let Some(title) = snapshot.titles.remove(&id) else {
            g.steam_minutes = None;
            g.steam_offset = 0;
            g.steam_last = 0;
            g.in_library = false;
            continue;
        };
        g.in_library = true;
        g.steam_minutes = title.minutes;
        g.reconcile_time();
        g.steam_last = title.last;
        count += 1;
    }
    for (id, title) in snapshot.titles {
        if title.name.is_empty() {
            continue;
        }
        let mut g = Game::new(format!("steam{id}"), &title.name, "Steam", PathBuf::new());
        g.steam_minutes = title.minutes;
        g.reconcile_time();
        g.steam_last = title.last;
        g.in_library = true;
        if let Some(d) = &dir {
            (g.cover, g.banner) = scan::artwork(d, &id.to_string())
        }
        db.games.push(g);
        count += 1;
    }
    db.steam = snapshot.account;
    db.steam.count = count;
    discard_unused(db);
    if count == 0 {
        return "已绑定 Steam，暂无本机缓存，可配置 Web API Key 同步完整游戏库".into();
    }
    format!("Steam 已同步 {count} 款游戏")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steam_total_does_not_double_count_local_time() {
        let mut g = Game::new("steam999".into(), "test", "Steam", PathBuf::new());
        g.seconds = 120;
        g.steam_minutes = Some(100);
        g.reconcile_time();
        assert_eq!(g.seconds + g.steam_offset, 6000);
        g.seconds += 60;
        g.reconcile_time();
        assert_eq!(g.seconds + g.steam_offset, 6060);
        g.steam_minutes = Some(101);
        g.reconcile_time();
        assert_eq!(g.seconds + g.steam_offset, 6060);
        g.steam_minutes = Some(105);
        g.reconcile_time();
        assert_eq!(g.seconds + g.steam_offset, 6300);
        g.steam_minutes = None;
        g.reconcile_time();
        assert_eq!(g.seconds + g.steam_offset, 180);
    }
    #[test]
    fn active_cache_read_only() -> Result<()> {
        let Some(id) = active() else {
            println!("No active Steam client in test environment");
            return Ok(());
        };
        let Some(dir) = scan::steam_dir() else {
            return Ok(());
        };
        let titles = cached(&dir, id)?;
        let named = titles.values().filter(|t| !t.name.is_empty()).count();
        println!(
            "Local cache: {named} named entries, {} time records",
            titles.values().filter(|t| t.minutes.is_some()).count()
        );
        let snapshot = Snapshot {
            account: Account {
                id: id.to_string(),
                ..Default::default()
            },
            titles,
        };
        let encoded = serde_json::to_value(&snapshot)?;
        let decoded: Snapshot = serde_json::from_value(encoded)?;
        assert_eq!(snapshot.titles.len(), decoded.titles.len());
        let mut temp = Library::default();
        temp.merge(scan::discover());
        let results = temp
            .games
            .iter()
            .filter(|g| !saves::discover(g, Some(id)).is_empty())
            .count();
        println!(
            "Real game folders detected for {results} installed entries with active Steam client"
        );
        merge(&mut temp, decoded);
        assert_eq!(
            temp.steam.count,
            temp.games.iter().filter(|g| g.in_library).count()
        );
        Ok(())
    }
    #[test]
    fn local_minutes() {
        let input = "\"Valve\"\n{\n\"Steam\"\n{\n\"Apps\"\n{\n\"123\"\n{\n\"group\"\n{\n\"Playtime\" \"777\"\n}\n\"Playtime\" \"58\"\n}\n}\n}\n}";
        assert_eq!(
            times(&format!("\"root\"\n{{\n{input}"))[&123].minutes,
            Some(58)
        );
    }
    #[test]
    fn merge_is_idempotent() -> Result<()> {
        let mut db = Library::default();
        let mut g = Game::new("steam123".into(), "昵称", "Steam", "D:/test".into());
        g.seconds = 99;
        g.favorite = true;
        db.games.push(g);
        for _ in 0..2 {
            let titles = owned(
                json!({"response":{"games":[{"appid":123,"name":"A","playtime_forever":222},{"appid":456,"name":"B","playtime_forever":0}]}}),
            )?;
            merge(
                &mut db,
                Snapshot {
                    account: Account::default(),
                    titles,
                },
            );
            assert_eq!(db.games.len(), 2);
            assert!(db.games[0].favorite);
            assert_eq!(db.games[0].seconds, 99);
            assert_eq!(db.games[0].steam_minutes, Some(222));
            assert_eq!(db.games[0].name, "昵称");
            assert!(db.games[1].dir.as_os_str().is_empty());
        }
        assert!(owned(json!({"response":{}})).is_err());
        detach(&mut db);
        assert_eq!(db.games[0].seconds, 99);
        assert!(db.games[0].steam_minutes.is_none());
        Ok(())
    }
}
