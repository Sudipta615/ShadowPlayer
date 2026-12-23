//! User-local Linux integration. Preserve existing file associations.
use std::{fs, io, path::Path, process::Command};

const ENTRY: &str = include_str!("../assets/shadowplayer.desktop");
const MARKER: &str = "X-ShadowPlayer-Managed=true";

fn launcher(exe: &Path, icon: &Path) -> io::Result<String> {
    let path = |p: &Path| {
        p.to_str()
            .filter(|s| !s.contains(['\r', '\n']))
            .map(str::to_owned)
            .ok_or_else(|| io::Error::other("Invalid desktop launcher path"))
    };
    // Exec has two escaping layers: desktop strings and quoted arguments.
    let mut quoted = String::new();
    for c in path(exe)?.chars() {
        match c {
            '\\' | '"' | '$' | '\x60' => quoted.push('\\'),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(c);
    }
    let exec = format!("Exec=\"{}\" -- %F", quoted.replace('\\', "\\\\"));
    let icon = format!("Icon={}", path(icon)?.replace('\\', "\\\\"));
    let mut entry = ENTRY
        .replace("Icon=shadowplayer", &icon)
        .replace("Exec=shadowplayer -- %F", &exec);
    entry.push_str(MARKER);
    entry.push('\n');
    Ok(entry)
}

// The bundled desktop file must not affect queries about the host's defaults.
fn host_command(program: &str) -> Command {
    let mut command = Command::new(program);
    command.env("LC_ALL", "C");
    if let Some(appdir) = std::env::var_os("APPDIR") {
        for key in ["XDG_DATA_DIRS", "LD_LIBRARY_PATH"] {
            if let Some(raw) = std::env::var_os(key) {
                let paths = std::env::split_paths(&raw)
                    .filter(|p| !p.as_os_str().is_empty() && !p.starts_with(&appdir));
                if let Ok(clean) = std::env::join_paths(paths) {
                    command.env(key, clean);
                }
            }
        }
    }
    command
}

fn preferred(mime: &str) -> Option<String> {
    let output = host_command("gio").args(["mime", mime]).output().ok()?;
    let text = std::str::from_utf8(&output.stdout).ok()?;
    let (_, id) = text
        .lines()
        .next()?
        .strip_prefix("Default application for ")?
        .rsplit_once(": ")?;
    id.ends_with(".desktop").then(|| id.to_owned())
}

pub(super) fn register() -> io::Result<()> {
    let data =
        dirs::data_dir().ok_or_else(|| io::Error::other("Missing desktop data directory"))?;
    let apps = data.join("applications");
    let target = apps.join("shadowplayer.desktop");
    let icon = data.join("icons/hicolor/256x256/apps/shadowplayer.png");
    let exe = match std::env::var_os("APPIMAGE") {
        Some(path) => std::path::absolute(path)?,
        None => std::env::current_exe()?,
    };
    let entry = launcher(&exe, &icon)?;
    if target.exists() {
        let current = fs::read_to_string(&target)?;
        if !current.lines().any(|s| s == MARKER) {
            return Err(io::Error::other(
                "Preserving existing custom shadowplayer.desktop",
            ));
        }
        if current == entry && icon.is_file() && apps.join("mimeinfo.cache").is_file() {
            return Ok(());
        }
    }
    // GIO may promote a user-local handler above an implicit system
    // default. Remember the effective choice before rebuilding the cache.
    let previous: Vec<_> = ENTRY
        .lines()
        .find_map(|s| s.strip_prefix("MimeType="))
        .unwrap_or_default()
        .split_terminator(';')
        .filter_map(|mime| preferred(mime).map(|id| (mime, id)))
        .filter(|(_, id)| id != "shadowplayer.desktop")
        .collect();
    fs::create_dir_all(&apps)?;
    if let Some(parent) = icon.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&icon, include_bytes!("../assets/icon-256.png"))?;
    fs::write(target, entry)?;
    if !host_command("update-desktop-database")
        .arg(&apps)
        .status()?
        .success()
    {
        return Err(io::Error::other("Desktop MIME cache update failed"));
    }
    for (mime, id) in previous {
        if preferred(mime).as_deref() == Some("shadowplayer.desktop") {
            let result = host_command("gio").args(["mime", mime, &id]).output()?;
            if !result.status.success() {
                eprintln!("Could not preserve {id} as the default for {mime}");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_passes_separate_paths_and_escapes_the_executable() {
        let text = launcher(
            Path::new("/My Music/100% $demo.AppImage"),
            Path::new("/icons/player.png"),
        )
        .unwrap();
        assert!(text.contains("Exec=\"/My Music/100%% \\\\$demo.AppImage\" -- %F\n"));
        assert!(text.contains("audio/mpeg;"));
        assert!(text.contains("audio/vnd.wave;"));
    }
}
