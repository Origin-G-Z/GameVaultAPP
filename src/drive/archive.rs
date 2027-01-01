//! Immutable, content-addressed backups. Paths are relative to a new staging
//! directory. Importing a backup never writes to the game's save directory.
use super::*;
use std::collections::HashSet;
use std::io::{Read, Write};
pub const LIMIT: usize = 250_000_000;
const HEADER: usize = 4 * 1024 * 1024;
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct File {
    pub name: String,
    pub stamp: u64,
    pub size: u64,
}
impl File {
    pub fn parse(name: &str) -> Option<(&str, Self)> {
        let mut parts = name.strip_prefix("gvb1-")?.strip_suffix(".bin")?.split('-');
        let key = parts.next()?;
        let stamp = parts.next()?.parse().ok()?;
        let size = parts.next()?.parse().ok()?;
        let digest = parts.next()?;
        if parts.next().is_some()
            || !hex(key, 64)
            || !hex(digest, 64)
            || stamp == 0
            || stamp > millis() + 86400000
            || size > LIMIT as u64
        {
            return None;
        }
        Some((
            key,
            Self {
                name: name.into(),
                stamp,
                size,
            },
        ))
    }
}
#[derive(Serialize, Deserialize)]
struct Entry {
    name: String,
    bytes: Option<u64>,
}
fn relative(s: &str) -> Result<PathBuf> {
    ensure!(
        !s.is_empty() && s.len() <= 4096 && s.split('/').count() <= 64,
        "存档文件路径过长或为空"
    );
    let mut path = PathBuf::new();
    for part in s.split('/') {
        let stem = part.split('.').next().unwrap().trim_end().to_uppercase();
        ensure!(
            !part.is_empty()
                && !part.ends_with([' ', '.'])
                && !part.contains(['\\', ':', '<', '>', '"', '?', '*', '|'])
                && !part.chars().any(char::is_control)
                && !matches!(
                    stem.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
                )
                && !["COM", "LPT"].iter().any(|p| {
                    stem.strip_prefix(p)
                        .is_some_and(|n| n.chars().count() == 1 && n.chars().all(char::is_numeric))
                }),
            "存档内含不安全的文件路径"
        );
        path.push(part);
    }
    Ok(path)
}

pub fn pack(root: &Path, id: &str, key: &str, b: &vault::Backup) -> Result<(File, Vec<u8>)> {
    ensure!(b.size < LIMIT as u64, "单份备份超过 250 MB");
    let path = root.join("backups").join(id).join(b.stamp.to_string());
    vault::check_dir(&root.join("backups"))?;
    vault::check_dir(path.parent().unwrap())?;
    let mut paths = vault::entries(&path)?;
    ensure!(paths.len() <= 20000, "存档文件数超过 20000");
    paths.sort();
    let mut files = vec![];
    let mut size = 0u64;
    for (p, dir) in paths {
        let name = p.to_str().context("存档文件名无法转换")?.replace('\\', "/");
        relative(&name)?;
        let bytes = if dir {
            None
        } else {
            let n = fs::metadata(path.join(p))?.len();
            size = size.checked_add(n).context("存档过大")?;
            Some(n)
        };
        files.push(Entry { name, bytes });
    }
    ensure!(size == b.size, "备份内容已变化");
    let header = serde_json::to_vec(&files)?;
    ensure!(
        header.len() <= HEADER && header.len() + 4 + size as usize <= LIMIT,
        "备份含索引超过 250 MB 或目录过大"
    );
    let mut bytes = Vec::with_capacity(header.len() + 4 + size as usize);
    bytes.extend_from_slice(&(header.len() as u32).to_le_bytes());
    bytes.extend(header);
    for item in files {
        if let Some(n) = item.bytes {
            let count = fs::File::open(path.join(relative(&item.name)?))?
                .take(n + 1)
                .read_to_end(&mut bytes)?;
            ensure!(count as u64 == n, "存档内容已变化");
        }
    }
    let name = format!("gvb1-{key}-{}-{size}-{}.bin", b.stamp, sha256(&bytes)?);
    Ok((
        File {
            name,
            stamp: b.stamp,
            size,
        },
        bytes,
    ))
}

fn extract(tmp: &Path, data: &[u8], size: u64) -> Result<()> {
    ensure!((4..=LIMIT).contains(&data.len()), "备份长度无效");
    let len = u32::from_le_bytes(data[..4].try_into()?) as usize;
    ensure!(
        len <= HEADER && len + 4 <= data.len() && (data.len() - 4 - len) as u64 == size,
        "备份索引无效"
    );
    let entries: Vec<Entry> = serde_json::from_slice(&data[4..4 + len])?;
    ensure!(entries.len() <= 20000, "备份文件过多");
    let mut rest = &data[len + 4..];
    let mut seen = HashSet::new();
    for e in entries {
        let rel = relative(&e.name)?;
        ensure!(seen.insert(e.name.to_lowercase()), "备份中有重名文件");
        let to = tmp.join(&rel);
        if let Some(n) = e.bytes {
            ensure!(n <= rest.len() as u64, "备份文件长度无效");
            // Parent directories always precede children in the sorted manifest.
            vault::check_dir(to.parent().unwrap())?;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(to)?;
            file.write_all(&rest[..n as usize])?;
            rest = &rest[n as usize..];
        } else {
            fs::create_dir(to)?;
        }
    }
    ensure!(rest.is_empty(), "备份大小不匹配");
    Ok(())
}

pub struct Import {
    pub id: String,
    pub key: String,
    pub backup: vault::Backup,
    tmp: PathBuf,
}
impl Drop for Import {
    fn drop(&mut self) {
        if !self.tmp.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }
}
impl Import {
    pub fn prepare(root: &Path, g: &Game, key: &str, f: &File, data: &[u8]) -> Result<Self> {
        Self::stage(root, g, key, f, data, false)
    }
    pub(super) fn stage(
        root: &Path,
        g: &Game,
        key: &str,
        f: &File,
        data: &[u8],
        portable: bool,
    ) -> Result<Self> {
        let expected = format!("gvb1-{key}-{}-{}-{}.bin", f.stamp, f.size, sha256(data)?);
        ensure!(expected == f.name, "OneDrive 备份校验失败，请重新同步");
        if !portable || !g.save.as_os_str().is_empty() {
            vault::validate(root, &g.save)?;
        }
        let tmp = root.join(format!("import-{}.partial", device_id()?));
        fs::create_dir(&tmp)?;
        let item = Self {
            id: g.id.clone(),
            key: key.into(),
            backup: vault::Backup {
                stamp: f.stamp,
                size: f.size,
                source: g.save.clone(),
                safety: false,
                downloaded: true,
                portable,
                cloud_file: f.name.clone(),
            },
            tmp,
        };
        extract(&item.tmp, data, f.size)?;
        Ok(item)
    }
    pub fn commit(self, root: &Path, db: &mut Library) -> Result<()> {
        self.commit_path(root, db).map(|_| ())
    }
    pub(super) fn commit_path(mut self, root: &Path, db: &mut Library) -> Result<PathBuf> {
        ensure!(
            keys(db)?.get(&self.key) == Some(&self.id),
            "游戏关联已变化，请重新同步"
        );
        let g = db.game(&self.id)?;
        ensure!(self.backup.source == g.save, "存档目录已变化，请重新导入");
        ensure!(
            !g.backups
                .iter()
                .any(|b| b.cloud_file == self.backup.cloud_file && b.source == g.save),
            "此备份已导入"
        );
        let base = root.join("backups").join(&g.id);
        fs::create_dir_all(&base)?;
        vault::check_dir(&root.join("backups"))?;
        vault::check_dir(&base)?;
        while base.join(self.backup.stamp.to_string()).exists()
            || g.backups.iter().any(|b| b.stamp == self.backup.stamp)
        {
            self.backup.stamp += 1;
        }
        let destination = base.join(self.backup.stamp.to_string());
        fs::rename(&self.tmp, &destination)?;
        self.tmp.clear();
        g.backups.push(self.backup.clone());
        g.backups.sort_by_key(|b| std::cmp::Reverse(b.stamp));
        Ok(destination)
    }
}

#[test]
fn reject_paths() {
    for s in [
        "../evil",
        "a/../../evil",
        "c:evil",
        "a/d:/escape",
        "/root",
        "a//file",
        "a/.. /x",
        "a\\b",
        "c/aux.txt",
        "LPT¹.exe",
        "a:b",
        "a/.",
        "NUL",
    ] {
        assert!(relative(s).is_err(), "{s}");
    }
    assert!(relative("关卡/1.sav").is_ok());
}
