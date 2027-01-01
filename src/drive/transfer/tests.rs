use super::*;

#[test]
fn two_installations_round_trip_and_repeated_import() -> Result<()> {
    let base = std::env::temp_dir().join(format!("gv-portable-{}", device_id()?));
    let source = base.join("first");
    let target = base.join("second");
    let save_a = base.join("old-saves");
    let save_b = base.join("new-saves");
    for path in [&source, &target, &save_a, &save_b] {
        fs::create_dir_all(path)?;
    }
    let data = base.join("games.gvpack");
    let mut a = Library::default();
    a.drive.device = device_id()?;
    a.global_note = "跨设备笔记".into();
    a.player = "PRIVATE_PLAYER_NAME".into();
    let mut g = Game::new("steam123".into(), "风雪", "Steam", "D:/PRIVATE_PATH".into());
    g.args = "PRIVATE_ARGUMENT".into();
    g.note = "第三关".into();
    g.status = "playing".into();
    g.favorite = true;
    g.seconds = 123;
    g.shots.push("D:/PRIVATE_IMAGE/file.png".into());
    g.metadata = serde_json::from_value(json!({"genres":"策略","rating":8}))?;
    g.save = save_a.clone();
    fs::write(save_a.join("slot.sav"), b"portable")?;
    g.backups.push(vault::backup(&source, &g, false)?);
    a.games.push(g);
    a.games.push(Game::new(
        "local2".into(),
        "not matched",
        "Epic",
        PathBuf::new(),
    ));
    a.sessions.push(Session {
        id: "steam123".into(),
        start: now() - 400,
        seconds: 100,
        process: "PRIVATE_PROCESS".into(),
        remote: String::new(),
    });
    let remote_start = now() - 100;
    a.sessions.push(Session {
        id: "steam123".into(),
        start: remote_start,
        seconds: 23,
        process: "other".into(),
        remote: format!("{}-{remote_start}-4", device_id()?),
    });
    export(&source, &data, &a)?;
    let bytes = fs::read(&data)?;
    assert!(!String::from_utf8_lossy(&bytes).contains("PRIVATE_"));
    let mut b = Library::default();
    b.drive.device = device_id()?;
    let mut local = Game::new("steam123".into(), "Test", "Steam", "C:/Games".into());
    local.metadata = serde_json::from_value(json!({"rating":10}))?;
    b.games.push(local);
    fs::write(save_b.join("slot.sav"), b"before")?;
    b.save(&target)?;
    assert!(inspect(&target, &data, &b, |_| false)?.is_none());
    assert!(!target.join("backups").exists());
    let mut damaged = bytes.clone();
    *damaged.last_mut().unwrap() ^= 1;
    let bad = base.join("broken.gvpack");
    fs::write(&bad, damaged)?;
    assert!(inspect(&target, &bad, &b, |_| true).is_err());
    assert_eq!(b.games[0].seconds, 0);
    for _ in 0..2 {
        let plan = inspect(&target, &data, &b, |message| message.contains("跳过 1 款"))?.unwrap();
        plan.commit(&target, &mut b)?;
        b = Library::load(&target)?;
        assert_eq!(b.games.len(), 1);
        assert_eq!(b.sessions.len(), 2);
        assert_eq!(b.games[0].seconds, 123);
        assert_eq!(b.games[0].status, "playing");
        assert_eq!(b.games[0].note, "第三关");
        assert!(b.games[0].favorite);
        assert_eq!(b.global_note, "跨设备笔记");
        assert_eq!(b.games[0].backups.len(), 1);
        assert!(b.games[0].backups[0].portable);
        let m = serde_json::to_value(&b.games[0].metadata)?;
        assert_eq!(m["rating"], 10);
        assert_eq!(m["genres"], "策略");
        assert_eq!(fs::read(save_b.join("slot.sav"))?, b"before");
    }
    b.games[0].save = save_b.clone();
    let stamp = b.games[0].backups[0].stamp;
    b.apply(
        &target,
        &json!({"action":"restore","id":"steam123","stamp":stamp}),
        None,
    )?;
    assert_eq!(fs::read(save_b.join("slot.sav"))?, b"portable");
    assert!(b.games[0].backups[0].safety);
    fs::remove_dir_all(base)?;
    Ok(())
}
