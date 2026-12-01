<div align="center">

<a href="https://kaidev.io/">
  <img src="https://kaidev.io/images/isotype_gradient.svg" width="42" alt="Kaidev">
</a>

<h1 align="center">Evolve your software with purpose</h1>

<p>
  <a href="https://kaidev.io/#philosophy"><img src="https://img.shields.io/badge/Philosophy-Kaizen-ea580c?style=flat-square" alt="Philosophy: Kaizen"></a>
  <a href="https://kaidev.io/#about"><img src="https://img.shields.io/badge/Value-Technical%20excellence-16a34a?style=flat-square" alt="Value: Technical excellence"></a>
  <a href="https://kaidev.io/#contact"><img src="https://img.shields.io/badge/Focus-Let%27s%20talk-2563eb?style=flat-square" alt="Focus: Let's talk"></a>
</p>

<h3 align="center">
  Kaidev is a software consultancy specializing in development and code refactoring.
  Guided by Kaizen, we strengthen architecture, performance, and automation to turn
  technical challenges into a competitive advantage.
</h3>

<p>
  <a href="https://kaidev.io/">Website</a> ·
  <a href="https://www.linkedin.com/company/kaidev/">LinkedIn</a> ·
  <a href="https://bsky.app/profile/jpascual.kaidev.io">Bluesky</a>
</p>

</div>

# TodoMVC — Rust/WASM on Laravel for Rust

A TodoMVC that implements the official spec with the whole UI running in Rust
compiled to WebAssembly, served by a Laravel for Rust application that owns the
state. No UI framework, no bundler, no hand-written JavaScript.

<p align="center">
  <img src="docs/demo.gif" width="700" alt="Adding todos, completing one, reloading the page: the list comes back from SQLite">
</p>

- Todos live in SQLite behind an HTTP API: reload the page and the list is still there.
- The UI is `crates/client`, a `web-sys` front end built with `wasm-pack` into `public/wasm`.
- The rules live in `crates/domain`, a pure crate compiled twice: natively into the server
  and to `wasm32-unknown-unknown` for the browser.

## One domain, two compilations

`crates/domain` holds `Todo`, `TodoId`, `Command`, `Filter` and `List::apply`, the only
mutation gateway: trimming, rejecting a blank title, the length limit, editing to empty
deleting the todo, and toggle-all/clear-completed. It has no `web-sys`, no SQL and no
framework dependency, so it builds for both targets.

The client calls `List::apply` to render optimistically and the server calls the same
`List::apply` before persisting, which makes the server the authority. A row in `todos`
is a storage representation, not a second model: the server hydrates a `List` with
`List::from_todos`, applies the command, and materialises the result in a transaction.
Because both sides compile the same crate, the compiler guarantees the two runs are the
same code.

## Layout

| Path | What it is |
|---|---|
| `src/` | the Laravel for Rust application: `main.rs`, `app.rs`, `routes/`, `http/`, `models/`, `config/`, `console/`, `events/`, `listeners/` |
| `crates/domain/` | the shared reducer, framework-free |
| `crates/client/` | the TodoMVC UI in `web-sys`, compiled to wasm |
| `resources/page.html` | the official TodoMVC markup, served by `GET /` |
| `public/css/todomvc.css` | the official `todomvc-app-css`, vendored without npm |
| `public/wasm/` | `wasm-pack` output (generated, not tracked) |
| `database/migrations/` | SQLite schema, including `todos` |
| `tests/` | HTTP feature tests |
| `docs/arquitectura.md` | the project map and the request and click paths |

## Build and run

```shell
rustup target add wasm32-unknown-unknown
cargo install wasm-pack

cp .env.example .env
cargo run -- key:generate
cargo run -- migrate

wasm-pack build crates/client --target web --out-dir ../../public/wasm
cargo run
```

Open http://127.0.0.1:8000. Rebuild the wasm after changing `crates/client` or
`crates/domain`: the server serves `public/wasm` as static files and does not build it.

## API

- `GET /api/todos` returns the list:
  `{"todos":[{"id":1,"title":"buy milk","completed":false}],"next_id":1}`
- `POST /api/todos/commands` takes one command and returns the resulting list:

```json
{"Add":{"title":"buy milk"}}
{"Toggle":{"id":1}}
{"Update":{"id":1,"title":"buy oat milk"}}
{"Delete":{"id":1}}
{"ToggleAll":{"completed":true}}
{"ClearCompleted":null}
```

A blank title is rejected with `422 {"message":"title cannot be empty"}`; a blank update
deletes the todo. The domain decides, not the route.

## Tests

```shell
cargo test            # HTTP feature tests
cargo test -p domain  # the reducer (workspace members run separately)
cargo fmt --check
cargo clippy --all-targets
```

## Scope

A proof of concept: one shared list, no accounts, no real-time sync between tabs. The
point of the exercise is the storage and the shared reducer, not multi-user features.

## License

MIT — see [LICENSE.md](LICENSE.md).
