# kwwiki

Contribution analysis for the Arabic Wikipedia Grand Competition (Wikipedia:مسابقة ويكيبيديا العربية الكبرى) — built for the organizing and judging committees.

> **Status: scaffold.** Release builds expose one route (`/`) with an Arabic RTL page and the text `Hello world`. Debug builds add `/__dev/version` so the page reloads itself after every edit. Analysis routes, storage, and ingestion are not implemented yet (see `docs/analysis-plan.md`).

## Quick start

Auto-reloading dev server — restarts on Rust/template/CSS changes and refreshes the open page:

```bash
./scripts/dev.sh
# http://127.0.0.1:8000
```

Requires `cargo-watch` (`cargo install cargo-watch`). Without it, plain `cargo run` serves the page but does not recompile or refresh.

Environment:

| Variable | Default | Meaning |
|---|---|---|
| `PORT` | `8000` | Port used when `BIND` is unset |
| `BIND` | `127.0.0.1:$PORT` | Full listen address, e.g. `0.0.0.0:8000` |
| `RUST_LOG` | `info` | `tracing` filter |

Checks:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## What is here

- `src/main.rs` — tracing, `PORT`/`BIND`, listener, graceful shutdown.
- `src/web.rs` — the router (only `/` in release; plus `/__dev/version` in debug), the Askama template, and the tests.
- `templates/base.html`, `templates/home.html` — Arabic-only RTL layout.
- `static/app.css` — dark theme tokens, inlined at render time (no asset route).
- `docs/` — architecture, MediaWiki API queries, planned analysis design, UI rules, runbook.
- `scripts/probe.sh` — run one contribution query and print counts/tags.
- `scripts/dev.sh` — `cargo-watch` dev loop: rebuild, restart, browser refresh.
- `AGENTS.md`, `agents/`, `skills/` — operating instructions for coding agents.

`ARABIC_WIKIPEDIA_GRAND_PLAN.md` at the repo root is the research snapshot of the competition page (content, committees, participants, rules). It is input data, not generated documentation; do not edit it.

## Docs

- [`docs/architecture.md`](docs/architecture.md)
- [`docs/queries.md`](docs/queries.md)
- [`docs/analysis-plan.md`](docs/analysis-plan.md)
- [`docs/design.md`](docs/design.md)
- [`docs/runbook.md`](docs/runbook.md)

## Related project

[`arwikistar`](https://github.com/loka1/arwikistar) — the sibling axum/Askama site whose layout conventions (single binary, templates, docs, agent guide) this scaffold follows.
