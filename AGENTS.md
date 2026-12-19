# Agent guide — kwwiki

Operating manual for coding agents. Read this before touching code.

## What this repo is

A contribution-analysis site for the Arabic Wikipedia Grand Competition. Current scope:

- **Eight pages plus machine routes in release:** `/` (المسابقات, the contests index), `/overview` (نظرة عامة, the dashboard), `/monitor` (مراقبة المسابقة), `/articles` (المقالات), `/users` (المستخدمون), `/indices` (المؤشرات), `/compare` (مقارنة), and the footer-only `/status`, sharing `templates/base.html`; the six-tab nav's «نظرة عامة» tab and the `/status` back link both point to `/overview`, while `/` is reached as the root URL and is not a tab; plus `/articles.csv`, `/healthz`, `/robots.txt`, `/sitemap.xml` and the six `/api/*` endpoints. Debug builds also serve `/__dev/version` for live reload.
- **Real data from three sources:** the Wiki Replica supplies participant revisions (MySQL), the Action API supplies participants/account metadata/reference counts, and SQLite stores everything. Web handlers read SQLite only; the sole wiki call the web process can make is one optional `siteinfo` request at startup with `ARWIKI_PROBE=1`.
- **Five-minute refresh:** `kwwiki refresh` (Toolforge scheduled job, `src/refresh.rs`) writes revisions, refs and one snapshot row. `/api/home`, `/api/monitor`, `/api/series`, and `/api/user` serve JSON to the page scripts (the overview fetches `/api/home` immediately, the monitor table on visibility); pages render the snapshot through `SnapshotCache`. With no snapshot, pages show placeholders and empty states, never demo numbers.
- Inline app JavaScript exists on `/overview` (immediate `/api/home` load, range selector, folds, heatmap filters, participation tablist and SMA/Bollinger indicators with the seven-day trend, daily top list, rankings), `/monitor` (grouped filters, chips, density, search, header sorting, totals, saved views), `/articles` (chips copy and saved filters), `/users`/`/indices` (sidebar drawer/search, chart controls, `#stock-summary` and status), `/compare` (two-slot pickers, side swapping and CSV), and `/status` (polling). Debug builds add the reload poller described below.
- **Public GitHub repo:** `loka1/kwwiki`. The Toolforge build service clones it anonymously, so it must stay public.

## Read order

1. `AGENTS.md` (this file)
2. `README.md`
3. `docs/architecture.md`
4. The matching skill in `skills/` (index below)
5. The doc for the area you are changing

## Gates (definition of done)

Every change must pass all three, from the repo root:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

A change without its docs update is not done. A change that alters the route surface, styling, or query contract updates `docs/architecture.md`, `docs/design.md`, or `docs/queries.md` in the same commit.

## Hard rules

- **Multi-language UI (ar/en/fr/de).** Arabic (`ar`) is the default. Locale is selected by `?lang=ar|en|fr|de` (valid) or the `lang` cookie (`Path=/; Max-Age=31536000; SameSite=Lax`); precedence is query > cookie > default `ar`, and invalid values fall back to `ar` (never guess). No path prefixes. `ar` renders RTL; `en`/`fr`/`de` render LTR. Machine keys (status/range/metric/wiki-group keys, API JSON error keys, query param names, CSS classes/ids) remain stable; user-visible copy is localized.
- **Do not add routes, handlers, pages, or state, or change the database schema, unless the request explicitly asks.** The release route set is the eight pages, `/articles.csv`, `/healthz`, `/robots.txt`, `/sitemap.xml`, and `/api/{home,monitor,series,user,meta,status}`; the only debug route is `/__dev/version` (`#[cfg(debug_assertions)]`) and its poller in `base.html` behind `{% if live_reload %}`, kept out of release behavior. After adding a requested route, update `docs/architecture.md` and the smoke test.
- **Time ranges use `RangeKey`.** `?range=` accepts only `1h`, `6h`, `12h`, `1d`, `2d`, `3d`, `yesterday`, `1w`, `2w`, `1m`, `3m`, `all`; absent/blank/`today`/unknown keeps the surface default (overview today, articles and monitor all). UTC bounds and the `range_stats` shape are documented in `docs/architecture.md`; do not add aliases or per-surface parsers. Range statistics come from `revisions` per request; monitor's fixed counters come from the snapshot.
- **Allowed external assets are pinned and SRI-checked.** Exactly these: ApexCharts `4.7.0` on the overview page (`dist/apexcharts.min.js` + `dist/apexcharts.css`) and Lightweight Charts `4.2.0` on the users/indices and compare pages (`dist/lightweight-charts.standalone.production.js`), all from jsDelivr with `integrity="sha384-…"` and `crossorigin="anonymous"`; plus the Cairo webfont from Google Fonts (weights 400-700). Use exact versions, never a moving tag (`@4`, `@4.2`), keep the offline fallback text in the templates, and record the hash in `docs/design.md` § «External assets». If a tag fails its hash in a browser, revert that tag — never ship a broken page. Do not add other CDN assets.
- **CSS lives in `static/app.css`** and is inlined by the templates through `include_str!`. The only external stylesheets are Cairo (Google Fonts) and ApexCharts' jsDelivr stylesheet on `/overview`; do not add an asset route or any other stylesheet.
- **Cairo is the only font.** All text inherits `--font-sans`; chart options set `fontFamily: "Cairo, sans-serif"`. Do not introduce another family.
- **One Arabic counted-noun formatter.** Use `time::arabic_count` (1/2/3–10/11+ agreement, thousands separators through `format_num`) for «تعديل/مقالة» phrases; do not add a per-module copy.
- **Logical CSS properties only** (`margin-inline`, `padding-inline`, `border-block`, `text-align: start`). `left`/`right` are bugs in RTL.
- **Pages read the snapshot, not the wiki.** Handlers use `SnapshotCache::get()`; only `refresh` may call the replica or the Action API, apart from the optional `ARWIKI_PROBE=1` startup `siteinfo` probe. `data/home.json` holds labels/placeholders only; article rows come from the snapshot. `SnapshotCache` loads the stored snapshot at startup and then revalidates `snapshot.version` at most once per second: snapshot reads inside that window are memory-only, and the first request after it reloads a changed version (so `/api/meta.generated_at` may trail a refresh by up to 1 s). The attempt is stamped before the version query, so a database failure is retried once per window, not per request. The cache keeps the last good snapshot when a version read or payload deserialization fails (`Db::try_snapshot_version`); only a row that no longer exists may swap in the empty placeholder, so never replace this with `unwrap_or_default()`.
- **The refresh job and the web process share one SQLite file.** Do not add a second database or a second writer. Schema changes bump `SCHEMA_VERSION` and update `docs/architecture.md`; keep `journal_mode=TRUNCATE`/`busy_timeout` for NFS.
- **Lazy endpoints are part of the contract.** `/api/home` (with the scoped `?view=users` / `?view=user-articles&u=` variants), `/api/monitor`, `/api/series`, and `/api/user` return JSON; page HTML must still render its headings and controls without JavaScript. `/api/user` and `/api/series` keep JSON error bodies (404 `{"error":"not_found"}` for an unknown user, 500 `{"error":"internal"}` for a failed computation) without exposing internal detail; series results are cached by db identity + snapshot version + mode/symbol/interval/metric for 60 s (256 entries / 120k candles, user entries evicted before index entries), and the computation runs in `spawn_blocking`; an unknown user symbol returns an empty series without touching `revisions`, and invalid series mode/interval/metric is a JSON 400.
- **Use tokens from `:root`**; do not invent colors outside the token table.
- **API query parameters come from `docs/queries.md`.** Do not redesign a query inline.
- **Analysis thresholds come from `docs/analysis-plan.md`.** Do not tune them without updating that doc and its calibration caveat.
- **`ARABIC_WIKIPEDIA_GRAND_PLAN.md` is research input.** Never edit it; it is committed as-is.
- **No secrets in the repo.** No tokens, cookies, or personal data in fixtures.
- Tests belong next to the code they cover; the router/page tests live in `src/web/tests/` (declared by `src/web/mod.rs`; one module per surface, shared fixtures in `tests/support.rs`).
- **Rendered markup is pinned by tests.** The page tests assert exact rendered fragments — tab labels/hrefs, `id="m-search"`, `>التعديلات</th>`, `apexcharts@4` (a substring of the pinned `apexcharts@4.7.0`), the empty-state text, and locale markers where relevant. Keep those ids, labels and headers stable, or update the matching assertion in the same change when the UI intentionally moves; never delete or narrow a test to make a template edit pass. Locale behavior (default `ar`, valid `?lang=`, invalid fallback, cookie persistence, `Vary: cookie`, locale-varying ETag) is also pinned by tests.
- **Keep the global chrome contract.** The skip link to `main#main-content`, `aria-current="page"` on the active tab, the visible `:focus-visible` ring, the 44px mobile target floor, the 11px mobile text floor, the `html.sheet-open` scroll lock and Escape/focus-return on filter trays, and the reduced-motion/print rules are part of the UI. Do not remove them without an explicit request and a `docs/design.md` update.

## Module map

| Path | Responsibility |
|---|---|
| `src/main.rs` | tracing, SQLite open, `web` vs `refresh` subcommand, listener, shutdown; `ARWIKI_PROBE=1` builds a client only for its one `siteinfo` probe |
| `src/lib.rs` | `arwiki`, `articles`, `content`, `db`, `model`, `refresh`, `replica`, `series`, `time`, `web` |
| `src/web/mod.rs` | `AppState`, `SnapshotCache` with its one-second version revalidation window and last-good fallback, `MetaStatus`, query structs, locale query/cookie/ETag wiring, `router`, and the stable public surface `web::{AppState, SnapshotCache, router, *Template, *Query}` |
| `src/web/pages.rs` | eight server-rendered pages minus the `/status` surface that lives in `meta.rs` (contests index, overview, monitor, articles, users, indices, compare) plus `/articles.csv` and their view models |
| `src/web/api.rs` | lazy JSON endpoints under `/api/*` |
| `src/web/meta.rs` | crawl surface (`/robots.txt`, `/sitemap.xml`), `/healthz`, 404 fallback, `/status` page and data, debug reload version |
| `src/web/format.rs` | Localized counted phrases/gaps, number and CSV formatting, percent-encoding |
| `src/i18n.rs` | Locale resolution (`?lang=`/`lang` cookie/default), typed `Messages` catalogs (ar/en/fr/de), count forms, language switcher options |
| `src/web/tests/` | `#[cfg(test)]` router/page tests, one module per surface plus shared fixtures in `support.rs` |
| `src/model/mod.rs` | model root: re-exports `build_snapshot`, `ui_group`, `RangeKey`/`RangeActivity`/`RangeTotals`/`RangeUser` and every snapshot type; competition window constants |
| `src/model/snapshot.rs` | serializable `Snapshot`, user/article/event/daily/hour/group types and `Snapshot` helpers |
| `src/model/build.rs` | `build_snapshot` aggregation (per-user windows including `edits_month`, daily rows, the seven-day `daily_top` leaders) and `ui_group` precedence |
| `src/model/range.rs` | `RangeKey` parse/label/UTC bounds and range result shapes |
| `src/model/home.rs` | `Snapshot::home_content` builder |
| `src/model/tests.rs` | `#[cfg(test)]` snapshot/aggregation tests |
| `src/refresh.rs` | the five-minute API + replica → SQLite pipeline |
| `src/replica.rs` | Wiki Replica MySQL client and participant revision query |
| `src/series/mod.rs` | series root: private `aggregate` and `tests`; re-exports `compute` and defines `Candle`, `VolumePoint`, `SeriesMeta`, `SeriesResponse` |
| `src/series/aggregate.rs` | bucketing of stored revisions into OHLC candles and volume points |
| `src/series/tests.rs` | `#[cfg(test)]` interval/bucket tests |
| `src/db/mod.rs` | store root: `Db`/`DbResult`, open helpers, NFS pragmas, `path_from_env`; re-exports `SCHEMA_VERSION` and metadata TTL constants |
| `src/db/schema.rs` | `SCHEMA_VERSION` (the authoritative constant), DDL and idempotent migrations |
| `src/db/events.rs` | revision upserts/window scans, hourly buckets, refresh-run log |
| `src/db/ranges.rs` | `range_activity`/`first_event_ts` window queries |
| `src/db/metadata.rs` | `article_refs` cache, tombstones and TTL constants |
| `src/db/snapshots.rs` | snapshot save/load/version, including `try_snapshot_version` |
| `src/db/test_support.rs` | `#[cfg(test)]` shared fixtures |
| `src/arwiki/mod.rs` | Action API root: `ArwikiClient`, `API_URL`, shared client construction; re-exports `ArwikiClient`, `ApiResult`, `ArticleMetaBatch`, `General`, `parse_participants` |
| `src/arwiki/http.rs` | shared request/JSON plumbing for the Action API client |
| `src/arwiki/participants.rs` | participants list and account metadata (`list=users`) queries |
| `src/arwiki/articles.rs` | `siteinfo` and article metadata (refs, langlinks, images, categories, infobox) |
| `templates/base.html` | RTL shell, header/footer, Cairo link, inlined CSS |
| `templates/contests.html` | contests index: registered-competition list linking `/overview` plus a disabled «إضافة مسابقة» button and its hint |
| `templates/home.html` | `/overview` dashboard, range selector, heatmap/rankings inline script |
| `templates/monitor.html`, `articles.html`, `stock.html`, `compare.html`, `status.html` | monitor table, article list, user/index charts, comparison, system status |
| `static/app.css` | dark tokens, Cairo `--font-sans`, layout |
| `docs/` | architecture, queries, analysis design, design, runbook |
| `scripts/probe.sh` | one `usercontribs` query, prints counts and tags |
| `scripts/dev.sh` | cargo-watch loop |
| `data/ai_phrases.txt` | seed phrase list for the planned analysis |

`src/refresh.rs` and `src/replica.rs` stay single files (their size does not
justify a split); `src/arwiki/` and `src/series/` are the only split modules.

## Skills index

| Skill | Use for |
|---|---|
| `skills/kwwiki-dev` | build, run, test, module layout, where code goes |
| `skills/kwwiki-ui` | Arabic RTL skin, templates, tokens, browser verification |
| `skills/kwwiki-queries` | Action API + replica SQL contracts, refresh/cron, probe script |
| `skills/kwwiki-pipeline` | the refresh job, SQLite schema, lazy endpoints, production checks |

## Agents

| Agent | Use for |
|---|---|
| `agents/rust-reviewer.md` | reviewing Rust diffs: correctness, scope, clippy, tests |
| `agents/ui-reviewer.md` | reviewing the page: RTL, tokens, overflow, Arabic-only |
| `agents/data-pipeline-reviewer.md` | reviewing refresh/SQLite/snapshot/lazy-endpoint changes |

## Style

- Boring, explicit Rust; no clever abstractions for one call site.
- Templates stay logic-free; computation belongs in Rust.
- Prefer deleting code over adding layers.
