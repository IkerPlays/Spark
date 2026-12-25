use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::i18n::Lang;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sort {
    #[default]
    Recent,
    Name,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Lang,
    pub theme: Theme,
    pub ui_scale: f32,
    pub check_updates: bool,
    pub devbuilds: bool,
    pub projects_dir: String,
    pub sort: Sort,
    /// Known projects, most recent first.
    pub projects: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Lang::system(),
            theme: Theme::default(),
            ui_scale: 1.0,
            check_updates: true,
            devbuilds: false,
            projects_dir: String::new(),
            sort: Sort::default(),
            projects: Vec::new(),
        }
    }
}

const FILE: &str = "settings.toml";

impl Settings {
    /// Loads settings. A damaged file is kept aside as `settings.toml.bak`.
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let Ok(text) = fs::read_to_string(&path) else {
            return Self::default();
        };
        let mut settings: Self = toml::from_str(&text).unwrap_or_else(|_| {
            let _ = fs::copy(&path, dir.join("settings.toml.bak"));
            Self::default()
        });
        settings.ui_scale = settings.ui_scale.clamp(0.75, 2.0);
        settings
    }

    pub fn save(&self, dir: &Path) -> io::Result<()> {
        fs::create_dir_all(dir)?;
        let text = toml::to_string_pretty(self).map_err(io::Error::other)?;
        let temp = dir.join("settings.toml.tmp");
        fs::write(&temp, text)?;
        fs::rename(temp, dir.join(FILE))
    }

    /// Puts a project at the top of the list.
    pub fn remember(&mut self, project: String) {
        self.projects.retain(|p| p != &project);
        self.projects.insert(0, project);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_recent_order() {
        let dir = std::env::temp_dir().join(format!("spark-settings-{}", std::process::id()));
        let mut settings = Settings {
            language: Lang::Es,
            ..Default::default()
        };
        settings.remember("a".into());
        settings.remember("b".into());
        settings.remember("a".into());
        settings.save(&dir).unwrap();
        settings.save(&dir).unwrap();
        let loaded = Settings::load(&dir);
        assert_eq!(loaded.language, Lang::Es);
        assert_eq!(loaded.projects, ["a", "b"]);
        fs::remove_dir_all(dir).unwrap();
    }
}
