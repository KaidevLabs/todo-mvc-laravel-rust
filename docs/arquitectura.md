# Architecture

This document maps the project and follows a request and a click end to end.
It describes the built state of commits b2e28d2, 2a11253 and 57bb50b.

## The map

```
laravel-rust/
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── app.rs
│   ├── testing.rs
│   ├── routes/{mod,web,api,channels}.rs
│   ├── http/
│   │   ├── handlers/{mod,welcome,todos}.rs
│   │   └── middleware/mod.rs
│   ├── models/{mod,todo,user}.rs
│   ├── config/{mod,database,cors,services}.rs
│   ├── console/{mod,inspire}.rs
│   ├── events/mod.rs
│   └── listeners/mod.rs
├── crates/
│   ├── domain/src/lib.rs
│   └── client/src/lib.rs
├── resources/page.html
├── public/
│   ├── css/todomvc.css
│   └── wasm/            (build artifact, gitignored)
├── database/migrations/
├── tests/{api,todos,welcome}.rs
└── docs/arquitectura.md
```

### Server

| Element | Responsibility |
|---|---|
| `src/main.rs` | Entry point; global `mimalloc` allocator; `app::configure().run()`. |
| `src/app.rs` | `Application::configure()`: `with_migrations` over `database/migrations`, `with_schema`, session auth with the `User` model, routing (`web`, `api`, `channels`, health `/up`) and the web middleware stack. |
| `src/routes/web.rs` | `GET /` → `welcome::show`; 404 fallback. |
| `src/routes/api.rs` | `GET /version`, `GET /todos`, `POST /todos/commands`. |
| `src/routes/channels.rs` | One example private broadcast channel; unused, there is no real-time layer. |
| `src/http/handlers/welcome.rs` | Serves `resources/page.html` with `Html::raw(include_str!(...))`. |
| `src/http/handlers/todos.rs` | `index` and `store`, plus `load`, `save` and `decode_command`. |
| `src/http/middleware/mod.rs` | `example_middleware`, a passthrough added to the web stack. |
| `src/models/todo.rs` (+ `src/models/mod.rs`) | `Todo` model with `#[model]` and its factory in the same file; `User` follows the same pattern. |
| `database/migrations/` | The framework migrations for users/cache/jobs plus `create_todos_table`. |
| `src/config/` | `database.rs` (SQLite connection and environment), `cors.rs`, `services.rs` (Sentry DSN), `mod.rs`. |
| `src/console/inspire.rs` | The example console command. |
| `src/events/mod.rs` and `src/listeners/mod.rs` | Empty registration points. |
| `src/testing.rs` | The test application: environment overrides (`APP_ENV=testing`, in-memory cache and session, `sync` queue) and `refresh_database()`, which gives each test its migrated copy. |
| `tests/` | HTTP feature tests (`api.rs`, `todos.rs`, `welcome.rs`). |

### Client and domain

- `crates/domain` — pure crate: `TodoId`, `Todo`, `Command`, `Filter`, `DomainError`, `MAX_TITLE_LEN = 512` and `List` with `apply`, `remaining`, `filtered`, `todo`, `from_todos`. No `web-sys`, no SQL, no framework. Compiles for the host and for `wasm32-unknown-unknown`.
- `crates/client` — the UI: `web-sys` plus `wasm-bindgen`, state in `thread_local!`, event delegation on `document`, `fetch` against the API. `crate-type = ["cdylib", "rlib"]`.
- `resources/page.html` — the official TodoMVC markup and the `<script type="module">` that loads the wasm.
- `public/css/todomvc.css` — the official `todomvc-app-css`, vendored.

## The wasm pipeline

`wasm-pack build crates/client --target web --out-dir ../../public/wasm` emits the glue (`client.js`), the binary (`client_bg.wasm`) and the `.d.ts` files inside `public/wasm`. `public/` is served as static files with `tower_http::ServeDir`, and `page.html` imports `/wasm/client.js` as a module and waits for `init()`. `public/wasm` is in `.gitignore`: it is a build artifact and the only JS is the generated glue. `#[wasm_bindgen(start)]` turns `start()` into the entry point that the glue runs on `init()`, because the wasm has no `main`.

```
wasm-pack build crates/client --target web --out-dir ../../public/wasm
        │
        ├── public/wasm/client.js + client_bg.wasm + *.d.ts
        └── ServeDir → page.html: import init from '/wasm/client.js'; await init()
```

## The path of a request

1. The browser sends `GET /api/todos`.
2. The router was mounted at startup in `app.rs`: migrations, schema, auth, routing and middleware; `routes::api::routes` registers the routes under `/api`.
3. The framework's global stack runs: `TrustHosts`, `HandleCors`, `SpoofMethods` and, what matters here, `TrimStrings` and `ConvertEmptyStringsToNull`, which rewrite the input, including nested JSON — the reason the POST handler reads the raw body. The route is an API route, so it does not go through `StartSession` or `PreventRequestForgery`, which belong to the `web` group.
4. The router matches `/api/todos` and calls `todos::index`.
5. `load()` runs `Todo::query().order_by(Todo::id).get()`, so the order is stable by id.
6. `List::from_todos` rebuilds the domain list from the rows, preserving their ids and setting `next_id` to the highest id.
7. `Json<List>` serializes the list; the response goes back to the browser.

For `POST /api/todos/commands`: `decode_command` reads `request.content()` and deserializes a `Command` with `serde_json` (a body that does not decode is `422`); then `db::transaction` loads the list, calls `list.apply(command)` — the only validation — and on `DomainError` returns `laravel::Error::new(422, error)`, which rolls back the transaction; if all goes well, `save()` deletes every row and reinserts the list with the same ids, and the resulting `List` is the response.

## The path of a click

1. A DOM event fires; the client registered one delegated listener per event type on `document` (`click`, `dblclick`, `keydown`, `focusout`) and one for `hashchange` on `window`.
2. The handler walks up to the nearest `[data-action]` and reads `data-action` and `data-id`.
3. The action becomes a `Command` (or, for `edit`, puts the row into edit mode).
4. `dispatch` applies the command to the client's `List` with `List::apply` — optimistically — and re-renders immediately.
5. `spawn_local(sync(command))` POSTs the command as JSON to `/api/todos/commands` without blocking the handler.
6. The server repeats the same path described above with the same `List::apply` and returns the resulting list.
7. `adopt` stores the server's list as the current state and as the last confirmed state (`synced`) and re-renders. If the request fails, `restore` returns `synced` and the error is shown with `alert`.

At startup, `start()` connects the listeners, reads the filter from the URL hash, renders and launches `spawn_local(load())`, which does the initial `GET /api/todos`.

Render is full: `render()` rebuilds `.todo-list` from the state, toggles the `hidden` class on `main`/`footer`, rewrites the counter, marks the selected filter and re-applies focus and caret to the input being edited.

## The UI contract

The markup and CSS are the official TodoMVC ones. The client must produce the official classes `completed`, `editing` and `selected`, keep `main` and `footer` hidden while the list is empty, write `1 item left` / `N items left`, and map the filters to `#/`, `#/active` and `#/completed`.

## Learning

### Step 00 — The front goes out

- The whole front (Inertia, React, Tailwind, Vite) is replaced by a minimal wasm shell: `GET /` serves `resources/page.html` and the page imports `/wasm/client.js`, with no intermediate JS layer.
- `Html::raw(include_str!(...))` puts the HTML into the binary: the page is compiled with the server, not read from disk at runtime.

### Step 01 — The UI in Rust

- The reducer as the single mutation gate is what allows compiling the same logic twice: `cargo test -p domain` on the host and `wasm-pack` for the browser. The compiler is the guarantee that both executions are the same, not a convention.
- `thread_local!` + `RefCell` is enough because the wasm runs on a single thread without async: the dynamic borrow replaces the reducer's `&mut self`, at the cost that an overlapping `borrow_mut` panics at runtime instead of failing at compile time.
- Delegation on `document` with `data-action`/`data-id`: one `Closure` per event type instead of a listener per row, and rebuilding the DOM stops breaking handlers; in exchange, `Closure::forget()` is a deliberate leak (the listener lives as long as the document).
- State→DOM without reconciliation: rebuilding the list makes render trivial, and the two things the DOM does not keep on its own — focus and caret — have to be re-applied by hand after every render.
- `#[wasm_bindgen(start)]`: in wasm there is no `main`; the entry point is a function that the `wasm-pack` glue runs on `init()`, before any event.

### Step 02 — The authoritative backend

- Putting `serde` in the domain, and not in an intermediate DTO, is what makes a single reducer travel: the server decodes exactly the `Command` the wasm serialized, and the compiler guarantees that both run the same `apply`.
- `List::from_todos` is the hydration seam: the row is storage representation and the reducer remains the owner of `id`/`next_id`; persisting is materializing its output, not reimplementing its rules in SQL.
- The framework rewrites the input before `Valid`/`request.json` (trim and `"" → null`), even inside nested JSON objects: when the domain is the authority the raw body has to be read, or the middleware decides for it.
- `db::transaction` propagates the connection ambiently to the model queries inside the callback; the `422` is built inside with `Error::new(422, DomainError)` and any `Err` rolls back the `delete`/`insert`.
- In wasm there is no runtime of its own: `spawn_local` + `JsFuture` make the event handler return before the response, so the optimistic state needs a full copy (`synced`) to be able to restore it.

### Step 03 — The audit

- Verifying is compiling twice and reading the diff: `cargo build --target wasm32-unknown-unknown -p domain` and `cargo test -p domain` are the literal proof that the reducer is the same; without them, "one domain, two compilations" would be a design claim.
- A headless browser (`chromium --headless --dump-dom`) runs the wasm and returns the already rendered DOM: it checks classes, counter and visibility without writing a UI test.
- Authority is demonstrated by comparing two reads: if the painted HTML after two loads is identical, the state comes from the server.
- `next_id` derived from `max(id)` reuses freed ids; it is the consequence of not persisting the counter and rebuilding the `List` from the rows.
- `cargo audit` audits `Cargo.lock`, not the code: it says which known CVEs are in the tree, not whether the application is secure.

## Known behavior

- `save()` materializes the whole list (deletes everything, inserts everything), so `created_at` is rewritten on every command; the small list is the price of not duplicating the reducer in SQL.
- Two very fast commands can apply their responses out of order and leave the render one step behind until the next interaction; two tabs do not synchronize.
- `next_id` is derived from the highest id on load, so a freed id can be reused; the response to a command may carry a `next_id` that a later `GET` recalculates.
- With a row in edit mode, double-clicking another one fires `blur` first (saves and re-renders), so the first double click is lost: the same sequence as official TodoMVC.
- No real time, no authentication, a single shared list.
