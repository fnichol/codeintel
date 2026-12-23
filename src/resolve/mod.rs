//! Choosing a server binary: the override, then Mason, then `PATH`.

pub mod probe;

use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fmt::{self, Display, Formatter},
    fs,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use crate::lang::{MasonEntry, SERVERS, ServerEntry};
use probe::{Broken, Env, probe_version};

/// Everything the choice depends on, besides the project itself.
pub struct ResolveInputs {
    /// What probes run in. `PATH` is read from here.
    // shortcut: this is the caller's environment, not the project's mise environment, slice 2.1.
    pub env: Env,
    /// By variable name. See `overrides_from`.
    pub overrides: BTreeMap<&'static str, PathBuf>,
    pub mason_dir: PathBuf,
    pub probe_timeout: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The variable's name.
    Override(&'static str),
    Mason,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub binary: PathBuf,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Found {
        candidate: Candidate,
        version: String,
    },
    Missing,
    Broken {
        candidate: Candidate,
        reason: Broken,
    },
}

/// The override variables in `env` that aren't empty, for every server. Relative paths are from `cwd`.
pub fn overrides_from(env: &Env, cwd: &Path) -> BTreeMap<&'static str, PathBuf> {
    SERVERS
        .iter()
        .filter_map(|server| {
            let path = env.get(OsStr::new(server.override_var))?;
            (!path.is_empty()).then(|| (server.override_var, cwd.join(path)))
        })
        .collect()
}

/// Override, then Mason, then `PATH`. A broken override doesn't fall through.
// shortcut: a toolchain the project pins is ignored, slice 3.7.
pub fn resolve_server(server: &ServerEntry, root: &Path, inputs: &ResolveInputs) -> Resolution {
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

/// `PATH` only. For ast-grep.
pub fn resolve_on_path(name: &str, root: &Path, inputs: &ResolveInputs) -> Resolution {
    first_that_answers(on_path(name, &inputs.env), root, inputs)
}

/// `bin/` first, then the package folder, where NeoVim's config leaves rust-analyzer.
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

/// Skips empty and relative entries, which would run a program out of the project being inspected.
fn on_path(name: &str, env: &Env) -> Vec<Candidate> {
    let path = env.get(OsStr::new("PATH")).cloned().unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| Candidate {
            binary: dir.join(name),
            source: Source::Path,
        })
        .collect()
}

/// The first candidate that answers, or else the first broken one, which the order prefers.
fn first_that_answers(
    candidates: impl IntoIterator<Item = Candidate>,
    root: &Path,
    inputs: &ResolveInputs,
) -> Resolution {
    let mut first_broken = Resolution::Missing;
    for candidate in candidates {
        if !is_executable_file(&candidate.binary) {
            continue;
        }
        let resolution = probe(candidate, root, inputs);
        if matches!(resolution, Resolution::Found { .. }) {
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

fn probe(candidate: Candidate, root: &Path, inputs: &ResolveInputs) -> Resolution {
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
