# kwwiki

Contribution analysis for the Arabic Wikipedia Grand Competition (Wikipedia:مسابقة ويكيبيديا العربية الكبرى) — built for the organizing and judging committees.

> **Status: static demo.** Release builds expose `/` (نظرة عامة), `/monitor` (مراقبة المسابقة), `/articles` (المقالات), `/users` (المستخدمون), `/indices` (المؤشرات), and `/healthz`, sharing one Arabic RTL layout and a compact metrics header. Debug builds add `/__dev/version` so the page reloads itself after every edit. Analysis ingestion is not implemented yet (see `docs/analysis-plan.md`). The site deploys to Toolforge on every merge to `main` (see [`docs/runbook.md`](docs/runbook.md)).

Live: <https://quarry-documentation.toolforge.org>

## Quick start

Auto-reloading dev server — restarts on Rust/template/CSS changes and refreshes the open page:

```bash
./scripts/dev.sh
# http://127.0.0.1:8000
```

Requires `cargo-watch` (`cargo install cargo-watch`). Without it, plain `cargo run` serves the page but does not recompile or refresh.

Home page text and numbers live in `data/home.json`: edit it and save; the dev server rebuilds and the open page refreshes.

SQLite and the arwiki Action API client are wired at startup (connection only). Pages still render the static demo data from `data/home.json` and `src/articles.rs`.

Environment:

| Variable | Default | Meaning |
|---|---|---|
| `PORT` | `8000` | Port used when `BIND` is unset |
| `BIND` | `0.0.0.0:$PORT` | Full listen address, e.g. `127.0.0.1:8000` |
| `RUST_LOG` | `info` | `tracing` filter |
| `DB_PATH` | `data/kwwiki.db` locally, `$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3` on Toolforge | SQLite file |
| `ARWIKI_PROBE` | unset | `1` logs one arwiki `siteinfo` round trip at startup |

Checks:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## What is here

- `src/main.rs` — tracing, `PORT`/`BIND`, listener, graceful shutdown.
- `src/web.rs` — the router (five pages plus `/healthz`; `/__dev/version` in debug), the Askama templates, and the tests.
- `data/home.json` — the editable header metrics, daily cards, and index cards (the panels below them are demo-rendered).
- `src/content.rs` — parses that file once and hands it to the template.
- `templates/base.html`, `templates/home.html`, `templates/monitor.html`, `templates/articles.html`, `templates/stock.html` — Arabic-only RTL layout, tabs, and the pages.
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
