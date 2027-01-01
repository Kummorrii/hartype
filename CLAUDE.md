# hartype

A Rust command-line tool that turns a HAR file (a browser network recording) into a typed TypeScript client. It uses no AI, works offline, and gives the same output for the same input.

## Who you're working with

I'm a second-year IT student and may be new to Rust. After each step, explain the new Rust ideas in plain words, using the code we just wrote. Work on one milestone at a time, then stop so I can run it and ask questions.

## Commands

- `hartype list <file.har>`: print the API endpoints found (milestone 1)
- `hartype generate <file.har> -o client.ts`: write the typed client (milestone 2)
- `hartype diff <old.har> <new.har>`: show what changed in the API (milestone 3)

## Milestones

### 1. List endpoints
- Read the HAR file and give a clear error if it is missing or invalid.
- Keep only requests whose response is JSON. Skip images, scripts, styles and fonts.
- Group by method, host and path. Turn ID-like path parts into parameters, so `/users/12` and `/users/57` both become `/users/{id}`. Treat whole numbers and UUIDs as IDs, also with a file ending, so `/t/12.json` becomes `/t/{id}.json`.
- Print method, host, path, status codes seen and number of calls, in a stable sorted order.

### 2. Generate the client
- Infer TypeScript types from JSON request and response bodies.
- Merge several samples of one endpoint: a field missing from some samples is optional, and a field with different types is a union.
- Handle empty arrays, nulls, base64-encoded bodies and keys that aren't valid TypeScript names.
- Output one `.ts` file that uses `fetch`, has no dependencies, and passes `tsc --strict --noEmit`.

### 3. Compare recordings
- Report endpoints added or not seen, and fields added, removed or changed in type.
- Word missing endpoints as "not seen in the new recording", since a recording never proves that an endpoint was removed.
- Exit with code 1 when there are differences and 0 when there are none, so it can run in CI.

## Safety rules

- HAR files contain live cookies, tokens and personal data. Never print or write header values, cookies, query values or body values. Output names and types only.
- Generated clients take auth as a parameter and never contain a recorded token.
- Add `*.har` to `.gitignore`, except `tests/fixtures/*.har`. Fixtures must be handwritten with fake data.
- The tool makes no network requests.

## Code rules

- Start with `clap` (derive), `serde`, `serde_json` and `anyhow`. Ask before adding other crates.
- Keep parsing, type inference and code generation in separate modules, with `main.rs` thin.
- No `unwrap()` or `expect()` outside tests.
- Every milestone needs tests, including one that checks that secrets in a fixture never reach the output.
- Before calling a milestone done, run `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test`.

## Not in scope for now

Browser recording, AI features, a GUI, and languages other than TypeScript.
