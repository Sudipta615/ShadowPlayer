//! User-requested installation. No executable is taken from a public downloads directory.
use super::{compatible_asset, version_is_newer, ReleaseAsset, UpdateCheck, UpdateClient};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug)]
pub enum InstallStatus {
    RestartRequired,
    InstallerOpened,
}

pub(super) fn preferred(assets: &[ReleaseAsset]) -> Option<&ReleaseAsset> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    #[cfg(target_os = "linux")]
    let suffix = linux::suffix();
    assets.iter().find(|asset| {
        let name = asset.name.to_ascii_lowercase();
        #[cfg(target_os = "linux")]
        let package = name.strip_suffix(".zip").unwrap_or(&name);
        (name.starts_with("shadowplayer-") || name.starts_with("shadowplayer_"))
            && compatible_asset(std::slice::from_ref(asset), os, arch).is_some()
            && match os {
                #[cfg(target_os = "linux")]
                "linux" => package.ends_with(suffix),
                "windows" => name.ends_with(".exe") && name.contains("setup"),
                "macos" => name.ends_with(".dmg"),
                _ => false,
            }
    })
}

impl UpdateClient {
    pub fn install_update(
        &self,
        check: &UpdateCheck,
        cancel: &AtomicBool,
    ) -> Result<InstallStatus, String> {
        let install = || -> Result<InstallStatus, Box<dyn std::error::Error>> {
            let asset = check
                .recommended_asset
                .as_ref()
                .ok_or("No compatible installer")?;
            if !check.newer_available
                || preferred(&check.release.assets) != Some(asset)
                || !version_is_newer(&check.release.version, env!("CARGO_PKG_VERSION"))
                || !check.release.assets.contains(asset)
                || self.repository() != super::DEFAULT_REPOSITORY
            {
                return Err("Not a newer compatible ShadowPlayer release".into());
            }
            if cancel.load(Ordering::Relaxed) {
                return Err("Update cancelled".into());
            }
            // Re-fetch from the configured repository so a stale check cannot
            // install a withdrawn release or supply its own checksum URLs.
            let latest = self.check(env!("CARGO_PKG_VERSION"))?;
            if latest.release.tag != check.release.tag
                || latest.recommended_asset.as_ref() != Some(asset)
                || !latest.installable
                || !latest.newer_available
            {
                return Err("Release changed. Check for updates again.".into());
            }
            let stage = tempfile::tempdir()?;
            let verified = self.download_verified(&latest.release, asset, stage.path(), false)?;
            if cancel.load(Ordering::Relaxed) {
                return Err("Update cancelled".into());
            }
            apply(&verified.path, stage.path(), cancel)
        };
        install().map_err(|e| format!("Update failed: {e}"))
    }
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux::apply;

#[cfg(not(target_os = "linux"))]
fn apply(
    path: &std::path::Path,
    _dir: &std::path::Path,
    _cancel: &AtomicBool,
) -> Result<InstallStatus, Box<dyn std::error::Error>> {
    #[cfg(target_os = "windows")]
    let status = std::process::Command::new(path).status()?;
    #[cfg(target_os = "macos")]
    let status = std::process::Command::new("/usr/bin/open")
        .arg(path)
        .status()?;
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    if status.success() {
        return Ok(InstallStatus::InstallerOpened);
    }
    Err("Could not open the platform installer".into())
}
