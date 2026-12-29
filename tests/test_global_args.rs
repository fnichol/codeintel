use crate::common::TestEnvironment;

#[test]
fn a_bad_folder_is_an_error_with_a_hint() {
    let t = TestEnvironment::new();
    insta::assert_snapshot!(t.run(t.codeintel().args(["-C", "nope", "doctor"])), @"
    ------- stderr -------
    error: not a directory: $TEST_ENV/work/nope
    hint: `-C` takes the directory of the project to work in
    [exit status: 1]
    ");
    // The flags work after the command too, and JSON errors go to stdout.
    insta::assert_snapshot!(t.run(t.codeintel().args(["doctor", "-C", "nope", "--json"])), @r#"
    {
      "error": {
        "kind": "user",
        "message": "not a directory: $TEST_ENV/work/nope",
        "hints": [
          "`-C` takes the directory of the project to work in"
        ]
      }
    }
    [exit status: 1]
    "#);
}

#[test]
fn clap_answers_for_usage_and_version() {
    let t = TestEnvironment::new();
    assert_eq!(
        t.codeintel().arg("dcotor").output().unwrap().status.code(),
        Some(2)
    );
    // Not a snapshot, because the version goes up after every tag.
    let version = concat!(
        "codeintel ",
        env!("CARGO_PKG_VERSION"),
        "\n[exit status: 0]"
    );
    assert_eq!(t.run(t.codeintel().arg("--version")).trim_end(), version);
}

#[test]
fn a_closed_pipe_ends_quietly() {
    let t = TestEnvironment::new();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = t.codeintel().arg("doctor").stdout(writer).output().unwrap();
    assert_eq!(output.status.code(), Some(141));
    assert!(output.stderr.is_empty());
}
