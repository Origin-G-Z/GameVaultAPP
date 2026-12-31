//! Use only OneDrive roots configured for this Windows user. The webview
//! selects a detected identity, never a path passed to a filesystem operation.
use super::*;
use std::io::{ErrorKind, Read, Write};
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows_sys::Win32::{
    Storage::FileSystem::*,
    System::SystemServices::{IO_REPARSE_TAG_CLOUD, IO_REPARSE_TAG_CLOUD_MASK},
};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct Folder {
    pub id: String,
    pub path: PathBuf,
    label: String,
}

impl Folder {
    fn for_account(root: &Path, account: &str, personal: bool) -> Result<Self> {
        ensure!(
            root.is_absolute() && root.parent().is_some() && !account.trim().is_empty(),
            "OneDrive 账号未就绪"
        );
        check(root, true)?;
        let path = root.join("GameVault");
        // A replacement account may reuse the same directory. Do not persist
        // the user's email or send it to the view.
        let id = sha256(
            format!(
                "{}\n{}",
                account.trim().to_lowercase(),
                path.to_string_lossy().to_lowercase()
            )
            .as_bytes(),
        )?;
        Ok(Self {
            id,
            path,
            label: if personal {
                "个人 OneDrive"
            } else {
                "工作或学校 OneDrive"
            }
            .into(),
        })
    }
    pub fn detect() -> Vec<Self> {
        let mut out = Vec::new();
        if let Ok(accounts) =
            RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\OneDrive\Accounts")
        {
            for slot in accounts.enum_keys().flatten() {
                let Ok(key) = accounts.open_subkey(&slot) else {
                    continue;
                };
                let read = |field: &str| {
                    key.get_value::<String, _>(field)
                        .ok()
                        .filter(|s| !s.trim().is_empty())
                };
                let Some(root) = read("UserFolder") else {
                    continue;
                };
                let Some(account) = read("cid").or_else(|| read("UserEmail")) else {
                    continue;
                };
                if let Ok(folder) = Self::for_account(
                    Path::new(&root),
                    &account,
                    slot.eq_ignore_ascii_case("Personal"),
                ) {
                    out.push(folder);
                }
            }
        }
        out.sort_by_key(|f| f.path.to_string_lossy().to_lowercase());
        out.dedup_by(|a, b| a.id == b.id);
        out
    }
    pub fn resolve(id: &str) -> Result<Self> {
        Self::detect().into_iter().find(|f|f.id==id)
            .context("原 OneDrive 账号或文件夹不可用，请检查客户端。若已换号或迁移目录，请先解除关联再选择。")
    }
    pub fn verify(&self) -> Result<()> {
        ensure!(
            &Self::resolve(&self.id)? == self,
            "OneDrive 目录已变化，请重新选择"
        );
        Ok(())
    }
    pub fn open(&self) -> Result<()> {
        self.verify()?;
        check(&self.path, true).context("尚未创建同步目录，请先完成一次同步")?;
        Command::new("explorer.exe").arg(&self.path).spawn()?;
        Ok(())
    }
}

// OneDrive Files On-Demand uses cloud reparse tags. Permit them, but not
// junctions, symlinks or other mechanisms redirecting to unrelated paths.
fn allowed_tag(tag: u32) -> bool {
    tag & !IO_REPARSE_TAG_CLOUD_MASK == IO_REPARSE_TAG_CLOUD
}
fn check(path: &Path, dir: bool) -> Result<()> {
    let f = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let mut info = FILE_ATTRIBUTE_TAG_INFO::default();
    let ok = unsafe {
        GetFileInformationByHandleEx(
            f.as_raw_handle(),
            FileAttributeTagInfo,
            (&mut info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    };
    ensure!(
        ok != 0 && (info.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) == dir,
        "同步路径类型异常"
    );
    ensure!(
        info.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0 || allowed_tag(info.ReparseTag),
        "同步路径含不支持的链接或重解析点"
    );
    Ok(())
}

pub struct Local {
    folder: Folder,
    verify: fn(&Folder) -> Result<()>,
}
impl Local {
    pub fn connect(folder: &Folder, root: &Path) -> Result<Self> {
        Self::prepare(folder, root, Folder::verify)
    }
    fn prepare(folder: &Folder, root: &Path, verify: fn(&Folder) -> Result<()>) -> Result<Self> {
        verify(folder)?;
        let base = folder.path.parent().context("无效的同步路径")?;
        check(base, true)?;
        let data = root.canonicalize()?.to_string_lossy().to_lowercase();
        let dest = base
            .canonicalize()?
            .join("GameVault")
            .to_string_lossy()
            .to_lowercase();
        ensure!(
            !Path::new(&dest).starts_with(&data) && !Path::new(&data).starts_with(&dest),
            "请勿将同步目录与 GameVault 本机数据目录重叠"
        );
        match fs::create_dir(&folder.path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).context("无法创建 OneDrive 同步目录，请检查写入权限"),
        }
        check(&folder.path, true)?;
        Ok(Self {
            folder: folder.clone(),
            verify,
        })
    }
    fn file(&self, name: &str) -> Result<PathBuf> {
        ensure!(valid_name(name), "无效的同步文件名");
        check(&self.folder.path, true)?;
        Ok(self.folder.path.join(name))
    }
}
fn valid_name(name: &str) -> bool {
    name.strip_prefix("gv1-")
        .and_then(|s| s.strip_suffix(".json"))
        .is_some_and(|s| hex(s, 32))
        || archive::File::parse(name).is_some()
}
impl Storage for Local {
    fn list(&self) -> Result<Vec<String>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.folder.path)? {
            let entry = entry?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if valid_name(&name) {
                check(&entry.path(), false)?;
                names.push(name);
            }
        }
        Ok(names)
    }
    fn get(&self, name: &str, limit: usize) -> Result<Vec<u8>> {
        let path = self.file(name)?;
        check(&path, false).context("同步文件不可用，请等待 OneDrive 完成同步后重试")?;
        let mut bytes = Vec::new();
        fs::File::open(&path)?
            .take(limit as u64 + 1)
            .read_to_end(&mut bytes)
            .context("无法读取文件，请检查 OneDrive 客户端或将文件设为始终保留在此设备上")?;
        ensure!(bytes.len() <= limit, "同步文件过大");
        Ok(bytes)
    }
    fn put(&self, name: &str, bytes: &[u8]) -> Result<()> {
        (self.verify)(&self.folder)?;
        let path = self.file(name)?;
        if path.try_exists()? {
            check(&path, false)?;
            ensure!(name.ends_with(".json"), "备份已存在，请重新同步");
        }
        // Readers on this PC see either the last complete file or the new one.
        // Other devices ignore temporary and conflict-copy filenames.
        let temp = self.folder.path.join(format!("gv-{}.tmp", device_id()?));
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let write = out.write_all(bytes).and_then(|_| out.sync_all());
        drop(out);
        let result = write.and_then(|_| fs::rename(&temp, &path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result.context("写入 OneDrive 文件夹失败，请检查空间和文件占用")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn test_only(_: &Folder) -> Result<()> {
        Ok(())
    }
    #[test]
    fn local_files_are_scoped_and_replaced_atomically() -> Result<()> {
        let base = std::env::temp_dir().join(format!("gv-folder-{}", device_id()?));
        let root = base.join("data");
        let mount = base.join("OneDrive 工作目录");
        fs::create_dir_all(&root)?;
        fs::create_dir_all(&mount)?;
        let folder = Folder::for_account(&mount, "mock-user", true)?;
        assert_ne!(
            folder.id,
            Folder::for_account(&mount, "other-user", true)?.id
        );
        assert!(!folder.path.exists());
        assert!(Local::prepare(&folder, &root, |_| bail!("account changed")).is_err());
        assert!(!folder.path.exists());
        let api = Local::prepare(&folder, &root, test_only)?;
        assert!(Local::prepare(&folder, &folder.path, test_only).is_err());
        let name = format!("gv1-{}.json", device_id()?);
        api.put(&name, b"one")?;
        api.put(&name, b"two")?;
        assert_eq!(api.get(&name, 3)?, b"two");
        assert!(api.get(&name, 2).is_err());
        for invalid in [
            "../other.json",
            r"D:\bad",
            "bad.tmp",
            "notes.txt",
            "gv1-test.json",
        ] {
            assert!(api.get(invalid, 100).is_err());
            assert!(api.put(invalid, b"data").is_err());
        }
        fs::write(folder.path.join("unrelated.txt"), "untouched")?;
        assert_eq!(api.list()?, vec![name]);
        assert!(allowed_tag(IO_REPARSE_TAG_CLOUD));
        assert!(allowed_tag(
            IO_REPARSE_TAG_CLOUD | IO_REPARSE_TAG_CLOUD_MASK
        ));
        assert!(!allowed_tag(0xA0000003));
        assert!(!allowed_tag(0xA000000C));
        fs::remove_dir_all(base)?;
        Ok(())
    }

    #[test]
    fn two_libraries_share_folder_without_game_credentials() -> Result<()> {
        let base = std::env::temp_dir().join(format!("gv-folder-{}", device_id()?));
        let mount = base.join("OneDrive");
        let ra = base.join("A");
        let rb = base.join("B");
        for dir in [&mount, &ra, &rb] {
            fs::create_dir_all(dir)?;
        }
        let folder = Folder::for_account(&mount, "mock-user", true)?;
        let mut a = Library::default();
        a.drive.folder = Some(folder.clone());
        a.drive.enabled = true;
        a.drive.device = device_id()?;
        let mut g = Game::new("steam7".into(), "Test", "Steam", PathBuf::new());
        g.favorite = true;
        g.note = "chapter 1".into();
        g.save = base.join("game");
        fs::create_dir(&g.save)?;
        fs::write(g.save.join("progress.sav"), b"save-data")?;
        g.backups.push(vault::backup(&ra, &g, false)?);
        a.games.push(g);
        a.save(&ra)?;
        a = Library::load(&ra)?;
        assert_eq!(a.drive.folder.as_ref(), Some(&folder));
        assert!(a.drive.enabled);
        let mut b = Library::default();
        b.drive.device = device_id()?;
        b.games
            .push(Game::new("steam7".into(), "Test", "Steam", PathBuf::new()));
        let sync_folder = |db: &mut Library, root: &Path| -> Result<()> {
            let task = Task {
                root: root.into(),
                cancel: Arc::new(AtomicBool::new(false)),
                events: mpsc::channel().0,
            };
            let api = Local::prepare(&folder, root, test_only)?;
            sync::exchange(&api, &task, db)?.apply(db)
        };
        sync_folder(&mut a, &ra)?;
        sync_folder(&mut b, &rb)?;
        assert_eq!(b.games[0].note, "chapter 1");
        assert!(b.games[0].favorite);
        assert!(b.games[0].backups.is_empty());
        assert_eq!(b.drive.files["steam7"].len(), 1);
        let f = &b.drive.files["steam7"][0];
        let api = Local::prepare(&folder, &rb, test_only)?;
        let bytes = api.get(&f.name, archive::LIMIT)?;
        assert!(bytes.ends_with(b"save-data"));
        assert_eq!(api.list()?.len(), 3);
        b.apply(
            &rb,
            &json!({"action":"note","id":"steam7","text":"chapter 2"}),
            None,
        )?;
        sync_folder(&mut b, &rb)?;
        sync_folder(&mut a, &ra)?;
        assert_eq!(a.games[0].note, "chapter 2");
        a.drive.unlink();
        assert!(!a.drive.enabled && a.drive.folder.is_none());
        assert!(folder.path.is_dir());
        assert_eq!(api.list()?.len(), 3);
        fs::remove_dir_all(base)?;
        Ok(())
    }

    #[test]
    fn old_graph_opt_in_does_not_enable_folder_sync() -> Result<()> {
        let mut state: State = serde_json::from_value(
            json!({"enabled":true,"account":"old","client":"old","synced":1,"global_rev":98}),
        )?;
        state.migrate();
        assert!(!state.enabled && state.folder.is_none() && state.synced == 0);
        assert_eq!(state.global_rev, 98);
        assert!(!serde_json::to_string(&state)?.contains("account"));
        Ok(())
    }

    #[test]
    #[ignore = "Read-only check for a configured Windows OneDrive account"]
    fn configured_root_detected() {
        let folders = Folder::detect();
        assert!(!folders.is_empty(), "No OneDrive client root detected");
        assert!(
            folders
                .iter()
                .all(|f| f.verify().is_ok() && f.path.ends_with("GameVault"))
        );
    }
}
