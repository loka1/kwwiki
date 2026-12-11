---
name: kwwiki-dev
description: Build, run, and test the kwwiki axum/Askama site; add code in the right module while keeping the documented route set. Use when working on src/, Cargo.toml, or CI.
---

# kwwiki development

## Commands

```bash
cargo run                      # http://127.0.0.1:8000
PORT=8080 cargo run            # ignored if BIND is set
BIND=0.0.0.0:8080 cargo run
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All three checks must pass before reporting done.

## Layout

- `src/main.rs` — tracing, SQLite + arwiki startup, `PORT`/`BIND`, listener, Ctrl-C shutdown.
- `src/lib.rs` — exposes `arwiki`, `articles`, `content`, `db`, `web` to the binary and tests.
- `src/web.rs` — `AppState`, `router(state)` with the documented routes, page handlers, tests.
- `src/content.rs` / `src/articles.rs` — embedded demo JSON and article fixtures.
- `templates/` — `base.html` shell plus `home.html`, `monitor.html`, `articles.html`, `stock.html`.
- `static/app.css` — inlined via `include_str!`.

## Adding code

1. Keep the documented route set (`/`, `/monitor`, `/articles`, `/users`, `/indices`, `/healthz`; `/__dev/version` in debug) unless the request explicitly adds a page.
2. A new page is three things: a `#[derive(Template, WebTemplate)]` struct with `#[template(path = "...")]`, a handler returning it, and a `.route(...)` in `router()`. Add a `oneshot` test in `src/web.rs` that asserts `200` and the page's Arabic text.
3. Use `askama_web`'s `WebTemplate`; import `askama::Template` and `askama_web::WebTemplate`.
4. Keep handlers free of business logic; put computation in a separate module with unit tests.
5. Any new dependency needs a reason: the scaffold is deliberately small.

## Testing

- Router tests use `tower::ServiceExt::oneshot` and `axum::body::to_bytes`.
- Assert observable output (status, Arabic strings, `dir="rtl"`), not template source.
- Do not add a test that only restates the template text without checking the response.

## Docs

Change `docs/architecture.md` when modules or routes change; `docs/runbook.md` when env vars or commands change; `docs/design.md` when the skin changes.
