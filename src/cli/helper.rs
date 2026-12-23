//! What every command needs, worked out from the process's inputs.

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
    resolve::{ResolveInputs, overrides_from},
};

/// The looping shim takes 0.25 s to give up. The rest is room for a cold disk.
pub const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

pub struct CommandHelper {
    directory: PathBuf,
    root: OnceCell<PathBuf>,
    resolve_inputs: ResolveInputs,
}

impl CommandHelper {
    /// `directory` is `-C`. If it isn't a folder, that's a `User` error.
    pub fn new(inputs: ProcessInputs, directory: Option<&Path>) -> Result<Self, CommandError> {
        let ProcessInputs { env, cwd, data_dir } = inputs;
        let directory = directory.map_or_else(|| cwd.clone(), |dir| cwd.join(dir));
        if !directory.is_dir() {
            let message = format!("not a folder: {}", directory.display());
            return Err(CommandError::user(message)
                .hinted("`-C` takes the folder of the project to work in"));
        }
        // `-C` doesn't change how these are read: a relative path is from the caller's folder.
        let overrides = overrides_from(&env, &cwd);
        let mason_var = env.get(OsStr::new("MASON")).map(OsString::as_os_str);
        let mason_dir = mason_dir(mason_var, &data_dir, &cwd);
        Ok(Self {
            directory,
            root: OnceCell::new(),
            resolve_inputs: ResolveInputs {
                env,
                overrides,
                mason_dir,
                probe_timeout: PROBE_TIMEOUT,
            },
        })
    }

    /// Found on first use, then remembered.
    pub fn project_root(&self) -> Result<&Path, CommandError> {
        if let Some(root) = self.root.get() {
            return Ok(root);
        }
        let root = find_root(&self.directory).map_err(|error| {
            CommandError::internal(format!("can't read {}: {error}", self.directory.display()))
        })?;
        Ok(self.root.get_or_init(|| root))
    }

    pub fn resolve_inputs(&self) -> &ResolveInputs {
        &self.resolve_inputs
    }
}
