//! The project root, and the languages found there.

use std::{
    io,
    path::{Path, PathBuf},
};

use crate::lang::{LANGUAGES, LanguageEntry, servers_for};

/// The Git top level above `start`, or `start` itself outside Git. Always canonical.
pub fn find_root(start: &Path) -> io::Result<PathBuf> {
    let start = start.canonicalize()?;
    let top = start.ancestors().find(|dir| is_git_top_level(dir));
    Ok(top.unwrap_or(&start).to_path_buf())
}

/// Determines whether the given path is at the top level of a Git repository.
///
/// # Implementation
///
/// Note that when working with Git worktrees and submodules, `.git` may be a file, whereas with a
/// regular Git clone `.git` is a directory containing a file called `HEAD`.
fn is_git_top_level(dir: &Path) -> bool {
    let git = dir.join(".git");

    git.is_file() || git.join("HEAD").is_file()
}

/// Returns a list of [`LanguageEntry`] refs with a server whose root marker is a file directly in
/// `root`, in table order.
pub fn languages_at(root: &Path) -> Vec<&'static LanguageEntry> {
    let has_marker = |language: &LanguageEntry| {
        servers_for(language)
            .flat_map(|server| server.root_markers)
            .any(|marker| root.join(marker).is_file())
    };

    LANGUAGES
        .iter()
        .copied()
        .filter(|language| has_marker(language))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Canonical, because macOS's temp folder sits behind a symlink.
    fn temp() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().canonicalize().unwrap();
        (dir, path)
    }

    fn git_init(dir: &Path) {
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::write(dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    }

    #[test]
    fn root_is_the_git_top_level() {
        let (_guard, top) = temp();
        git_init(&top);
        fs::create_dir_all(top.join("a/b")).unwrap();
        assert_eq!(find_root(&top.join("a/b")).unwrap(), top);
    }

    #[test]
    fn a_worktree_is_its_own_root() {
        let (_guard, top) = temp();
        git_init(&top);
        let worktree = top.join("worktree");
        fs::create_dir_all(worktree.join("src")).unwrap();
        fs::write(
            worktree.join(".git"),
            "gitdir: ../.git/worktrees/worktree\n",
        )
        .unwrap();
        assert_eq!(find_root(&worktree.join("src")).unwrap(), worktree);
    }

    #[test]
    fn outside_git_the_folder_is_its_own_root() {
        let (_guard, top) = temp();
        fs::create_dir_all(top.join("a/b")).unwrap();
        assert_eq!(find_root(&top.join("a/b")).unwrap(), top.join("a/b"));
    }

    #[test]
    fn an_empty_git_folder_is_not_a_repository() {
        let (_guard, top) = temp();
        fs::create_dir_all(top.join(".git")).unwrap();
        fs::create_dir_all(top.join("a")).unwrap();
        assert_eq!(find_root(&top.join("a")).unwrap(), top.join("a"));
    }

    #[test]
    fn the_root_is_canonical() {
        let (_guard, top) = temp();
        fs::create_dir(top.join("real")).unwrap();
        std::os::unix::fs::symlink(top.join("real"), top.join("link")).unwrap();
        assert_eq!(find_root(&top.join("link")).unwrap(), top.join("real"));
    }

    #[test]
    fn languages_come_from_markers_at_the_root() {
        let names = |root: &Path| {
            languages_at(root)
                .iter()
                .map(|l| l.name)
                .collect::<Vec<_>>()
        };
        let (_guard, top) = temp();
        assert!(names(&top).is_empty());

        fs::create_dir(top.join("nested")).unwrap();
        fs::write(top.join("nested/Cargo.toml"), "").unwrap();
        assert!(names(&top).is_empty(), "a nested marker doesn't count");
        assert_eq!(names(&top.join("nested")), ["rust"]);

        fs::create_dir(top.join("Cargo.toml")).unwrap();
        assert!(names(&top).is_empty(), "a folder isn't a marker");
    }
}
