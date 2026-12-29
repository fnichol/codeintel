//! Resolution of language server binaries.
//!
//! A server binary is chosen from up to three places, in order of preference:
//! - an override variable
//! - a [Mason] installation
//! - from the environment's `PATH`
//!
//! [Mason]: https://github.com/mason-org/mason.nvim

pub mod probe;

use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsStr,
    fmt::{self, Display, Formatter},
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::lang::{MasonEntry, SERVERS, ServerEntry};
use probe::{Broken, Env, path_dirs, probe_version};

/// The inputs to binary resolution, other than the project itself.
pub struct ResolvedInputs {
    /// The environment that probes run in.
    ///
    // shortcut: this is the caller's environment, not the project's mise environment, slice 2.1.
    pub env: Env,
    /// Binary paths chosen by the user and keyed by the name of the override variable.
    ///
    /// See [`overrides_from`].
    pub overrides: BTreeMap<&'static str, PathBuf>,
    /// The Mason installation directory, which holds the `bin/` and `packages/` directories.
    pub mason_dir: PathBuf,
    /// The time each probe is given to finish.
    ///
    /// Note that the limit applies to each candidate separately, not to resolution as a whole.
    pub probe_timeout: Duration,
}

/// The place where a [`Candidate`] binary was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// An override variable, holding the name of that variable.
    Override(&'static str),
    /// A Mason installation.
    Mason,
    /// A directory in `PATH`.
    Path,
}

impl Display for Source {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Override(var) => var,
            Self::Mason => "Mason",
            Self::Path => "PATH",
        })
    }
}

/// A binary that a resolution considered and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    /// The path to the binary.
    pub binary: PathBuf,
    /// The place where the binary was found.
    pub source: Source,
}

/// The outcome of resolving a binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// A candidate answered the probe.
    Found {
        /// The binary that answered.
        candidate: Candidate,
        /// The version it printed.
        version: String,
    },
    /// There was no candidate to probe.
    Missing,
    /// A candidate exists, but it cannot be used.
    Broken {
        /// The binary that cannot be used.
        candidate: Candidate,
        /// Why it cannot be used.
        reason: Broken,
    },
}

/// Returns the override variables set in `env` for every registered server.
///
/// Relative paths are resolved using the current working directory and variables with empty values
/// are treated as unset.
///
/// Note that this function does *not* check that the path exists.
pub fn overrides_from(env: &Env, cwd: &Path) -> BTreeMap<&'static str, PathBuf> {
    SERVERS
        .iter()
        .filter_map(|server| {
            let path = env.get(OsStr::new(server.override_var))?;
            (!path.is_empty()).then(|| (server.override_var, cwd.join(path)))
        })
        .collect()
}

/// Resolves the binary for the given server by probing candidates from within the given root.
///
/// The candidates are, in order:
///
/// 1. the server's file in Mason's `bin/` directory
/// 2. the matching files in its Mason package directory, sorted by path
/// 3. the server's name in each absolute directory of `PATH`
///
/// Candidates that are not executable are skipped, as are those that lead to a file already probed.
/// The first candidate that answers the probe is returned as [`Resolution::Found`]. If none
/// answers, the first one that failed is returned as [`Resolution::Broken`], and if there was
/// nothing to probe, the result is [`Resolution::Missing`].
///
/// Note that if an override is set for the server then it is the only candidate that will be
/// checked. That is, a broken override will not fall back to another binary.
///
// shortcut: a toolchain the project pins is ignored, slice 3.7.
pub fn resolve_server(server: &ServerEntry, root: &Path, inputs: &ResolvedInputs) -> Resolution {
    if let Some(binary) = inputs.overrides.get(server.override_var) {
        let candidate = Candidate {
            binary: binary.clone(),
            source: Source::Override(server.override_var),
        };

        if !binary.is_file() {
            return Resolution::Broken {
                candidate,
                reason: Broken::NoSuchFile,
            };
        }

        return probe(candidate, root, inputs);
    }

    let mason = in_mason(&server.mason, &inputs.mason_dir)
        .into_iter()
        .map(|binary| Candidate {
            binary,
            source: Source::Mason,
        });

    first_that_answers(
        mason.chain(on_path(server.path_name, &inputs.env)),
        root,
        inputs,
    )
}

/// Resolves the binary called `name` using only `PATH`, probing from within the given root.
///
/// Candidates are chosen as described in [`resolve_server`].
pub fn resolve_on_path(name: &str, root: &Path, inputs: &ResolvedInputs) -> Resolution {
    first_that_answers(on_path(name, &inputs.env), root, inputs)
}

fn in_mason(entry: &MasonEntry, mason_dir: &Path) -> Vec<PathBuf> {
    let package_dir = mason_dir.join("packages").join(entry.package);

    let mut packaged: Vec<PathBuf> = fs::read_dir(package_dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|file| {
            file.file_name()
                .as_encoded_bytes()
                .starts_with(entry.binary_prefix.as_bytes())
        })
        .map(|file| file.path())
        .collect();
    packaged.sort();
    packaged.insert(0, mason_dir.join("bin").join(entry.bin));

    packaged
}

fn on_path(name: &str, env: &Env) -> Vec<Candidate> {
    path_dirs(env)
        .into_iter()
        .map(|dir| Candidate {
            binary: dir.join(name),
            source: Source::Path,
        })
        .collect()
}

fn first_that_answers(
    candidates: impl IntoIterator<Item = Candidate>,
    root: &Path,
    inputs: &ResolvedInputs,
) -> Resolution {
    let mut first_broken = Resolution::Missing;
    let mut probed = BTreeSet::new();

    for candidate in candidates {
        // Mason's `bin/` links into `packages/`, and `PATH` can repeat a directory
        if !is_executable_file(&candidate.binary)
            || !probed.insert(candidate.binary.canonicalize().ok())
        {
            continue;
        }

        let resolution = probe(candidate, root, inputs);
        if matches!(resolution, Resolution::Found { .. }) {
            // Early return on first found
            return resolution;
        }

        if first_broken == Resolution::Missing {
            first_broken = resolution;
        }
    }

    first_broken
}

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn probe(candidate: Candidate, root: &Path, inputs: &ResolvedInputs) -> Resolution {
    match probe_version(&candidate.binary, root, &inputs.env, inputs.probe_timeout) {
        Ok(version) => Resolution::Found { candidate, version },
        Err(reason) => Resolution::Broken { candidate, reason },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_are_paths_from_the_callers_folder() {
        let read = |value: &str| {
            let env = Env::from([("CODEINTEL_RUST_ANALYZER".into(), value.into())]);
            overrides_from(&env, Path::new("/cwd")).remove("CODEINTEL_RUST_ANALYZER")
        };
        assert_eq!(read("/opt/ra"), Some("/opt/ra".into()));
        assert_eq!(read("target/ra"), Some("/cwd/target/ra".into()));
        assert_eq!(read(""), None, "an empty override counts as unset");
        assert!(overrides_from(&Env::new(), Path::new("/cwd")).is_empty());
    }
}
