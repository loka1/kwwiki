# Architecture

## Request flow

```mermaid
flowchart LR
  client[Browser] --> axum["axum router<br/>src/web.rs"]
  axum --> pages["five SSR pages"]
  axum --> api["lazy JSON<br/>/api/home, /api/monitor, /api/series, /api/user"]
  cache["SnapshotCache<br/>version check"] --> axum
  db[(SQLite<br/>snapshot + revisions)] --> cache
  pages --> base["Askama + base.html<br/>inlined CSS"]
  api --> db
```

One release binary. Each page renders from an immutable snapshot in
`web::SnapshotCache`. The cache reads `snapshot.version` on every request and
deserializes the JSON only after the refresh job writes a new version. Heavy
wiki queries never run in a request.

The overview's secondary sections (heatmap, groups, participation, four
rankings, daily activity, article quality, recent articles) and the monitor
table are **lazy**: the HTML ships headings and controls, then
an `IntersectionObserver` fetches `/api/home` or `/api/monitor` with
`rootMargin: 200px`. The stock pages fetch `/api/series` for the selected
symbol/interval/metric and cache results in the page.

## Refresh loop (every five minutes)

```mermaid
flowchart LR
  cron["Toolforge scheduled job<br/>kwwiki refresh"] --> api["Action API<br/>participants, users, refs"]
  cron --> replica["Wiki Replica<br/>arwiki_p revision rows"]
  api --> refresh["src/refresh.rs"]
  replica --> refresh
  refresh --> sqlite[(SQLite<br/>revisions, article_refs,<br/>snapshot)]
  sqlite --> web["web process"]
```

The same build image runs two commands: `web` (Procfile, port 8000) and
`/workspace/target/release/kwwiki refresh` (scheduled job, `toolforge jobs run
--schedule '*/5 * * * *' --image tools-harbor.wmcloud.org/tool-quarry-documentation/web:latest`). Both use `--mount all`; the job writes the NFS-backed
SQLite file while the web process reads it (`journal_mode=TRUNCATE`,
`synchronous=FULL`, `busy_timeout=5000`).

`refresh` steps:

1. `action=parse` the participant wikitext; trim bidi marks and deduplicate.
2. Batch `list=users` (50 per request) for registration, edit count, groups.
3. Query the replica for every participant revision in namespace 0 from
   `2026-12-10T00:00:00Z` to now. The actor filter comes from the participant
   list, so the scan is small.
4. Upsert revisions into SQLite (`rev_id` primary key; deletions are not
   reconciled, which is acceptable for this competition window).
5. Fetch `<ref` counts for creations whose cached value is missing or older
   than six hours.
6. Build one `Snapshot` (per-user windows/gaps, daily series, groups, article
   rows) and write it to the `snapshot` table.

If the replica or participant fetch fails, the job exits non-zero and the old
snapshot stays live. The footer shows the snapshot timestamp and source.

## SQLite schema (version 2)

| Table | Contents |
|---|---|
| `revisions` | `rev_id`, user, unix timestamp, page id/title, parent id, size, previous size, delta, creation/minor flags; indexes on `(user, ts)`, `ts`, `page_id` |
| `article_refs` | page id, `<ref` count, `updated_at`; refreshed after six hours |
| `snapshot` | one row: monotonically increasing `version`, `generated_at`, `source`, JSON payload |
| `refresh_runs` | start/finish, status, source, detail for the cron log |
| `meta` | `schema_version` and small key/value state |

The snapshot is the page contract; `revisions` powers the lazy candlestick
endpoint. Old revision rows are kept: the window is short and a full re-query
would be more expensive than the storage.

## Lazy endpoints

| Route | Returns |
|---|---|
| `/api/home` | snapshot timestamp/source, users/groups, daily rows, and article rows used by the heatmap, pulse, participation, rankings, daily chart, quality panel, and recent-articles table |
| `/api/monitor` | the 18 monitor fields per participant |
| `/api/series?mode=user|index&symbol=…&interval=…&metric=…` | OHLC candles + volume, computed from `revisions` on demand (edits, articles, bytes, net, ratios, and the cumulative `newEditors`, `creationShare`, `avgBytes` indices) |
| `/api/user?u=…` | one participant row for the stock-page summary cards |

All four return JSON, never HTML, and read only SQLite (the snapshot or revision rows). `Cache-Control` is not set; the browser fetches on visibility and again after a symbol/interval change.

The articles page (`/articles`) filters the snapshot rows in `src/web.rs`
before pagination: `q` (case-insensitive substring over title or creator),
`creator` (substring), `min_bytes`, `min_refs`, `sort`
(`created|title|bytes|edits|refs`) and `dir` (`asc|desc`). Unknown values fall
back to creation date and the sort's natural direction (newest first, titles
A→Z); an unknown ref count (`—`) never satisfies `min_refs`. `?page=` is clamped
after filtering, and the pager links plus the page-jump form carry the active
filters as a percent-encoded suffix.

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | tracing, SQLite open, `web` vs `refresh` subcommand, listener, shutdown |
| `src/lib.rs` | modules: `arwiki`, `articles`, `content`, `db`, `model`, `refresh`, `replica`, `series`, `time`, `web` |
| `src/model.rs` | shared snapshot/event/row types; aggregation, groups, daily series, `HomeContent` builder |
| `src/refresh.rs` | the five-minute pipeline (API + replica → SQLite → snapshot) |
| `src/replica.rs` | MySQL connection (env or `~/replica.my.cnf`), participant revision query |
| `src/arwiki.rs` | Action API: participants, account metadata, article refs |
| `src/series.rs` | lazy candlestick/volume aggregation |
| `src/db.rs` | schema/migrations, event upserts, snapshot cache reads, refs, run log |
| `src/web.rs` | `AppState`, `SnapshotCache`, router, pages, JSON endpoints, tests |
| `src/content.rs` | page labels + placeholder values (`data/home.json`) |
| `src/articles.rs` | articles page size (100 rows per page); rows come from the snapshot |
| `templates/` | base shell; home, monitor, articles, stock pages + lazy scripts |
| `static/app.css` | dark tokens, Cairo, layout, status/loading text |

## Deployment

`.github/workflows/deploy.yml` runs tests/clippy/build on every push to `main`,
then triggers the Toolforge component. `toolforge.yaml` defines the `web`
webservice (`command: web`, port 8000, `mount: all`, `/healthz`). The scheduled
job references the published build image (`--image tools-harbor.wmcloud.org/tool-quarry-documentation/web:latest`) and writes the shared DB.

## Conventions

- axum 0.8 + Askama 0.16 (`WebTemplate` from `askama_web`).
- Arabic-only UI (`lang="ar"`, `dir="rtl"`), no language switch.
- Server-rendered HTML; JavaScript is inline per page and progressive. No asset
  route: templates, CSS and the checked-in JSON are embedded with `include_str!`.
- Cairo is the only font; chart options set the same family.
- The release route surface is the five pages, `/healthz`, and the four
  `/api/*` endpoints (`home`, `monitor`, `series`, `user`); debug adds `/__dev/version`.
