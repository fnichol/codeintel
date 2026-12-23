use std::time::{Duration, Instant};

use codeintel::resolve::probe::{Broken, Env, probe_version};

use crate::common::{HANGS, LOOPS, TestEnvironment, assert_process_ends, prints};

/// Long enough that only a real hang reaches it.
const PATIENT: Duration = Duration::from_secs(10);

fn probe(t: &TestEnvironment, script: &str, timeout: Duration) -> Result<String, Broken> {
    let binary = t.write_script("bin/tool", script);
    // The caller's environment asks for installs; the probe must overrule it.
    let env = Env::from([
        ("PATH".into(), t.bin().into()),
        ("RUSTUP_AUTO_INSTALL".into(), "1".into()),
        ("MISE_AUTO_INSTALL".into(), "1".into()),
    ]);
    probe_version(&binary, &t.work(), &env, timeout)
}

#[test]
fn a_tool_that_answers_has_a_version() {
    let t = TestEnvironment::new();
    assert_eq!(
        probe(&t, &prints("tool 1.2.3"), PATIENT),
        Ok("1.2.3".into())
    );
}

#[test]
fn a_tool_that_calls_itself_is_broken() {
    let t = TestEnvironment::new();
    assert_eq!(
        probe(&t, LOOPS, PATIENT),
        Err(Broken::Exited {
            code: 1,
            message: Some("infinite recursion detected".into())
        })
    );
}

#[test]
fn a_tool_that_hangs_times_out() {
    let t = TestEnvironment::new();
    let timeout = Duration::from_millis(100);
    let start = Instant::now();
    assert_eq!(probe(&t, HANGS, timeout), Err(Broken::TimedOut(timeout)));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[test]
fn other_failures_are_told_apart() {
    let t = TestEnvironment::new();
    assert_eq!(
        probe(&t, "#!/bin/sh\nexit 0\n", PATIENT),
        Err(Broken::NoVersion)
    );
    assert_eq!(
        probe(&t, "#!/bin/sh\nkill -9 $$\n", PATIENT),
        Err(Broken::Killed {
            signal: 9,
            message: None
        })
    );
    assert!(matches!(
        probe(&t, "not a program\n", PATIENT),
        Err(Broken::CannotRun(_))
    ));
}

#[test]
fn nothing_may_install_a_toolchain() {
    let t = TestEnvironment::new();
    let script = "#!/bin/sh\necho \"tool 1.$RUSTUP_AUTO_INSTALL.$MISE_AUTO_INSTALL\"\n";
    assert_eq!(probe(&t, script, PATIENT), Ok("1.0.0".into()));
}

#[test]
fn the_probe_runs_in_the_folder_it_is_given() {
    let t = TestEnvironment::new();
    t.write_file("work/here", "");
    assert_eq!(
        probe(&t, "#!/bin/sh\n[ -f here ] && echo tool 1.2.3\n", PATIENT),
        Ok("1.2.3".into())
    );
}

#[test]
fn a_timeout_ends_the_tools_children_too() {
    let t = TestEnvironment::new();
    let pid = t.root().join("pid");
    let script = format!(
        "#!/bin/sh\n/bin/sleep 30 &\necho $! > '{}'\nwait\n",
        pid.display()
    );
    let timeout = Duration::from_millis(500);
    assert_eq!(probe(&t, &script, timeout), Err(Broken::TimedOut(timeout)));
    assert_process_ends(&pid);
}

#[test]
fn a_tool_that_leaves_its_group_still_times_out() {
    let t = TestEnvironment::new();
    // A shell can't move itself to another group, so this is Perl. It joins the test's own group.
    let script = "#!/usr/bin/perl\nsetpgrp(0, getpgrp(getppid())) or die;\nsleep 5;\n";
    let timeout = Duration::from_millis(500);
    let start = Instant::now();
    assert_eq!(probe(&t, script, timeout), Err(Broken::TimedOut(timeout)));
    assert!(start.elapsed() < Duration::from_secs(3));
}

#[test]
fn a_child_left_behind_neither_blocks_the_answer_nor_survives() {
    let t = TestEnvironment::new();
    let pid = t.root().join("pid");
    let script = format!(
        "#!/bin/sh\n/bin/sleep 30 &\necho $! > '{}'\necho tool 1.2.3\n",
        pid.display()
    );
    let start = Instant::now();
    assert_eq!(probe(&t, &script, PATIENT), Ok("1.2.3".into()));
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_process_ends(&pid);
}

#[test]
fn a_detached_child_does_not_hide_the_answer() {
    let t = TestEnvironment::new();
    // `set -m` gives the child its own process group, so the probe's kill misses it. It ends by itself.
    let script = "#!/bin/sh\nset -m\n/bin/sleep 10 &\necho tool 1.2.3\n";
    let start = Instant::now();
    assert_eq!(probe(&t, script, PATIENT), Ok("1.2.3".into()));
    assert!(start.elapsed() < Duration::from_secs(5));
}
