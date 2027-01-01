//! These tests run the real `hartype generate` command.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const FIXTURE: &str = "tests/fixtures/generate.har";

/// An empty folder inside `target/`, so tests can't disturb each other.
fn temp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run_generate(har: &Path, output: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_hartype"))
        .arg("generate")
        .arg(har)
        .arg("-o")
        .arg(output)
        .output()
        .unwrap()
}

fn generate_from_fixture(test: &str) -> String {
    let file = temp_dir(test).join("client.ts");
    let output = run_generate(Path::new(FIXTURE), &file);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    fs::read_to_string(file).unwrap()
}

fn assert_contains(client: &str, expected: &str) {
    assert!(
        client.contains(expected),
        "missing:\n{expected}\n\nin:\n{client}"
    );
}

#[test]
fn merges_samples_and_leaves_error_bodies_out() {
    let client = generate_from_fixture("merge");

    assert_contains(
        &client,
        "export type GetUsersByIdResponse = {
  \"first-name\"?: string;
  id: number;
  name: string;
  nickname: string | null;
  score: string | number;
  tags: string[];
};",
    );
    assert!(!client.contains("problem"));
}

#[test]
fn describes_request_bodies() {
    let client = generate_from_fixture("bodies");

    assert_contains(
        &client,
        "export type PostUsersBody = {\n  age?: number;\n  name: string;\n};",
    );
    assert_contains(&client, "body: BodyInit");
}

#[test]
fn makes_one_client_per_host() {
    let client = generate_from_fixture("hosts");

    assert_contains(&client, "export function createApiExampleTestClient(");
    assert_contains(&client, "export function createStatsExampleTestClient(");
    assert_contains(&client, "\"http://stats.example.test\"");
    assert!(!client.contains("cdn.example.test"));
}

#[test]
fn ids_with_a_file_ending_share_one_function() {
    let dir = temp_dir("file-ending");
    let entry = |id: u32| {
        format!(
            r#"{{"request":{{"method":"GET","url":"https://forum.test/t/{id}.json"}},
            "response":{{"status":200,"content":{{"mimeType":"application/json","text":"{{}}"}}}}}}"#
        )
    };
    let har = dir.join("forum.har");
    let entries = [entry(12), entry(57)].join(",");
    fs::write(&har, format!(r#"{{"log":{{"entries":[{entries}]}}}}"#)).unwrap();

    let output = run_generate(&har, &dir.join("client.ts"));
    let client = fs::read_to_string(dir.join("client.ts")).unwrap();

    assert!(String::from_utf8_lossy(&output.stdout).contains("Wrote 1 endpoint "));
    assert_contains(&client, "getTByIdJson: (args: { id: string | number })");
    assert_contains(&client, "\"/t/\" + encodeURIComponent(args.id) + \".json\"");
}

#[test]
fn never_writes_secrets_from_the_recording() {
    let fixture = fs::read_to_string(FIXTURE).unwrap();
    assert!(fixture.contains("SECRET"), "the fixture must hold secrets");
    let file = temp_dir("secrets").join("client.ts");

    let output = run_generate(Path::new(FIXTURE), &file);
    let client = fs::read_to_string(file).unwrap();

    assert_contains(&client, "getUsersById");
    for text in [client.as_bytes(), &output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(text).contains("SECRET"));
    }
}

#[test]
fn gives_the_same_file_every_time() {
    assert_eq!(
        generate_from_fixture("same-1"),
        generate_from_fixture("same-2")
    );
}

#[test]
fn writes_no_file_when_there_are_no_endpoints() {
    let dir = temp_dir("empty");
    let har = dir.join("empty.har");
    fs::write(&har, r#"{"log":{"entries":[]}}"#).unwrap();

    let output = run_generate(&har, &dir.join("client.ts"));

    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("no JSON endpoints found"));
    assert!(!dir.join("client.ts").exists());
}

#[test]
fn refuses_to_overwrite_the_recording_itself() {
    let har = temp_dir("same-file").join("recording.har");
    fs::copy(FIXTURE, &har).unwrap();

    let output = run_generate(&har, &har);

    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("would overwrite the recording"));
    assert_eq!(fs::read(&har).unwrap(), fs::read(FIXTURE).unwrap());
}

/// Needs the TypeScript compiler, so plain `cargo test` skips it.
#[test]
#[ignore = "needs tsc on the PATH"]
fn generated_client_passes_strict_type_checking() {
    let dir = temp_dir("tsc");
    let output = run_generate(Path::new(FIXTURE), &dir.join("client.ts"));
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    fs::copy("tests/fixtures/usage.ts", dir.join("usage.ts")).unwrap();

    let tsc = if cfg!(windows) { "tsc.cmd" } else { "tsc" };
    let check = Command::new(tsc)
        .args(["--strict", "--noEmit", "client.ts", "usage.ts"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        check.status.success(),
        "{}",
        String::from_utf8_lossy(&check.stdout)
    );
}
