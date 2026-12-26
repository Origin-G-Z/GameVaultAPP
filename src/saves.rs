//! Read-only discovery. Never accept an arbitrary path from the webview.
use super::*;
use std::{
    ffi::OsString,
    os::windows::{ffi::OsStringExt, fs::MetadataExt},
    path::Component,
    ptr::null_mut,
};
use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
use windows_sys::core::GUID;

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let mut raw = null_mut();
        if SHGetKnownFolderPath(id, 0, null_mut(), &mut raw) < 0 || raw.is_null() {
            return None;
        }
        let mut n = 0;
        while *raw.add(n) != 0 {
            n += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(raw, n));
        CoTaskMemFree(raw.cast());
        Some(path.into())
    }
}
#[derive(Serialize, Debug)]
pub struct Candidate {
    pub path: PathBuf,
    pub token: String,
    source: &'static str,
    count: usize,
    modified: u64,
    limited: bool,
}
struct Finder {
    dirs: HashMap<&'static str, PathBuf>,
    found: Vec<Candidate>,
    seen: std::collections::HashSet<PathBuf>,
}
fn normal(rel: &Path) -> bool {
    rel.components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
        && !rel.to_string_lossy().contains([':', '*', '?', '{', '}'])
}
fn has_save(name: &str) -> bool {
    name.contains("save")
        || [
            ".sav",
            ".dsv",
            ".sls",
            ".sl2",
            ".dat",
            ".rpgsave",
            ".profile",
            ".zks",
            ".ess",
            ".srm",
            ".slot",
            ".progress",
            ".sgd",
            ".player",
            ".lsv",
            ".gd",
            ".sfs",
            ".vdf",
        ]
        .iter()
        .any(|end| name.ends_with(end))
}
impl Finder {
    fn new(game: &Game) -> Self {
        let mut dirs = HashMap::new();
        for (key, id) in [
            ("winmydocuments", FOLDERID_Documents),
            ("winappdatalocal", FOLDERID_LocalAppData),
            ("winappdatalocallow", FOLDERID_LocalAppDataLow),
            ("winappdataroaming", FOLDERID_RoamingAppData),
            ("winsavedgames", FOLDERID_SavedGames),
        ] {
            if let Some(p) = known(&id) {
                dirs.insert(key, p);
            }
        }
        if game.dir.is_dir() {
            dirs.insert("gameinstall", game.dir.clone());
        }
        Self {
            dirs,
            found: vec![],
            seen: Default::default(),
        }
    }
    fn add(&mut self, key: &str, rel: &Path, source: &'static str, guess: bool) {
        let Some(base) = self.dirs.get(key) else {
            return;
        };
        if !normal(rel) || self.found.len() >= 12 {
            return;
        }
        let mut path = base.clone();
        for part in rel.components() {
            if let Component::Normal(name) = part {
                path.push(name);
                if !fs::symlink_metadata(&path)
                    .is_ok_and(|m| m.is_dir() && m.file_attributes() & 0x400 == 0)
                {
                    return;
                }
            }
        }
        if path == *base || self.seen.contains(&path) {
            return;
        }
        let leaf = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if matches!(
            leaf.as_str(),
            "my games"
                | "temp"
                | "microsoft"
                | "programs"
                | "windows"
                | "packages"
                | "crashes"
                | "logs"
                | "config"
                | "cfg"
                | "settings"
        ) {
            return;
        }
        let mut count = 0;
        let mut modified = 0;
        let mut limited = false;
        let mut useful = false;
        for (n, entry) in WalkDir::new(&path)
            .max_depth(6)
            .into_iter()
            .flatten()
            .enumerate()
        {
            if n >= 2000 {
                limited = true;
                break;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name == "steam_autocloud.vdf" || name == "desktop.ini" || name.ends_with(".log") {
                continue;
            }
            useful |= has_save(&name);
            count += 1;
            if let Ok(m) = entry.metadata()
                && let Ok(at) = m.modified()
                && let Ok(t) = at.duration_since(UNIX_EPOCH)
            {
                modified = modified.max(t.as_secs())
            }
        }
        if count == 0 || (guess && !useful) {
            return;
        }
        // A Steam rule and a cache entry can use different spellings of one folder.
        let identity = path.canonicalize().unwrap_or_else(|_| path.clone());
        let token = id_for(&identity);
        if !self.seen.insert(identity) {
            return;
        }
        self.found.push(Candidate {
            token,
            path,
            source,
            count,
            modified,
            limited,
        });
    }
    fn rules(&mut self, meta: &steam_cache::Metadata, uid: Option<u64>) {
        for rule in meta.saves.values() {
            let Some(root) = rule.get("root") else {
                continue;
            };
            let mut path = rule
                .get("path")
                .cloned()
                .unwrap_or_default()
                .replace('\\', "/");
            if let Some(id) = uid {
                path = path
                    .replace("{64BitSteamID}", &id.to_string())
                    .replace("{Steam3AccountID}", &(id as u32).to_string())
            }
            if let Some((prefix, _)) = path.split_once('*') {
                path = prefix.rsplit_once('/').map(|x| x.0).unwrap_or("").into()
            }
            self.add(
                &root.to_ascii_lowercase(),
                Path::new(&path),
                "Steam 云存档规则",
                false,
            )
        }
    }
    fn remote(&mut self, steam: &Path, uid: u64, app: u32) {
        let home = steam
            .join("userdata")
            .join((uid as u32).to_string())
            .join(app.to_string());
        self.dirs.insert("userdata", home.clone());
        self.add("userdata", Path::new("remote"), "Steam 用户云文件", false);
        let Ok(index) = fs::read_to_string(home.join("remotecache.vdf")) else {
            return;
        };
        let mut common: HashMap<&str, PathBuf> = HashMap::new();
        steam_cache::visit(&index, |path, k, v| {
            if path.len() != 2 || k != "root" {
                return;
            }
            let root = match v {
                "1" => "gameinstall",
                "2" => "winmydocuments",
                "3" => "winappdatalocal",
                "4" => "winappdataroaming",
                "9" => "winsavedgames",
                "12" => "winappdatalocallow",
                _ => return,
            };
            let Some(base) = self.dirs.get(root) else {
                return;
            };
            let file = Path::new(&path[1]);
            if !normal(file) || !base.join(file).is_file() {
                return;
            }
            if let Some(parent) = file.parent() {
                let p = common.entry(root).or_insert_with(|| parent.into());
                while !parent.starts_with(&p) && p.pop() {}
            }
        });
        for (key, dir) in common {
            if self.found.iter().any(|c| {
                self.dirs
                    .get(key)
                    .is_some_and(|p| p.join(&dir).starts_with(&c.path))
            }) {
                continue;
            }
            self.add(key, &dir, "Steam 云同步记录", false)
        }
    }
    fn guesses(&mut self, g: &Game) {
        for name in [
            &g.name[..],
            g.dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or_default(),
        ] {
            let clean = name.replace(['™', '®', ':'], "");
            if clean.len() < 3 || clean.contains(['/', '\\']) {
                continue;
            }
            for (base, pre) in [
                ("winmydocuments", "My Games"),
                ("winmydocuments", ""),
                ("winsavedgames", ""),
                ("winappdatalocal", ""),
                ("winappdataroaming", ""),
            ] {
                let root = PathBuf::from(pre).join(&clean);
                for sub in [
                    "Saved/SaveGames",
                    "SaveGames",
                    "Saves",
                    "Save",
                    "savedata",
                    "",
                ] {
                    if base == "winappdatalocal" && sub.is_empty() {
                        continue;
                    }
                    let dir = root.join(sub);
                    if self.found.iter().any(|c| {
                        self.dirs
                            .get(base)
                            .is_some_and(|p| c.path.starts_with(p.join(&dir)))
                    }) {
                        break;
                    }
                    let prev = self.found.len();
                    self.add(base, &dir, "按游戏名匹配", true);
                    if self.found.len() > prev {
                        break;
                    }
                }
            }
        }
        for dir in ["Saved/SaveGames", "Saves", "Save", "SaveData"] {
            self.add("gameinstall", Path::new(dir), "游戏安装目录", true)
        }
    }
}
fn app_id(game: &Game) -> Option<u32> {
    game.id.strip_prefix("steam")?.parse().ok()
}

/// Read Steam's metadata once per library scan, even for hundreds of games.
pub struct Scan {
    steam: Option<PathBuf>,
    uid: Option<u64>,
    info: HashMap<u32, steam_cache::Metadata>,
}
impl Scan {
    pub fn new<'a>(games: impl IntoIterator<Item = &'a Game>, uid: Option<u64>) -> Self {
        let ids: Vec<_> = games.into_iter().filter_map(app_id).collect();
        let steam = if ids.is_empty() {
            None
        } else {
            scan::steam_dir()
        };
        let info = steam
            .as_ref()
            .map(|root| steam_cache::metadata(root, ids))
            .unwrap_or_default();
        Self {
            steam,
            uid: uid.or_else(steam::active),
            info,
        }
    }
    fn candidates(&self, g: &Game) -> Vec<Candidate> {
        let mut f = Finder::new(g);
        // The publisher's Steam FAQ documents a local path independent of Cloud.
        if g.id == "steam1366540" {
            f.add(
                "winmydocuments",
                Path::new("Dyson Sphere Program/Save"),
                "游戏官方存档路径",
                true,
            );
        }
        if let Some(app) = app_id(g)
            && let Some(root) = &self.steam
        {
            if let Some(meta) = self.info.get(&app) {
                f.rules(meta, self.uid)
            }
            if let Some(id) = self.uid {
                f.remote(root, id, app)
            }
        }
        if f.found.is_empty() {
            f.guesses(g)
        }
        f.found.sort_by_key(|c| std::cmp::Reverse(c.modified));
        f.found
    }

    /// Only count usable directories. Multiple save slots in one directory stay together.
    pub fn resolve(&self, root: &Path, g: &mut Game) -> Vec<Candidate> {
        let mut items = self.candidates(g);
        items.retain(|item| vault::validate(root, &item.path).is_ok());
        if g.save.as_os_str().is_empty() {
            g.save_choices = items.len();
            if let [only] = items.as_slice() {
                g.save = only.path.clone();
                g.save_auto = true;
                g.save_choices = 0;
            }
        }
        items
    }
}
pub fn discover(g: &Game, uid: Option<u64>) -> Vec<Candidate> {
    Scan::new([g], uid).candidates(g)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_only_for_a_unique_save_directory() -> Result<()> {
        let base =
            std::env::temp_dir().join(format!("gv-select-{}-{}", std::process::id(), millis()));
        let root = base.join("library");
        fs::create_dir_all(&root)?;
        let mut db = Library::default();
        for id in ["none", "single", "multi", "manual", "hidden"] {
            let dir = base.join(id);
            fs::create_dir_all(&dir)?;
            let mut g = Game::new(
                id.to_owned(),
                &format!("gv-fixture-{id}"),
                "本地",
                dir.clone(),
            );
            if id != "none" {
                fs::create_dir(dir.join("Saves"))?;
                for slot in ["a.sav", "b.sav"] {
                    fs::write(dir.join("Saves").join(slot), slot)?;
                }
            }
            if id == "multi" {
                fs::create_dir(dir.join("SaveData"))?;
                fs::write(dir.join("SaveData/other.sav"), "second")?;
            }
            if id == "manual" {
                g.save = dir.join("custom");
                fs::create_dir(&g.save)?;
            }
            g.hidden = id == "hidden";
            db.games.push(g);
        }
        assert_eq!(db.scan_saves(&root), (1, 1));
        assert_eq!(db.game("single")?.save, base.join("single/Saves"));
        assert!(db.game("single")?.save_auto);
        assert_eq!(db.game("multi")?.save_choices, 2);
        for id in ["none", "multi", "hidden"] {
            assert!(db.game(id)?.save.as_os_str().is_empty());
        }
        assert_eq!(db.game("manual")?.save, base.join("manual/custom"));
        assert_eq!(db.scan_saves(&root), (0, 1));
        let choice = base.join("multi/SaveData");
        let options = discover(db.game("multi")?, None);
        let option = options
            .iter()
            .find(|c| c.path == choice)
            .context("missing second save folder")?;
        db.apply(
            &root,
            &json!({"action":"adoptSave","id":"multi","token":option.token}),
            None,
        )?;
        db.save(&root)?;
        let mut reloaded = Library::load(&root)?;
        assert_eq!(reloaded.scan_saves(&root), (0, 0));
        assert_eq!(reloaded.game("multi")?.save, choice);
        assert!(!reloaded.game("multi")?.save_auto);
        assert!(reloaded.game("single")?.save_auto);
        assert!(!root.join("backups").exists());
        assert_eq!(fs::read(base.join("single/Saves/b.sav"))?, b"b.sav");
        fs::remove_dir_all(base)?;
        Ok(())
    }
    #[test]
    fn installed_candidates() {
        let games = scan::discover();
        let mut found = 0;
        for game in &games {
            let results = discover(game, None);
            if !results.is_empty() {
                found += 1;
            }
            for c in results {
                assert!(c.path.is_dir());
                assert_ne!(c.path, game.dir);
                assert!(c.count > 0);
            }
        }
        println!(
            "Detected real candidate folders for {found}/{} installed entries",
            games.len()
        );
    }
    #[test]
    fn safe_candidates() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("gv-save-{}", millis()));
        let root = dir.join("Saved/SaveGames");
        fs::create_dir_all(&root)?;
        let mut f = Finder::new(&Game::new("x".into(), "Example", "本地", dir.clone()));
        f.add("gameinstall", Path::new("Saved/SaveGames"), "test", false);
        assert!(f.found.is_empty());
        fs::write(root.join("progress.sav"), b"fixture")?;
        for p in [
            "",
            "..",
            "../other",
            "C:/Windows",
            "Saved/SaveGames",
            "Saved/SaveGames",
        ] {
            f.add("gameinstall", Path::new(p), "test", true)
        }
        assert_eq!(f.found.len(), 1);
        assert_eq!(f.found[0].path, root);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
