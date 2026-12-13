---
name: kwwiki-dev
description: Build, run, test, and extend the kwwiki axum/Askama site, including the web and refresh subcommands and the lazy JSON endpoints. Use when working on src/, Cargo.toml, or CI.
---

# kwwiki development

## Commands

```bash
cargo run                      # web, http://127.0.0.1:8000
cargo run -- refresh           # heavy refresh; needs replica access
PORT=8080 cargo run            # ignored if BIND is set
BIND=0.0.0.0:8080 cargo run
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

All three checks must pass before reporting done. Handlers read SQLite only;
the web process makes no replica query, and its only wiki call is the optional
`ARWIKI_PROBE=1` startup `siteinfo` probe. Only `refresh` ingests.

## Layout

- `src/main.rs` — tracing, SQLite open, `refresh` subcommand, listener, shutdown.
- `src/web/` — split by responsibility: `mod.rs` (`AppState`,
  `SnapshotCache`, router and the stable re-exports), `pages.rs` (seven pages
  plus `/articles.csv`), `api.rs` (`/api/home`, `/api/monitor`, `/api/series`,
  `/api/user`, `/api/meta`, `/api/status`), `meta.rs` (crawl surface, health,
  404, `/status`), `format.rs`, and `tests/` (per-surface test modules plus
  `support.rs` fixtures).
- `src/model/` — snapshot types and aggregation (`mod.rs` re-exports the
  public types; `snapshot.rs`, `build.rs`, `range.rs`, `home.rs`).
- `src/refresh.rs` — the five-minute pipeline.
- `src/replica.rs` — MySQL participant revision query.
- `src/arwiki/` — Action API client: `mod.rs` (`ArwikiClient`, `ApiResult`,
  `API_URL`; re-exports `ArticleMetaBatch`, `General`, `parse_participants`),
  `http.rs` (request/JSON plumbing), `participants.rs` (participants, account
  metadata), `articles.rs` (`siteinfo`, article refs).
- `src/db/` — SQLite store (`mod.rs` handle/pragmas, `schema.rs` with
  `SCHEMA_VERSION`, `events.rs`, `ranges.rs`, `metadata.rs`, `snapshots.rs`
  including `try_snapshot_version`).
- `src/series/` — lazy candles/volume from `revisions`: `mod.rs` (types;
  re-exports `compute`), `aggregate.rs` (bucketing), `tests.rs`.
- `templates/` — base + pages; the overview loads `/api/home` immediately, the monitor table and stock/compare charts fetch on visibility or control changes.
- `static/app.css` — dark tokens, Cairo, inlined by `base.html`.

## Adding code

1. Keep the release route set: the eight SSR pages (the seven in `pages.rs` —
   `/` contests index, `/overview`, `/monitor`, `/articles`, `/users`,
   `/indices`, `/compare` — plus `/status` from `meta.rs`), `/articles.csv`,
   `/healthz`, `/robots.txt`, `/sitemap.xml`, and
   `/api/{home,monitor,series,user,meta,status}`; debug adds `/__dev/version`.
   Ask before adding another page.
2. New page = Askama struct + handler + route + `oneshot` test asserting status,
   Arabic text, and `dir="rtl"`.
3. Handlers read only `SnapshotCache` / SQLite. The cache must keep the last
   good snapshot on a version-read or deserialize error and go empty only for
   an absent row; a failed series query returns JSON 500, never HTML or an
   error string. Computation belongs in a pure module with unit tests; handlers
   never call the wiki (the only web-process wiki call is the optional
   `ARWIKI_PROBE=1` startup `siteinfo` probe).
4. Schema changes bump `SCHEMA_VERSION` in `src/db/schema.rs`, migrate idempotently, and
   update `docs/architecture.md` + `docs/queries.md`.
5. New dependency needs a reason; mysql exists only for the refresh job.

## Testing

- Router tests use `tower::ServiceExt::oneshot` + `axum::body::to_bytes`.
- Seed a snapshot with `db.save_snapshot` and events with `db.upsert_events` to
  exercise `/api/*`.
- Assert observable output (status, JSON fields, Arabic strings), not template
  source. Do not re-pin demo values that only exist in the fallback.

## Docs

`docs/architecture.md` for modules/routes/refresh, `docs/queries.md` for SQL/API,
`docs/runbook.md` for commands/env/cron, `docs/design.md` for the skin.
