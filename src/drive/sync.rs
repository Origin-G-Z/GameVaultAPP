use super::*;
use std::collections::{BTreeMap, HashSet};
const SNAPSHOT_LIMIT: usize = 16 * 1024 * 1024;

// Only these fields are written to the OneDrive folder. Never serialize Library or Game here.
#[derive(Serialize, Deserialize, Default, Clone)]
struct Record {
    favorite: (u64, bool),
    note: (u64, String),
}
#[derive(Serialize, Deserialize)]
struct Play {
    key: String,
    seq: u64,
    start: u64,
    seconds: u64,
}
#[derive(Serialize, Deserialize, Default)]
pub(super) struct Profile {
    device: String,
    games: BTreeMap<String, Record>,
    global: (u64, String),
    plays: Vec<Play>,
}

pub(super) fn keys(db: &Library) -> Result<HashMap<String, String>> {
    let mut map = HashMap::new();
    for g in &db.games {
        let name = if g
            .id
            .strip_prefix("steam")
            .is_some_and(|s| s.parse::<u32>().is_ok())
        {
            g.id.clone()
        } else {
            format!("{}\n{}", g.platform, g.name.trim().to_lowercase())
        };
        let key = sha256(name.as_bytes())?;
        map.entry(key)
            .and_modify(|id: &mut String| id.clear())
            .or_insert_with(|| g.id.clone());
    }
    // Never guess which of two identically named titles owns a save.
    map.retain(|_, v| !v.is_empty());
    Ok(map)
}
fn note(rev: u64, text: &str) -> (u64, String) {
    (rev.max(u64::from(!text.is_empty())), text.to_owned())
}
impl Profile {
    fn capture(db: &Library, keys: &HashMap<String, String>) -> Self {
        let mut snap = Self {
            device: db.drive.device.clone(),
            global: note(db.drive.global_rev, &db.global_note),
            ..Default::default()
        };
        let ids: HashMap<_, _> = keys.iter().map(|(k, id)| (id, k)).collect();
        for g in &db.games {
            let Some(&key) = ids.get(&g.id) else { continue };
            let record = Record {
                favorite: (g.favorite_rev.max(u64::from(g.favorite)), g.favorite),
                note: note(g.note_rev, &g.note),
            };
            if record.favorite.0 > 0 || record.note.0 > 0 {
                snap.games.insert(key.clone(), record);
            }
        }
        for (i, s) in db.sessions.iter().enumerate() {
            if let Some(&key) = ids.get(&s.id)
                && s.remote.is_empty()
                && s.seconds > 0
            {
                snap.plays.push(Play {
                    key: key.clone(),
                    seq: i as u64,
                    start: s.start,
                    seconds: s.seconds,
                });
            }
        }
        snap
    }
    fn validate(&self, device: &str) -> Result<()> {
        let max = millis() + 86400000;
        let valid =
            |(rev, text): &(u64, String)| *rev <= max && text.encode_utf16().count() <= 12000;
        ensure!(
            self.device == device
                && valid(&self.global)
                && self
                    .games
                    .iter()
                    .all(|(k, r)| hex(k, 64) && r.favorite.0 <= max && valid(&r.note))
                && self.plays.iter().all(|p| hex(&p.key, 64)
                    && p.start > 0
                    && p.start <= max / 1000
                    && p.seconds <= max / 1000 - p.start),
            "同步记录格式或时间异常，请检查系统时钟"
        );
        Ok(())
    }
}
// Preserve the original author of imported sessions so OneDrive and repeated
// offline transfers agree on the same (device, start, sequence) identity.
pub(super) fn portable(db: &Library, map: &HashMap<String, String>) -> Result<Vec<Profile>> {
    let mut peers = vec![Profile::capture(db, map)];
    let ids: HashMap<_, _> = map.iter().map(|(key, id)| (id, key)).collect();
    let mut imported: BTreeMap<String, Profile> = BTreeMap::new();
    for s in &db.sessions {
        if s.remote.is_empty() {
            continue;
        }
        let Some(&key) = ids.get(&s.id) else { continue };
        let mut parts = s.remote.split('-');
        let device = parts.next().unwrap_or_default();
        ensure!(
            hex(device, 32) && parts.next().and_then(|v| v.parse().ok()) == Some(s.start),
            "跨设备会话标识无效"
        );
        let seq = parts.next().context("缺少会话序号")?.parse()?;
        let p = imported.entry(device.into()).or_insert_with(|| Profile {
            device: device.into(),
            ..Default::default()
        });
        p.plays.push(Play {
            key: key.clone(),
            seq,
            start: s.start,
            seconds: s.seconds,
        });
    }
    peers.extend(imported.into_values());
    Ok(peers)
}
pub(super) fn restore_profiles(
    db: &mut Library,
    peers: Vec<Profile>,
    known: impl Fn(&str) -> bool,
) -> Result<()> {
    for p in &peers {
        ensure!(hex(&p.device, 32), "迁移来源无效");
        p.validate(&p.device)?;
        ensure!(
            p.games.keys().all(|key| known(key)) && p.plays.iter().all(|play| known(&play.key)),
            "迁移文件包含未声明的游戏"
        );
    }
    Changes {
        peers,
        transfer: true,
        ..Default::default()
    }
    .apply(db)
}
#[derive(Default)]
pub(super) struct Changes {
    transfer: bool,
    peers: Vec<Profile>,
    files: Vec<archive::File>,
    receipts: Vec<(String, u64, String)>,
    pub skipped: usize,
    upload_error: Option<String>,
}

fn merge_note(
    local: &mut String,
    rev: &mut u64,
    new: (u64, String),
    label: &str,
    old: &mut Vec<Previous>,
) {
    if new.0 == 0 || (new.0, &new.1) <= ((*rev).max(u64::from(!local.is_empty())), &*local) {
        return;
    }
    if !local.is_empty() && new.1 != *local {
        old.insert(
            0,
            Previous {
                label: label.into(),
                text: local.clone(),
                at: now(),
            },
        );
    }
    *rev = new.0;
    *local = new.1;
}
impl Changes {
    pub fn apply(self, db: &mut Library) -> Result<()> {
        let map = keys(db)?;
        let index: HashMap<_, _> = db
            .games
            .iter()
            .enumerate()
            .map(|(i, g)| (g.id.clone(), i))
            .collect();
        let find = |k: &str| map.get(k).and_then(|id| index.get(id)).copied();
        let mut positions: HashMap<_, _> = db
            .sessions
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.remote.is_empty())
            .map(|(i, s)| (s.remote.clone(), i))
            .collect();
        let mut records: HashMap<String, Record> = HashMap::new();
        let mut global = (0, String::new());
        for peer in self.peers {
            global = global.max(peer.global);
            for (key, r) in peer.games {
                let rec = records.entry(key).or_default();
                rec.favorite = rec.favorite.max(r.favorite);
                rec.note = std::mem::take(&mut rec.note).max(r.note);
            }
            if peer.device == db.drive.device {
                continue;
            }
            for p in peer.plays {
                let Some(i) = find(&p.key) else { continue };
                if p.start <= db.drive.ignore_before {
                    continue;
                }
                let g = &mut db.games[i];
                // A local game's display name can change without creating another session.
                let remote = format!("{}-{}-{}", peer.device, p.start, p.seq);
                // Append only: the tracker holds live indices into this vector.
                let pos = *positions.entry(remote.clone()).or_insert_with(|| {
                    db.sessions.push(Session {
                        id: g.id.clone(),
                        start: p.start,
                        seconds: 0,
                        process: if self.transfer {
                            "迁移 · 其他设备"
                        } else {
                            "OneDrive · 其他设备"
                        }
                        .into(),
                        remote,
                    });
                    db.sessions.len() - 1
                });
                let s = &mut db.sessions[pos];
                if s.id != g.id {
                    continue;
                }
                let delta = p.seconds.saturating_sub(s.seconds);
                s.seconds += delta;
                g.last = g.last.max(p.start);
                g.seconds = g.seconds.checked_add(delta).context("游玩时长超出范围")?;
                g.steam_offset = g.steam_offset.saturating_sub(delta);
                g.reconcile_time();
            }
        }
        merge_note(
            &mut db.prefs.global_note,
            &mut db.prefs.drive.global_rev,
            global,
            "通用笔记",
            &mut db.prefs.drive.previous,
        );
        for (k, r) in records {
            let Some(i) = find(&k) else { continue };
            let g = &mut db.games[i];
            if r.favorite > (g.favorite_rev.max(u64::from(g.favorite)), g.favorite) {
                (g.favorite_rev, g.favorite) = r.favorite;
            }
            merge_note(
                &mut g.note,
                &mut g.note_rev,
                r.note,
                &g.name,
                &mut db.prefs.drive.previous,
            );
        }
        for (id, stamp, file) in self.receipts {
            if let Some(&i) = index.get(&id)
                && let Some(b) = db.games[i].backups.iter_mut().find(|b| b.stamp == stamp)
            {
                b.cloud_file = file;
            }
        }
        if self.transfer {
            return Ok(());
        }
        db.drive.files.clear();
        for f in self.files {
            if let Some((k, _)) = archive::File::parse(&f.name)
                && let Some(id) = map.get(k)
            {
                db.drive.files.entry(id.clone()).or_default().push(f);
            }
        }
        for entries in db.drive.files.values_mut() {
            entries.sort_by_key(|f| std::cmp::Reverse(f.stamp));
        }
        db.drive.skipped = self.skipped;
        db.drive.upload_error = self.upload_error;
        db.drive.synced = now();
        Ok(())
    }
}

// Each installation writes only its own snapshot. Concurrent devices cannot
// replace one another's history, even if both were offline during edits.
pub(super) fn exchange(api: &impl Storage, task: &Task, db: &Library) -> Result<Changes> {
    let map = keys(db)?;
    let device = &db.drive.device;
    ensure!(hex(device, 32), "本机同步标识损坏");
    task.report("正在读取 OneDrive 文件夹");
    let mut names: HashSet<_> = api.list()?.into_iter().collect();
    let mut changes = Changes {
        skipped: db.games.len() - map.len(),
        ..Default::default()
    };
    let own = format!("gv1-{device}.json");
    let mut snapshot = Profile::capture(db, &map);
    let mut total = 0;
    let mut identical = false;
    for n in &names {
        task.check()?;
        let Some(id) = n
            .strip_prefix("gv1-")
            .and_then(|n| n.strip_suffix(".json"))
            .filter(|n| hex(n, 32))
        else {
            continue;
        };
        ensure!(changes.peers.len() < 100, "同步设备记录过多");
        let bytes = api.get(n, SNAPSHOT_LIMIT)?;
        total += bytes.len();
        ensure!(total <= 64 * 1024 * 1024, "同步记录过大");
        let mut profile: Profile =
            serde_json::from_slice(&bytes).context("同步记录损坏，已停止同步")?;
        profile.validate(id)?;
        if n == &own {
            // Preserve records for games not currently present in this library.
            // A failed local save must not overwrite a newer cloud revision.
            snapshot.global = snapshot.global.max(profile.global.clone());
            for (k, r) in &profile.games {
                let record = snapshot.games.entry(k.clone()).or_default();
                record.favorite = record.favorite.max(r.favorite);
                if r.note > record.note {
                    record.note = r.note.clone();
                }
            }
            for p in profile.plays.drain(..) {
                if !map.contains_key(&p.key) && p.start > db.drive.ignore_before {
                    snapshot.plays.push(p);
                }
            }
            identical = serde_json::to_vec(&snapshot)? == bytes;
        }
        changes.peers.push(profile);
    }
    if !identical {
        snapshot.validate(device)?;
        let bytes = serde_json::to_vec(&snapshot)?;
        ensure!(
            bytes.len() <= SNAPSHOT_LIMIT,
            "本机记录超过单设备 16 MB 上限"
        );
        task.check()?;
        api.put(&own, &bytes)?;
    }
    let ids: HashMap<_, _> = map.iter().map(|(k, id)| (id, k)).collect();
    let mut uploads = 0;
    for g in &db.games {
        let Some(&key) = ids.get(&g.id) else { continue };
        let prefix = format!("gvb1-{key}-");
        for b in &g.backups {
            if b.downloaded || (b.cloud_file.starts_with(&prefix) && names.contains(&b.cloud_file))
            {
                continue;
            }
            if changes.upload_error.is_some() {
                changes.skipped += 1;
                continue;
            }
            task.check()?;
            let Ok((file, bytes)) = archive::pack(&task.root, &g.id, key, b) else {
                changes.skipped += 1;
                continue;
            };
            if names.insert(file.name.clone()) {
                uploads += 1;
                task.report(&format!("正在写入第 {uploads} 份备份"));
                task.check()?;
                if let Err(error) = api.put(&file.name, &bytes) {
                    task.check()?;
                    names.remove(&file.name);
                    changes.skipped += 1;
                    changes.upload_error = Some(error.to_string());
                    continue;
                }
            }
            changes.receipts.push((g.id.clone(), b.stamp, file.name));
        }
    }
    changes.files = names
        .iter()
        .filter_map(|n| archive::File::parse(n).map(|(_, f)| f))
        .collect();
    Ok(changes)
}
