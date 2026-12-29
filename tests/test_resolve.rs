use std::{collections::BTreeMap, fs, os::unix::fs::symlink, time::Duration};

use codeintel::{
    lang::rust::RUST_ANALYZER,
    resolve::{
        Resolution, ResolvedInputs, Source,
        probe::{Broken, Env},
        resolve_server,
    },
};

use crate::common::{LOOPS, MASON, MASON_BIN, MASON_PACKAGE, TestEnvironment, prints};

const VAR: &str = "CODEINTEL_RUST_ANALYZER";

fn inputs(t: &TestEnvironment) -> ResolvedInputs {
    ResolvedInputs {
        env: Env::from([("PATH".into(), t.bin().into())]),
        overrides: BTreeMap::new(),
        mason_dir: t.root().join(MASON),
        probe_timeout: Duration::from_secs(10),
    }
}

fn resolve(t: &TestEnvironment, inputs: &ResolvedInputs) -> Resolution {
    resolve_server(&RUST_ANALYZER, &t.work(), inputs)
}

#[track_caller]
fn assert_found(resolution: Resolution, source: &str, version: &str) {
    match resolution {
        Resolution::Found {
            candidate,
            version: found,
        } => {
            assert_eq!(
                (candidate.source.to_string().as_str(), found.as_str()),
                (source, version)
            );
        }
        other => panic!("expected {source} {version}, got {other:?}"),
    }
}

#[test]
fn override_then_mason_bin_then_mason_package_then_path() {
    let t = TestEnvironment::new();
    let chosen = t.write_script("elsewhere/rust-analyzer", &prints("rust-analyzer 1.0.0"));
    let bin = t.write_script(MASON_BIN, &prints("rust-analyzer 2.0.0"));
    let package = t.write_script(MASON_PACKAGE, &prints("rust-analyzer 3.0.0"));
    let on_path = t.write_script("bin/rust-analyzer", &prints("rust-analyzer 4.0.0"));

    let mut inputs = inputs(&t);
    inputs.overrides.insert(VAR, chosen);
    assert_found(resolve(&t, &inputs), VAR, "1.0.0");
    inputs.overrides.clear();
    assert_found(resolve(&t, &inputs), "Mason", "2.0.0");
    fs::remove_file(bin).unwrap();
    assert_found(resolve(&t, &inputs), "Mason", "3.0.0");
    fs::remove_file(package).unwrap();
    assert_found(resolve(&t, &inputs), "PATH", "4.0.0");
    fs::remove_file(on_path).unwrap();
    assert_eq!(resolve(&t, &inputs), Resolution::Missing);
}

#[test]
fn a_broken_override_does_not_fall_through() {
    let t = TestEnvironment::new();
    t.write_script(MASON_BIN, &prints("rust-analyzer 2.0.0"));
    let mut inputs = inputs(&t);

    inputs
        .overrides
        .insert(VAR, t.write_script("bin/rust-analyzer", LOOPS));
    let Resolution::Broken { candidate, reason } = resolve(&t, &inputs) else {
        panic!("not broken")
    };
    assert_eq!(candidate.source, Source::Override(VAR));
    assert_eq!(
        reason.to_string(),
        "exited 1: \"infinite recursion detected\""
    );

    for not_a_file in [t.root().join("nope"), t.work()] {
        inputs.overrides.insert(VAR, not_a_file);
        assert!(matches!(
            resolve(&t, &inputs),
            Resolution::Broken {
                reason: Broken::NoSuchFile,
                ..
            }
        ));
    }
}

#[test]
fn a_broken_candidate_is_skipped_when_a_later_one_works() {
    let t = TestEnvironment::new();
    t.write_script(MASON_BIN, LOOPS);
    t.write_script("bin/rust-analyzer", LOOPS);
    t.write_script("bin2/rust-analyzer", &prints("rust-analyzer 4.0.0"));
    let mut inputs = inputs(&t);
    let path = std::env::join_paths([t.bin(), t.root().join("bin2")]).unwrap();
    inputs.env.insert("PATH".into(), path);
    assert_found(resolve(&t, &inputs), "PATH", "4.0.0");
}

#[test]
fn when_nothing_works_the_preferred_candidate_is_reported() {
    let t = TestEnvironment::new();
    let bin = t.write_script(MASON_BIN, "#!/bin/sh\nexit 7\n");
    t.write_script("bin/rust-analyzer", LOOPS);
    let Resolution::Broken { candidate, reason } = resolve(&t, &inputs(&t)) else {
        panic!("not broken")
    };
    assert_eq!((candidate.binary, candidate.source), (bin, Source::Mason));
    assert_eq!(
        reason,
        Broken::Exited {
            code: 7,
            message: None
        }
    );
}

#[test]
fn a_half_installed_mason_package_counts_as_absent() {
    let t = TestEnvironment::new();
    t.write_file(
        &format!("{MASON}/packages/rust-analyzer/mason-receipt.json"),
        "{}",
    );
    t.write_file(&format!("{MASON_PACKAGE}.gz"), "not executable");
    assert_eq!(resolve(&t, &inputs(&t)), Resolution::Missing);
    t.write_script("bin/rust-analyzer", &prints("rust-analyzer 4.0.0"));
    assert_found(resolve(&t, &inputs(&t)), "PATH", "4.0.0");
}

/// A script that adds a line to `runs` under `root()` each time it runs, then fails.
fn counts_and_fails(t: &TestEnvironment) -> String {
    format!(
        "#!/bin/sh\necho run >> '{}'\nexit 7\n",
        t.root().join("runs").display()
    )
}

#[track_caller]
fn assert_ran_once(t: &TestEnvironment) {
    assert_eq!(
        fs::read_to_string(t.root().join("runs")).unwrap(),
        "run\n",
        "one line for each run"
    );
}

#[test]
fn a_mason_link_and_the_file_it_points_to_are_probed_once() {
    let t = TestEnvironment::new();
    let package = t.write_script(MASON_PACKAGE, &counts_and_fails(&t));
    let link = t.root().join(MASON_BIN);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(package, &link).unwrap();

    let Resolution::Broken { candidate, .. } = resolve(&t, &inputs(&t)) else {
        panic!("not broken")
    };
    assert_eq!(candidate.binary, link, "the preferred path is reported");
    assert_ran_once(&t);
}

#[test]
fn a_folder_twice_on_path_is_probed_once() {
    let t = TestEnvironment::new();
    t.write_script("bin/rust-analyzer", &counts_and_fails(&t));
    let mut inputs = inputs(&t);
    let path = std::env::join_paths([t.bin(), t.bin()]).unwrap();
    inputs.env.insert("PATH".into(), path);

    assert!(matches!(resolve(&t, &inputs), Resolution::Broken { .. }));
    assert_ran_once(&t);
}
