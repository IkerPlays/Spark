//! Desktop game export: a copy of Spark next to the game's files. When Spark
//! starts and finds `game/project.spark` beside itself, it only runs that game.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::project::{folder_name, PROJECT_FILE};

pub const GAME_DIR: &str = "game";

/// The game bundled with the running executable, if any.
pub fn bundled_game() -> Option<PathBuf> {
    let dir = std::env::current_exe().ok()?.parent()?.join(GAME_DIR);
    dir.join(PROJECT_FILE).is_file().then_some(dir)
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = to.join(entry.file_name());
        // Links are skipped so nothing outside the project gets bundled.
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// Writes `<destination>/<name>/` with the player and the game files.
/// `player` is the executable to copy. Returns the new folder.
pub fn export(
    project: &Path,
    name: &str,
    player: &Path,
    destination: &Path,
) -> io::Result<PathBuf> {
    let name = folder_name(name).ok_or_else(|| io::Error::other("invalid project name"))?;
    let out = destination.join(&name);
    if out.starts_with(project) {
        return Err(io::Error::other("export outside the project folder"));
    }
    if out.exists() && fs::read_dir(&out)?.next().is_some() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("{} is not empty", out.display()),
        ));
    }
    let game = out.join(GAME_DIR);
    fs::create_dir_all(&game)?;
    fs::copy(project.join(PROJECT_FILE), game.join(PROJECT_FILE))?;
    for folder in ["assets", "scenes", "scripts"] {
        if project.join(folder).is_dir() {
            copy_tree(&project.join(folder), &game.join(folder))?;
        }
    }
    let binary = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name
    };
    fs::copy(player, out.join(binary))?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{self, Template};

    #[test]
    fn exports_the_game_files_and_the_player() {
        let base = std::env::temp_dir().join(format!("spark-export-{}", std::process::id()));
        let dir = project::create(&base, "Demo", Template::Empty).unwrap();
        fs::write(dir.join("scripts/a.rhai"), "x += 1;").unwrap();
        let player = base.join("player-binary");
        fs::write(&player, "binary").unwrap();
        let out = export(&dir, "Demo", &player, &base.join("out")).unwrap();
        assert!(out.join("game/project.spark").is_file());
        assert!(out.join("game/scripts/a.rhai").is_file());
        assert!(export(&dir, "Demo", &player, &base.join("out")).is_err());
        assert!(export(&dir, "Demo", &player, &dir).is_err());
        fs::remove_dir_all(base).unwrap();
    }
}
