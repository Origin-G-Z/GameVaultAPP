use super::*;
use winreg::{RegKey, enums::*};

pub fn steam_dir() -> Option<PathBuf> {
    let mut dirs = Vec::new();
    for (root, key, name) in [
        (HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
    ] {
        if let Some(s) = RegKey::predef(root)
            .open_subkey(key)
            .ok()
            .and_then(|k| k.get_value::<String, _>(name).ok())
        {
            dirs.push(PathBuf::from(s));
        }
    }
    dirs.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    for d in drives() {
        dirs.push(d.join("steam"));
    }
    dirs.into_iter().find(|d| d.join("steam.exe").is_file())
}
fn drives() -> Vec<PathBuf> {
    let mask = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    (2..26)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| PathBuf::from(format!("{}:\\", (65 + i) as u8 as char)))
        .filter(|d| unsafe {
            windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(wide(d.as_os_str()).as_ptr())
                == 3
        })
        .collect()
}
fn pairs(data: &str) -> impl Iterator<Item = (&str, &str)> {
    data.lines().filter_map(|line| {
        let mut a = line.split('"');
        Some((a.nth(1)?, a.nth(1)?))
    })
}
fn files(p: &Path) -> impl Iterator<Item = PathBuf> {
    fs::read_dir(p)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
}
pub fn artwork(root: &Path, id: &str) -> (PathBuf, PathBuf) {
    let cache = root.join("appcache/librarycache");
    let mut banners = vec![];
    let mut choices: Vec<_> = WalkDir::new(cache.join(id))
        .max_depth(2)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let n = e.file_name().to_str()?.to_lowercase();
            if n.starts_with("library_hero") && !n.contains("blur") && picture(e.path()) {
                banners.push((!n.contains("schinese"), e.into_path()));
                return None;
            }
            let priority = if n.starts_with("library_600x900") || n.starts_with("library_capsule") {
                0
            } else if n.starts_with("library_header") || n.starts_with("header") {
                4
            } else {
                return None;
            };
            Some((
                priority
                    + if n.contains("schinese") {
                        0
                    } else if n.ends_with("e.jpg") || n.ends_with("0.jpg") {
                        1
                    } else {
                        2
                    },
                e.into_path(),
            ))
        })
        .collect();
    choices.sort();
    let cover = choices
        .into_iter()
        .map(|(_, p)| p)
        .chain([
            cache.join(format!("{id}_library_600x900.jpg")),
            cache.join(format!("{id}_header.jpg")),
        ])
        .find(|p| p.is_file())
        .unwrap_or_default();
    let legacy = cache.join(format!("{id}_library_hero.jpg"));
    let banner = banners
        .into_iter()
        .min()
        .map(|(_, p)| p)
        .or_else(|| legacy.is_file().then_some(legacy))
        .unwrap_or_default();
    (cover, banner)
}
pub fn discover() -> Vec<Game> {
    let mut out = vec![];
    let steam = steam_dir();
    let mut libraries = Vec::new();
    if let Some(dir) = &steam {
        libraries.push(dir.clone());
        let data = fs::read_to_string(dir.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        for (k, v) in pairs(&data) {
            if k == "path" {
                libraries.push(PathBuf::from(v.replace("\\\\", "\\")));
            }
        }
    }
    let drives = drives();
    libraries.extend(drives.iter().map(|p| p.join("SteamLibrary")));
    libraries.sort();
    libraries.dedup();
    for dir in libraries {
        let apps = dir.join("steamapps");
        for p in files(&apps).filter(|p| p.extension().is_some_and(|x| x == "acf")) {
            let Ok(data) = fs::read_to_string(p) else {
                continue;
            };
            let get = |key: &str| {
                pairs(&data)
                    .find(|(k, _)| *k == key)
                    .map(|(_, v)| v)
                    .unwrap_or_default()
            };
            let app = get("appid");
            let name = get("name");
            let path = apps.join("common").join(get("installdir"));
            if app.parse::<u32>().is_err()
                || matches!(app, "228980" | "431960" | "365670" | "250820")
                || get("installdir").is_empty()
                || name.is_empty()
                || !path.is_dir()
            {
                continue;
            }
            let mut g = Game::new(format!("steam{app}"), name, "Steam", path);
            (g.cover, g.banner) = steam.as_ref().map(|r| artwork(r, app)).unwrap_or_default();
            g.last = get("LastPlayed").parse().unwrap_or_default();
            out.push(g)
        }
    }
    let epic = PathBuf::from(std::env::var_os("PROGRAMDATA").unwrap_or("C:\\ProgramData".into()))
        .join("Epic/EpicGamesLauncher/Data/Manifests");
    for p in files(&epic).filter(|p| p.extension().is_some_and(|x| x == "item")) {
        let Some(v) = fs::read(p)
            .ok()
            .and_then(|d| serde_json::from_slice::<Value>(&d).ok())
        else {
            continue;
        };
        let (Some(name), Some(root), Some(exe)) = (
            v["DisplayName"].as_str(),
            v["InstallLocation"].as_str(),
            v["LaunchExecutable"].as_str(),
        ) else {
            continue;
        };
        if v["bIsIncompleteInstall"] == true || name.starts_with("Unreal Engine") {
            continue;
        }
        let file = Path::new(root).join(exe);
        if valid_exe(&file) {
            let mut g = Game::new(id_for(&file), name, "Epic", root.into());
            g.exe = file;
            out.push(g);
        }
    }
    for d in drives {
        for path in files(&d.join("WeGameApps/rail_apps")).filter(|p| p.is_dir()) {
            let Some(file) = files(&path).find(|f| {
                valid_exe(f)
                    && f.file_stem()
                        .unwrap()
                        .to_string_lossy()
                        .to_lowercase()
                        .ends_with("client")
            }) else {
                continue;
            };
            let n = path.file_name().unwrap().to_string_lossy();
            let mut g = Game::new(
                id_for(&file),
                n.split('(').next().unwrap(),
                "WeGame",
                path.clone(),
            );
            g.exe = file;
            out.push(g);
        }
    }
    out.sort_by_key(|g| std::cmp::Reverse(g.last));
    out
}
#[test]
fn library_artwork_prefers_localized_assets() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("gv-art-{}", millis()));
    let cache = dir.join("appcache/librarycache/42/revision");
    fs::create_dir_all(&cache)?;
    for file in [
        "library_hero_blur.jpg",
        "library_hero.jpg",
        "library_hero_schinese.jpg",
        "library_header.jpg",
        "library_capsule_schinese.jpg",
    ] {
        fs::write(cache.join(file), b"fixture")?;
    }
    let (cover, banner) = artwork(&dir, "42");
    assert_eq!(cover, cache.join("library_capsule_schinese.jpg"));
    assert_eq!(banner, cache.join("library_hero_schinese.jpg"));
    assert_eq!(artwork(&dir, "43"), (PathBuf::new(), PathBuf::new()));
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn vdf() {
    assert_eq!(
        pairs("\t\"name\"\t\"中文 空格\"\r\n").next(),
        Some(("name", "中文 空格"))
    );
}
