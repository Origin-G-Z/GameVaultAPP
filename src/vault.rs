use super::*;
use std::os::windows::fs::MetadataExt;

pub(crate) fn check_dir(path: &Path) -> Result<()> {
    ensure!(
        fs::symlink_metadata(path)?.file_attributes() & 0x400 == 0,
        "不支持链接或重解析点"
    );
    ensure!(
        path.is_dir() && path.canonicalize()?.parent().is_some(),
        "请选择具体的存档文件夹"
    );
    Ok(())
}
pub(crate) fn entries(root: &Path) -> Result<Vec<(PathBuf, bool)>> {
    check_dir(root)?;
    let mut list = vec![];
    for entry in WalkDir::new(root).min_depth(1) {
        let entry = entry?;
        let m = fs::symlink_metadata(entry.path())?;
        ensure!(
            m.file_attributes() & 0x400 == 0 && (m.is_file() || m.is_dir()),
            "存档中包含链接，操作已停止"
        );
        list.push((entry.path().strip_prefix(root)?.to_owned(), m.is_dir()));
    }
    Ok(list)
}
fn copy_tree(from: &Path, to: &Path, allow_empty: bool) -> Result<u64> {
    let paths = entries(from)?;
    ensure!(
        allow_empty || paths.iter().any(|(_, dir)| !*dir),
        "所选目录没有存档文件"
    );
    fs::create_dir_all(to)?;
    check_dir(to)?;
    let mut size = 0;
    for (rel, dir) in paths {
        let dst = to.join(&rel);
        if dir {
            fs::create_dir_all(&dst)?;
            check_dir(&dst)?
        } else {
            let temp = dst.with_file_name(format!(".gv-{}-{}.tmp", now(), size));
            let mut target = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?;
            let mut src = fs::File::open(from.join(&rel))?;
            size += std::io::copy(&mut src, &mut target)?;
            target.sync_all()?;
            drop(target);
            fs::rename(temp, &dst)?;
        }
    }
    Ok(size)
}
pub fn validate(root: &Path, dir: &Path) -> Result<()> {
    check_dir(dir)?;
    let a = root.canonicalize()?.to_string_lossy().to_lowercase();
    let b = dir.canonicalize()?.to_string_lossy().to_lowercase();
    ensure!(
        !Path::new(&a).starts_with(&b) && !Path::new(&b).starts_with(&a),
        "存档位置与游戏库数据目录不能重叠"
    );
    Ok(())
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Backup {
    pub stamp: u64,
    pub size: u64,
    pub source: PathBuf,
    pub safety: bool,
    #[serde(default)]
    pub cloud_file: String,
    #[serde(default)]
    pub downloaded: bool,
    #[serde(default)]
    pub portable: bool,
}
pub fn backup(root: &Path, g: &Game, safety: bool) -> Result<Backup> {
    validate(root, &g.save)?;
    let base = root.join("backups").join(&g.id);
    fs::create_dir_all(&base)?;
    let stamp = millis().max(
        g.backups
            .iter()
            .map(|b| b.stamp)
            .max()
            .unwrap_or(0)
            .saturating_add(1),
    );
    let tmp = base.join(format!("{stamp}.partial"));
    fs::create_dir(&tmp)?;
    let size = copy_tree(&g.save, &tmp, safety).inspect_err(|_| {
        // Only discard the staging folder created by this call.
        let _ = fs::remove_dir_all(&tmp);
    })?;
    fs::rename(&tmp, base.join(stamp.to_string()))?;
    Ok(Backup {
        stamp,
        size,
        source: g.save.clone(),
        safety,
        cloud_file: String::new(),
        downloaded: false,
        portable: false,
    })
}
pub fn restore(root: &Path, g: &Game, stamp: u64) -> Result<()> {
    let b = g
        .backups
        .iter()
        .find(|b| b.stamp == stamp)
        .context("找不到备份")?;
    ensure!(
        b.source == g.save || b.portable && b.source.as_os_str().is_empty(),
        "存档目录已改变，请先选回原目录"
    );
    validate(root, &g.save)?;
    let from = root.join("backups").join(&g.id).join(stamp.to_string());
    let mut bytes = 0;
    for (p, dir) in entries(&from)? {
        if !dir {
            bytes += fs::metadata(from.join(p))?.len();
        }
    }
    ensure!(bytes == b.size, "备份大小与原始记录不符，已取消恢复");
    entries(&g.save)?;
    copy_tree(&from, &g.save, true)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("gv-test-{}", millis()));
        let root = dir.join("data");
        let saves = dir.join("存档");
        fs::create_dir_all(&root)?;
        fs::create_dir_all(saves.join("子目录"))?;
        let file = saves.join("子目录/one.sav");
        fs::write(&file, b"old")?;
        let mut g = Game::new("x".into(), "test", "", PathBuf::new());
        g.save = saves;
        let b = backup(&root, &g, false)?;
        g.backups.push(b.clone());
        fs::write(&file, b"new")?;
        let safe = backup(&root, &g, true)?;
        g.backups.push(safe.clone());
        restore(&root, &g, b.stamp)?;
        assert_eq!(fs::read(&file)?, b"old");
        restore(&root, &g, safe.stamp)?;
        assert_eq!(fs::read(&file)?, b"new");
        fs::write(
            root.join("backups/x")
                .join(b.stamp.to_string())
                .join("子目录/one.sav"),
            b"broken",
        )?;
        assert!(restore(&root, &g, b.stamp).is_err());
        assert_eq!(fs::read(&file)?, b"new");
        assert!(validate(&root, &dir).is_err());
        assert!(validate(&root, &root).is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
