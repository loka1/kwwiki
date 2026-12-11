# Architecture

## Request flow

```mermaid
flowchart LR
  client[Browser] --> axum["axum router<br/>src/web.rs"]
  axum --> pages["five SSR pages"]
  axum --> api["lazy JSON<br/>/api/home, /api/monitor, /api/series,<br/>/api/user, /api/meta"]
  base["base.html shell<br/>1 s countdown"] --> api
  cache["SnapshotCache<br/>version check"] --> axum
  db[(SQLite<br/>snapshot + revisions)] --> cache
  pages --> base["Askama + base.html<br/>inlined CSS"]
  api --> db
```

One release binary. Each page renders from an immutable snapshot in
`web::SnapshotCache`. The cache reads `snapshot.version` on every request and
deserializes the JSON only after the refresh job writes a new version. Heavy
wiki queries never run in a request.

Two tower-http layers wrap the router in `src/main.rs`: a `CompressionLayer`
(gzip + brotli) for bodies ≥512 bytes that skips already-encoded responses,
images, event streams, non-2xx statuses and `/healthz`, and a `cache_control`
middleware that stamps `Cache-Control: no-cache` on every response except
`/healthz`. HTML and JSON bodies measure roughly 80% smaller on the wire; both
headers apply to the snapshot pages and all `/api/*` endpoints.

The shell (`templates/base.html`) server-renders the header countdown and the
footer update line, then the inline script ticks the countdown every second and
re-polls `/api/meta` every 60 s; a failed poll retries after 10 s while a
snapshot is present. The countdown is anchored to `generated_at + 300 s`, so it
shows «التحديث القادم بعد mm:ss», switches to «جارٍ التحديث…» when overdue, and
«بانتظار أول تحديث» without a snapshot. A snapshot older than 15 minutes
(three missed runs) is flagged `stale`; the footer then shows the «بيانات قديمة»
chip.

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
not an automated verdict. «نبض المجموعات» lists the real MediaWiki groups
aggregated from each participant's `wiki_groups`.

Two feature rows follow, also fed by `/api/home`: «سلاسل النشاط» ranks
consecutive days with at least one created article (min two days; only streaks
whose latest creation is in the last data day or the day before), «أرقام قياسية
اليوم» shows the window's peak daily articles/edits/editors/bytes plus the
longest article and highest ref count, «وافدون جدد» lists participants whose
first stored contribution falls on the last data day, and «مقالات تحتاج
مراجعة» lists articles with a known zero ref or category count. Because the
articles page has no zero/max metadata filter, that panel's links open
`/articles?sort=refs&dir=asc` and `/articles?sort=categories&dir=asc`.

An inline filter tray sits above the heatmap: user-name search, scope
(all/rules/watch/observer/top/low), a wiki-group subfilter shown for «حسب
القواعد» and built from the `groups` payload, size big/small against the median,
the area metric, change-vs-size coloring, a minimum today's-edit count and an
up/down change threshold. It also shows the active-filter count with «مسح الكل»
and «إغلاق». Filtering repaints the treemap client-side; it never refetches.
Every lazy panel ships a loading placeholder (`progress.is-loading` or
`.skeleton` blocks) and `aria-busy="true"`, and a failed `/api/home` replaces
each panel with one shared error message.

**`/monitor`.** The 18-column table filters by user scope, contest group
(`accepted|new|admin|reviewer`), size bucket, 24-hour change and name, and sorts
by any column. «الأعمدة» toggles four column groups — edits (5), articles (5),
gaps (2), summary (4) — persisted in `localStorage` under
`kwwiki.monitor.columns`; base columns المستخدم/المجموعة always stay. «تنزيل
CSV» exports the currently filtered and sorted rows with only the visible
column groups (UTF-8 BOM, CRLF, timestamped filename). «تحديث» force-refetches
`/api/monitor`; the presets «الأكثر نشاطًا اليوم», «جدد» and «بلا نشاط اليوم»
set scope/group/size filters in one click. The line above the table shows the
last `generated_at` (server-rendered from the snapshot, then refreshed from the
endpoint).

**Stock pages (`/users`, `/indices`).** Both default to the 5-minute interval
over `/api/series`; `?i=` selects another interval and the range tabs
(`?r=1h|1d|3d|1w|1M|all`) pick the closest interval and cap the visible bars
inside the 96-bucket response, while «ملاءمة» clears the range. Candles, line
and area are shared, with SMA 9/21, EMA 9/21, VWAP, Bollinger(20, 2σ) on by
default, optional RSI(14)/ATR(14), volume and log-scale toggles. The chart box
carries a crosshair legend (time, selected metric, open/high/low/close, volume,
plus Bollinger/RSI/ATR cells that appear only when enabled) and a
visible-range high/low row. «نسخ رابط العرض» copies the canonical
`?u/&i/&r` URL (with a readonly fallback input) and `R` refetches the current
series unless a field is focused. A failed fetch hides the legend and leaves
`#chart-status` with the error, while a thin top `#load-bar` and the in-chart
pill mark loading and the legend is hidden during the request.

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
`min_bytes`, `min_refs`, `min_images`, `min_categories`, the flags
`has_langlinks`/`has_infobox`/`has_refs` (active only when sent as `1`; the
first and third require a known count > 0, the second a known infobox), `sort`
(`created|title|bytes|edits|refs|langlinks|images|categories`) and `dir`
(`asc|desc`). Unknown sort values fall back to creation date and an unknown
direction to the sort's natural default (newest first, titles A→Z). `min_refs`,
`min_images` and `min_categories` never match an uncollected (`—`) count.
Metadata sorts keep `—` last in both directions. `per_page` accepts
25/50/100/200 (default 100); `?page=` is clamped after filtering, and the pager
links plus the page-jump form carry the active filters (including the flags and
`per_page`) as a percent-encoded suffix. An empty result distinguishes «لا
نتائج مطابقة للتصفية» (the snapshot has articles, the filters matched none)
from «لا مقالات بعد» (no articles at all). There is no zero/max metadata
filter, which is why the home review panel links to ascending `refs` and
`categories` sorts instead.

Metadata columns — «ويكيات أخرى» (langlinks), «صور» (images), «تصنيفات»
(categories), «معلومات» (infobox) and «الفاصل عن السابق» (the gap to the same
creator's previous creation) — come from the Action API metadata cache
(`prop=revisions|langlinks|images|categories`). Unknown counts render `—`,
infobox renders «نعم» only when present, and a first article shows «أول مقالة».

## Refresh loop (every five minutes)

```mermaid
flowchart LR
  cron["Toolforge scheduled job<br/>kwwiki refresh"] --> api["Action API<br/>participants, users,<br/>article metadata"]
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
2. Batch `list=users` (50 per request) for registration, edit count and raw
   `groups` (stored as `wiki_groups` on each user row).
3. Query the replica for every participant revision in namespace 0 from
   `2026-12-10T00:00:00Z` to now. The actor filter comes from the participant
   list, so the scan is small.
4. Upsert revisions into SQLite (`rev_id` primary key; deletions are not
   reconciled, which is acceptable for this competition window).
5. Fetch article metadata for creations whose `article_refs` row is missing,
   incomplete, or older than six hours: one
   `prop=revisions|langlinks|images|categories` request per ≤50 titles with
   `lllimit/imlimit/cllimit=max`, `rvslots=main` and the usual `maxlag=5` +
   150 ms spacing. It yields `<ref` count, infobox detection and the three list
   counts. Pages the API reports with `pageid: null` (deleted between the
   replica pass and the query) are tombstoned via `missing_at`: fresh
   tombstones are skipped, and one older than seven days is retried once,
   clearing the tombstone on success or restamping it if the page is still
   missing. List continuation is **not** followed, so counts are capped at the
   API list limit.
6. Build one `Snapshot` (per-user windows/gaps, today/yesterday, daily series,
   wiki-group aggregates, article rows with `prev_gap_s`) and write it to the
   `snapshot` table.

If the replica or participant fetch fails, the job exits non-zero and the old
snapshot stays live. A failed metadata batch only keeps the previous cached
values. The footer shows the snapshot timestamp and source.

## SQLite schema (version 4)

| Table | Contents |
|---|---|
| `revisions` | `rev_id`, user, unix timestamp, page id/title, parent id, size, previous size, delta, creation/minor flags; indexes on `(user, ts)`, `ts`, `page_id` |
| `article_refs` | page id, nullable `<ref` count, `langlinks`, `images`, `categories`, `infobox`, nullable `missing_at` tombstone, `updated_at`; refreshed after six hours |
| `snapshot` | one row: monotonically increasing `version`, `generated_at`, `source`, JSON payload |
| `refresh_runs` | start/finish, status, source, detail for the cron log |
| `meta` | `schema_version` and small key/value state |

Version 3 added the nullable metadata columns; version 4 adds the nullable
`missing_at` tombstone. `CREATE TABLE IF NOT EXISTS` cannot add columns, so
startup checks `PRAGMA table_info(article_refs)` and runs one `ALTER TABLE ...
ADD COLUMN` per missing column before stamping `schema_version=4`. The migration
is idempotent and runs in both `web` and `refresh` (each opens the DB through
`Db::open`). `metadata_needed` skips tombstones younger than seven days
(`MISSING_RETRY_S`) and retries an older one once; `save_metadata` clears the
tombstone on success, while a still-missing page is restamped.

The snapshot is the page contract; `revisions` powers the lazy candlestick
endpoint. Old revision rows are kept: the window is short and a full re-query
would be more expensive than the storage.

## Snapshot model

- `users[]` carries the contest status and a UI `group`, the raw
  `wiki_groups` from `usprop=groups`, the windowed counters and
  today/yesterday aggregates.
- `groups[]` is no longer contest status: it aggregates real MediaWiki groups
  across participants. Implicit `*`/`user` are skipped; known groups appear in
  `WIKI_GROUP_LABELS` precedence (إداريون، بيروقراطيون، مراجعون، …) with summed
  today/yesterday edits and created articles, and any remaining group follows
  alphabetically under its raw key. This is the «نبض المجموعات» and heatmap
  wiki-group subfilter source.
- The UI `group` used by the monitor group filter has its own precedence:
  `sysop` → admin, then `editor|reviewer|rollbacker|patroller` → reviewer, then
  status `new`, else accepted.
- `articles[]` carries the metadata columns (`langlinks`, `images`,
  `categories`, `infobox`) as optionals plus `prev_gap_s`, the seconds since the
  same creator's previous creation (first article = none).

## Lazy endpoints

| Route | Returns |
|---|---|
| `/api/meta` | `generated_at`, `source`, `participants_total`, `articles_total`, `stale` — the header/footer status contract |
| `/api/home` | snapshot timestamp/source, `window_start`/`window_end`, users (with `wiki_groups`), wiki groups, daily rows, and article rows (with metadata + `prev_gap_s`) used by the progress panel, today-vs-yesterday table, needs-attention list, heatmap, pulse, participation, rankings, daily chart, quality panel, streaks, records, arrivals, review-flag list, recent-articles table, user sidebar sort and user latest-articles panel |
| `/api/monitor` | `generated_at`, `source` and the 18 monitor fields per participant (the table's «آخر تحديث» line) |
| `/api/series?mode=user\|index&symbol=…&interval=…&metric=…` | OHLC candles + volume, computed from `revisions` on demand (edits, articles, bytes, net, ratios, and the cumulative `newEditors`, `creationShare`, `avgBytes` indices) |
| `/api/user?u=…` | one participant row for the stock-page summary cards |

All five return JSON, never HTML, and read only SQLite (the snapshot or revision
rows). They carry `Cache-Control: no-cache` and are gzip/brotli compressed when
the client accepts it. `/api/meta` is polled by the shell every 60 s; page
sections fetch on visibility, and `/api/series` again after a
symbol/interval/metric change.

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | tracing, SQLite open, `web` vs `refresh` subcommand, compression + `Cache-Control` middleware, listener, shutdown |
| `src/lib.rs` | modules: `arwiki`, `articles`, `content`, `db`, `model`, `refresh`, `replica`, `series`, `time`, `web` |
| `src/model.rs` | shared snapshot/event/row types; per-user aggregation, wiki-group aggregates, daily series, `HomeContent` builder |
| `src/refresh.rs` | the five-minute pipeline (API + replica → SQLite → snapshot) |
| `src/replica.rs` | MySQL connection (env or `~/replica.my.cnf`), participant revision query |
| `src/arwiki.rs` | Action API: participants, account metadata (`wiki_groups`), article metadata (refs, langlinks, images, categories, infobox) |
| `src/series.rs` | lazy candlestick/volume aggregation |
| `src/db.rs` | schema/migrations, event upserts, snapshot cache reads, metadata cache/needs, run log |
| `src/web.rs` | `AppState`, `SnapshotCache`, router, pages, JSON endpoints, tests |
| `src/content.rs` | page labels + placeholder values (`data/home.json`) |
| `src/articles.rs` | default `/articles` page size (100); `per_page` also accepts 25/50/200 |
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
- The release route surface is the five pages, `/healthz`, and the five
  `/api/*` endpoints (`meta`, `home`, `monitor`, `series`, `user`); debug adds
  `/__dev/version`.
