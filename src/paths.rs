//! Where things live, worked out from base folders passed in.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// Determines the path to Mason's directory.
pub fn mason_dir(
    nvim_appname_var: Option<&OsStr>,
    mason_var: Option<&OsStr>,
    data_dir: &Path,
    cwd: &Path,
) -> PathBuf {
    match mason_var {
        Some(dir) if !dir.is_empty() => cwd.join(dir),
        _ => data_dir
            .join(
                nvim_appname_var
                    .filter(|name| !name.is_empty())
                    .unwrap_or(OsStr::new("nvim")),
            )
            .join("mason"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mason_follows_its_variable_then_the_data_folder() {
        let dir = |var: Option<&str>| {
            mason_dir(
                None,
                var.map(OsStr::new),
                Path::new("/home/me/.local/share"),
                Path::new("/cwd"),
            )
        };
        assert_eq!(dir(None), Path::new("/home/me/.local/share/nvim/mason"));
        assert_eq!(dir(Some("")), Path::new("/home/me/.local/share/nvim/mason"));
        assert_eq!(dir(Some("/opt/mason")), Path::new("/opt/mason"));
        assert_eq!(dir(Some("mason")), Path::new("/cwd/mason"));
    }

    #[test]
    fn custom_nvim_name_is_used() {
        let dir = mason_dir(
            Some(OsStr::new("nvim-coolpants")),
            None,
            Path::new("/home/me/.local/share"),
            Path::new("/cwd"),
        );

        assert_eq!(dir, Path::new("/home/me/.local/share/nvim-coolpants/mason"));
    }

    #[test]
    fn custom_nvim_name_is_skipped_if_set_but_empty() {
        let dir = mason_dir(
            Some(OsStr::new("")),
            None,
            Path::new("/home/me/.local/share"),
            Path::new("/cwd"),
        );

        assert_eq!(dir, Path::new("/home/me/.local/share/nvim/mason"));
    }
}
