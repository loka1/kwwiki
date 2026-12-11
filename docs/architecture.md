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

The overview's secondary sections (competition progress, today vs yesterday,
needs-attention articles, heatmap, groups, participation, four rankings, daily
activity, article quality, recent articles) and the monitor table are **lazy**:
the HTML ships headings and controls, then an `IntersectionObserver` fetches
`/api/home` or `/api/monitor` with `rootMargin: 200px`. One memoized
`/api/home` fetch feeds every overview section and starts from whichever
observed section (`.progress-panel`, `.heatmap`, `.dual-row`, `.help-row`,
`.triple-row`) becomes visible first. `/users` and `/indices` fetch `/api/series`
for the selected symbol/interval/metric; `/users` also fetches `/api/user` for
the summary cards and `/api/home` once for the sidebar sort counts and the
latest-articles table. All are cached in the page.

## Pages

**`/` (overview).** The header metrics, today cards and index cards render from
the snapshot; the rest is lazy from `/api/home`. «تقدم المسابقة» derives the
day number, elapsed percent and remaining days from `window_start`,
`window_end` (snapshot time clamped to `COMPETITION_END`, 2027-01-30) and the
fixed deadline. «خلاصة اليوم مقابل الأمس» compares the last two `daily` rows on
edits, created articles, active editors and added bytes, showing `—` when
yesterday has no row. «تحتاج اهتمامًا» lists up to eight created articles with a
known ref count, fewest refs first then smallest size, as a human-review hint,
not an automated verdict.

**`/users`.** A stock-style page over the participant list: searchable sidebar
plus three sort toggles — name (Arabic collation), total edits, today's edits —
whose counts (`edits_total`, `edits_today`) come from the same `/api/home`
payload; numeric sorts start descending, name ascending. The selected user's
«صفحة المستخدم» and «مساهماته» links point at arwiki and follow the selection,
as do the `/api/user` summary cards, the `/api/series?mode=user` chart and the
«أحدث مقالات المستخدم» panel: that creator's newest eight rows filtered
client-side from `/api/home.articles`.

**`/indices`.** Eleven cumulative indices from `/api/series?mode=index`, each
with a one-line description under the chart title from a client-side map. The
sidebar is grouped into المحتوى (articles, edits, existing, bytes, net),
المجتمع (editors, articlesPerEditor, newEditors) and الجودة (perArticle,
creationShare, avgBytes); a group with no visible member is hidden. Search
still filters the list.

**`/articles`.** Server-side filter of the snapshot before pagination: `q`
(case-insensitive substring over title or creator), `creator` (substring),
`min_bytes`, `min_refs`, `sort` (`created|title|bytes|edits|refs`) and `dir`
(`asc|desc`). Unknown values fall back to creation date and the sort's natural
direction (newest first, titles A→Z); an unknown ref count (`—`) never satisfies
`min_refs`. `?page=` is clamped after filtering, and the pager links plus the
page-jump form carry the active filters as a percent-encoded suffix. An empty
result distinguishes «لا نتائج مطابقة للتصفية» (the snapshot has articles, the
filters matched none) from «لا مقالات بعد» (no articles at all).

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
| `/api/home` | snapshot timestamp/source, `window_start`/`window_end`, users/groups, daily rows, and article rows used by the progress panel, today-vs-yesterday table, needs-attention list, heatmap, pulse, participation, rankings, daily chart, quality panel, recent-articles table, user sidebar sort and user latest-articles panel |
| `/api/monitor` | the 18 monitor fields per participant |
| `/api/series?mode=user\|index&symbol=…&interval=…&metric=…` | OHLC candles + volume, computed from `revisions` on demand (edits, articles, bytes, net, ratios, and the cumulative `newEditors`, `creationShare`, `avgBytes` indices) |
| `/api/user?u=…` | one participant row for the stock-page summary cards |

All four return JSON, never HTML, and read only SQLite (the snapshot or revision rows). `Cache-Control` is not set; the browser fetches on visibility and again after a symbol/interval change.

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
