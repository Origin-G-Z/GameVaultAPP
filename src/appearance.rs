use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Appearance {
    pub theme: String,
    pub slides: Vec<String>,
    pub background: String,
    pub brightness: u8,
    pub blur: u8,
    pub rotate: bool,
    pub interval: u16,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "fixed".into(),
            slides: vec!["ridge".into(), "harbor".into(), "aurora".into()],
            background: "aurora".into(),
            brightness: 35,
            blur: 3,
            rotate: true,
            interval: 20,
        }
    }
}
pub type Gallery = BTreeMap<String, PathBuf>;
impl Library {
    pub fn migrate_wall(&mut self) {
        if self.wall.as_os_str().is_empty() {
            return;
        }
        let old = std::mem::take(&mut self.wall);
        let key = id_for(&old);
        self.gallery.insert(key.clone(), old);
        self.appearance.slides = vec![key];
        self.appearance.rotate = false;
    }

    pub fn import_pictures(&mut self, paths: Vec<PathBuf>) -> Result<String> {
        let mut added = 0;
        let mut rejected = 0;
        for path in paths {
            if !picture(&path)
                || !fs::metadata(&path)
                    .is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= 64 * 1024 * 1024)
            {
                rejected += 1;
                continue;
            }
            let key = id_for(&path);
            if self.gallery.insert(key, path).is_none() {
                added += 1;
            }
        }
        if rejected > 0 {
            return Ok(format!(
                "已导入 {added} 张，跳过 {rejected} 张无效或超过 64 MB 的图片"
            ));
        }
        if added == 0 {
            return Ok("图片已在「我的图片」中".into());
        }
        Ok(format!("已导入 {added} 张图片"))
    }

    pub fn apply_appearance(&mut self, v: &Value) -> Result<()> {
        let mut next: Appearance = serde_json::from_value(v["appearance"].clone())?;
        ensure!(
            (1..=16).contains(&next.slides.len()),
            "请为首页选择 1 至 16 张大图"
        );
        ensure!(
            (15..=85).contains(&next.brightness)
                && next.blur <= 24
                && [10, 20, 30, 60, 120].contains(&next.interval),
            "壁纸参数超出范围"
        );
        ensure!(
            matches!(next.theme.as_str(), "fixed" | "clock" | "art"),
            "请选择有效主题"
        );
        let valid = |key: &str| {
            matches!(key, "ridge" | "harbor" | "aurora")
                || self.gallery.contains_key(key)
                || key
                    .strip_prefix("game:")
                    .is_some_and(|id| self.games.iter().any(|g| g.id == id && !g.hidden))
        };
        ensure!(
            next.slides.iter().all(|k| valid(k)),
            "首页大图已失效，请重新选择"
        );
        ensure!(
            matches!(next.background.as_str(), "none" | "follow") || valid(&next.background),
            "游戏库壁纸已失效，请重新选择"
        );
        let mut used = std::collections::HashSet::new();
        next.slides.retain(|s| used.insert(s.clone()));
        if let Some(removed) = v["forget"].as_array() {
            for id in removed.iter().filter_map(Value::as_str) {
                if !used.contains(id) && next.background != id {
                    self.gallery.remove(id);
                }
            }
        }
        self.appearance = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn appearance_survives_library_reload() -> Result<()> {
        let dir =
            std::env::temp_dir().join(format!("gv-style-{}-{}", std::process::id(), millis()));
        fs::create_dir(&dir)?;
        let mut db = Library::default();
        let local = PathBuf::from("assets/harbor.png").canonicalize()?;
        let id = id_for(&local);
        db.import_pictures(vec![local.clone()])?;
        let edit = json!({"action":"profile","player":"用户","scene":"night","accent":"#6affd5","motion":false,
            "appearance":{"background":id,"brightness":47,"blur":11,"rotate":true,"interval":60,"slides":["aurora","ridge"]}});
        db.apply(&dir, &edit, None)?;
        db.save(&dir)?;
        let restored = Library::load(&dir)?;
        assert_eq!(restored.appearance, db.appearance);
        assert_eq!(restored.appearance.background, id);
        assert_eq!(restored.gallery[&id], local);
        assert_eq!(restored.player, "用户");
        assert_eq!(restored.scene, "night");
        assert!(!restored.motion);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
    #[test]
    fn upgrade_preserves_custom_banner() -> Result<()> {
        let mut db: Library =
            serde_json::from_value(json!({"wall":"D:/old.png","player":"原玩家"}))?;
        db.migrate_wall();
        assert_eq!(db.appearance.slides.len(), 1);
        assert_eq!(
            db.gallery[&db.appearance.slides[0]],
            PathBuf::from("D:/old.png")
        );
        assert_eq!(db.player, "原玩家");
        assert!(!db.appearance.rotate);
        db.migrate_wall();
        assert_eq!(db.gallery.len(), 1);
        Ok(())
    }
    #[test]
    fn independent_wallpaper_and_slides() -> Result<()> {
        let mut db = Library::default();
        let mut v = json!({"appearance":{"slides":["ridge","aurora","ridge"],"background":"harbor","brightness":50,"blur":9,"rotate":true,"interval":30}});
        db.apply_appearance(&v)?;
        assert_eq!(db.appearance.slides, ["ridge", "aurora"]);
        assert_eq!(db.appearance.background, "harbor");
        assert_eq!(db.appearance.theme, "fixed");
        v["appearance"]["theme"] = json!("art");
        db.apply_appearance(&v)?;
        assert_eq!(db.appearance.theme, "art");
        v["appearance"]["theme"] = json!("invalid");
        assert!(db.apply_appearance(&v).is_err());
        v["appearance"]["theme"] = json!("clock");
        let saved = db.appearance.clone();
        v["appearance"]["background"] = json!("D:/not-picked.png");
        assert!(db.apply_appearance(&v).is_err());
        assert_eq!(db.appearance, saved);
        v["appearance"]["background"] = json!("follow");
        db.apply_appearance(&v)?;
        let checked: Library = serde_json::from_slice(&serde_json::to_vec(&db)?)?;
        assert_eq!(checked.appearance, db.appearance);
        Ok(())
    }
    #[test]
    fn removing_from_gallery_keeps_original() -> Result<()> {
        let path = PathBuf::from("assets/ridge.png");
        let mut db = Library::default();
        db.import_pictures(vec![path.clone(), path.clone()])?;
        assert_eq!(db.gallery.len(), 1);
        db.apply_appearance(&json!({"appearance":{"background":"none"},"forget":[id_for(&path)]}))?;
        assert!(db.gallery.is_empty() && path.is_file());
        Ok(())
    }
}
