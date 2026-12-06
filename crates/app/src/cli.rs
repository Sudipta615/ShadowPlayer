//! Command-line parsing for the options that need no window.

use std::path::PathBuf;

/// Command-line options that do not need a window.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Cli {
    /// Run the transport and control socket with no window.
    pub(super) headless: bool,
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

impl Cli {
    pub(super) fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, CliError> {
        let mut cli = Self::default();
        let mut args = args.into_iter().peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--headless" => cli.headless = true,
                "--play" => {
                    let path = args
                        .next()
                        .ok_or_else(|| CliError::Invalid("--play needs a file path".to_string()))?;
                    cli.play.push(PathBuf::from(path));
                }
                "--help" | "-h" => {
                    return Err(CliError::Help(
                        "Usage: shadowplayer [--headless] [--play PATH]…\n\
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
                    cli.play.push(PathBuf::from(path));
                }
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

    #[test]
    fn the_cli_refuses_unknown_arguments() {
        assert!(Cli::parse(["--windowed"].into_iter().map(String::from)).is_err());
    }
}
