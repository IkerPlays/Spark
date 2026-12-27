use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::scene::Scene;

pub const PROJECT_FILE: &str = "project.spark";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Template {
    Empty,
    #[default]
    Game2D,
    Game3D,
    TopDown,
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

/// What Spark itself puts in a project folder. Copying and deleting never touch
/// anything else the user keeps there.
const CONTENT: [&str; 4] = [PROJECT_FILE, "assets", "scenes", "scripts"];

fn write(dir: &Path, project: &Project) -> Result<(), ProjectError> {
    let text = toml::to_string_pretty(project).map_err(|e| ProjectError::Io(e.to_string()))?;
    fs::write(dir.join(PROJECT_FILE), text)?;
    Ok(())
}

/// Changes the name of a project. Its folder stays where it is.
pub fn rename(dir: &Path, name: &str) -> Result<(), ProjectError> {
    folder_name(name).ok_or(ProjectError::InvalidName)?;
    let mut project = load(dir)?;
    project.name = name.trim().to_string();
    write(dir, &project)
}

fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = fs::symlink_metadata(from)?.file_type();
    if kind.is_dir() {
        fs::create_dir_all(to)?;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            copy(&entry.path(), &to.join(entry.file_name()))?;
        }
    } else if kind.is_file() {
        fs::copy(from, to)?;
    }
    Ok(())
}

/// Copies a project next to itself under the next free name.
pub fn duplicate(dir: &Path) -> Result<PathBuf, ProjectError> {
    let mut project = load(dir)?;
    let (Some(parent), Some(folder)) = (dir.parent(), dir.file_name()) else {
        return Err(ProjectError::NotAProject);
    };
    let folder = folder.to_string_lossy();
    let number = (2..1000)
        .find(|n| !parent.join(format!("{folder} {n}")).exists())
        .ok_or(ProjectError::FolderNotEmpty)?;
    let target = parent.join(format!("{folder} {number}"));
    fs::create_dir(&target)?;
    for item in CONTENT {
        let from = dir.join(item);
        if from.exists() {
            copy(&from, &target.join(item))?;
        }
    }
    project.name = format!("{} {number}", project.name);
    write(&target, &project)?;
    Ok(target)
}

/// Copies a project from somewhere Spark cannot keep using into `into`.
#[cfg_attr(not(any(test, target_os = "ios")), allow(dead_code))]
pub fn import(from: &Path, into: &Path) -> Result<PathBuf, ProjectError> {
    let project = load(from)?;
    // Already inside: nothing to copy.
    if from.parent() == Some(into) {
        return Ok(from.to_path_buf());
    }
    let folder = from
        .file_name()
        .and_then(|name| folder_name(&name.to_string_lossy()))
        .or_else(|| folder_name(&project.name))
        .ok_or(ProjectError::InvalidName)?;
    let target = std::iter::once(folder.clone())
        .chain((2..1000).map(|n| format!("{folder} {n}")))
        .map(|name| into.join(name))
        .find(|path| !path.exists())
        .ok_or(ProjectError::FolderNotEmpty)?;
    fs::create_dir_all(&target)?;
    for item in CONTENT {
        let source = from.join(item);
        if source.exists() {
            copy(&source, &target.join(item))?;
        }
    }
    Ok(target)
}

/// What a project can use as an asset: images, sounds, models and the files
/// models keep next to them.
pub const ASSET_EXTENSIONS: [&str; 11] = [
    "png", "jpg", "jpeg", "wav", "ogg", "mp3", "glb", "gltf", "obj", "mtl", "bin",
];

/// Copies a file into `assets/` and returns its name there, or `None` when it is
/// not something a project can use. A different file with the same name is kept.
pub fn add_asset(dir: &Path, source: &Path) -> std::io::Result<Option<String>> {
    let Some(name) = source.file_name().and_then(|n| n.to_str()) else {
        return Ok(None);
    };
    let Some((stem, extension)) = name.rsplit_once('.') else {
        return Ok(None);
    };
    let known = ASSET_EXTENSIONS
        .iter()
        .any(|e| extension.eq_ignore_ascii_case(e));
    if !known || stem.is_empty() || name.starts_with('.') || name.contains(['\\', ':']) {
        return Ok(None);
    }
    let assets = dir.join("assets");
    fs::create_dir_all(&assets)?;
    let content = fs::read(source)?;
    let names = std::iter::once(name.to_string())
        .chain((2..1000).map(|n| format!("{stem} {n}.{extension}")));
    for candidate in names {
        let target = assets.join(&candidate);
        match fs::read(&target) {
            // Already imported.
            Ok(found) if found == content => return Ok(Some(candidate)),
            Ok(_) => {}
            Err(_) => {
                fs::write(target, content)?;
                return Ok(Some(candidate));
            }
        }
    }
    Ok(None)
}

/// Whether a file, given relative to the project, is one the user may rename or
/// delete on its own: something directly in `assets/` or `scripts/`.
pub fn managed_file(relative: &str) -> Option<(&str, &str)> {
    let (folder, name) = relative.split_once(['/', '\\'])?;
    let inside = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', ':']);
    (matches!(folder, "assets" | "scripts") && inside).then_some((folder, name))
}

/// Renames an asset or a script, keeping its extension, and points the nodes of
/// every scene at the new name.
pub fn rename_file(dir: &Path, relative: &str, new: &str) -> Result<(), ProjectError> {
    let (folder, old) = managed_file(relative).ok_or(ProjectError::InvalidName)?;
    let extension = |name: &str| {
        name.rsplit_once('.')
            .filter(|(stem, _)| !stem.is_empty())
            .map(|(_, e)| e.to_ascii_lowercase())
    };
    let target = format!("{folder}/{new}");
    if managed_file(&target).is_none() || extension(new) != extension(old) {
        return Err(ProjectError::InvalidName);
    }
    let folder_path = dir.join(folder);
    if folder_path.join(new).exists() {
        return Err(ProjectError::InvalidName);
    }
    fs::rename(folder_path.join(old), folder_path.join(new))?;

    for entry in fs::read_dir(dir.join("scenes"))? {
        let path = entry?.path();
        // A scene that cannot be read is left as it is.
        let Ok(mut scene) = Scene::load(&path) else {
            continue;
        };
        let mut changed = false;
        for node in &mut scene.nodes {
            let used = if folder == "assets" {
                [Some(&mut node.image), Some(&mut node.model)]
            } else {
                [Some(&mut node.script), None]
            };
            for used in used.into_iter().flatten() {
                if used == old {
                    *used = new.to_string();
                    changed = true;
                }
            }
        }
        if changed {
            scene.save(&path)?;
        }
    }
    Ok(())
}

/// Points the instances of a renamed scene at its new name, in every scene.
pub fn rename_instances(dir: &Path, old: &str, new: &str) -> Result<(), ProjectError> {
    for entry in fs::read_dir(dir.join("scenes"))? {
        let path = entry?.path();
        // A scene that cannot be read is left as it is.
        let Ok(mut scene) = Scene::load(&path) else {
            continue;
        };
        let mut changed = false;
        for node in scene.nodes.iter_mut().filter(|n| n.instance == old) {
            node.instance = new.to_string();
            changed = true;
        }
        if changed {
            scene.save(&path)?;
        }
    }
    Ok(())
}

pub fn delete_file(dir: &Path, relative: &str) -> Result<(), ProjectError> {
    let (folder, name) = managed_file(relative).ok_or(ProjectError::InvalidName)?;
    fs::remove_file(dir.join(folder).join(name))?;
    Ok(())
}

/// Deletes the files of a project, and its folder if nothing else is left.
pub fn delete(dir: &Path) -> Result<(), ProjectError> {
    load(dir)?;
    // The project file goes last, so a failure can be retried.
    for item in CONTENT.iter().rev() {
        let path = dir.join(item);
        match fs::symlink_metadata(&path) {
            Ok(found) if found.is_dir() => fs::remove_dir_all(path)?,
            Ok(_) => fs::remove_file(path)?,
            Err(_) => {}
        }
    }
    // Fails, as intended, when the user has other files there.
    let _ = fs::remove_dir(dir);
    Ok(())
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
    fn rename_duplicate_and_delete() {
        let parent = std::env::temp_dir().join(format!("spark-manage-{}", std::process::id()));
        let dir = create(&parent, "Game", Template::Empty).unwrap();
        fs::write(dir.join("scripts/a.rhai"), "x += 1.0;").unwrap();
        rename(&dir, "Better").unwrap();
        assert_eq!(load(&dir).unwrap().name, "Better");
        let copy = duplicate(&dir).unwrap();
        assert_eq!(load(&copy).unwrap().name, "Better 2");
        assert!(copy.join("scripts/a.rhai").is_file());
        let elsewhere = parent.join("imports");
        let imported = import(&dir, &elsewhere).unwrap();
        assert_eq!(load(&imported).unwrap().name, "Better");
        assert!(import(&dir, &elsewhere).unwrap() != imported);
        assert_eq!(import(&imported, &elsewhere).unwrap(), imported);
        assert!(import(&parent, &elsewhere).is_err());
        fs::write(dir.join("notes.txt"), "mine").unwrap();
        delete(&dir).unwrap();
        assert!(dir.join("notes.txt").is_file() && !dir.join(PROJECT_FILE).exists());
        delete(&copy).unwrap();
        assert!(!copy.exists());
        fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn assets_are_copied_without_overwriting() {
        let base = std::env::temp_dir().join(format!("spark-assets-{}", std::process::id()));
        let project = base.join("project");
        let source = base.join("hero.PNG");
        fs::create_dir_all(&base).unwrap();
        fs::write(&source, "one").unwrap();
        let add = || add_asset(&project, &source).unwrap();
        assert_eq!(add().as_deref(), Some("hero.PNG"));
        assert_eq!(add().as_deref(), Some("hero.PNG"));
        fs::write(&source, "two").unwrap();
        assert_eq!(add().as_deref(), Some("hero 2.PNG"));
        fs::write(base.join("notes.txt"), "no").unwrap();
        assert_eq!(add_asset(&project, &base.join("notes.txt")).unwrap(), None);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn renaming_a_file_follows_it_into_the_scenes() {
        let parent = std::env::temp_dir().join(format!("spark-files-{}", std::process::id()));
        let dir = create(&parent, "Game", Template::Empty).unwrap();
        fs::write(dir.join("assets/a.png"), "x").unwrap();
        let mut scene = Scene::default();
        let id = scene.add(crate::scene::Node {
            image: "a.png".into(),
            ..Default::default()
        });
        let saved = dir.join("scenes/main.scene");
        scene.save(&saved).unwrap();
        for bad in ["b.jpg", "../b.png", ".png", "a.png"] {
            assert!(rename_file(&dir, "assets/a.png", bad).is_err(), "{bad}");
        }
        assert!(rename_file(&dir, "scenes/main.scene", "x.scene").is_err());
        rename_file(&dir, "assets/a.png", "b.png").unwrap();
        assert_eq!(Scene::load(&saved).unwrap().get(id).unwrap().image, "b.png");
        assert!(delete_file(&dir, "project.spark").is_err());
        delete_file(&dir, "assets/b.png").unwrap();
        assert!(!dir.join("assets/b.png").exists());
        fs::remove_dir_all(parent).unwrap();
    }

    #[test]
    fn instances_follow_a_renamed_scene() {
        let parent = std::env::temp_dir().join(format!("spark-rename-{}", std::process::id()));
        let dir = create(&parent, "Game", Template::Empty).unwrap();
        let mut scene = Scene::default();
        let id = scene.add(crate::scene::Node {
            instance: "tree".into(),
            ..Default::default()
        });
        let saved = dir.join("scenes/main.scene");
        scene.save(&saved).unwrap();
        rename_instances(&dir, "tree", "pine").unwrap();
        assert_eq!(
            Scene::load(&saved).unwrap().get(id).unwrap().instance,
            "pine"
        );
        fs::remove_dir_all(parent).unwrap();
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
