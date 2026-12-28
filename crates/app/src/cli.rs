//! Command-line parsing for desktop file launches and headless mode.

use std::path::PathBuf;

/// Startup options shared by the desktop and headless player.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Cli {
    /// Run the transport and control socket with no window.
    pub(super) headless: bool,
    #[cfg(target_os = "linux")]
    pub(super) registration: Option<crate::desktop_entry::Registration>,
    /// Files to open, in order. The first starts playing; the rest are queued.
    pub(super) play: Vec<PathBuf>,
}

/// Why parsing the command line did not produce a runnable configuration.
#[derive(Debug)]
pub(super) enum CliError {
    /// `--help` was asked for; this is not an error in the invocation.
    Help(String),
    /// The arguments were not understood.
    Invalid(String),
}

fn local_file(arg: &str) -> Result<PathBuf, CliError> {
    if arg.starts_with("file:") {
        let uri = url::Url::parse(arg).map_err(|_| CliError::Invalid("Invalid file URI".into()))?;
        if uri.host_str().is_none() || uri.host_str() == Some("localhost") {
            return uri
                .to_file_path()
                .map_err(|_| CliError::Invalid("Invalid file URI".into()));
        }
    } else if !arg.contains("://") && !arg.is_empty() {
        return Ok(PathBuf::from(arg));
    }
    Err(CliError::Invalid("Expected a local music file".into()))
}

impl Cli {
    pub(super) fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, CliError> {
        let mut cli = Self::default();
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                #[cfg(target_os = "linux")]
                "--install-desktop" => {
                    cli.registration = Some(crate::desktop_entry::Registration::Install)
                }
                #[cfg(target_os = "linux")]
                "--register-desktop" => {
                    cli.registration = Some(crate::desktop_entry::Registration::Select)
                }
                "--" => {
                    for path in args {
                        cli.play.push(local_file(&path)?);
                    }
                    break;
                }
                "--headless" => cli.headless = true,
                "--play" => {
                    let path = args
                        .next()
                        .ok_or_else(|| CliError::Invalid("--play needs a file path".to_string()))?;
                    cli.play.push(local_file(&path)?);
                }
                "--help" | "-h" => {
                    return Err(CliError::Help(
                        "Usage: shadowplayer [--headless] [--play PATH]… [--] [FILE]…\n\
                         \n\
                         --headless   run the audio engine and loopback control socket without a window\n\
                         --play PATH  open PATH; repeat to queue more files\n"
                            .to_string(),
                    ));
                }
                other if other.starts_with("--play=") => {
                    let path = &other["--play=".len()..];
                    if path.is_empty() {
                        return Err(CliError::Invalid("--play needs a file path".to_string()));
                    }
                    cli.play.push(local_file(path)?);
                }
                path if !path.starts_with('-') => cli.play.push(local_file(path)?),
                other => {
                    return Err(CliError::Invalid(format!("unknown argument: {other}")));
                }
            }
        }
        Ok(cli)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cli_understands_headless_and_repeated_play() {
        let cli = Cli::parse(
            [
                "--headless",
                "--play",
                "/music/a.flac",
                "--play=/music/b.flac",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        assert!(cli.headless);
        assert_eq!(
            cli.play,
            vec![
                PathBuf::from("/music/a.flac"),
                PathBuf::from("/music/b.flac")
            ]
        );
    }

    #[test]
    fn the_cli_refuses_a_play_without_a_path() {
        assert!(Cli::parse(["--play"].into_iter().map(String::from)).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn desktop_paths_and_local_uris_keep_their_order() {
        let cli = Cli::parse(
            [
                "a song.flac",
                "--",
                "-b.mp3",
                "file:///music/%C3%A9%20%23.wav",
            ]
            .into_iter()
            .map(String::from),
        )
        .unwrap();
        assert_eq!(
            cli.play,
            vec![
                PathBuf::from("a song.flac"),
                PathBuf::from("-b.mp3"),
                PathBuf::from("/music/é #.wav")
            ]
        );
        assert!(Cli::parse(["https://example.org/file.mp3".into()].into_iter()).is_err());
        assert!(Cli::parse(["file://remote/music.mp3".into()].into_iter()).is_err());
    }

    #[test]
    fn the_cli_refuses_unknown_arguments() {
        assert!(Cli::parse(["--windowed"].into_iter().map(String::from)).is_err());
    }
}
