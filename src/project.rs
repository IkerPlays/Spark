use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

pub const PROJECT_FILE: &str = "project.spark";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Template {
    Empty,
    #[default]
    Game2D,
    Game3D,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub name: String,
    pub engine_version: String,
    pub template: Template,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProjectError {
    InvalidName,
    FolderNotEmpty,
    NotAProject,
    Io(String),
}

impl From<std::io::Error> for ProjectError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err.to_string())
    }
}

/// Turns a project name into a folder name that is valid on every platform.
pub fn folder_name(name: &str) -> Option<String> {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .take(64)
        .collect();
    let cleaned = cleaned.trim_matches([' ', '.']).to_string();
    let stem = cleaned.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    (!cleaned.is_empty() && !reserved).then_some(cleaned)
}

/// Creates `<parent>/<name>` and returns the new project folder.
pub fn create(parent: &Path, name: &str, template: Template) -> Result<PathBuf, ProjectError> {
    let folder = folder_name(name).ok_or(ProjectError::InvalidName)?;
    let dir = parent.join(folder);
    if dir.exists() && fs::read_dir(&dir)?.next().is_some() {
        return Err(ProjectError::FolderNotEmpty);
    }
    for sub in ["assets", "scenes", "scripts"] {
        fs::create_dir_all(dir.join(sub))?;
    }
    let project = Project {
        name: name.trim().to_string(),
        engine_version: crate::VERSION.to_string(),
        template,
    };
    let text = toml::to_string_pretty(&project).map_err(|e| ProjectError::Io(e.to_string()))?;
    fs::write(dir.join(PROJECT_FILE), text)?;
    Ok(dir)
}

pub fn load(dir: &Path) -> Result<Project, ProjectError> {
    let text = fs::read_to_string(dir.join(PROJECT_FILE)).map_err(|_| ProjectError::NotAProject)?;
    toml::from_str(&text).map_err(|_| ProjectError::NotAProject)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_are_safe() {
        assert_eq!(folder_name("  My Game  ").as_deref(), Some("My Game"));
        assert_eq!(folder_name("../../etc").as_deref(), Some("_.._etc"));
        assert_eq!(folder_name(" .. "), None);
        assert_eq!(folder_name("CON"), None);
        assert_eq!(folder_name("com1.txt"), None);
    }

    #[test]
    fn create_then_load() {
        let parent = std::env::temp_dir().join(format!("spark-project-{}", std::process::id()));
        let dir = create(&parent, "Demo", Template::Game3D).unwrap();
        let project = load(&dir).unwrap();
        assert_eq!(project.name, "Demo");
        assert_eq!(project.template, Template::Game3D);
        assert_eq!(
            create(&parent, "Demo", Template::Empty),
            Err(ProjectError::FolderNotEmpty)
        );
        assert!(load(&parent).is_err());
        fs::remove_dir_all(parent).unwrap();
    }
}
