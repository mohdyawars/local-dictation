//! Saved user choices.
use crate::models::Catalog;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Missing fields take their default, so older settings files keep the user's choices.
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: String,
    pub left_command: bool,
    pub spoken_commands: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: "en".into(),
            left_command: false,
            spoken_commands: false,
        }
    }
}

/// Returns the defaults if the file is missing, unreadable or names an unknown language.
pub fn read_settings(path: &Path, catalog: &Catalog) -> Settings {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
        .filter(|s| catalog.pack(&s.language).is_ok())
        .unwrap_or_default()
}

pub fn save_settings(path: &Path, settings: &Settings) -> Result<()> {
    use std::io::Write;
    let dir = path.parent().context("Missing settings directory")?;
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    f.write_all(&serde_json::to_vec_pretty(settings)?)?;
    f.as_file().sync_all()?;
    f.persist(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> Settings {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, json).unwrap();
        read_settings(&path, &Catalog::load().unwrap())
    }

    #[test]
    fn old_file_keeps_choices_and_leaves_commands_off() {
        let s = read(r#"{"language":"hi","left_command":true}"#);
        assert_eq!(s.language, "hi");
        assert!(s.left_command);
        assert!(!s.spoken_commands);
    }

    #[test]
    fn unknown_language_or_bad_file_gives_defaults() {
        for json in [r#"{"language":"nope","spoken_commands":true}"#, "not json"] {
            let s = read(json);
            assert_eq!(s.language, "en");
            assert!(!s.spoken_commands);
        }
    }

    #[test]
    fn saved_settings_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let mut s = Settings {
            spoken_commands: true,
            ..Settings::default()
        };
        save_settings(&path, &s).unwrap();
        let catalog = Catalog::load().unwrap();
        assert!(read_settings(&path, &catalog).spoken_commands);
        s.spoken_commands = false;
        save_settings(&path, &s).unwrap();
        assert!(!read_settings(&path, &catalog).spoken_commands);
    }
}
