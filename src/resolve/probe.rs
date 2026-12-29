//! Probing of binaries with `--version` flags.
//!
//! A probe is bounded by a timeout, and it strives to not install anything as a side effect.

use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fmt::{self, Display, Formatter},
    io::Read,
    os::{
        fd::AsFd,
        unix::process::{CommandExt, ExitStatusExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, Signal, kill_process_group};

/// A complete process environment, mapping variable names to values.
pub type Env = BTreeMap<OsString, OsString>;

const POLL_INTERVAL: Duration = Duration::from_millis(2);
const MAX_MESSAGE_CHARS: usize = 200;

/// The reason why a binary cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Broken {
    /// When the path does not name a file.
    NoSuchFile,
    /// When the process could not be started or waited on, holds the OS error message.
    CannotRun(String),
    /// When the process exited with a non-zero status.
    Exited {
        /// The exit code.
        code: i32,
        /// The line of standard error that may explain the failure, if any.
        message: Option<String>,
    },
    /// When the process was terminated by a signal.
    Killed {
        /// The signal number.
        signal: i32,
        /// The line of standard error that may explain the failure, if any.
        message: Option<String>,
    },
    /// When the process did not finish within the given time limit.
    TimedOut(Duration),
    /// When the process exited successfully but no version was found in its output.
    NoVersion,
}

impl Display for Broken {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::NoSuchFile => return f.write_str("no such file"),
            Self::CannotRun(error) => return write!(f, "can't run: {error}"),
            Self::TimedOut(timeout) => {
                return write!(f, "no answer to --version within {timeout:?}");
            }
            Self::NoVersion => return f.write_str("--version printed no version"),
            Self::Exited { code, message } => {
                write!(f, "exited {code}")?;
                message
            }
            Self::Killed { signal, message } => {
                write!(f, "killed by signal {signal}")?;
                message
            }
        };
        match message {
            Some(message) => write!(f, ": \"{message}\""),
            None => Ok(()),
        }
    }
}

/// Runs `<binary> --version` in `cwd` and returns the version it prints.
///
/// The version is the first word starting with a digit on the first non-blank line of standard
/// output, with any `-standalone` suffix removed.
///
/// The process runs with the provided `env` as its environment with some additional entries that
/// attempt to prevent tools such as Rustup and Mise from automatically installing software.
///
/// # Errors
///
/// This function returns an error if:
///
/// * the process cannot be started or waited on ([`Broken::CannotRun`])
/// * probe does not finish within given timeout ([`Broken::TimedOut`])
/// * probe is terminated by a signal ([`Broken::Killed`])
/// * probe exits with a non-zero status ([`Broken::Exited`])
/// * probe succeeds without printing a version ([`Broken::NoVersion`])
pub fn probe_version(
    binary: &Path,
    cwd: &Path,
    env: &Env,
    timeout: Duration,
) -> Result<String, Broken> {
    let mut command = Command::new(binary);
    command
        .arg("--version")
        .current_dir(cwd)
        .env_clear()
        .envs(env)
        // Force no colors for programs honoring the setting
        .env("NO_COLOR", "1")
        // Rustup ignores Mise's variable and Mise ignores Rustup's, and either can download a
        // toolchain.
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env("MISE_AUTO_INSTALL", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        // shortcut: Ctrl-C ends codeintel but not a hanging tool, which has its own group; pass the
        // signal on if that strands one.
        .process_group(0);
    // A wrapper looks up its interpreter here, and an empty PATH means the current folder too.
    match std::env::join_paths(path_dirs(env)) {
        Ok(path) if !path.is_empty() => command.env("PATH", path),
        _ => command.env_remove("PATH"),
    };
    let mut child = command
        .spawn()
        .map_err(|error| Broken::CannotRun(error.to_string()))?;

    let start = Instant::now();
    let ended = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) if start.elapsed() < timeout => thread::sleep(POLL_INTERVAL),
            Ok(None) => break Err(Broken::TimedOut(timeout)),
            Err(error) => break Err(Broken::CannotRun(error.to_string())),
        }
    };
    // Even after a normal exit, because a child it left behind would outlive us.
    let _ = kill_process_group(Pid::from_child(&child), Signal::KILL);
    let status = match ended {
        Ok(status) => status,
        Err(reason) => {
            let _ = child.kill(); // in case it left its group
            let _ = child.wait();
            return Err(reason);
        }
    };

    // shortcut: a tool that prints more than a pipe holds (64 KiB) times out; read inside the loop
    // if a real one does.
    let stdout = read_available(child.stdout.take());
    let stderr = read_available(child.stderr.take());
    match (status.code(), status.signal()) {
        (Some(0), _) => parse_version(&stdout).ok_or(Broken::NoVersion),
        (_, Some(signal)) => Err(Broken::Killed {
            signal,
            message: last_words(&stderr),
        }),
        (code, None) => Err(Broken::Exited {
            code: code.unwrap_or_default(),
            message: last_words(&stderr),
        }),
    }
}

/// The folders in `PATH`, without the empty and relative ones: those would run a program out of the
/// project being inspected.
pub(super) fn path_dirs(env: &Env) -> Vec<PathBuf> {
    let path = env.get(OsStr::new("PATH")).cloned().unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .collect()
}

/// What the pipe holds now. A child that left the group may keep it open, so never wait for its
/// end.
fn read_available(pipe: Option<impl Read + AsFd>) -> String {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe
        && rustix::io::ioctl_fionbio(&pipe, true).is_ok()
    {
        // An open pipe ends in "would block", after the bytes that arrived.
        let _ = pipe.read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The first word on the first non-blank line that starts with a digit.
fn parse_version(stdout: &str) -> Option<String> {
    let line = stdout.lines().find(|line| !line.trim().is_empty())?;
    let version = line
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))?;
    Some(
        version
            .strip_suffix("-standalone")
            .unwrap_or(version)
            .to_string(),
    )
}

/// The line that says what went wrong: the first one marked as an error, or else the last.
fn last_words(stderr: &str) -> Option<String> {
    let clean = |line: &str| {
        let line: String = line.chars().filter(|c| !c.is_control()).collect();
        Some(line.trim().to_string()).filter(|line| !line.is_empty())
    };
    let marked = stderr.lines().find_map(|line| {
        ["error:", "mise ERROR"]
            .iter()
            .find_map(|marker| line.strip_prefix(marker))
            .and_then(clean)
    });
    let words = marked.or_else(|| stderr.lines().rev().find_map(clean))?;
    Some(match words.char_indices().nth(MAX_MESSAGE_CHARS) {
        Some((end, _)) => format!("{}…", &words[..end]),
        None => words,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_read_from_the_first_line() {
        assert_eq!(
            parse_version("rust-analyzer 0.3.3154-standalone\n").as_deref(),
            Some("0.3.3154")
        );
        assert_eq!(
            parse_version("rust-analyzer 1.93.0 (254b5960 2026-01-19)\n").as_deref(),
            Some("1.93.0")
        );
        assert_eq!(
            parse_version("rust-analyzer 1.95.0-nightly (0 2026-01-19)\n").as_deref(),
            Some("1.95.0-nightly")
        );
        assert_eq!(
            parse_version("ast-grep 0.51.1\n").as_deref(),
            Some("0.51.1")
        );
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("usage: tool [options]\nversion 2\n"), None);
    }

    #[test]
    fn last_words_are_the_line_that_says_what_went_wrong() {
        // The stale shim on this machine.
        assert_eq!(
            last_words("info: falling back to \"/shims/rust-analyzer\"\nerror: infinite recursion detected\n").as_deref(),
            Some("infinite recursion detected")
        );
        // rustup puts advice after the error.
        assert_eq!(
            last_words("error: Unknown binary 'x'\nTo install, run `rustup component add x`\n")
                .as_deref(),
            Some("Unknown binary 'x'")
        );
        // So does mise.
        assert_eq!(
            last_words("mise ERROR No version is set for shim: x\nmise ERROR Version: 2026.12.15\nmise ERROR Run with --verbose\n").as_deref(),
            Some("No version is set for shim: x")
        );
        // With no marker, the last line that isn't blank.
        assert_eq!(
            last_words("starting\nConnection input stream is not set\n\n").as_deref(),
            Some("Connection input stream is not set")
        );
        assert_eq!(last_words(" \n"), None);
        assert_eq!(last_words("bell\u{7}\n").as_deref(), Some("bell"));
        assert_eq!(
            last_words(&"a".repeat(300)),
            Some(format!("{}…", "a".repeat(200)))
        );
    }

    #[test]
    fn reasons_read_as_sentences() {
        let message = Some("infinite recursion detected".to_string());
        assert_eq!(Broken::NoSuchFile.to_string(), "no such file");
        assert_eq!(
            Broken::CannotRun("Permission denied (os error 13)".into()).to_string(),
            "can't run: Permission denied (os error 13)"
        );
        assert_eq!(
            Broken::Exited {
                code: 1,
                message: message.clone()
            }
            .to_string(),
            "exited 1: \"infinite recursion detected\""
        );
        assert_eq!(
            Broken::Exited {
                code: 1,
                message: None
            }
            .to_string(),
            "exited 1"
        );
        assert_eq!(
            Broken::Killed { signal: 9, message }.to_string(),
            "killed by signal 9: \"infinite recursion detected\""
        );
        assert_eq!(
            Broken::TimedOut(Duration::from_secs(5)).to_string(),
            "no answer to --version within 5s"
        );
        assert_eq!(
            Broken::NoVersion.to_string(),
            "--version printed no version"
        );
    }
}
