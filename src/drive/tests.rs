use super::*;
use std::cell::RefCell;

#[derive(Default)]
struct Memory(RefCell<HashMap<String, Vec<u8>>>);
struct Full<'a>(&'a Memory);
impl Storage for Full<'_> {
    fn list(&self) -> Result<Vec<String>> {
        self.0.list()
    }
    fn get(&self, name: &str, limit: usize) -> Result<Vec<u8>> {
        self.0.get(name, limit)
    }
    fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        ensure!(!name.ends_with(".bin"), "OneDrive 空间不足");
        self.0.put(name, bytes)
    }
}
impl Storage for Memory {
    fn list(&self) -> Result<Vec<String>> {
        Ok(self.0.borrow().keys().cloned().collect())
    }
    fn get(&self, name: &str, limit: usize) -> Result<Vec<u8>> {
        let files = self.0.borrow();
        let bytes = files.get(name).context("missing")?;
        ensure!(bytes.len() <= limit, "limit");
        Ok(bytes.clone())
    }
    fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        self.0.borrow_mut().insert(name.into(), bytes.to_vec());
        Ok(())
    }
}
fn task(root: &Path) -> Task {
    Task {
        root: root.into(),
        cancel: Arc::new(AtomicBool::new(false)),
        events: mpsc::channel().0,
    }
}
fn library(id: &str) -> Result<Library> {
    let mut db = Library::default();
    assert!(!db.drive.enabled && db.drive.folder.is_none());
    db.drive.device = device_id()?;
    db.games.push(Game::new(
        id.into(),
        "风雪",
        "本地",
        r"D:\private\data".into(),
    ));
    db.games[0].args = "private arguments".into();
    Ok(db)
}
fn sync_all(mem: &Memory, db: &mut Library) -> Result<()> {
    sync::exchange(mem, &task(Path::new("")), db)?.apply(db)
}
#[test]
fn two_devices_merge_sessions_notes_and_tombstones() -> Result<()> {
    let mut a = library("local1")?;
    let mut b = library("local2")?;
    let mem = Memory::default();
    let g = &mut a.games[0];
    g.favorite = true;
    g.note = "进度 B".into();
    g.note_rev = 10;
    a.prefs.global_note = "全局".into();
    a.sessions.push(Session {
        id: g.id.clone(),
        process: "private.exe".into(),
        start: now() - 500,
        seconds: 120,
        remote: String::new(),
    });
    g.seconds = 120;
    b.games[0].steam_minutes = Some(5);
    b.games[0].reconcile_time();
    b.games[0].note = "进度 A".into();
    sync_all(&mem, &mut a)?;
    for data in mem.0.borrow().values() {
        let s = std::str::from_utf8(data)?;
        assert!(
            !s.contains("private")
                && !s.contains("local1")
                && !s.contains("steam")
                && !s.contains("process")
                && !s.contains("save")
        );
    }
    sync_all(&mem, &mut b)?;
    assert!(b.games[0].favorite);
    assert_eq!(b.games[0].note, "进度 B");
    assert_eq!(b.global_note, "全局");
    assert_eq!(b.drive.previous[0].text, "进度 A");
    assert_eq!(b.sessions[0].id, "local2");
    assert_eq!(b.games[0].seconds, 120);
    assert_eq!(b.games[0].steam_offset, 180);
    a.sessions[0].seconds += 50;
    sync_all(&mem, &mut a)?;
    sync_all(&mem, &mut b)?;
    sync_all(&mem, &mut b)?;
    assert_eq!(b.sessions.len(), 1);
    assert_eq!(b.games[0].seconds, 170);
    assert_eq!(b.games[0].steam_offset, 130);
    b.apply(
        Path::new(""),
        &json!({"action":"favorite","id":"local2"}),
        None,
    )?;
    b.apply(
        Path::new(""),
        &json!({"action":"note","id":"local2","text":""}),
        None,
    )?;
    sync_all(&mem, &mut b)?;
    sync_all(&mem, &mut a)?;
    assert!(a.games[0].note.is_empty() && !a.games[0].favorite);
    assert_eq!(a.sessions.len(), 1);
    b.apply(Path::new(""), &json!({"action":"clearHistory"}), None)?;
    sync_all(&mem, &mut b)?;
    assert!(b.sessions.is_empty());
    Ok(())
}
#[test]
fn preserve_in_flight_edits_and_active_indices() -> Result<()> {
    let mut a = library("steam777")?;
    let mut b = library("steam777")?;
    a.games[0].name = "Title EN".into();
    a.games[0].note = "远端修改".into();
    a.games[0].note_rev = 100;
    a.sessions.push(Session {
        id: "steam777".into(),
        start: now() - 500,
        seconds: 20,
        remote: String::new(),
        process: String::new(),
    });
    let mem = Memory::default();
    sync_all(&mem, &mut a)?;
    let result = sync::exchange(&mem, &task(Path::new("")), &b)?;
    b.games[0].note = "本机最新".into();
    b.games[0].note_rev = 101;
    b.sessions.push(Session {
        id: "steam777".into(),
        start: now(),
        seconds: 1,
        remote: String::new(),
        process: "active".into(),
    });
    result.apply(&mut b)?;
    assert_eq!(b.games[0].note, "本机最新");
    assert_eq!(b.sessions.len(), 2);
    assert_eq!(b.sessions[0].process, "active");
    Ok(())
}
#[test]
fn ambiguous_games_and_damaged_snapshots_are_not_imported() -> Result<()> {
    let mut db = library("first")?;
    db.games
        .push(Game::new("second".into(), "风雪", "本地", PathBuf::new()));
    assert!(keys(&db)?.is_empty());
    let mem = Memory::default();
    mem.put(&format!("gv1-{}.json", device_id()?), b"{")?;
    assert!(sync_all(&mem, &mut db).is_err());
    assert_eq!(mem.0.borrow().len(), 1);
    assert!(db.sessions.is_empty());
    Ok(())
}
#[test]
fn download_only_creates_a_local_backup_and_restore_is_explicit() -> Result<()> {
    let base = std::env::temp_dir().join(format!("gv-drive-test-{}", device_id()?));
    let ra = base.join("dataA");
    let rb = base.join("dataB");
    let mut a = library("localA")?;
    let mut b = library("localB")?;
    a.games[0].save = base.join("saveA");
    b.games[0].save = base.join("saveB");
    for p in [&ra, &rb, &a.games[0].save, &b.games[0].save] {
        fs::create_dir_all(p.join("子目录"))?;
    }
    let file = b.games[0].save.join("子目录/1.sav");
    fs::write(a.games[0].save.join("子目录/1.sav"), b"cloud version")?;
    fs::write(&file, b"local version")?;
    a.apply(&ra, &json!({"action":"backup","id":"localA"}), None)?;
    let mem = Memory::default();
    sync::exchange(&Full(&mem), &task(&ra), &a)?.apply(&mut a)?;
    assert_eq!(a.drive.skipped, 1);
    assert!(a.drive.upload_error.is_some());
    assert!(a.games[0].backups[0].cloud_file.is_empty());
    sync::exchange(&mem, &task(&ra), &a)?.apply(&mut a)?;
    assert_eq!(a.drive.skipped, 0);
    assert!(a.drive.upload_error.is_none());
    sync::exchange(&mem, &task(&rb), &b)?.apply(&mut b)?;
    let item = b.drive.files["localB"][0].clone();
    assert_eq!(fs::read(&file)?, b"local version");
    assert!(b.games[0].backups.is_empty());
    let (key, _) = archive::File::parse(&item.name).unwrap();
    let bytes = mem.get(&item.name, archive::LIMIT)?;
    assert!(archive::Import::prepare(&rb, &b.games[0], key, &item, &bytes[1..]).is_err());
    let staged = archive::Import::prepare(&rb, &b.games[0], key, &item, &bytes)?;
    staged.commit(&rb, &mut b)?;
    assert_eq!(fs::read(&file)?, b"local version");
    assert_eq!(b.games[0].backups[0].source, b.games[0].save);
    sync::exchange(&mem, &task(&rb), &b)?.apply(&mut b)?;
    assert_eq!(
        mem.list()?.iter().filter(|k| k.ends_with(".bin")).count(),
        1
    );
    b.apply(
        &rb,
        &json!({"action":"restore","id":"localB","stamp":item.stamp}),
        None,
    )?;
    assert_eq!(fs::read(&file)?, b"cloud version");
    assert!(b.games[0].backups[0].safety);
    vault::restore(&rb, &b.games[0], b.games[0].backups[0].stamp)?;
    assert_eq!(fs::read(&file)?, b"local version");
    b.save(&rb)?;
    let loaded = Library::load(&rb)?;
    assert_eq!(loaded.drive.device, b.drive.device);
    assert!(!loaded.drive.enabled);
    fs::remove_dir_all(base)?;
    Ok(())
}
