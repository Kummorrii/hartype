//! These tests run the real `hartype` program, the way a user would.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIXTURE: &str = "tests/fixtures/basic.har";

fn run_list(file: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hartype"))
        .arg("list")
        .arg(file)
        .output()
        .unwrap()
}

/// Writes a throwaway file inside `target/`. Each test uses its own name.
fn temp_file(name: &str, contents: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, contents).unwrap();
    path
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

#[test]
fn lists_json_endpoints_grouped_and_sorted() {
    let output = run_list(Path::new(FIXTURE));

    let expected = "\
METHOD  HOST                    PATH          STATUS   CALLS
GET     api.example.test        /health       200      1
GET     api.example.test        /orders/{id}  200      1
GET     api.example.test        /users        200      1
GET     api.example.test        /users/{id}   200,404  3
POST    api.example.test        /users        201      1
POST    auth.example.test:8443  /login        200      1
";
    assert_eq!(stdout(&output), expected);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn never_prints_secrets_from_the_recording() {
    let fixture = fs::read_to_string(FIXTURE).unwrap();
    assert!(fixture.contains("SECRET"), "the fixture must hold secrets");

    let output = run_list(Path::new(FIXTURE));

    // Check it really listed something, so silence can't pass this test.
    assert!(stdout(&output).contains("/users"));
    assert!(!stdout(&output).contains("SECRET"));
    assert!(!stderr(&output).contains("SECRET"));
}

#[test]
fn missing_file_gives_a_clear_error() {
    let output = run_list(Path::new("no-such-file.har"));

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("could not read no-such-file.har"));
}

#[test]
fn broken_json_gives_a_clear_error() {
    let file = temp_file("broken.har", "{ \"log\": ");
    let output = run_list(&file);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("not valid JSON"));
    assert!(stderr(&output).contains("line 1"));
}

#[test]
fn json_that_is_not_a_har_gives_an_error_without_quoting_it() {
    let file = temp_file("not-a-har.har", r#"{"log":{"entries":"SECRET-VALUE"}}"#);
    let output = run_list(&file);

    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("not a HAR recording"));
    assert!(!stderr(&output).contains("SECRET"));
}

#[test]
fn recording_without_json_says_so() {
    let file = temp_file("empty.har", r#"{"log":{"entries":[]}}"#);
    let output = run_list(&file);

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(stdout(&output), "No JSON endpoints found.\n");
}

#[test]
fn accepts_a_file_that_starts_with_a_byte_order_mark() {
    let file = temp_file("bom.har", "\u{feff}{\"log\":{\"entries\":[]}}");
    let output = run_list(&file);

    assert_eq!(stdout(&output), "No JSON endpoints found.\n");
    assert_eq!(output.status.code(), Some(0));
}
