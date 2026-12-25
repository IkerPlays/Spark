//! Self-updater based on the GitHub releases of the Spark repository.
//!
//! Desktop builds download the new binary, verify it against the release's
//! `SHA256SUMS` and replace themselves. Android and iOS do not allow that, so
//! there the app only links to the download.

use std::{
    io::Read,
    sync::{Arc, Mutex},
    thread,
};

use semver::Version;
use serde::Deserialize;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use sha2::{Digest, Sha256};

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const SUMS: &str = "SHA256SUMS";
const MAX_DOWNLOAD: u64 = 300 * 1024 * 1024;

/// Raw executable published for this platform, if it can replace itself.
pub const BINARY_ASSET: Option<&str> = if cfg!(all(windows, target_arch = "x86_64")) {
    Some("spark-bin-windows-x86_64.exe")
} else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("spark-bin-linux-x86_64")
} else if cfg!(target_os = "macos") {
    Some("spark-bin-macos-universal")
} else {
    None
};

#[derive(Clone, Debug, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub html_url: String,
    pub draft: bool,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

impl Release {
    /// `v1.2.3` (stable) or `devbuild-v1.2.3`.
    pub fn version(&self) -> Option<Version> {
        let tag = self
            .tag_name
            .strip_prefix("devbuild-")
            .unwrap_or(&self.tag_name);
        Version::parse(tag.strip_prefix('v')?).ok()
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// Newest release above `current` in the chosen channel.
pub fn pick(releases: Vec<Release>, current: &Version, devbuilds: bool) -> Option<Release> {
    releases
        .into_iter()
        .filter(|r| !r.draft && (devbuilds || !r.prerelease))
        .filter_map(|r| r.version().map(|v| (v, r)))
        .filter(|(v, _)| v > current)
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r)
}

fn get(url: &str) -> Result<Vec<u8>, String> {
    #[allow(deprecated)] // ring cross-compiles cleanly to every target we ship.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(std::time::Duration::from_secs(300)));
    #[cfg(not(target_os = "android"))]
    let config = config.tls_config(
        ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build(),
    );
    let agent: ureq::Agent = config.build().into();
    let mut response = agent
        .get(url)
        .header("User-Agent", "Spark-updater")
        .call()
        .map_err(|e| e.to_string())?;
    let mut body = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(MAX_DOWNLOAD)
        .read_to_end(&mut body)
        .map_err(|e| e.to_string())?;
    Ok(body)
}

pub fn check(devbuilds: bool) -> Result<Option<Release>, String> {
    let url = format!(
        "https://api.github.com/repos/{}/releases?per_page=50",
        crate::REPO
    );
    let releases: Vec<Release> = serde_json::from_slice(&get(&url)?).map_err(|e| e.to_string())?;
    let current = Version::parse(crate::VERSION).map_err(|e| e.to_string())?;
    Ok(pick(releases, &current, devbuilds))
}

#[cfg(any(test, not(any(target_os = "android", target_os = "ios"))))]
fn expected_hash<'a>(sums: &'a str, name: &str) -> Option<&'a str> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then_some(hash)
    })
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn install(release: &Release) -> Result<(), String> {
    let name = BINARY_ASSET.ok_or("no update binary for this platform")?;
    let binary = release
        .asset(name)
        .ok_or("release has no binary for this platform")?;
    let sums = release.asset(SUMS).ok_or("release has no SHA256SUMS")?;
    let sums = String::from_utf8(get(&sums.browser_download_url)?).map_err(|e| e.to_string())?;
    let expected = expected_hash(&sums, name).ok_or("binary missing from SHA256SUMS")?;
    let bytes = get(&binary.browser_download_url)?;
    if !hex_sha256(&bytes).eq_ignore_ascii_case(expected) {
        return Err("checksum mismatch, update discarded".into());
    }

    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let staged = exe.with_extension("update");
    std::fs::write(&staged, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }
    let result = self_replace::self_replace(&staged).map_err(|e| e.to_string());
    let _ = std::fs::remove_file(&staged);
    result
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub fn install(_release: &Release) -> Result<(), String> {
    Err("this platform cannot update itself".into())
}

pub fn run_cli(devbuilds: bool, apply: bool) -> Result<String, String> {
    let Some(release) = check(devbuilds)? else {
        return Ok(format!("Spark {} is up to date", crate::VERSION));
    };
    if apply {
        install(&release)?;
        Ok(format!("Updated to {}", release.tag_name))
    } else {
        Ok(format!("Update available: {}", release.tag_name))
    }
}

#[derive(Clone, Debug, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Installing,
    Installed,
    Failed(String),
}

/// Runs update work on a background thread so the UI never blocks.
#[derive(Clone, Default)]
pub struct Updater {
    state: Arc<Mutex<State>>,
}

impl Updater {
    pub fn state(&self) -> State {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, state: State) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = state;
    }

    fn spawn(
        &self,
        ctx: &eframe::egui::Context,
        busy: State,
        work: impl FnOnce() -> State + Send + 'static,
    ) {
        if matches!(self.state(), State::Checking | State::Installing) {
            return;
        }
        self.set(busy);
        let (this, ctx) = (self.clone(), ctx.clone());
        thread::spawn(move || {
            this.set(work());
            ctx.request_repaint();
        });
    }

    pub fn check(&self, ctx: &eframe::egui::Context, devbuilds: bool) {
        self.spawn(ctx, State::Checking, move || match check(devbuilds) {
            Ok(Some(release)) => State::Available(release),
            Ok(None) => State::UpToDate,
            Err(err) => State::Failed(err),
        });
    }

    pub fn install(&self, ctx: &eframe::egui::Context, release: Release) {
        self.spawn(ctx, State::Installing, move || match install(&release) {
            Ok(()) => State::Installed,
            Err(err) => State::Failed(err),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str) -> Release {
        Release {
            tag_name: tag.into(),
            html_url: String::new(),
            draft: false,
            prerelease: tag.starts_with("devbuild-"),
            assets: Vec::new(),
        }
    }

    #[test]
    fn picks_by_channel_and_version() {
        let all = || {
            vec![
                release("v0.1.0"),
                release("devbuild-v0.3.1"),
                release("v0.2.0"),
            ]
        };
        let current = Version::new(0, 1, 0);
        assert_eq!(pick(all(), &current, false).unwrap().tag_name, "v0.2.0");
        assert_eq!(
            pick(all(), &current, true).unwrap().tag_name,
            "devbuild-v0.3.1"
        );
        assert!(pick(all(), &Version::new(0, 3, 1), true).is_none());
    }

    #[test]
    fn reads_checksum_file() {
        let sums = "aaa  spark-a\nbbb *spark-b\n";
        assert_eq!(expected_hash(sums, "spark-b"), Some("bbb"));
        assert_eq!(expected_hash(sums, "spark"), None);
    }
}
