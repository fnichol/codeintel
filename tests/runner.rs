//! The one integration-test binary, so the tests link once. Declare each `tests/*.rs` file here.

use std::{fs, path::Path};

mod common;
mod test_doctor_command;
mod test_global_args;
mod test_probe;
mod test_resolve;

#[test]
fn every_test_file_is_declared() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let runner = fs::read_to_string(dir.join("runner.rs")).unwrap();
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let stem = path.file_stem().unwrap().to_str().unwrap();
        if path.extension().is_some_and(|e| e == "rs") && stem != "runner" {
            assert!(
                runner.lines().any(|line| line == format!("mod {stem};")),
                "tests/{stem}.rs isn't declared in tests/runner.rs, so it never runs"
            );
        }
    }
}
