//! Exercise the actual launcher and registration CLI without a desktop session.
#![cfg(target_os = "linux")]
#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn script(path: &Path, body: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn desktop_launches_preferred_copy_and_falls_back_in_order() {
    let home = std::env::temp_dir().join(format!(
        "shadowplayer-desktop-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&home).unwrap();
    let data = home.join(".local/share");
    let entry = data.join("applications/shadowplayer.desktop");
    let open = data.join("shadowplayer/desktop/open");
    let tools = home.join("tools");
    script(
        &tools.join("update-desktop-database"),
        r#": > "$1/mimeinfo.cache""#,
    );
    script(&tools.join("gio"), "exit 1");
    let register = |path: &Path, flag: &str| {
        Command::new(env!("CARGO_BIN_EXE_shadowplayer"))
            .env("HOME", &home)
            .env("XDG_DATA_HOME", &data)
            .env("APPIMAGE", path)
            .env("PATH", &tools)
            .arg(flag)
            .output()
            .unwrap()
    };
    let check = |path: &Path| {
        let result = Command::new(&open)
            .env("HOME", &home)
            .args(["--", "/song #é.mp3", "/100% $track.wav"])
            .output()
            .unwrap();
        assert!(result.status.success());
        assert_eq!(
            String::from_utf8(result.stdout).unwrap(),
            format!("{}\n--\n/song #é.mp3\n/100% $track.wav\n", path.display())
        );
    };
    let image = home.join("Music 100% $demo.AppImage");
    let deb = home.join("usr/bin/shadowplayer");
    let tar = home.join(".local/bin/shadowplayer");
    for path in [&image, &deb, &tar] {
        script(path, r#"printf '%s\n' "$0" "$@""#);
    }
    assert!(register(&image, "--register-desktop").status.success());
    let managed = fs::read_to_string(&entry).unwrap();
    assert!(managed.contains(&format!("Exec=\"{}\" -- %F", open.display())));
    assert!(register(&tar, "--install-desktop").status.success());
    check(&image);
    for path in [&deb, &tar, &image] {
        assert!(register(path, "--register-desktop").status.success());
        check(path);
        assert_eq!(fs::read_to_string(&entry).unwrap(), managed);
    }
    fs::remove_file(&image).unwrap();
    check(&tar);
    fs::remove_file(&tar).unwrap();
    assert!(Command::new(&open)
        .env("HOME", &home)
        .arg("--prune")
        .status()
        .unwrap()
        .success());
    check(&deb);
    fs::remove_file(&deb).unwrap();
    if !Path::new("/usr/bin/shadowplayer").exists()
        && !Path::new("/usr/local/bin/shadowplayer").exists()
    {
        assert!(Command::new(&open)
            .env("HOME", &home)
            .env("XDG_DATA_HOME", &data)
            .arg("--prune")
            .status()
            .unwrap()
            .success());
        assert!(!entry.exists());
    }
    fs::write(&entry, "custom").unwrap();
    assert!(!register(&image, "--register-desktop").status.success());
    assert_eq!(fs::read_to_string(&entry).unwrap(), "custom");
    fs::remove_dir_all(home).unwrap();
}
