//! Small desktop integrations.

use std::{io, path::Path};

pub const CAN_REVEAL: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// Shows a folder in the system's file manager.
pub fn reveal(dir: &Path) -> io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program).arg(dir).spawn()?;
    // Reap the helper so it does not stay around as a zombie process.
    std::thread::spawn(move || child.wait());
    Ok(())
}
