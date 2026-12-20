use std::io::{Read, Write};
use std::path::Path;
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::compare::{constant_time_eq, hex, temporary_sibling};
use super::{
    checksum_asset_candidates, compatible_asset, parse_checksum, parse_release, safe_destination,
    version_is_newer, ReleaseAsset, ReleaseInfo, UpdateCheck, VerifiedDownload, DEFAULT_REPOSITORY,
};
use crate::MediaError;

/// Largest text response (release JSON, checksum files) accepted. These
/// are small by nature; an unbounded `into_string` let a hostile or
/// broken endpoint stream gigabytes into memory.
const MAX_TEXT_BYTES: u64 = 4 * 1024 * 1024;
/// Hard ceiling for one asset download when the release publishes no
/// size (or lies smaller): bigger than any ShadowPlayer artefact, small
/// enough that a slow-drip server cannot fill the disk — the per-read
/// timeout alone never bounds total bytes.
const MAX_DOWNLOAD_BYTES: u64 = 512 * 1024 * 1024;
/// Slack over the published asset size before aborting.
const DOWNLOAD_SLACK_BYTES: u64 = 1024 * 1024;

/// Update material may only be fetched from GitHub over HTTPS. Asset
/// URLs come from release JSON, which a compromised release could point
/// anywhere; the checksum sidecar is only as trustworthy as its host, so
/// both go through the same allowlist. Release downloads redirect to
/// `objects.githubusercontent.com` / `release-assets...`, which ureq
/// follows after the initial (validated) URL.
fn ensure_trusted_url(url: &str) -> Result<(), MediaError> {
    const TRUSTED_PREFIXES: [&str; 4] = [
        "https://github.com/",
        "https://api.github.com/",
        "https://objects.githubusercontent.com/",
        "https://release-assets.githubusercontent.com/",
    ];
    if TRUSTED_PREFIXES.iter().any(|p| url.starts_with(p)) {
        Ok(())
    } else {
        Err(MediaError::InvalidInput(format!(
            "refusing to fetch update material from an untrusted URL: {url}"
        )))
    }
}

/// A repository slug must be exactly `owner/name` with conservative
/// characters — it is interpolated into the API URL, so anything else
/// (extra path segments, traversal) is refused before any request.
fn ensure_valid_repository(repository: &str) -> Result<(), MediaError> {
    let valid = match repository.split_once('/') {
        Some((owner, name)) => {
            !owner.is_empty()
                && !name.is_empty()
                && !name.contains('/')
                && owner
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        }
        None => false,
    };
    if valid {
        Ok(())
    } else {
        Err(MediaError::InvalidInput(format!(
            "invalid update repository {repository:?} (expected owner/name)"
        )))
    }
}

pub struct UpdateClient {
    repository: String,
    enabled: bool,
    agent: ureq::Agent,
    signature_key: Option<[u8; 32]>,
}

impl UpdateClient {
    pub fn new(enabled: bool) -> Self {
        Self {
            repository: DEFAULT_REPOSITORY.to_string(),
            enabled,
            agent: build_agent(),
            signature_key: super::TRUSTED_UPDATE_PUBLIC_KEY,
        }
    }

    /// Require release signatures verified against `public_key`
    /// (Ed25519, 32 raw bytes). Downloads without a valid `<asset>.sig`
    /// are refused before any asset bytes are fetched.
    pub fn with_trusted_key(mut self, public_key: [u8; 32]) -> Self {
        self.signature_key = Some(public_key);
        self
    }

    /// A client over another repository, for tests and forks.
    pub fn with_repository(enabled: bool, repository: impl Into<String>) -> Self {
        Self {
            repository: repository.into(),
            enabled,
            agent: build_agent(),
            signature_key: super::TRUSTED_UPDATE_PUBLIC_KEY,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn repository(&self) -> &str {
        &self.repository
    }

    /// Fetch the latest release. Disabled clients refuse without networking.
    pub fn check(&self, current_version: &str) -> Result<UpdateCheck, MediaError> {
        ensure_valid_repository(&self.repository)?;
        if !self.enabled {
            return Err(MediaError::UpdateDisabled);
        }
        let url = format!(
            "https://api.github.com/repos/{}/releases/latest",
            self.repository
        );
        let body = self.get_text(&url)?;
        let release = parse_release(&body)?;
        let installer = super::install::preferred(&release.assets);
        let installable = installer.is_some();
        let recommended_asset = installer
            .or_else(|| {
                compatible_asset(
                    &release.assets,
                    std::env::consts::OS,
                    std::env::consts::ARCH,
                )
            })
            .cloned();
        Ok(UpdateCheck {
            installable,
            current_version: current_version.to_string(),
            newer_available: version_is_newer(&release.version, current_version),
            release,
            recommended_asset,
        })
    }

    /// Download `asset` from `release` into `directory`, verifying its
    /// published SHA-256 before it is given a final name.
    ///
    /// The checksum is mandatory. If a release has no checksum sidecar or
    /// checksum listing, this returns [`MediaError::MissingChecksum`] without
    /// downloading the asset. A mismatch removes the partial file.
    pub fn download_verified(
        &self,
        release: &ReleaseInfo,
        asset: &ReleaseAsset,
        directory: impl AsRef<Path>,
        overwrite: bool,
    ) -> Result<VerifiedDownload, MediaError> {
        if !self.enabled {
            return Err(MediaError::UpdateDisabled);
        }
        let expected = self.expected_checksum(release, &asset.name)?;
        // Authenticity gate: when a trusted signature key is configured
        // the release must carry a valid detached signature over the
        // digest, verified before any asset bytes are fetched.
        let signature_verified = if let Some(public_key) = self.signature_key {
            let sig_name = super::signature_asset_name(&asset.name);
            let Some(sig_asset) = release
                .assets
                .iter()
                .find(|item| item.name.eq_ignore_ascii_case(&sig_name))
            else {
                return Err(MediaError::MissingSignature {
                    version: release.version.clone(),
                    asset: asset.name.clone(),
                });
            };
            let signature = self.get_bytes(&sig_asset.url, MAX_TEXT_BYTES)?;
            if !super::verify_signature(&public_key, &expected, &signature) {
                return Err(MediaError::SignatureMismatch {
                    asset: asset.name.clone(),
                });
            }
            true
        } else {
            false
        };
        let final_path = safe_destination(directory.as_ref(), &asset.name)?;
        if final_path.exists() && !overwrite {
            return Err(MediaError::InvalidInput(format!(
                "{} already exists; choose another folder or allow overwriting",
                final_path.display()
            )));
        }
        let bytes = self.download_to(&asset.url, &final_path, &expected, asset.size)?;
        Ok(VerifiedDownload {
            path: final_path,
            version: release.version.clone(),
            asset: asset.name.clone(),
            sha256: expected,
            bytes,
            signature_verified,
        })
    }

    /// Look up and fetch the published checksum for `asset_name`.
    fn expected_checksum(
        &self,
        release: &ReleaseInfo,
        asset_name: &str,
    ) -> Result<String, MediaError> {
        let candidates = checksum_asset_candidates(asset_name);
        let mut last_error = None;
        for candidate in candidates {
            let Some(checksum_asset) = release
                .assets
                .iter()
                .find(|item| item.name.eq_ignore_ascii_case(&candidate))
            else {
                continue;
            };
            match self.get_text(&checksum_asset.url) {
                Ok(text) => {
                    if let Some(expected) = parse_checksum(&text, asset_name) {
                        return Ok(expected);
                    }
                    last_error = Some(format!(
                        "{} did not contain a checksum for {asset_name}",
                        checksum_asset.name
                    ));
                }
                Err(error) => last_error = Some(error.to_string()),
            }
        }
        match last_error {
            Some(detail) => Err(MediaError::MissingChecksum {
                version: format!("{} ({detail})", release.version),
            }),
            None => Err(MediaError::MissingChecksum {
                version: release.version.clone(),
            }),
        }
    }

    fn get_text(&self, url: &str) -> Result<String, MediaError> {
        ensure_trusted_url(url)?;
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|error| MediaError::Network(format!("GET {url}: {error}")))?;
        // Bounded read: one byte past the cap proves overflow without
        // ever holding more than the cap plus one in memory.
        let mut reader = response.into_reader().take(MAX_TEXT_BYTES + 1);
        let mut text = String::new();
        reader
            .read_to_string(&mut text)
            .map_err(|error| MediaError::Network(format!("reading {url}: {error}")))?;
        if text.len() as u64 > MAX_TEXT_BYTES {
            return Err(MediaError::Network(format!(
                "{url} returned more than {MAX_TEXT_BYTES} bytes; refusing it"
            )));
        }
        Ok(text)
    }

    /// Bounded binary fetch (signatures and other small binary sidecars).
    fn get_bytes(&self, url: &str, cap: u64) -> Result<Vec<u8>, MediaError> {
        ensure_trusted_url(url)?;
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|error| MediaError::Network(format!("GET {url}: {error}")))?;
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(cap + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| MediaError::Network(format!("reading {url}: {error}")))?;
        if bytes.len() as u64 > cap {
            return Err(MediaError::Network(format!(
                "{url} returned more than {cap} bytes; refusing it"
            )));
        }
        Ok(bytes)
    }

    /// Stream the response into a temporary sibling, hashing as it is written,
    /// and only rename it after the digest matches.
    fn download_to(
        &self,
        url: &str,
        destination: &Path,
        expected: &str,
        expected_size: u64,
    ) -> Result<u64, MediaError> {
        ensure_trusted_url(url)?;
        // Bound total bytes: the published size plus slack when known,
        // the hard ceiling otherwise. Without this a slow-drip server
        // (each read inside the 60s timeout) fills the disk indefinitely
        // and the checksum mismatch is only discovered at the end.
        let cap = if expected_size > 0 {
            expected_size.saturating_add(DOWNLOAD_SLACK_BYTES)
        } else {
            MAX_DOWNLOAD_BYTES
        };
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let temp = temporary_sibling(destination);
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|error| MediaError::Network(format!("GET {url}: {error}")))?;
        let mut reader = response.into_reader();
        let mut hasher = Sha256::new();
        let mut bytes = 0u64;
        {
            let mut file = std::fs::File::create(&temp)?;
            let mut buffer = [0u8; 64 * 1024];
            loop {
                let read = match reader.read(&mut buffer) {
                    Ok(read) => read,
                    Err(error) => {
                        drop(file);
                        let _ = std::fs::remove_file(&temp);
                        return Err(MediaError::Network(format!("downloading {url}: {error}")));
                    }
                };
                if read == 0 {
                    break;
                }
                hasher.update(&buffer[..read]);
                if let Err(error) = file.write_all(&buffer[..read]) {
                    drop(file);
                    let _ = std::fs::remove_file(&temp);
                    return Err(MediaError::Io(error));
                }
                bytes += read as u64;
                if bytes > cap {
                    drop(file);
                    let _ = std::fs::remove_file(&temp);
                    return Err(MediaError::Network(format!(
                        "download from {url} exceeded {cap} bytes; aborting"
                    )));
                }
            }
            file.sync_all()?;
        }

        let actual = hex(&hasher.finalize());
        if !constant_time_eq(expected.as_bytes(), actual.as_bytes()) {
            let _ = std::fs::remove_file(&temp);
            return Err(MediaError::ChecksumMismatch {
                path: destination.to_path_buf(),
                expected: expected.to_string(),
                actual,
            });
        }
        std::fs::rename(&temp, destination).map_err(|error| {
            let _ = std::fs::remove_file(&temp);
            MediaError::Io(error)
        })?;
        Ok(bytes)
    }
}

fn build_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(concat!(
            "ShadowPlayer/",
            env!("CARGO_PKG_VERSION"),
            " (+https://github.com/Sudipta615/ShadowPlayer)"
        ))
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .timeout_write(Duration::from_secs(60))
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_github_urls_are_trusted() {
        for url in [
            "https://github.com/Sudipta615/ShadowPlayer/releases/download/v1/x.tar.gz",
            "https://api.github.com/repos/Sudipta615/ShadowPlayer/releases/latest",
            "https://objects.githubusercontent.com/github-production-release-asset/1/x",
            "https://release-assets.githubusercontent.com/github-production-release-asset/1/x",
        ] {
            assert!(ensure_trusted_url(url).is_ok(), "trusted: {url}");
        }
        for url in [
            "http://github.com/Sudipta615/ShadowPlayer/releases/download/v1/x",
            "https://evil.example.com/payload.tar.gz",
            "https://github.com.evil.example.com/x",
            "https://api.github.com.evil.example.com/x",
            "ftp://github.com/x",
            "github.com/x",
            "",
        ] {
            assert!(ensure_trusted_url(url).is_err(), "untrusted: {url}");
        }
    }

    #[test]
    fn repository_must_be_a_plain_slug() {
        assert!(ensure_valid_repository("Sudipta615/ShadowPlayer").is_ok());
        assert!(ensure_valid_repository("owner/name-with.dots_ok").is_ok());
        for bad in [
            "",
            "noslash",
            "a/b/c",
            "/name",
            "owner/",
            "a/../b",
            "ow ner/name",
            "owner/na me",
        ] {
            assert!(ensure_valid_repository(bad).is_err(), "invalid: {bad:?}");
        }
    }

    /// An invalid repository is refused before any networking, so this
    /// stays offline.
    #[test]
    fn check_refuses_an_invalid_repository_without_network() {
        let client = UpdateClient::with_repository(true, "not a slug");
        assert!(matches!(
            client.check("0.0.1"),
            Err(MediaError::InvalidInput(_))
        ));
    }
}
