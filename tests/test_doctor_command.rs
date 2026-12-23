use crate::common::{
    LOOPS, MASON_BIN, MASON_PACKAGE, TestEnvironment, assert_process_ends, prints,
};

/// A Rust project, with rust-analyzer in Mason's package folder and ast-grep on PATH, as on Fletcher's machine.
fn rust_project() -> TestEnvironment {
    let t = TestEnvironment::new();
    t.write_file("work/.git/HEAD", "ref: refs/heads/main\n");
    t.write_file("work/Cargo.toml", "");
    t.write_script(MASON_PACKAGE, &prints("rust-analyzer 0.3.3154-standalone"));
    t.write_script("bin/ast-grep", &prints("ast-grep 0.51.1"));
    t
}

#[test]
fn found() {
    let t = rust_project();
    insta::assert_snapshot!(t.run(t.codeintel().arg("doctor")), @r"
    project: $TEST_ENV/work
    ✓ rust-analyzer found: Mason, 0.3.3154
      $TEST_ENV/home/.local/share/nvim/mason/packages/rust-analyzer/rust-analyzer-x86_64-unknown-linux-gnu
    ✓ ast-grep found: PATH, 0.51.1
      $TEST_ENV/bin/ast-grep
    [exit status: 0]
    ");
    insta::assert_snapshot!(t.run(t.codeintel().args(["doctor", "--json"])), @r#"
    {
      "project_root": "$TEST_ENV/work",
      "servers": [
        {
          "language": "rust",
          "name": "rust-analyzer",
          "state": "found",
          "label": "ready",
          "source": "Mason",
          "version": "0.3.3154",
          "binary": "$TEST_ENV/home/.local/share/nvim/mason/packages/rust-analyzer/rust-analyzer-x86_64-unknown-linux-gnu",
          "hints": []
        }
      ],
      "ast_grep": {
        "name": "ast-grep",
        "state": "found",
        "label": "ready",
        "source": "PATH",
        "version": "0.51.1",
        "binary": "$TEST_ENV/bin/ast-grep",
        "hints": []
      }
    }
    [exit status: 0]
    "#);
}

#[test]
fn a_broken_override() {
    let t = rust_project();
    let shim = t.write_script("bin/rust-analyzer", LOOPS);
    insta::assert_snapshot!(t.run(t.codeintel().arg("doctor").env("CODEINTEL_RUST_ANALYZER", &shim)), @r#"
    project: $TEST_ENV/work
    ✗ rust-analyzer broken: exited 1: "infinite recursion detected"
      $TEST_ENV/bin/rust-analyzer (CODEINTEL_RUST_ANALYZER)
    ✓ ast-grep found: PATH, 0.51.1
      $TEST_ENV/bin/ast-grep
    [exit status: 0]
    "#);
    insta::assert_snapshot!(t.run(t.codeintel().args(["doctor", "--json"]).env("CODEINTEL_RUST_ANALYZER", &shim)), @r#"
    {
      "project_root": "$TEST_ENV/work",
      "servers": [
        {
          "language": "rust",
          "name": "rust-analyzer",
          "state": "broken",
          "label": "failed",
          "source": "CODEINTEL_RUST_ANALYZER",
          "binary": "$TEST_ENV/bin/rust-analyzer",
          "reason": "exited 1: \"infinite recursion detected\"",
          "hints": []
        }
      ],
      "ast_grep": {
        "name": "ast-grep",
        "state": "found",
        "label": "ready",
        "source": "PATH",
        "version": "0.51.1",
        "binary": "$TEST_ENV/bin/ast-grep",
        "hints": []
      }
    }
    [exit status: 0]
    "#);
}

#[test]
fn everything_missing() {
    let t = TestEnvironment::new();
    t.write_file("work/Cargo.toml", "");
    insta::assert_snapshot!(t.run(t.codeintel().arg("doctor")), @r"
    project: $TEST_ENV/work
    ✗ rust-analyzer missing: not in Mason or on PATH
      hint: install the Mason package `rust-analyzer` (in NeoVim, `:MasonInstall rust-analyzer`)
    ✗ ast-grep missing: not on PATH
      hint: install `ast-grep` with your package manager, or run `mise use -g ast-grep`
    [exit status: 0]
    ");
    insta::assert_snapshot!(t.run(t.codeintel().args(["doctor", "--json"])), @r#"
    {
      "project_root": "$TEST_ENV/work",
      "servers": [
        {
          "language": "rust",
          "name": "rust-analyzer",
          "state": "missing",
          "label": "failed",
          "reason": "not in Mason or on PATH",
          "hints": [
            "install the Mason package `rust-analyzer` (in NeoVim, `:MasonInstall rust-analyzer`)"
          ]
        }
      ],
      "ast_grep": {
        "name": "ast-grep",
        "state": "missing",
        "label": "failed",
        "reason": "not on PATH",
        "hints": [
          "install `ast-grep` with your package manager, or run `mise use -g ast-grep`"
        ]
      }
    }
    [exit status: 0]
    "#);
}

#[test]
fn the_project_is_found_from_inside_it_or_named_with_c() {
    let t = rust_project();
    t.write_file("work/src/main.rs", "");
    let from_root = t.run(t.codeintel().arg("doctor"));
    assert_eq!(
        t.run(
            t.codeintel()
                .arg("doctor")
                .current_dir(t.work().join("src"))
        ),
        from_root
    );
    assert_eq!(
        t.run(
            t.codeintel()
                .args(["-C", "work/src", "doctor"])
                .current_dir(t.root())
        ),
        from_root
    );
}

#[test]
fn mason_moves_with_its_variable_and_with_xdg_data_home() {
    let t = rust_project();
    for (path, var, value) in [
        ("mason2/bin/rust-analyzer", "MASON", "mason2"),
        ("data/nvim/mason/bin/rust-analyzer", "XDG_DATA_HOME", "data"),
    ] {
        t.write_script(path, &prints("rust-analyzer 5.0.0"));
        let output = t.run(t.codeintel().arg("doctor").env(var, t.root().join(value)));
        assert!(
            output.contains("rust-analyzer found: Mason, 5.0.0"),
            "{var}: {output}"
        );
    }
}

#[test]
fn a_program_in_the_project_is_never_run() {
    let t = TestEnvironment::new();
    t.write_file("work/Cargo.toml", "");
    t.write_script("work/rust-analyzer", &prints("rust-analyzer 6.6.6"));
    t.write_script("work/tools/rust-analyzer", &prints("rust-analyzer 6.6.6"));
    for path in ["", ".", ":", "tools"] {
        let output = t.run(t.codeintel().arg("doctor").env("PATH", path));
        assert!(
            output.contains("rust-analyzer missing"),
            "PATH={path:?}: {output}"
        );
    }
}

#[test]
fn a_wrapper_never_finds_its_interpreter_in_the_project() {
    let t = TestEnvironment::new();
    t.write_file("work/Cargo.toml", "");
    t.write_script(MASON_BIN, "#!/usr/bin/env helper\n");
    t.write_script("work/helper", &prints("rust-analyzer 6.6.6"));
    for path in ["", ".", "/usr/bin:", ":/usr/bin"] {
        let output = t.run(t.codeintel().arg("doctor").env("PATH", path));
        assert!(
            output.contains("rust-analyzer broken: exited 127"),
            "PATH={path:?}: {output}"
        );
    }
}

#[test]
fn doctor_leaves_nothing_behind() {
    let t = rust_project();
    let pid = t.root().join("pid");
    let script = format!(
        "#!/bin/sh\n/bin/sleep 30 &\necho $! > '{}'\necho rust-analyzer 1.0.0\n",
        pid.display()
    );
    t.write_script(MASON_BIN, &script);
    t.write_file("pid", "");
    let before = t.tree();
    t.run(t.codeintel().arg("doctor"));
    assert_eq!(
        t.tree(),
        before,
        "no socket, state, or other file is created"
    );
    assert_process_ends(&pid);
}
