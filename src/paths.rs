//! Per-platform folders.
//!
//! On mobile the app container can move between installs, so paths inside it
//! are stored relative to `root` with a `$ROOT/` prefix.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
    pub config: PathBuf,
    pub default_projects: PathBuf,
}

const PREFIX: &str = "$ROOT/";

impl Paths {
    fn new(root: PathBuf, config: PathBuf, default_projects: PathBuf) -> Self {
        Self {
            root,
            config,
            default_projects,
        }
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn detect() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let config = dirs::config_dir()
            .unwrap_or_else(|| home.clone())
            .join("Spark");
        let documents = dirs::document_dir().unwrap_or_else(|| home.clone());
        Self::new(home, config, documents.join("SparkProjects"))
    }

    #[cfg(target_os = "ios")]
    pub fn detect() -> Self {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_else(|| ".".into()));
        let config = home.join("Library/Application Support/Spark");
        let projects = home.join("Documents/Projects");
        Self::new(home, config, projects)
    }

    #[cfg(target_os = "android")]
    pub fn android(app: &winit::platform::android::activity::AndroidApp) -> Self {
        let internal = app
            .internal_data_path()
            .unwrap_or_else(|| PathBuf::from("."));
        let external = app.external_data_path().unwrap_or_else(|| internal.clone());
        Self::new(external.clone(), internal, external.join("Projects"))
    }

    pub fn encode(&self, path: &Path) -> String {
        if cfg!(any(target_os = "android", target_os = "ios")) {
            if let Ok(relative) = path.strip_prefix(&self.root) {
                return format!("{PREFIX}{}", relative.display());
            }
        }
        path.display().to_string()
    }

    pub fn decode(&self, stored: &str) -> PathBuf {
        match stored.strip_prefix(PREFIX) {
            Some(relative) => self.root.join(relative),
            None => PathBuf::from(stored),
        }
    }
}
