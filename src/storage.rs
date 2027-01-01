//! Single writer. Stable session ordinals double as indices in the live tracker.
//! No game files, screenshots or credential blobs are copied into SQLite.
use super::*;
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashSet;
#[cfg(test)]
mod tests;

const FILE: &str = "library.sqlite3";
const STANDBY: &str = "library.previous.sqlite3";
const MANUAL: &str = "library.manual.sqlite3";
const SCHEMA: &str = r#"
CREATE TABLE preferences(singleton INTEGER PRIMARY KEY CHECK(singleton=1), data TEXT NOT NULL) STRICT;
CREATE TABLE games(
    id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL, name TEXT NOT NULL, platform TEXT NOT NULL,
    favorite INTEGER NOT NULL, status TEXT NOT NULL, note TEXT NOT NULL,
    seconds INTEGER NOT NULL CHECK(seconds>=0), last INTEGER NOT NULL, details TEXT NOT NULL
) STRICT;
CREATE TABLE sessions(
    seq INTEGER PRIMARY KEY CHECK(seq>=0), game_id TEXT NOT NULL, process TEXT NOT NULL,
    start INTEGER NOT NULL, seconds INTEGER NOT NULL CHECK(seconds>=0), remote TEXT NOT NULL
) STRICT;
CREATE INDEX game_history ON sessions(game_id,start DESC);
PRAGMA application_id=1196837964;
PRAGMA user_version=1;
"#;

fn connect(path: &Path) -> Result<Connection> {
    // Never silently recreate a missing or damaged database on a write.
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(Duration::from_secs(2))?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
    let app: i64 = db.query_row("PRAGMA application_id", [], |row| row.get(0))?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    ensure!(
        app == 1196837964 && version == 1,
        "数据库格式或版本不受支持，请检查文件或使用匹配的 GameVault 版本"
    );
    Ok(db)
}

fn verify(conn: &Connection) -> Result<()> {
    let result: String = conn.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
    ensure!(result == "ok", "数据库完整性检查失败");
    Ok(())
}

fn read(path: &Path) -> Result<Library> {
    let mut c = connect(path)?;
    let tx = c.transaction()?;
    verify(&tx)?;
    let settings: String = tx.query_row(
        "SELECT data FROM preferences WHERE singleton=1",
        [],
        |row| row.get(0),
    )?;
    let mut db = Library {
        prefs: serde_json::from_str(&settings)?,
        ..Library::default()
    };
    {
        let mut query=tx.prepare("SELECT id,name,platform,favorite,status,note,seconds,last,details FROM games ORDER BY ordinal")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            let mut g: Game = serde_json::from_str(&row.get::<_, String>(8)?)?;
            g.id = row.get(0)?;
            g.name = row.get(1)?;
            g.platform = row.get(2)?;
            g.favorite = row.get(3)?;
            g.status = row.get(4)?;
            g.note = row.get(5)?;
            g.seconds = row.get(6)?;
            g.last = row.get(7)?;
            db.games.push(g);
        }
    }
    {
        let mut query = tx.prepare(
            "SELECT seq,game_id,process,start,seconds,remote FROM sessions ORDER BY seq",
        )?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            ensure!(
                row.get::<_, usize>(0)? == db.sessions.len(),
                "游玩记录编号不连续"
            );
            db.sessions.push(Session {
                id: row.get(1)?,
                process: row.get(2)?,
                start: row.get(3)?,
                seconds: row.get(4)?,
                remote: row.get(5)?,
            });
        }
    }
    tx.commit()?;
    Library::prepare(db)
}

fn settings(tx: &Connection, db: &Library) -> Result<()> {
    tx.execute("INSERT INTO preferences VALUES(1,?1) ON CONFLICT(singleton) DO UPDATE SET data=excluded.data WHERE data<>excluded.data",
        [serde_json::to_string(&db.prefs)?])?;
    Ok(())
}

fn game(tx: &Connection, index: usize, g: &Game) -> Result<()> {
    // Explicit columns are authoritative. The remaining per-game fields can
    // evolve with serde defaults without duplicating the play counters.
    let mut value = serde_json::to_value(g)?;
    let map = value.as_object_mut().context("游戏资料格式错误")?;
    for key in [
        "id",
        "name",
        "platform",
        "favorite",
        "status",
        "note",
        "seconds",
        "last",
        "running",
        "save_choices",
    ] {
        map.remove(key);
    }
    tx.prepare_cached("INSERT INTO games VALUES(?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET
        ordinal=excluded.ordinal,name=excluded.name,platform=excluded.platform,favorite=excluded.favorite,
        status=excluded.status,note=excluded.note,seconds=excluded.seconds,last=excluded.last,details=excluded.details
        WHERE (ordinal,name,platform,favorite,status,note,seconds,last,details)
        IS NOT (excluded.ordinal,excluded.name,excluded.platform,excluded.favorite,excluded.status,excluded.note,excluded.seconds,excluded.last,excluded.details)")?
        .execute(params![g.id,index,g.name,g.platform,g.favorite,g.status,g.note,g.seconds,g.last,serde_json::to_string(&value)?])?;
    Ok(())
}

fn session(tx: &Connection, seq: usize, s: &Session) -> Result<()> {
    tx.prepare_cached("INSERT INTO sessions VALUES(?,?,?,?,?,?) ON CONFLICT(seq) DO UPDATE SET
        game_id=excluded.game_id,process=excluded.process,start=excluded.start,seconds=excluded.seconds,remote=excluded.remote
        WHERE (game_id,process,start,seconds,remote) IS NOT (excluded.game_id,excluded.process,excluded.start,excluded.seconds,excluded.remote)")?
        .execute(params![seq,s.id,s.process,s.start,s.seconds,s.remote])?;
    Ok(())
}

fn snapshot(tx: &Connection, db: &Library) -> Result<()> {
    settings(tx, db)?;
    let ids: HashSet<_> = db.games.iter().map(|g| g.id.as_str()).collect();
    ensure!(ids.len() == db.games.len(), "存在重复游戏标识，已取消写入");
    {
        let mut stmt = tx.prepare("SELECT id FROM games")?;
        let existing = stmt
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for id in existing {
            if !ids.contains(id.as_str()) {
                tx.execute("DELETE FROM games WHERE id=?", [id])?;
            }
        }
    }
    for (i, g) in db.games.iter().enumerate() {
        game(tx, i, g)?;
    }
    for (i, s) in db.sessions.iter().enumerate() {
        session(tx, i, s)?;
    }
    tx.execute("DELETE FROM sessions WHERE seq>=?", [db.sessions.len()])?;
    Ok(())
}

fn staged(root: &Path, work: impl FnOnce(&Path) -> Result<()>) -> Result<PathBuf> {
    let tmp = root.join(format!(
        ".gv-{}-{}.sqlite3.tmp",
        std::process::id(),
        millis()
    ));
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)?;
    if let Err(e) = work(&tmp) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

fn create(root: &Path, db: &Library) -> Result<()> {
    let tmp = staged(root, |path| {
        let mut c = Connection::open(path)?;
        let tx = c.transaction()?;
        tx.execute_batch(SCHEMA)?;
        snapshot(&tx, db)?;
        tx.commit()?;
        drop(c);
        let check = read(path)?;
        ensure!(
            check.games.len() == db.games.len() && check.sessions == db.sessions,
            "迁移后记录不一致"
        );
        if root.join("library.json").try_exists()? {
            ensure!(
                serde_json::to_value(&check.prefs)? == serde_json::to_value(&db.prefs)?,
                "偏好设置迁移校验失败"
            );
            for (old, new) in db.games.iter().zip(&check.games) {
                ensure!(
                    serde_json::to_value(old)? == serde_json::to_value(new)?,
                    "游戏资料迁移校验失败"
                );
            }
        }
        Ok(())
    })?;
    // Hard-link promotion is not available on every Windows volume. Use a
    // no-overwrite move, after all connections to the new file have closed.
    use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
    if unsafe {
        MoveFileExW(
            wide(&tmp).as_ptr(),
            wide(root.join(FILE)).as_ptr(),
            MOVEFILE_WRITE_THROUGH,
        )
    } == 0
    {
        let error = std::io::Error::last_os_error();
        let _ = fs::remove_file(tmp);
        return Err(error).context("数据库初始化失败");
    }
    Ok(())
}

pub fn load(root: &Path) -> Result<Library> {
    let path = root.join(FILE);
    if path.try_exists()? {
        return read(&path).with_context(|| {
            format!(
                "无法打开 {}。原文件已保留，请检查权限、可用空间和数据库备份。",
                path.display()
            )
        });
    }
    ensure!(
        !root.join(STANDBY).try_exists()? && !root.join(MANUAL).try_exists()?,
        "主数据库缺失，已停止导入旧 JSON。请先检查 {} 中的数据库备份",
        root.display()
    );
    let legacy = root.join("library.json");
    let db = if legacy.try_exists()? {
        Library::prepare(
            serde_json::from_slice(&fs::read(legacy)?).context("旧游戏库无法解析，已保留原文件")?,
        )?
    } else {
        Library::default()
    };
    create(root, &db).context("无法建立 SQLite 游戏库，旧数据未改动")?;
    Ok(db)
}

pub fn save(root: &Path, db: &Library) -> Result<()> {
    let path = root.join(FILE);
    // New isolated libraries are also used by importers and tests.
    if !path.try_exists()? {
        ensure!(
            !root.join("library.json").try_exists()?
                && !root.join(STANDBY).try_exists()?
                && !root.join(MANUAL).try_exists()?,
            "数据库缺失，已停止写入"
        );
        return create(root, db);
    }
    let mut c = connect(&path)?;
    let tx = c.transaction()?;
    snapshot(&tx, db)?;
    tx.commit()?;
    Ok(())
}

pub fn save_change(
    root: &Path,
    db: &Library,
    action: &str,
    id: &str,
    active: &HashMap<String, usize>,
) -> Result<()> {
    let one_game = matches!(
        action,
        "favorite"
            | "metadata"
            | "status"
            | "hide"
            | "edit"
            | "watch"
            | "resetWatch"
            | "cover"
            | "resetCover"
            | "saveDir"
            | "adoptSave"
            | "album"
            | "refresh"
            | "launch"
    ) || (action == "note" && !id.is_empty());
    let config = matches!(
        action,
        "profile"
            | "#gallery"
            | "autoUpdate"
            | "autoInstall"
            | "background"
            | "autoGuides"
            | "alarm"
            | "note"
    );
    if !one_game && !config {
        return save(root, db);
    }
    let mut c = connect(&root.join(FILE))?;
    let tx = c.transaction()?;
    if one_game {
        let index = db
            .games
            .iter()
            .position(|g| g.id == id)
            .context("游戏已移除")?;
        game(&tx, index, &db.games[index])?;
        if let Some(&seq) = active.get(id) {
            session(&tx, seq, &db.sessions[seq])?;
        }
    } else {
        settings(&tx, db)?;
    }
    tx.commit()?;
    Ok(())
}

pub fn checkpoint(root: &Path, db: &Library, changed: &HashMap<String, usize>) -> Result<()> {
    let mut c = connect(&root.join(FILE))?;
    let tx = c.transaction()?;
    for (id, &seq) in changed {
        let g = db
            .games
            .iter()
            .find(|g| &g.id == id)
            .context("计时游戏已移除")?;
        let s = db
            .sessions
            .get(seq)
            .filter(|s| &s.id == id)
            .context("计时会话不匹配")?;
        ensure!(
            tx.execute(
                "UPDATE games SET seconds=?,last=? WHERE id=?",
                params![g.seconds, g.last, id]
            )? == 1,
            "游戏计时行缺失"
        );
        session(&tx, seq, s)?;
    }
    tx.commit()?;
    Ok(())
}

pub fn backup(root: &Path, manual: bool) -> Result<()> {
    let target = root.join(if manual { MANUAL } else { STANDBY });
    if !manual
        && fs::metadata(&target)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age < Duration::from_secs(86400))
    {
        return Ok(());
    }
    let tmp = staged(root, |path| {
        let source = connect(&root.join(FILE))?;
        source.backup(
            rusqlite::MAIN_DB,
            path,
            None::<fn(rusqlite::backup::Progress)>,
        )?;
        read(path)?;
        Ok(())
    })?;
    fs::rename(&tmp, target).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(())
}
