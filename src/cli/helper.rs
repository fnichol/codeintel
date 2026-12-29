//! Helper for CLI commands.

use std::{
    cell::OnceCell,
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    time::Duration,
};

use super::{ProcessInputs, error::CommandError};
use crate::{
    paths::mason_dir,
    project::find_root,
    resolve::{ResolvedInputs, overrides_from},
};

const ENV_VAR_MASON: &str = "MASON";
const ENV_VAR_NVIM_APPNAME: &str = "NVIM_APPNAME";

/// Server probe timeout.
///
/// Note that the looping shim takes 0.25 s to give up. The rest is room for a cold disk.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// A helper with resolved process inputs and context.
pub struct CommandHelper {
    directory: PathBuf,
    root: OnceCell<PathBuf>,
    resolved_inputs: ResolvedInputs,
}

impl CommandHelper {
    /// Creates a helper with resolved process inputs and context.
    pub fn create(inputs: ProcessInputs, directory: Option<&Path>) -> Result<Self, CommandError> {
        let ProcessInputs { env, cwd, data_dir } = inputs;

        let directory = directory.map_or_else(|| cwd.clone(), |dir| cwd.join(dir));
        // If the provided context directory isn't a directory, then return a user error
        if !directory.is_dir() {
            return Err(
                CommandError::user(format!("not a directory: {}", directory.display()))
                    .hinted("`-C` takes the directory of the project to work in"),
            );
        }

        let overrides = overrides_from(&env, &cwd);
        let mason_var = env.get(OsStr::new(ENV_VAR_MASON)).map(OsString::as_os_str);
        let nvim_appname_var = env
            .get(OsStr::new(ENV_VAR_NVIM_APPNAME))
            .map(OsString::as_os_str);
        let mason_dir = mason_dir(nvim_appname_var, mason_var, &data_dir, &cwd);

        Ok(Self {
            directory,
            root: OnceCell::new(),
            resolved_inputs: ResolvedInputs {
                env,
                overrides,
                mason_dir,
                probe_timeout: PROBE_TIMEOUT,
            },
        })
    }

    /// Finds, caches, and returns the project root path.
    pub fn project_root(&self) -> Result<&Path, CommandError> {
        if let Some(root) = self.root.get() {
            return Ok(root);
        }

        let root = find_root(&self.directory).map_err(|error| {
            CommandError::internal(format!("can't read {}: {error}", self.directory.display()))
        })?;

        Ok(self.root.get_or_init(|| root))
    }

    /// Gets the resolved process inputs.
    pub fn resolved_inputs(&self) -> &ResolvedInputs {
        &self.resolved_inputs
    }
}
