//! Linux releases wrap each individual package in a single-entry ZIP.
use super::{AtomicBool, InstallStatus, Ordering};
use std::{
    fs::File,
    io::{self, Read, Seek},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const LIMIT: u64 = 512 * 1024 * 1024;

fn image() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| {
        p.is_absolute()
            && p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("AppImage"))
    })
}

pub(super) fn suffix() -> &'static str {
    if image().is_some() {
        ".appimage"
    } else if std::env::current_exe().is_ok_and(|p| p == Path::new("/usr/bin/shadowplayer"))
        && Path::new("/var/lib/dpkg/info/shadowplayer.list").exists()
    {
        ".deb"
    } else {
        ".tar.gz"
    }
}

fn copy_limited(input: impl Read, out: &mut File) -> Result<()> {
    if io::copy(&mut input.take(LIMIT + 1), out)? > LIMIT {
        return Err("Update exceeds size limit".into());
    }
    out.rewind()?;
    Ok(())
}

fn unpack(path: &Path, dir: &Path) -> Result<PathBuf> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("Missing package name")?;
    let Some(inner) = name.strip_suffix(".zip") else {
        return Ok(path.to_owned());
    };
    let mut archive = zip::ZipArchive::new(File::open(path)?)?;
    if archive.len() != 1 {
        return Err("Expected one package in the update archive".into());
    }
    let mut entry = archive.by_index(0)?;
    if !entry.is_file() || entry.name()?.as_ref() != inner {
        return Err("Unexpected update archive entry".into());
    }
    let package = dir.join("payload");
    copy_limited(&mut entry, &mut File::create_new(&package)?)?;
    Ok(package)
}

pub(super) fn apply(path: &Path, dir: &Path, cancel: &AtomicBool) -> Result<InstallStatus> {
    let package = unpack(path, dir)?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled".into());
    }
    if suffix() == ".deb" {
        let status = std::process::Command::new("/usr/bin/pkexec")
            .args(["/usr/bin/dpkg", "--install"])
            .arg(package)
            .status()?;
        if !status.success() {
            return Err("Debian installation was cancelled or failed".into());
        }
    } else {
        let exe = std::env::current_exe()?;
        let image = image();
        let target = image.as_deref().unwrap_or(&exe);
        replace(target, File::open(package)?, image.is_some(), cancel)?;
    }
    Ok(InstallStatus::RestartRequired)
}

fn replace(target: &Path, input: File, appimage: bool, cancel: &AtomicBool) -> Result<()> {
    let meta = target.symlink_metadata()?;
    if !meta.is_file() || meta.permissions().mode() & 0o111 == 0 {
        return Err("Invalid installation target".into());
    }
    let mut staged =
        tempfile::NamedTempFile::new_in(target.parent().ok_or("Missing application directory")?)?;
    if appimage {
        copy_limited(input, staged.as_file_mut())?;
    } else {
        let gz = flate2::read::GzDecoder::new(input);
        let mut archive = tar::Archive::new(gz.take(LIMIT));
        let mut found = false;
        for item in archive.entries()? {
            let mut item = item?;
            if item.path()?.ends_with("bin/shadowplayer") && item.header().entry_type().is_file() {
                if found {
                    return Err("Ambiguous application archive".into());
                }
                copy_limited(&mut item, staged.as_file_mut())?;
                found = true;
            }
        }
        if !found {
            return Err("The package has no ShadowPlayer executable".into());
        }
    }
    let mut header = [0u8; 64];
    staged.read_exact(&mut header)?;
    let machine = u16::from_le_bytes([header[18], header[19]]);
    if !header.starts_with(b"\x7fELF\x02\x01")
        || !matches!(
            (std::env::consts::ARCH, machine),
            ("x86_64", 62) | ("aarch64", 183)
        )
        || (appimage && &header[8..11] != b"AI\x02")
    {
        return Err("Wrong executable format or architecture".into());
    }
    staged
        .as_file()
        .set_permissions(std::fs::Permissions::from_mode(
            meta.permissions().mode() & 0o755,
        ))?;
    staged.as_file().sync_all()?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled".into());
    }
    // Stage the fallback beside the running program. Keep the old fallback
    // until a complete, synced copy exists and never write through a symlink.
    let parent = target.parent().ok_or("Missing application directory")?;
    let mut backup_name = target
        .file_name()
        .ok_or("Missing application name")?
        .to_os_string();
    backup_name.push(".previous");
    let backup = parent.join(backup_name);
    let mut previous = tempfile::NamedTempFile::new_in(parent)?;
    copy_limited(File::open(target)?, previous.as_file_mut())?;
    previous
        .as_file()
        .set_permissions(std::fs::Permissions::from_mode(
            meta.permissions().mode() & 0o755,
        ))?;
    previous.as_file().sync_all()?;
    if cancel.load(Ordering::Relaxed) {
        return Err("Update cancelled".into());
    }
    previous.persist(backup)?;
    // Publish only after verification and extraction. The running inode remains open.
    staged.persist(target)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    #[test]
    fn verified_release_layout_replaces_a_disposable_player_only_after_success() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("shadowplayer");
        let old = b"old player";
        fs::write(&target, old)?;
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755))?;
        // Use a real ELF matching the host without launching it.
        let binary = fs::read("/bin/true")?;
        let gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut tar = tar::Builder::new(gzip);
        let mut header = tar::Header::new_gnu();
        header.set_size(binary.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(
            &mut header,
            "shadowplayer-test/bin/shadowplayer",
            &binary[..],
        )?;
        let payload = tar.into_inner()?.finish()?;
        let path = dir.path().join("shadowplayer-linux.tar.gz.zip");
        let mut zip = zip::ZipWriter::new(File::create(&path)?);
        zip.start_file(
            "shadowplayer-linux.tar.gz",
            zip::write::SimpleFileOptions::default(),
        )?;
        zip.write_all(&payload)?;
        zip.finish()?;
        let package = unpack(&path, dir.path())?;
        assert!(replace(
            &target,
            File::open(&package)?,
            false,
            &AtomicBool::new(true)
        )
        .is_err());
        assert!(replace(&target, File::open(&path)?, false, &AtomicBool::new(false)).is_err());
        assert_eq!(fs::read(&target)?, old);
        let backup = dir.path().join("shadowplayer.previous");
        assert!(!backup.exists());
        replace(
            &target,
            File::open(&package)?,
            false,
            &AtomicBool::new(false),
        )?;
        assert_eq!(fs::read(&target)?, binary);
        assert_eq!(fs::read(&backup)?, old);
        assert_eq!(backup.metadata()?.permissions().mode() & 0o777, 0o755);
        assert_eq!(target.metadata()?.permissions().mode() & 0o777, 0o755);
        Ok(())
    }

    #[test]
    fn appimage_rejects_plain_elf_and_wrong_architecture() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("player.AppImage");
        fs::copy("/bin/true", &target)?;
        let cancel = AtomicBool::new(false);
        assert!(replace(&target, File::open("/bin/true")?, true, &cancel).is_err());
        let mut binary = fs::read("/bin/true")?;
        binary[8..11].copy_from_slice(b"AI\x02");
        let image = dir.path().join("image");
        fs::write(&image, &binary)?;
        replace(&target, File::open(&image)?, true, &cancel)?;
        binary[18] = 0;
        fs::write(&image, &binary)?;
        assert!(replace(&target, File::open(&image)?, true, &cancel).is_err());
        assert_ne!(fs::read(&target)?, binary);
        Ok(())
    }
}

#[test]
fn debian_zip_matches_the_correct_cpu() {
    use crate::update::{compatible_asset, ReleaseAsset};
    let assets = [
        "shadowplayer_1.0_arm64.deb.zip",
        "shadowplayer_1.0_amd64.deb.zip",
    ]
    .map(|name| ReleaseAsset {
        name: name.into(),
        size: 0,
        url: String::new(),
    });
    assert_eq!(
        compatible_asset(&assets, "linux", "x86_64"),
        Some(&assets[1])
    );
    assert_eq!(
        compatible_asset(&assets, "linux", "aarch64"),
        Some(&assets[0])
    );
}
