//! The hermetic test environment and the builders of fake trees.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::process::{Pid, test_kill_process};

pub const MASON: &str = "home/.local/share/nvim/mason";
pub const MASON_BIN: &str = "home/.local/share/nvim/mason/bin/rust-analyzer";
pub const MASON_PACKAGE: &str =
    "home/.local/share/nvim/mason/packages/rust-analyzer/rust-analyzer-x86_64-unknown-linux-gnu";

pub struct TestEnvironment {
    _guard: tempfile::TempDir,
    root: PathBuf,
}

impl TestEnvironment {
    /// A canonical temp folder holding empty home/, bin/, run/, and work/.
    pub fn new() -> Self {
        let guard = tempfile::tempdir().unwrap();
        let root = guard.path().canonicalize().unwrap();
        for dir in ["home", "bin", "run", "work"] {
            fs::create_dir(root.join(dir)).unwrap();
        }
        Self {
            _guard: guard,
            root,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The fake `PATH`.
    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }

    /// The project under test.
    pub fn work(&self) -> PathBuf {
        self.root.join("work")
    }

    /// `path` is relative to `root()`. Creates parent folders. Returns the full path.
    pub fn write_file(&self, path: &str, contents: &str) -> PathBuf {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        path
    }

    /// The same, and executable.
    ///
    /// A child writes the file. If this process opened it, another test's fork could briefly hold
    /// a copy of the open file, and running the script would fail with "Text file busy".
    pub fn write_script(&self, path: &str, script: &str) -> PathBuf {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut child = Command::new("/bin/sh")
            .args(["-c", r#"cat > "$1" && chmod 755 "$1""#, "sh"])
            .arg(&path)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(script.as_bytes())
            .unwrap();
        assert!(
            child.wait().unwrap().success(),
            "couldn't write {}",
            path.display()
        );
        path
    }

    /// The real binary, run in `work/` with nothing inherited from the caller's environment.
    pub fn codeintel(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_codeintel"));
        command
            .current_dir(self.work())
            .env_clear()
            .env("HOME", self.root.join("home"))
            .env("PATH", self.bin())
            .env("XDG_RUNTIME_DIR", self.root.join("run"));
        command
    }

    /// Runs it, and replaces `root()` with `$TEST_ENV` in what it printed.
    ///
    /// Returns stdout, then stderr under a heading if there is any, then the exit status.
    pub fn run(&self, command: &mut Command) -> String {
        let output = command.output().unwrap();
        let mut text = String::from_utf8(output.stdout).unwrap();
        if !output.stderr.is_empty() {
            text += "------- stderr -------\n";
            text += &String::from_utf8(output.stderr).unwrap();
        }
        text += &format!("[exit status: {}]\n", output.status.code().unwrap());
        text.replace(self.root.to_str().unwrap(), "$TEST_ENV")
    }

    /// Every path under `root()`, sorted.
    pub fn tree(&self) -> Vec<PathBuf> {
        let mut paths = vec![self.root.clone()];
        let mut next = 0;
        while next < paths.len() {
            if paths[next].is_dir() {
                let entries = fs::read_dir(&paths[next]).unwrap();
                paths.extend(entries.map(|entry| entry.unwrap().path()));
            }
            next += 1;
        }
        paths.sort();
        paths
    }
}

/// Fails unless the process whose id is in `pid_file` ends within 2 seconds.
#[track_caller]
pub fn assert_process_ends(pid_file: &Path) {
    let pid = fs::read_to_string(pid_file).unwrap();
    let pid = Pid::from_raw(pid.trim().parse().unwrap()).unwrap();
    let start = Instant::now();
    while test_kill_process(pid).is_ok() {
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "process {pid:?} is still running"
        );
        thread::sleep(Duration::from_millis(5));
    }
}

/// A script that prints `line` and exits 0.
pub fn prints(line: &str) -> String {
    format!("#!/bin/sh\necho '{line}'\n")
}

/// Calls itself, as the stale mise shim does by way of rustup, which gives up after 20 rounds.
/// Bounded, so a bug in the probe can't leave it running.
pub const LOOPS: &str = r#"#!/bin/sh
depth="${FAKE_DEPTH:-0}"
if [ "$depth" -ge 20 ]; then
  echo "error: infinite recursion detected" >&2
  exit 1
fi
echo "info: falling back to \"$0\"" >&2
FAKE_DEPTH=$((depth + 1)) exec "$0" "$@"
"#;

pub const HANGS: &str = "#!/bin/sh\nexec /bin/sleep 30\n";
