//! Only explicitly saved text enters the library. A store response is a preview.
use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metadata {
    app: String,
    developer: String,
    publisher: String,
    released: String,
    genres: String,
    tags: String,
    description: String,
    rating: u8,
}

pub fn steam_app(id: &str, input: &str) -> Result<u32> {
    let n = id.strip_prefix("steam").unwrap_or(input.trim());
    ensure!(
        n.len() <= 10 && n.bytes().all(|b| b.is_ascii_digit()),
        "请输入 Steam 数字 AppID"
    );
    n.parse::<u32>()
        .ok()
        .filter(|&n| n > 0)
        .context("请输入有效的 Steam AppID")
}
impl Metadata {
    pub fn has_data(&self) -> bool {
        self != &Self::default()
    }
    pub fn from_input(id: &str, value: &Value) -> Result<Self> {
        let mut info: Self = serde_json::from_value(value.clone()).context("游戏资料格式错误")?;
        ensure!(info.rating <= 10, "评分应在 0 到 10 之间");
        if id.starts_with("steam") || info.app.trim().is_empty() {
            info.app.clear()
        } else {
            info.app = steam_app(id, &info.app)?.to_string()
        }
        for (field, limit) in [
            (&mut info.developer, 180),
            (&mut info.publisher, 180),
            (&mut info.genres, 180),
            (&mut info.tags, 180),
            (&mut info.released, 60),
            (&mut info.description, 2000),
        ] {
            ensure!(
                field.encode_utf16().count() <= limit,
                "游戏资料超过长度限制"
            );
            *field = field.trim().into()
        }
        Ok(info)
    }
}

fn parse(value: &Value, app: u32) -> Result<Metadata> {
    let item = &value[app.to_string()];
    ensure!(
        item["success"] == true,
        "Steam 未提供这款游戏的资料，请检查 AppID 或手动填写"
    );
    let data = &item["data"];
    let names = |key: &str| -> String {
        data[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|entry| entry.as_str().or_else(|| entry["description"].as_str()))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("、")
    };
    let info = Metadata {
        app: app.to_string(),
        developer: names("developers"),
        publisher: names("publishers"),
        genres: names("genres"),
        released: data["release_date"]["date"]
            .as_str()
            .unwrap_or_default()
            .into(),
        description: data["short_description"]
            .as_str()
            .unwrap_or_default()
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&amp;", "&"),
        ..Default::default()
    };
    ensure!(
        [
            &info.developer,
            &info.publisher,
            &info.released,
            &info.description,
            &info.genres
        ]
        .iter()
        .any(|v| !v.is_empty()),
        "这款游戏暂无可补全的资料"
    );
    Ok(info)
}
pub fn fetch(app: u32) -> Result<Metadata> {
    let bytes = steam_net::public_search(
        "store.steampowered.com",
        &format!(
            "/api/appdetails?appids={app}&l=schinese&filters=basic,developers,publishers,genres,release_date"
        ),
    )?;
    parse(
        &serde_json::from_slice(&bytes).context("Steam 商店暂时不可用")?,
        app,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curated_fields_survive_scan_and_reload() -> Result<()> {
        let root =
            std::env::temp_dir().join(format!("gv-catalog-{}-{}", std::process::id(), millis()));
        fs::create_dir(&root)?;
        let mut db: Library =
            serde_json::from_value(json!({"games":[{"id":"local1","name":"测试"}]}))?;
        assert!(db.games[0].status.is_empty());
        let update = |action: &str, extra: Value| json!({"action":action,"id":"local1","status":extra,"metadata":extra});
        db.apply(&root, &update("status", json!("done")), None)?;
        db.apply(
            &root,
            &update(
                "metadata",
                json!({"developer":" 测试工作室 ","rating":9,"tags":"剧情,战术","app":"007"}),
            ),
            None,
        )?;
        db.merge(vec![Game::new(
            "local1".into(),
            "新名称",
            "本地",
            PathBuf::new(),
        )]);
        db.save(&root)?;
        let saved = Library::load(&root)?;
        assert_eq!(saved.games[0].status, "done");
        assert_eq!(saved.games[0].metadata.developer, "测试工作室");
        assert_eq!(saved.games[0].metadata.app, "7");
        assert!(
            db.apply(&root, &update("status", json!("invalid")), None)
                .is_err()
        );
        assert!(
            db.apply(&root, &update("metadata", json!({"rating":11})), None)
                .is_err()
        );
        assert_eq!(db.games[0].metadata.rating, 9);
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn store_fields_are_plain_text_and_appids_are_numeric() -> Result<()> {
        let item = parse(
            &json!({"7":{"success":true,"data":{"developers":["A","B"],"genres":[{"description":"探索"}],"short_description":"A &amp; B","release_date":{"date":"2020"}}}}),
            7,
        )?;
        assert_eq!(item.developer, "A、B");
        assert_eq!(item.genres, "探索");
        assert_eq!(item.description, "A & B");
        assert!(parse(&json!({}), 7).is_err());
        assert_eq!(steam_app("steam7", "11")?, 7);
        assert!(steam_app("local", "7&test").is_err());
        Ok(())
    }
    #[test]
    #[ignore = "public Steam store request"]
    fn live_store() -> Result<()> {
        let data = fetch(620)?;
        ensure!(
            !data.developer.is_empty() && !data.genres.is_empty() && !data.description.is_empty(),
            "incomplete response"
        );
        Ok(())
    }
}
