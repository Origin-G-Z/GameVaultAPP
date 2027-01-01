use super::*;

fn dir(name: &str) -> Result<PathBuf> {
    let root =
        std::env::temp_dir().join(format!("gv-db-{}-{name}-{}", std::process::id(), millis()));
    fs::create_dir(&root)?;
    Ok(root)
}
fn fixture() -> Value {
    json!({
        "player":"旧版玩家","auto_update":true,"track":true,"global_note":"助手",
        "appearance":{"theme":"art","slides":["ridge"]},
        "games":[{"id":"steam7","platform":"Steam","name":"测试","favorite":true,
        "status":"done","note":"记录","metadata":{"rating":8},"seconds":150,
        "steam_minutes":10,"shots":["D:/album/1.png"],"save":"D:/game/saves",
        "backups":[{"stamp":5,"size":42,"source":"D:/game/saves","safety":true}]},
        {"id":"local5","platform":"本地","name":"第二款","seconds":45}],
        "sessions":[{"id":"local5","process":"游戏.exe","seconds":45,"start":50},
                    {"id":"steam7","process":"OneDrive","seconds":150,"start":30,"remote":"device-record"}]
    })
}
#[test]
fn migrates_once_preserves_json_and_supports_partial_writes() -> Result<()> {
    let root = dir("legacy")?;
    let source = root.join("library.json");
    let original = serde_json::to_vec(&fixture())?;
    fs::write(&source, &original)?;
    let mut db = load(&root)?;
    let after = load(&root)?;
    assert_eq!(serde_json::to_value(&db)?, serde_json::to_value(&after)?);
    assert_eq!(db.player, "旧版玩家");
    assert!(db.auto_update && !db.auto_install);
    assert_eq!(db.games[0].metadata, after.games[0].metadata);
    assert_eq!(db.games[0].steam_offset, 450);
    assert_eq!(db.sessions[1].remote, "device-record");
    assert_eq!(db.games[0].backups[0].stamp, 5);
    assert_eq!(db.games[0].shots.len(), 1);
    db.games[0].favorite = false;
    db.games[1].note = "untouched".into();
    save_change(&root, &db, "favorite", "steam7", &HashMap::new())?;
    db.player = "迁移后".into();
    save_change(&root, &db, "profile", "", &HashMap::new())?;
    let mut after = load(&root)?;
    assert!(!after.games[0].favorite);
    assert!(after.games[1].note.is_empty());
    assert_eq!(after.player, "迁移后");
    assert_eq!(fs::read(&source)?, original);
    after.games.remove(0);
    after.sessions.clear();
    save(&root, &after)?;
    let again = load(&root)?;
    assert_eq!(again.games.len(), 1);
    assert_eq!(again.games[0].id, "local5");
    assert!(again.sessions.is_empty());
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn invalid_legacy_and_corrupt_databases_never_fall_back_to_empty() -> Result<()> {
    let root = dir("invalid")?;
    let input = root.join("library.json");
    fs::write(&input, b"{")?;
    assert!(load(&root).is_err() && !root.join(FILE).exists());
    assert_eq!(fs::read(&input)?, b"{");
    let mut duplicate = fixture();
    duplicate["games"][1]["id"] = json!("steam7");
    fs::write(&input, serde_json::to_vec(&duplicate)?)?;
    assert!(load(&root).is_err() && !root.join(FILE).exists());
    fs::write(&input, serde_json::to_vec(&fixture())?)?;
    fs::write(root.join(FILE), b"not a database")?;
    assert!(load(&root).is_err());
    assert!(save(&root, &Library::default()).is_err());
    assert_eq!(fs::read(root.join(FILE))?, b"not a database");
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn constraint_failure_rolls_back_all_rows_and_backups_are_independent() -> Result<()> {
    let root = dir("backup")?;
    let mut db: Library = serde_json::from_value(fixture())?;
    save(&root, &db)?;
    backup(&root, false)?;
    db.player = "new".into();
    db.games[0].note = "new".into();
    db.sessions[1].seconds = u64::MAX;
    assert!(save(&root, &db).is_err());
    let old = load(&root)?;
    assert_eq!(old.player, "旧版玩家");
    assert_eq!(old.games[0].note, "记录");
    db.sessions[1].seconds = 150;
    save(&root, &db)?;
    backup(&root, true)?;
    backup(&root, false)?;
    assert_eq!(read(&root.join(MANUAL))?.player, "new");
    assert_eq!(read(&root.join(STANDBY))?.player, "旧版玩家");
    fs::rename(root.join(FILE), root.join("unavailable"))?;
    assert!(load(&root).is_err());
    assert!(!root.join(FILE).exists());
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn large_library_clock_delta_and_transaction() -> Result<()> {
    let root = dir("large")?;
    let mut db = Library::default();
    for i in 0..500 {
        db.games.push(Game::new(
            format!("steam{i}"),
            "测试",
            "Steam",
            PathBuf::new(),
        ));
    }
    for i in 0..10000 {
        db.sessions.push(Session {
            id: format!("steam{}", i % 500),
            start: 1000 + i * 60,
            seconds: 60,
            process: "game.exe".into(),
            remote: String::new(),
        });
    }
    db.games[499].running = "game.exe".into();
    db.games[499].seconds = 1200;
    save(&root, &db)?;
    let mut mirror = db.clone();
    let active = HashMap::from([("steam499".to_owned(), 9999)]);
    db.sessions[9999].seconds += 1;
    db.games[499].seconds += 1;
    let payload = counter_patch(&db, &mut mirror, &active).unwrap();
    let original = serde_json::to_vec(&db)?;
    println!(
        "500 games / 10000 sessions: full {} bytes, delta {} bytes",
        original.len(),
        payload.len()
    );
    assert!(payload.len() < 128 && payload.len() * 1000 < original.len());
    assert_eq!(serde_json::to_vec(&mirror)?, original);
    db.sessions[9999].process = "new.exe".into();
    assert!(counter_patch(&db, &mut mirror, &active).is_none());
    checkpoint(&root, &db, &active)?;
    let loaded = load(&root)?;
    assert_eq!(loaded.sessions.len(), 10000);
    assert_eq!(loaded.sessions[9999].seconds, 61);
    assert_eq!(loaded.games[499].seconds, 1201);
    assert_eq!(loaded.sessions[9999].process, "new.exe");
    fs::remove_dir_all(root)?;
    Ok(())
}
