//! Portable migration is independent of OneDrive. A bundle contains a
//! length-limited JSON manifest and a stream of individually verified backups.
use super::*;
#[cfg(test)]
mod tests;
use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Write};
const MAGIC: &[u8] = b"GVAULT01";
const MAX_MANIFEST: usize = 64 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
struct Info {
    name: String,
    status: String,
    metadata: catalog::Metadata,
}
#[derive(Serialize, Deserialize)]
struct Manifest {
    games: BTreeMap<String, Info>,
    profiles: Vec<sync::Profile>,
    backups: usize,
}
fn put(out: &mut fs::File, b: &[u8]) -> Result<()> {
    out.write_all(&u32::try_from(b.len())?.to_le_bytes())?;
    out.write_all(b)?;
    Ok(())
}
fn get(input: &mut fs::File, limit: usize) -> Result<Vec<u8>> {
    let mut n = [0; 4];
    input.read_exact(&mut n)?;
    let len = u32::from_le_bytes(n) as usize;
    ensure!(len > 0 && len <= limit, "迁移文件数据长度异常");
    let mut bytes = vec![0; len];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}
fn export(root: &Path, path: &Path, db: &Library) -> Result<String> {
    ensure!(
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("gvpack")),
        "请选择 .gvpack 文件"
    );
    let dir = path.parent().context("导出目录无效")?;
    ensure!(
        !dir.canonicalize()?.starts_with(root.canonicalize()?),
        "请选择游戏库数据目录以外的位置"
    );
    let map = keys(db)?;
    let ids: HashMap<_, _> = map.iter().map(|(k, id)| (id, k)).collect();
    let mut data = Manifest {
        games: BTreeMap::new(),
        profiles: sync::portable(db, &map)?,
        backups: 0,
    };
    for g in &db.games {
        if let Some(&k) = ids.get(&g.id) {
            data.games.insert(
                k.clone(),
                Info {
                    name: g.name.clone(),
                    status: g.status.clone(),
                    metadata: g.metadata.clone(),
                },
            );
            data.backups += g.backups.len();
        }
    }
    let header = serde_json::to_vec(&data)?;
    ensure!(
        header.len() <= MAX_MANIFEST && data.backups <= 20000,
        "游戏库或备份数量超过迁移上限"
    );
    let tmp = dir.join(format!(".gv-{}.partial", device_id()?));
    let mut out = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)?;
    let result = (|| -> Result<()> {
        out.write_all(MAGIC)?;
        out.write_all(sha256(&header)?.as_bytes())?;
        put(&mut out, &header)?;
        for g in &db.games {
            let Some(&key) = ids.get(&g.id) else { continue };
            for backup in &g.backups {
                let (file, bytes) = archive::pack(root, &g.id, key, backup)
                    .with_context(|| format!("无法导出《{}》的备份", g.name))?;
                put(&mut out, file.name.as_bytes())?;
                put(&mut out, &bytes)?;
            }
        }
        out.sync_all()?;
        drop(out);
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(tmp);
        return Err(e);
    }
    Ok(format!(
        "导出完成 · {} 款游戏，{} 份备份，跳过 {} 款重名游戏",
        map.len(),
        data.backups,
        db.games.len() - map.len()
    ))
}

struct Plan {
    manifest: Manifest,
    matched: HashMap<String, String>,
    staged: Vec<archive::Import>,
}
fn inspect(
    root: &Path,
    path: &Path,
    db: &Library,
    confirm: impl FnOnce(&str) -> bool,
) -> Result<Option<Plan>> {
    let mut input = fs::File::open(path)?;
    let mut magic = [0; 8];
    input.read_exact(&mut magic)?;
    ensure!(magic == MAGIC, "无法识别迁移文件或版本不兼容");
    let mut digest = [0; 64];
    input.read_exact(&mut digest)?;
    let header = get(&mut input, MAX_MANIFEST)?;
    ensure!(sha256(&header)?.as_bytes() == digest, "迁移文件校验失败");
    let manifest: Manifest = serde_json::from_slice(&header).context("迁移目录格式无效")?;
    ensure!(
        manifest.backups <= 20000 && manifest.games.keys().all(|s| hex(s, 64)),
        "游戏或备份目录无效"
    );
    let mut matched = keys(db)?;
    matched.retain(|k, _| manifest.games.contains_key(k));
    let missing = manifest
        .games
        .iter()
        .filter(|(k, _)| !matched.contains_key(*k))
        .map(|(_, info)| info.name.chars().take(60).collect::<String>())
        .collect::<Vec<_>>();
    let hint = if missing.is_empty() {
        String::new()
    } else {
        format!(
            "\n未匹配示例：{}。可添加对应游戏后再次导入。",
            missing
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join("、")
        )
    };
    if !confirm(&format!(
        "匹配 {} 款游戏，跳过 {} 款。文件内共 {} 份备份。{hint}\n\n将补全本机空白资料和状态，按修改时间合并收藏与笔记，去重合并记录。仅导入匹配游戏的备份，不会写入游戏目录。请确认文件来源可信。",
        matched.len(),
        missing.len(),
        manifest.backups
    )) {
        return Ok(None);
    }
    let mut staged = Vec::new();
    let mut seen = HashSet::new();
    for _ in 0..manifest.backups {
        let name = String::from_utf8(get(&mut input, 256)?)?;
        let (key, file) = archive::File::parse(&name).context("迁移备份标识无效")?;
        ensure!(manifest.games.contains_key(key), "未声明的游戏备份");
        let bytes = get(&mut input, archive::LIMIT)?;
        ensure!(
            name.ends_with(&format!("-{}.bin", sha256(&bytes)?)),
            "存档备份校验失败，已停止导入"
        );
        let Some(id) = matched.get(key) else { continue };
        let g = db
            .games
            .iter()
            .find(|g| &g.id == id)
            .context("游戏已移除")?;
        if !seen.insert(name.clone())
            || g.backups.iter().any(|b| {
                b.cloud_file == name
                    || b.stamp == file.stamp
                        && archive::pack(root, id, key, b).is_ok_and(|(f, _)| f.name == name)
            })
        {
            continue;
        }
        staged.push(archive::Import::stage(root, g, key, &file, &bytes, true)?);
    }
    ensure!(input.read(&mut [0])? == 0, "迁移文件存在多余数据");
    Ok(Some(Plan {
        manifest,
        matched,
        staged,
    }))
}
impl Plan {
    fn commit(self, root: &Path, db: &mut Library) -> Result<String> {
        let keys = keys(db)?;
        let mut next = db.clone();
        ensure!(
            keys.iter()
                .filter(|(k, _)| self.manifest.games.contains_key(*k))
                .count()
                == self.matched.len(),
            "游戏库已变化，请重新导入"
        );
        for (key, id) in &self.matched {
            ensure!(keys.get(key) == Some(id), "游戏匹配已变化，请重新导入");
            let info = &self.manifest.games[key];
            let g = next.game(id)?;
            ensure!(
                matches!(
                    info.status.as_str(),
                    "" | "planned" | "playing" | "paused" | "done" | "perfect" | "dropped"
                ),
                "游戏状态异常"
            );
            if g.status.is_empty() {
                g.status = info.status.clone();
            }
            let mut current = serde_json::to_value(&g.metadata)?;
            let other = serde_json::to_value(&info.metadata)?;
            for (k, v) in current.as_object_mut().context("游戏资料异常")? {
                if *v == "" || *v == 0 {
                    *v = other[k].clone();
                }
            }
            g.metadata = catalog::Metadata::from_input(id, &current)?;
        }
        sync::restore_profiles(&mut next, self.manifest.profiles, |key| {
            self.manifest.games.contains_key(key)
        })?;
        let mut created = vec![];
        let result = (|| -> Result<()> {
            for stage in self.staged {
                created.push(stage.commit_path(root, &mut next)?);
            }
            next.save(root)
        })();
        if let Err(e) = result {
            for path in created {
                let _ = fs::remove_dir_all(path);
            }
            return Err(e);
        }
        let count = next.sessions.len() - db.sessions.len();
        *db = next;
        Ok(format!(
            "已匹配 {} 款游戏，新增 {count} 条记录、{} 份备份。存档请手动恢复",
            self.matched.len(),
            created.len()
        ))
    }
}
enum Outcome {
    Exported(String),
    Import(Option<Plan>),
}
#[derive(Default)]
pub(crate) struct Service {
    pending: Option<mpsc::Receiver<Result<Outcome>>>,
}
impl Service {
    pub fn start(
        &mut self,
        root: &Path,
        path: Option<PathBuf>,
        exporting: bool,
        db: &mut Library,
    ) -> Result<()> {
        ensure!(self.pending.is_none(), "已有迁移任务正在运行");
        let path = path.context("未选择迁移文件")?;
        if db.drive.device.is_empty() {
            db.drive.device = device_id()?;
            db.save(root)?;
        }
        let root = root.to_owned();
        let snapshot = db.clone();
        let (tx, rx) = mpsc::channel();
        thread::Builder::new()
            .name("migration".into())
            .spawn(move || {
                let result = if exporting {
                    export(&root, &path, &snapshot).map(Outcome::Exported)
                } else {
                    inspect(&root, &path, &snapshot, |text| {
                        rfd::MessageDialog::new()
                            .set_title("确认合并迁移数据")
                            .set_description(text)
                            .set_buttons(rfd::MessageButtons::YesNo)
                            .show()
                            == rfd::MessageDialogResult::Yes
                    })
                    .map(Outcome::Import)
                };
                let _ = tx.send(result);
            })?;
        self.pending = Some(rx);
        Ok(())
    }
    pub fn poll(&mut self, db: &mut Library, root: &Path) -> Option<(bool, Result<String>)> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err(anyhow::anyhow!("迁移任务中断")),
        };
        self.pending = None;
        Some(match result {
            Ok(Outcome::Exported(msg)) => (false, Ok(msg)),
            Ok(Outcome::Import(None)) => (false, Ok("已取消迁移".into())),
            Ok(Outcome::Import(Some(plan))) => {
                let result = plan.commit(root, db);
                (result.is_ok(), result)
            }
            Err(e) => (false, Err(e)),
        })
    }
}
