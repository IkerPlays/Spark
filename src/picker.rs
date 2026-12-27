//! Asks the system's file explorer for a folder or a `project.spark` file.
//!
//! The answer can arrive frames later (Android opens another screen), so a view
//! calls [`request`] with its own id and then [`poll`]s for it.

use std::{path::PathBuf, sync::Mutex};

use eframe::egui;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Folder,
    ProjectFile,
    /// An image or a sound to copy into a project.
    Asset,
}

/// Why no path came back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Problem {
    /// Android: the user has to grant access to files and try again.
    NeedsPermission,
    /// The chosen place is not a folder on this device.
    Unsupported,
    /// iOS: the chosen folder could not be copied as a project.
    NotAProject,
}

pub type Answer = Result<PathBuf, Problem>;

/// Whether any folder can be browsed to and used where it is. iOS only lets an
/// app copy a folder in, which [`request`] does for [`Kind::Folder`].
pub const AVAILABLE: bool = !cfg!(target_os = "ios");

struct Pending {
    id: egui::Id,
    answer: Option<Answer>,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

fn pending() -> std::sync::MutexGuard<'static, Option<Pending>> {
    PENDING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn request(id: egui::Id, kind: Kind) {
    let dialog = rfd::FileDialog::new();
    let chosen = match kind {
        Kind::Folder => dialog.pick_folder(),
        Kind::ProjectFile => dialog.add_filter("project.spark", &["spark"]).pick_file(),
        Kind::Asset => dialog
            .add_filter(
                "PNG / JPG / WAV / OGG / MP3 / GLB / GLTF / OBJ",
                &crate::project::ASSET_EXTENSIONS,
            )
            .pick_file(),
    };
    *pending() = chosen.map(|path| Pending {
        id,
        answer: Some(Ok(path)),
    });
}

#[cfg(target_os = "android")]
pub fn request(id: egui::Id, kind: Kind) {
    let file = kind != Kind::Folder;
    let asked = android::with_activity(|env, activity| {
        env.call_method(
            activity,
            "pick",
            "(Z)V",
            &[jni::objects::JValue::Bool(file.into())],
        )
        .map(|_| ())
    });
    *pending() = Some(Pending {
        id,
        answer: asked.err().map(|_| Err(Problem::Unsupported)),
    });
}

#[cfg(target_os = "ios")]
pub fn request(id: egui::Id, kind: Kind) {
    *pending() = Some(Pending { id, answer: None });
    let folder = kind == Kind::Folder;
    let shown = crate::picker_ios::pick(
        folder,
        Box::new(move |chosen| {
            let mut pending = pending();
            let Some(chosen) = chosen else {
                *pending = None;
                return;
            };
            // What was chosen can only be read now, so it is copied at once.
            let copied = if folder {
                let into = crate::paths::Paths::detect().default_projects;
                crate::project::import(&chosen, &into).map_err(|_| Problem::NotAProject)
            } else {
                keep(&chosen).map_err(|_| Problem::Unsupported)
            };
            if let Some(waiting) = pending.as_mut().filter(|p| p.id == id) {
                waiting.answer = Some(copied);
            }
        }),
    );
    if !shown {
        *pending() = Some(Pending {
            id,
            answer: Some(Err(Problem::Unsupported)),
        });
    }
}

/// Copies a chosen file somewhere Spark can still read it later.
#[cfg(target_os = "ios")]
fn keep(chosen: &std::path::Path) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join("picked");
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(chosen.file_name().unwrap_or_default());
    std::fs::copy(chosen, &target)?;
    Ok(target)
}

/// The answer to the request made with `id`, once it is there.
pub fn poll(ctx: &egui::Context, id: egui::Id) -> Option<Answer> {
    let mut pending = pending();
    let waiting = pending.as_mut().filter(|p| p.id == id)?;
    #[cfg(target_os = "android")]
    if waiting.answer.is_none() {
        match android::take_picked() {
            Some(reply) if reply == "cancel:" => {
                *pending = None;
                return None;
            }
            Some(reply) => waiting.answer = Some(parse(&reply)),
            None => {}
        }
    }
    match waiting.answer.clone() {
        Some(answer) => {
            *pending = None;
            Some(answer)
        }
        None => {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
            None
        }
    }
}

/// Reads a reply of `SparkActivity.takePicked`.
#[cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]
fn parse(reply: &str) -> Answer {
    match reply.split_once(':') {
        Some(("path", path)) if !path.is_empty() => Ok(PathBuf::from(path)),
        Some(("permission", _)) => Err(Problem::NeedsPermission),
        _ => Err(Problem::Unsupported),
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::{objects::JObject, JNIEnv};

    /// Runs a call on the activity, clearing any Java exception it leaves.
    pub fn with_activity<T>(
        call: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>,
    ) -> Result<T, String> {
        crate::installer::with_activity(call)
    }

    pub fn take_picked() -> Option<String> {
        with_activity(|env, activity| {
            let value = env
                .call_method(activity, "takePicked", "()Ljava/lang/String;", &[])?
                .l()?;
            if value.is_null() {
                return Ok(None);
            }
            let text = env.get_string(&value.into())?.into();
            Ok(Some(text))
        })
        .ok()
        .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_replies_of_the_activity() {
        assert_eq!(
            parse("path:/storage/emulated/0/a:b"),
            Ok(PathBuf::from("/storage/emulated/0/a:b"))
        );
        assert_eq!(parse("permission:"), Err(Problem::NeedsPermission));
        assert_eq!(parse("unsupported:"), Err(Problem::Unsupported));
        assert_eq!(parse("path:"), Err(Problem::Unsupported));
    }
}
