//! Steam's text KeyValues files and local app metadata. Unsupported records are skipped.
use super::*;
use std::collections::HashSet;

// Retain only the fields requested by the caller, never the entire client configuration.
pub fn visit(text: &str, mut field: impl FnMut(&[String], &str, &str)) {
    let mut stack = Vec::new();
    let mut pending = String::new();
    for line in text.lines() {
        let s = line.trim().trim_start_matches('\u{feff}');
        if s.starts_with('{') {
            stack.push(std::mem::take(&mut pending));
            continue;
        }
        if s.starts_with('}') {
            stack.pop();
            continue;
        }
        if !s.starts_with('"') {
            continue;
        }
        let mut it = s.split('"');
        let Some(k) = it.nth(1) else { continue };
        if let Some(v) = it.nth(1) {
            field(&stack, k, v)
        } else {
            pending = k.replace("\\\\", "\\")
        }
    }
}

#[derive(Default, Debug)]
pub struct Metadata {
    pub name: String,
    kind: String,
    pub saves: HashMap<String, HashMap<String, String>>,
}
impl Metadata {
    pub fn is_game(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "game" | "demo" | "application" | "mod" | "beta"
        ) && !self.name.is_empty()
    }
}
fn num(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}
fn string<'a>(d: &'a [u8], at: &mut usize) -> Option<&'a str> {
    let data = d.get(*at..)?;
    let n = data.iter().position(|c| *c == 0)?;
    *at += n + 1;
    Some(std::str::from_utf8(&data[..n]).unwrap_or_default())
}
fn parse_fields(data: &[u8], keys: Option<&[&str]>) -> Metadata {
    let mut meta = Metadata::default();
    let mut path: Vec<&str> = vec![];
    let mut i = 0;
    while i < data.len() && path.len() < 64 {
        let tag = data[i];
        i += 1;
        if tag == 8 {
            if path.pop().is_none() {
                break;
            }
            continue;
        }
        let key = if let Some(table) = keys {
            let Some(key) = num(data, i).and_then(|n| table.get(n)) else {
                break;
            };
            i += 4;
            *key
        } else {
            let Some(key) = string(data, &mut i) else {
                break;
            };
            key
        };
        match tag {
            0 => path.push(key),
            1 => {
                let Some(v) = string(data, &mut i) else { break };
                match path.as_slice() {
                    ["appinfo", "common"] if key == "name" => meta.name = v.into(),
                    ["appinfo", "common"] if key == "type" => meta.kind = v.to_ascii_lowercase(),
                    ["appinfo", "ufs", "savefiles", index]
                        if matches!(key, "root" | "path" | "pattern") =>
                    {
                        meta.saves
                            .entry(index.to_string())
                            .or_default()
                            .insert(key.into(), v.into());
                    }
                    _ => {}
                }
            }
            2 | 3 | 4 | 6 => i += 4,
            7 | 10 => i += 8,
            _ => break,
        }
    }
    meta
}
fn read_blob(data: &[u8], wanted: &HashSet<u32>, out: &mut HashMap<u32, Metadata>) -> Option<()> {
    let magic = num(data, 0)?;
    if magic == 0x0756442a {
        // Steam appinfo v42 consists of 256 shards with independent key tables.
        let count = num(data, 16)?;
        let index_bytes = num(data, 20)?;
        let key_bytes = num(data, 28)?;
        if count > 100_000 || index_bytes != count * 80 {
            return None;
        }
        let start = 44 + index_bytes;
        let payload = start + key_bytes;
        let keys: Vec<_> = data
            .get(start..payload)?
            .split(|&b| b == 0)
            .map(|s| std::str::from_utf8(s).unwrap_or_default())
            .collect();
        for idx in 0..count {
            let pos = 44 + idx * 80;
            let id = num(data, pos)? as u32;
            if !wanted.contains(&id) {
                continue;
            }
            let start = payload + num(data, pos + 4)?;
            let end = start + num(data, pos + 8)?;
            if let Some(body) = data.get(start + 20..end) {
                out.insert(id, parse_fields(body, Some(&keys)));
            }
        }
    } else if (0x07564427..=0x07564429).contains(&magic) {
        let mut pos = 8;
        let mut keys = None;
        if magic == 0x07564429 {
            let offset = num(data, 8)?;
            pos = 16;
            let count = num(data, offset)?.min(500_000);
            keys = Some(
                data.get(offset + 4..)?
                    .split(|&b| b == 0)
                    .take(count)
                    .map(|s| std::str::from_utf8(s).unwrap_or_default())
                    .collect::<Vec<_>>(),
            );
        }
        while let Some(id) = num(data, pos) {
            if id == 0 {
                break;
            }
            let end = pos + 8 + num(data, pos + 4)?;
            let start = pos + if magic == 0x07564427 { 48 } else { 68 };
            if wanted.contains(&(id as u32))
                && let Some(body) = data.get(start..end)
            {
                out.insert(id as u32, parse_fields(body, keys.as_deref()));
            }
            pos = end;
        }
    }
    Some(())
}
pub fn metadata(root: &Path, wanted: impl IntoIterator<Item = u32>) -> HashMap<u32, Metadata> {
    let wanted = wanted.into_iter().collect::<HashSet<_>>();
    let cache = root.join("appcache");
    let mut out = HashMap::new();
    let mut files = vec![];
    if cache.join("appinfo").is_dir() {
        for i in 0..256 {
            files.push(cache.join(format!("appinfo/appinfo_{i:02x}.vdf")))
        }
    } else {
        files.push(cache.join("appinfo.vdf"))
    }
    for p in files {
        if let Ok(data) = fs::read(p) {
            read_blob(&data, &wanted, &mut out);
        }
        if out.len() == wanted.len() {
            break;
        }
    }
    out
}

#[test]
fn installed_metadata() {
    let Some(steam) = scan::steam_dir() else {
        return;
    };
    let games = scan::discover();
    let ids: Vec<u32> = games
        .iter()
        .filter_map(|g| g.id.strip_prefix("steam")?.parse().ok())
        .collect();
    let entries = metadata(&steam, ids.iter().copied());
    println!(
        "Appinfo: {}/{} games, {} games with cloud folder rules",
        entries.values().filter(|e| e.is_game()).count(),
        ids.len(),
        entries.values().filter(|e| !e.saves.is_empty()).count()
    );
}
