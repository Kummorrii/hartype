# hartype

hartype turns a browser network recording (a HAR file) into a typed TypeScript client. It works offline, uses no AI, and gives the same output for the same input.

## Why I built this

I wanted a portfolio project in Rust that does something useful, not just something that looks nice. hartype helps when a website's API has no clear instructions: it reads a recording of what the browser did and writes the code for you. I built it with help from Claude while learning Rust.

## Example

I recorded a few requests on [pokeapi.co](https://pokeapi.co) and saved them as `real.har`. First, see which API endpoints were used:

```
> hartype list real.har
METHOD  HOST        PATH                  STATUS  CALLS
GET     pokeapi.co  /api/v2/pokemon/{id}  200     4
GET     pokeapi.co  /api/v2/type/{id}     200     2
```

Then generate a client:

```
> hartype generate real.har -o client.ts
Wrote 2 endpoints to client.ts
```

And use it, with types worked out from the recorded responses:

```ts
import { createPokeapiCoClient } from "./client";

const api = createPokeapiCoClient();
const pokemon = await api.getApiV2PokemonById({ id: 7 });

console.log(pokemon.name); // "squirtle"
```

Pokémon 7 was not in the recording. The client works for any ID.

## Install

You need [Rust](https://rustup.rs). Clone this repository, then run this inside its folder:

```
cargo install --path .
```

You can also run it without installing. Put `cargo run --` in place of `hartype`:

```
cargo run -- list tests/fixtures/basic.har
```

## Make a recording

1. Open a website in your browser, press `F12` and choose the **Network** tab.
2. Use the site for a minute. Open a few similar pages, so there are several samples to compare.
3. Save the recording as a HAR file. In Firefox, click the gear icon and choose **Save All As HAR**. In Chrome or Edge, use the download icon.

## Commands

### `hartype list <file.har>`

Prints every endpoint that answered with JSON. Numbers and UUIDs in a path become `{id}`, so `/users/12` and `/users/57` count as one endpoint.

### `hartype generate <file.har> -o client.ts`

Writes one TypeScript file that uses `fetch` and has no dependencies. If the output file exists, it is replaced.

- Each host gets its own client, so a token meant for one host is not sent to another.
- A field missing from some samples is optional. A field with different types becomes a union, such as `string | null`.
- A response outside 200-299 throws an `ApiError` with the status and body.

If the API needs a login, pass the token in yourself:

```ts
const api = createApiExampleTestClient({
  headers: { Authorization: `Bearer ${token}` },
});
```

### `hartype diff <old.har> <new.har>`

Shows what changed between two recordings:

```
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
```

The exit code makes it usable in automated checks:

| Code | Meaning |
|---|---|
| 0 | No differences |
| 1 | Something differs |
| 2 | An error, such as a missing file |

## Privacy

**Treat a HAR file like a password.** It can contain live cookies, tokens and personal data, so don't share or commit it. This repository ignores `*.har` files, apart from the handwritten test files.

hartype makes no network requests. Its output contains names and types, never header values, cookies, query values or body values.

Check the output before you share it, though. Host names, paths and field names are kept, so a username inside a path, such as `/users/alice`, would be visible.

## Limits

- It only knows what was recorded. A list that was always empty becomes `unknown[]`, and a field that was always present looks required.
- Only calls with a JSON response are included. A `DELETE` that returns nothing is left out.
- Only numbers and UUIDs are recognised as IDs. Names in a path, such as `/pokemon/ditto`, stay as separate endpoints.
- Request bodies get types only when they are JSON.
- "Not seen in the new recording" does not prove that an endpoint was removed. For a fair comparison, do the same steps in both recordings.

## Development

```
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

One test checks the generated client with the real TypeScript compiler, so plain `cargo test` skips it. To include it, you need [Node.js](https://nodejs.org):

```
npx -y -p typescript@7.1.2 cargo test -- --include-ignored
```

## License

[MIT](LICENSE)
