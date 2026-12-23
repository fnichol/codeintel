//! Where things live, worked out from base folders passed in.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// `$MASON` if set and not empty, taken from `cwd` if relative; otherwise `<data_dir>/nvim/mason`.
pub fn mason_dir(mason_var: Option<&OsStr>, data_dir: &Path, cwd: &Path) -> PathBuf {
    match mason_var {
        Some(dir) if !dir.is_empty() => cwd.join(dir),
        _ => data_dir.join("nvim/mason"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mason_follows_its_variable_then_the_data_folder() {
        let dir = |var: Option<&str>| {
            mason_dir(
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
}
