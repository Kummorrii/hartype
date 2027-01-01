//! These tests run the real `hartype diff` command.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const OLD: &str = "tests/fixtures/old.har";
const NEW: &str = "tests/fixtures/new.har";

fn run_diff(old: &str, new: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hartype"))
        .args(["diff", old, new])
        .output()
        .unwrap()
}

#[test]
fn reports_what_changed_and_exits_with_1() {
    let output = run_diff(OLD, NEW);

    let expected = "\
- GET   api.example.test  /health  (not seen in the new recording)
+ GET   api.example.test  /teams  (added in the new recording)
~ GET   api.example.test  /users/{id}
    - response.age: number
    + response.email: string
    ~ response.items[].name: string -> null
    ~ response.score: number -> string
~ POST  api.example.test  /users
    + request.role: string

4 endpoints differ.
";
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn same_recording_has_no_differences_and_exits_with_0() {
    let output = run_diff(OLD, OLD);

    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "No differences found.\n"
    );
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn errors_exit_with_2() {
    let output = run_diff(OLD, "no-such-file.har");

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("could not read no-such-file.har"));
}

#[test]
fn never_prints_secrets_from_either_recording() {
    for file in [OLD, NEW] {
        assert!(
            fs::read_to_string(Path::new(file))
                .unwrap()
                .contains("SECRET")
        );
    }

    for (old, new) in [(OLD, NEW), (NEW, OLD)] {
        let output = run_diff(old, new);

        assert!(String::from_utf8_lossy(&output.stdout).contains("/users/{id}"));
        assert!(!String::from_utf8_lossy(&output.stdout).contains("SECRET"));
        assert!(!String::from_utf8_lossy(&output.stderr).contains("SECRET"));
    }
}
