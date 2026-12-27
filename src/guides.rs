//! Read-only guide lookup. Keep results in memory and never open a result automatically.
use super::*;
use url::Url;

#[derive(Clone, Debug, Serialize)]
pub struct Guide {
    title: String,
    source: String,
    #[serde(skip)]
    link: String,
}

fn normalize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}
fn plain(s: &str) -> String {
    s.trim()
        .trim_start_matches("<![CDATA[")
        .trim_end_matches("]]>")
        .replace("<em class=\"keyword\">", "")
        .replace("</em>", "")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&amp;", "&")
}
fn relevant(name: &str, title: &str, handbook: bool) -> bool {
    let n = normalize(name);
    let t = normalize(title);
    n.chars().count() >= 2
        && t.contains(&n)
        && (handbook
            || [
                "攻略",
                "教程",
                "指南",
                "技巧",
                "入门",
                "全收集",
                "通关",
                "教学",
                "新手",
                "成就",
                "流程",
                "玩法",
                "wiki",
                "guide",
                "walkthrough",
            ]
            .iter()
            .any(|s| t.contains(s)))
        && !["外挂", "修改器", "破解", "激活码", "下载地址"]
            .iter()
            .any(|s| t.contains(s))
}
fn safe(link: &str) -> Option<&'static str> {
    let url = Url::parse(link).ok()?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
        || url.path() == "/"
    {
        return None;
    }
    match url.host_str()? {
        "www.gamersky.com"
            if url.path().starts_with("/handbook/")
                && url.path().ends_with(".shtml")
                && url.query().is_none() =>
        {
            Some("游民星空")
        }
        "www.bilibili.com" if url.path().starts_with("/video/BV") => Some("哔哩哔哩视频"),
        _ => None,
    }
}
// Only extract article names and direct links. No remote HTML enters the WebView.
fn articles(name: &str, body: &str) -> Vec<Guide> {
    let mut out = vec![];
    for entry in body.split(r#"<div class="t2"><a href=""#).skip(1) {
        let Some((link, tail)) = entry.split_once('"') else {
            continue;
        };
        let Some(source) = safe(link) else { continue };
        let Some((_, tail)) = tail.split_once('>') else {
            continue;
        };
        let Some((raw, _)) = tail.split_once("</a>") else {
            continue;
        };
        let mut tag = false;
        let text: String = raw
            .chars()
            .filter(|c| match c {
                '<' => {
                    tag = true;
                    false
                }
                '>' => {
                    tag = false;
                    false
                }
                _ => !tag,
            })
            .collect();
        let title = plain(&text);
        if !relevant(name, &title, true) || !title.contains('《') {
            continue;
        }
        if out
            .iter()
            .any(|g: &Guide| g.title == title || g.link == link)
        {
            continue;
        }
        out.push(Guide {
            title: title.chars().take(140).collect(),
            source: source.into(),
            link: link.into(),
        });
        if out.len() == 5 {
            break;
        }
    }
    out
}
fn videos(name: &str, body: &[u8]) -> Vec<Guide> {
    let Ok(data) = serde_json::from_slice::<Value>(body) else {
        return vec![];
    };
    let Some(items) = data["data"]["result"].as_array() else {
        return vec![];
    };
    items
        .iter()
        .filter_map(|item| {
            let title = plain(item["title"].as_str()?);
            let bv = item["bvid"].as_str()?;
            if !bv.starts_with("BV")
                || bv.len() != 12
                || !bv.bytes().all(|b| b.is_ascii_alphanumeric())
                || !relevant(name, &title, false)
            {
                return None;
            }
            Some(Guide {
                title: title.chars().take(140).collect(),
                source: "哔哩哔哩视频".into(),
                link: format!("https://www.bilibili.com/video/{bv}/"),
            })
        })
        .take(4)
        .collect()
}
fn localized(app: u32) -> Option<String> {
    let data = steam_net::public_search(
        "store.steampowered.com",
        &format!("/api/appdetails?appids={app}&l=schinese&filters=basic"),
    )
    .ok()?;
    let value: Value = serde_json::from_slice(&data).ok()?;
    let label = value[app.to_string()]["data"]["name"].as_str()?.trim();
    (!label.is_empty()).then(|| label.to_owned())
}
pub fn search(id: &str, name: &str) -> Vec<Guide> {
    let chinese = id
        .strip_prefix("steam")
        .and_then(|s| s.parse().ok())
        .and_then(localized);
    let name = chinese
        .as_deref()
        .unwrap_or(name)
        .trim()
        .trim_end_matches(".exe")
        .replace(['™', '®'], "");
    if name.contains(['\\', '/', '\n', '\r', '@'])
        || name.len() > 240
        || normalize(&name).chars().count() < 2
    {
        return vec![];
    }
    let encoded =
        url::form_urlencoded::byte_serialize(format!("{name} 攻略").as_bytes()).collect::<String>();
    let mut out = thread::scope(|scope| {
        let video = scope.spawn(|| {
            steam_net::public_search(
                "api.bilibili.com",
                &format!("/x/web-interface/search/type?search_type=video&keyword={encoded}"),
            )
            .map(|body| videos(&name, &body))
            .unwrap_or_default()
        });
        let mut hits = steam_net::public_search(
            "so.gamersky.com",
            &format!(
                "/all/handbook?s={}",
                url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>()
            ),
        )
        .map(|body| articles(&name, &String::from_utf8_lossy(&body)))
        .unwrap_or_default();
        hits.extend(video.join().unwrap_or_default());
        hits
    });
    let mut seen = std::collections::HashSet::new();
    out.retain(|g| seen.insert(g.link.trim_end_matches('/').to_owned()));
    out.truncate(8);
    out
}

#[derive(Default)]
pub struct Cache {
    items: HashMap<String, (Instant, Vec<Guide>)>,
    pending: std::collections::HashSet<String>,
    generation: u64,
}
impl Cache {
    pub fn clear(&mut self) {
        self.generation += 1;
        self.pending.clear();
        self.items.clear();
    }
    pub fn request(&mut self, id: String, name: String, refresh: bool, p: &Proxy) {
        if self.pending.contains(&id) {
            return;
        }
        if !refresh
            && let Some((stamp, _)) = self.items.get(&id)
            && stamp.elapsed() < Duration::from_secs(600)
        {
            return;
        }
        self.pending.insert(id.clone());
        let generation = self.generation;
        let proxy = p.clone();
        thread::spawn(move || {
            let result = search(&id, &name);
            let _ = proxy.send_event(EventMsg::GuideResults(generation, id, result));
        });
    }
    pub fn finish(&mut self, generation: u64, id: String, items: Vec<Guide>) -> bool {
        if generation != self.generation {
            return false;
        }
        self.pending.remove(&id);
        self.items.insert(id, (Instant::now(), items));
        true
    }
    pub fn get(&self, id: &str) -> &[Guide] {
        self.items
            .get(id)
            .map(|x| x.1.as_slice())
            .unwrap_or_default()
    }
    pub fn open(&self, id: &str, index: usize) -> Result<()> {
        let g = self.get(id).get(index).context("找不到该攻略")?;
        ensure!(safe(&g.link).is_some(), "无效的攻略链接");
        steam_net::open(&g.link)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignore_unrelated_or_unsafe_results() {
        let xml = r#"<div class="t2"><a href="https://www.gamersky.com/handbook/123.shtml">《<font>示例游戏</font>》图文攻略</a></div><div class="t2"><a href="https://www.gamersky.com.invalid/handbook/test.shtml">《示例游戏》攻略</a></div><div class="t2"><a href="https://www.gamersky.com/handbook/456.shtml">《其他游戏》攻略</a></div>"#;
        let items = articles("示例游戏", xml);
        assert_eq!(items.len(), 1);
        assert!(
            serde_json::to_value(&items).unwrap()[0]
                .get("link")
                .is_none()
        );
        assert!(articles("不存在", xml).is_empty());
        assert!(safe("file:///C:/a.exe").is_none());
        assert!(videos("示例游戏", br#"{"code":-1}"#).is_empty());
    }
    #[test]
    #[ignore = "live public network check"]
    fn online() {
        let hits = search("steam1366540", "Dyson Sphere Program");
        println!(
            "{} public results: {:?}",
            hits.len(),
            hits.iter().map(|g| g.source.as_str()).collect::<Vec<_>>()
        );
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|g| safe(&g.link).is_some()));
    }
}
