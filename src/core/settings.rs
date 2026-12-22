use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::{json, Value};
use tempfile::NamedTempFile;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub folder: PathBuf,
    /// The usual quality and format, such as `1080-mkv`.
    pub usual: String,
    /// The browser to sign in with, or `None`.
    pub browser: String,
}

impl Settings {
    /// A field that is missing or wrong gets its default.
    pub fn load(file: &Path) -> Self {
        let text = std::fs::read_to_string(file).unwrap_or_default();
        let data: Value = serde_json::from_str(&text).unwrap_or_default();
        let field = |name: &str| data[name].as_str().filter(|text| !text.is_empty());
        let defaults = Self::default();
        Self {
            folder: field("folder").map_or(defaults.folder, PathBuf::from),
            usual: field("usual").map_or(defaults.usual, str::to_string),
            browser: field("browser").map_or(defaults.browser, str::to_string),
        }
    }

    /// Replaces the file in one step, so that it is never half written.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        let data = json!({
            "folder": self.folder.to_string_lossy(),
            "usual": self.usual,
            "browser": self.browser,
        });
        let folder = file.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(folder)?;
        let mut new = NamedTempFile::new_in(folder)?;
        writeln!(new, "{data:#}")?;
        new.persist(file)?;
        Ok(())
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            folder: dirs::download_dir()
                .or_else(dirs::home_dir)
                .unwrap_or_default(),
            usual: "best-mp4".to_string(),
            browser: "None".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn what_is_saved_is_loaded() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("new/settings.json");
        let mut settings = Settings {
            folder: "/a \"b\"/é".into(),
            usual: "1080-mkv".into(),
            browser: "Firefox".into(),
        };
        settings.save(&file).unwrap();
        assert_eq!(Settings::load(&file), settings);

        // Over the first one, and without leaving the temporary file.
        settings.usual = "mp3".into();
        settings.save(&file).unwrap();
        assert_eq!(Settings::load(&file), settings);
        assert_eq!(fs::read_dir(tmp.path().join("new")).unwrap().count(), 1);
    }

    #[test]
    fn a_missing_or_broken_file_gives_the_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.json");
        let defaults = Settings::default();
        assert_eq!(defaults.usual, "best-mp4");
        assert_eq!(defaults.browser, "None");
        assert!(defaults.folder.is_absolute());

        assert_eq!(Settings::load(&file), defaults);
        for text in ["", "{\"usual\": \"mp3\"", "[]", "null"] {
            fs::write(&file, text).unwrap();
            assert_eq!(Settings::load(&file), defaults, "{text:?}");
        }
    }

    #[test]
    fn each_bad_field_falls_back_on_its_own() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("settings.json");
        let defaults = Settings::default();

        fs::write(&file, r#"{"folder": 3, "usual": "mp3", "new": {}}"#).unwrap();
        let expected = Settings {
            usual: "mp3".into(),
            ..defaults.clone()
        };
        assert_eq!(Settings::load(&file), expected);

        let text = r#"{"folder": "", "usual": null, "browser": "Edge"}"#;
        fs::write(&file, text).unwrap();
        let expected = Settings {
            browser: "Edge".into(),
            ..defaults
        };
        assert_eq!(Settings::load(&file), expected);
    }
}
