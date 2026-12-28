//! User-local Linux integration. Preserve existing file associations.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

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

const DISPATCHER: &str = include_str!("../assets/open-with.sh");

fn write_changed(path: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
        && fs::read(path).is_ok_and(|old| old == bytes)
    {
        if fs::metadata(path)?.permissions().mode() & 0o777 != mode {
            fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
        }
        return Ok(());
    }
    // Registration is serialized. Readers see either complete version.
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(mode)
        .open(&tmp)?;
    let result = file.write_all(bytes).and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

// Recover the previous AppImage location when upgrading a v0.53.0 launcher.
// Only accept the exact Exec format written by the previous release.
fn previous_image(entry: &str) -> Option<PathBuf> {
    let raw = entry
        .lines()
        .find_map(|l| l.strip_prefix("Exec=\""))?
        .strip_suffix("\" -- %F")?;
    let mut path = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '%' if chars.next()? == '%' => path.push('%'),
            '\\' if chars.next()? == '\\' => match chars.next()? {
                '\\' if chars.next()? == '\\' => path.push('\\'),
                c @ ('"' | '$' | '\x60') => path.push(c),
                _ => return None,
            },
            '"' | '%' | '\\' => return None,
            _ => path.push(c),
        }
    }
    let path = PathBuf::from(path);
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("AppImage"))
        .then_some(path)
}

fn candidates(exe: &Path, old: &str, legacy: Option<PathBuf>, install: bool) -> io::Result<String> {
    use std::os::unix::fs::PermissionsExt;
    let current = exe
        .to_str()
        .filter(|s| exe.is_absolute() && !s.contains(['\r', '\n']))
        .ok_or_else(|| io::Error::other("Invalid player path"))?;
    let mut paths = Vec::new();
    if !install {
        paths.push(current);
    }
    for path in old.lines().chain(legacy.as_deref().and_then(Path::to_str)) {
        let file = Path::new(path);
        if file.is_absolute()
            && !paths.contains(&path)
            && file
                .metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        {
            paths.push(path);
        }
    }
    if !paths.contains(&current) {
        paths.push(current);
    }
    Ok(paths.join("\n") + "\n")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Registration {
    Launch,
    Select,
    Install,
}

fn packaged_player(path: &Path, data: &Path) -> bool {
    if !path.ends_with("bin/shadowplayer") {
        return false;
    }
    // Both the Debian package and the extracted portable archive have
    // a sibling share directory. A per-user install may use a custom prefix.
    path.parent().and_then(Path::parent).is_some_and(|prefix| {
        prefix
            .join("share/applications/shadowplayer.desktop")
            .is_file()
            || dirs::home_dir().is_some_and(|home| prefix == home.join(".local"))
            || fs::read_to_string(data.join("shadowplayer/desktop/players"))
                .is_ok_and(|paths| paths.lines().any(|s| Path::new(s) == path))
    })
}

pub(super) fn register(mode: Registration) -> io::Result<()> {
    let data =
        dirs::data_dir().ok_or_else(|| io::Error::other("Missing desktop data directory"))?;
    let exe = match std::env::var_os("APPIMAGE") {
        Some(path) => std::path::absolute(path)?,
        None => {
            let path = std::env::current_exe()?;
            // Development builds and test harnesses must not claim the user's launcher.
            if mode == Registration::Launch && !packaged_player(&path, &data) {
                return Ok(());
            }
            path
        }
    };
    register_at(&data, &exe, mode == Registration::Install)
}

fn register_at(data: &Path, exe: &Path, install: bool) -> io::Result<()> {
    let apps = data.join("applications");
    let target = apps.join("shadowplayer.desktop");
    let dir = data.join("shadowplayer/desktop");
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(dir.join("registration.lock"))?;
    lock.lock()?;
    let icon = dir.join("shadowplayer.png");
    let dispatch = dir.join("open");
    let entry = launcher(&dispatch, &icon)? + "X-ShadowPlayer-Dispatcher=1\n";
    let current = match fs::read_to_string(&target) {
        Ok(text) if text == ENTRY || text.lines().any(|s| s == MARKER) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
        _ => {
            return Err(io::Error::other(
                "Preserving existing custom shadowplayer.desktop",
            ))
        }
    };
    let list = dir.join("players");
    let old = match fs::read_to_string(&list) {
        Ok(s) => s,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e),
    };
    let paths = candidates(exe, &old, previous_image(&current), install)?;
    write_changed(&list, paths.as_bytes(), 0o600)?;
    write_changed(&dispatch, DISPATCHER.as_bytes(), 0o755)?;
    write_changed(&icon, include_bytes!("../assets/icon-256.png"), 0o644)?;
    if current == entry && apps.join("mimeinfo.cache").is_file() {
        return Ok(());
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
    write_changed(&target, entry.as_bytes(), 0o644)?;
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
        assert_eq!(
            previous_image(&text),
            Some(PathBuf::from("/My Music/100% $demo.AppImage"))
        );
        assert!(text.contains("audio/mpeg;"));
        assert!(text.contains("audio/vnd.wave;"));
    }
}
