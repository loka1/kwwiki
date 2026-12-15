# kwwiki

Contribution analysis for the Arabic Wikipedia Grand Competition (Wikipedia:مسابقة ويكيبيديا العربية الكبرى) — built for the organizing and judging committees.

> **Status: live data.** The site reads a SQLite snapshot refreshed every five minutes from the Wiki Replica (`arwiki_p`), the MediaWiki Action API, and the local store. Pages load the snapshot; the overview fetches `/api/home` immediately for its progress, today vs yesterday, needs-attention, «خريطة الحرارة», participation (with its SMA/Bollinger chips and seven-day trend), rankings and daily tables, while the monitor table and user/index charts fetch JSON when their panel approaches the viewport or a control changes. Debug builds add `/__dev/version` so the page reloads after every edit. The site deploys to Toolforge on every merge to `main` with two web replicas (`replicas: 2`) so one pod keeps serving during a rollout; a forced rebuild measured ~4 s of connection churn and no 503s, after the single-replica rollout had shown ~67 s of 503s. A scheduled job runs the refresh (see [`docs/runbook.md`](docs/runbook.md)).

Live: <https://quarry-documentation.toolforge.org>

## Pages

| Route | Contents |
|---|---|
| `/` | the contests index: the «المسابقات» heading and a list of registered competitions from the static registry (`src/content.rs`: `Contest`, `contests()`), one card per contest with its name, period and status «نشطة», each card linking `/overview`; below the list a disabled «إضافة مسابقة» button and a hint linking developer لوقا on arwiki (adding a contest is a code/registry edit). The page renders no snapshot metrics, cards or charts — it is only the selector into `/overview`, and it is not one of the nav tabs (the nav's «نظرة عامة» tab and the `/status` back link point to `/overview`) |
| `/overview` | the dashboard: header metrics, today cards and today-scoped index cards («مقالات أُنشئت اليوم», «تعديلات اليوم», «تعديلات اليوم على المقالات القائمة», «مستخدمون نشطون اليوم», each change labelled «مقارنة بالأمس») from the snapshot, plus a «المدة» selector that switches the index cards, heatmap and participation chart to a `?range=` window while the other today-only sections stay annotated and a «حالة المقالات» selector (`all|live|redirected|deleted`) that filters the article lists, review, quality, streaks and records; «تقدم المسابقة», «خلاصة اليوم مقابل الأمس», «تحتاج اهتمامًا» (fewest known refs, then smallest size), «خريطة الحرارة» with its inline filter tray (search, scope الكل/حسب القواعد/«الأكثر تغيرًا»/«الأكثر نشاطًا»/«الأقل نشاطًا», wiki groups, size, metric, color, minimum today's edits, change threshold), «نبض المجموعات» from real wiki groups, participation bars with SMA/Bollinger indicator chips and a «اتجاه آخر 7 أيام» chart from the `daily` series, four rankings, daily activity, quality, «أفضل المشاركين» as a daily-only table of up to seven rows (date, top editor + edits, top creator + articles), «نشاط الساعة» (48 ascending UTC hourly buckets of edits and articles as bars, with editors in a collapsible table), recent articles and the feature rows «سلاسل النشاط» / «أرقام قياسية خلال المسابقة» / «وافدون جدد» / «مقالات تحتاج مراجعة» load from a single `/api/home` payload that fires immediately on script start (skeletons only until it resolves); the review panel links to ascending refs/categories sorts since no zero filter exists |
| `/monitor` | filterable/sortable table from `/api/monitor` (with `?status=all|live|redirected|deleted` filtering article columns and rows) with 19 data columns (المستخدم/المجموعة/وتيرة plus edits 5, articles 5, gaps 2, summary 4) after a leading «تحديد» selection column, whose user-name cell stays pinned while the table scrolls. The table is a named `role="region"` scroll area with a screen-reader caption and scoped header cells; every sortable `th[data-key]` holds a real `.sort-btn` and the active column carries `aria-sort` (name/group ascending, numeric descending, toggled by a second click). Filters compose over user scope (الكل/حسب القواعد/«الأكثر تغيرًا» with stored key `observer`/الأكثر نشاطًا/الأقل نشاطًا), the contest-group subfilter shown under «حسب القواعد», wiki group, «الفترة» (`edits_1h/6h/24h/72h/yesterday/7d`, the rolling `12h/2d/2w/1m/3m` from `/api/home?range=<key>`, and `all`), pace (صاعدة/مستقرة/هادئة), minimum last-hour edits and search. The gaps group is «متوسط الفاصل (تعديل)» (بين التعديلات) and «متوسط الفاصل (مقالة)» (بين المقالات). «الأعمدة» hides column groups. Grouped radio rows carry `role="group"` Arabic labels and every saved-view delete button has a per-view `aria-label` («حذف العرض: <name>»). «العروض المحفوظة» saves named search/preset/column/filter combinations in `kwwiki.monitor.views.v4` with a default view (v1–v3 views load and migrate on read), and exports/imports the list as a version-4 JSON file (version-3 files migrate; merge by name or replace all). «تنزيل CSV» exports the filtered, sorted rows with column parity over the data columns, and «تحديث» refetches. The rolling `12h`/`2d`/`2w`/`1m`/`3m` options lazily fetch `/api/home?range=<key>` once per key; the month option always comes from that endpoint, so users without seven-day activity still appear. The «تحديد» checkbox column is not a data column: «الأعمدة», «تنزيل CSV» and saved views never include it. Picking is capped at two users — a third box is refused and the bar says «يمكن تحديد مستخدمين اثنين فقط للمقارنة.». One pick shows «اختر مستخدمًا آخر للمقارنة»; two reveal «قارن المحددين» linking to `/compare?mode=user&a=<first>&b=<second>` in pick order. Selection is keyed by user name, so it survives sorting and «تحديث», but presets, a user-scope change and applying a saved view clear it. Arrow keys move between rows, Enter opens the user, `c` copies the focused row as TSV (clipboard with textarea fallback). A derived «وتيرة» badge compares the last hour with the 24-hour hourly average: ≥1.5 صاعدة, ≤0.5 هادئة, else مستقرة |
| `/articles` | a server-rendered «الفترة» strip (`range=1h/6h/12h/1d/2d/3d/yesterday/1w/2w/1m/3m/all`, default all) plus server-side filters (`status=all|live|redirected|deleted`, default all; `q` over title/creator, `creator`, `min_bytes`, `min_refs`, `min_images`, `min_categories`, `has_langlinks`/`has_infobox`/`has_refs` flags, `sort=created/title/bytes/edits/refs/langlinks/images/categories`, `dir`) over creations in pages of 25/50/100/200, with filter-preserving الأولى/السابقة/التالية/الأخيرة and page-jump controls, «عرض x–y من n» position lines, metadata and status columns (الحالة «قائمة/محوّلة/محذوفة», other wikis, images, categories, «معلومات» infobox, «الفاصل عن المقالة السابقة» gap بين المقالات) where «معلومات» renders «نعم»/«لا»/«—» (present, known absent, not collected) and `—` elsewhere means not collected yet, a filtered summary strip (count, bytes, average refs, average gap), an active-filter chip row that removes one filter per chip, «نسخ رابط التصفية» with a manual fallback, «مسح الكل», and distinct no-results and empty states. «التصفيات المحفوظة» stores the current query string minus `page` under a name in `kwwiki.articles.filters.v1` (`localStorage`), applies an entry as a link back to `/articles?<filters>&page=1`, and deletes it with ×; an entry shows its count of non-default filters, saving an existing name replaces it, and no saved filter is auto-applied on page load. «تصدير CSV» uses the same filters and sorts, dropping paging |
| `/articles.csv` | UTF-8 BOM + CRLF CSV of the same `range`/filters/sort as `/articles` (14 Arabic headers including «الحالة», timestamped filename, at most 10,000 rows; `X-Truncated` and `X-Total-Rows` report the cap). Text fields beginning with `=`, `+`, `-`, `@`, tab or CR are quoted and prefixed with `'` so a spreadsheet cannot evaluate them as formulas |
| `/compare` | `/compare?mode=user\|index&a=…&b=…&i=…&m=…&status=…` overlays two participants or two indices on one line chart from two `/api/series` fetches (article-status filter included in the series queries); percent-from-first-close is the default view with an absolute toggle and a «الفرق (ب − أ)» table (first value, current, change %, high, low). Unknown sides are canonicalized (exact then case-insensitive), a never renders the same symbol as b, and defaults are the first two accepted participants or the first two indices. With no usable pair the shell reads «لا يوجد مشاركون صالحون للمقارنة في البيانات المحمّلة بعد؛ ستظهر المقارنة بعد أول تحديث.» (participants) or «لا توجد مؤشرات صالحة للمقارنة بعد؛ ستظهر المقارنة بعد أول تحديث.» (indices); one empty side reads «لا توجد بيانات كافية للطرف أ («…») بعد؛ يُعرض الطرف ب وحده.» (or the mirrored ب/أ sentence), and both empty read «لا توجد بيانات كافية للمقارنة بعد؛ لم تُسجَّل أي تعديلات لأي من الطرفين.». Each picker search matches the English key and the visible Arabic label, and the canonical URL plus both pickers' hrefs are synced before the two series fetches. «تبديل الطرفين» swaps أ and ب live — picker heads/highlights, legend keys, chart colors (side أ keeps `--c1`, side ب keeps `--c2`, so the entities trade colors), the server-rendered participant table (columns and mirrored deltas) and every «ب − أ» delta — and rewrites the canonical URL; a modifier or middle click instead follows the server-rendered swapped href, which already preserves `mode`, `i` and `m`. «نسخ رابط المقارنة» is hidden until JavaScript runs and copies the absolute canonical `/compare?mode=…&a=…&b=…&i=…[&m=…]` URL through the Clipboard API on a secure context, otherwise a revealed readonly input plus `execCommand("copy")` with an aria-live status. «تنزيل CSV» exports the loaded comparison rows as UTF-8 BOM + CRLF with Arabic headers |
| `/users` | searchable sidebar sortable by name, total edits or today's edits (counts from the projected `/api/home?view=users&status=…`), the «حالة المقالات» filter applied to sidebar counts, user-articles panel, summary cards and chart series, arwiki user-page and contributions links, summary cards from `/api/user`, a latest-articles panel that lazy-loads `/api/home?view=user-articles&u=…`, and 5-minute-default stock charts from `/api/series` opening on the «المقالات المنشأة» metric, with SMA, EMA 9/21, VWAP, Bollinger(20, 2σ), RSI(14), ATR(14), volume and log toggles, price lines/trend lines/rectangles with undo (Ctrl+Z) and PNG snapshot export, range presets (`?r=`), copied view links and a «تنزيل CSV» of the loaded candles. The time and indicator controls sit above the chart, the sidebar search is a compact 18rem-max control, and an `#stock-summary` strip above the chart shows total edits (summed volume), created articles (cumulative close − open) and average edits per bucket; when the chart shows another metric, one extra `/api/series?metric=articles` request fills the creation count. With no participants the page reads «لا يوجد مستخدمون في هذه اللقطة بعد؛ ستظهر القائمة بعد أول تحديث.»; a selected user with no chart points shows «لا توجد بيانات كافية لهذا المستخدم بعد؛ ستظهر بعد أول تحديث.», unknown `?u=` is rewritten to the first listed user, and the latest-articles panel reads «لا بيانات لعرض المقالات.» with no selection or «لا مقالات مسجلة لهذا المستخدم بعد.» when the user has no creation |
| `/indices` | eleven cumulative competition indices with a one-line description each and a sidebar grouped into المحتوى/المجتمع/الجودة, as 5-minute-default stock charts sharing the same indicators, article-status filter, drawing/undo tools, snapshot export, range presets, copy-view control and loaded-candle CSV export |
| `/status` | read-only system page reachable from the footer («حالة النظام»), deliberately not one of the nav tabs: freshness chip, two grouped rows of cards — «اللقطة الحالية» (snapshot age/ISO time, participants, article creations, schema version) and «التحديث والفحص» (last `refresh_runs` outcome with status/finish/duration, data source, `/healthz` link) — plus the local «آخر فحص للصفحة» time. The cards poll `/api/status` every 60 s and re-render in place with a 1-second countdown; without a snapshot every count is `—` and the chip reads «بانتظار أول تحديث» |
| `/api/status` | JSON contract behind `/status`: `now`, `generated_at`, `age_s`, `stale`, `articles_total`, `participants_total`, `schema_version`, and the last `refresh` (`finished_at`, `status`, `duration_s`, never its free-form detail). `stale` is true when there is no snapshot **or** `age_s` ≥ 300; the status surface's 5-minute window is deliberately stricter than the shell's 15-minute chip |
| `/healthz` | plain health check |
| `/robots.txt` | `User-agent: *`, `Allow: /`, then `Disallow:` lines for `/api/`, `/articles.csv` and `/healthz`, a blank line and one `Sitemap:` line pointing at the canonical origin; plain text, no HTML shell, so crawlers index the eight pages and skip the machine surfaces |
| `/sitemap.xml` | sitemap.org 0.9 `urlset` with the eight public documents in sitemap order (`/`, `/overview`, `/monitor`, `/articles`, `/users`, `/indices`, `/compare`, `/status`), each with an absolute `<loc>` and a `<lastmod>` from the snapshot `generated_at`; `/api/*`, `/articles.csv`, `/healthz`, `/robots.txt` and the 404 stay out; HEAD-safe |

### Usability and accessibility

Every page shares the sticky header + tab chrome with a first-tab skip link,
`aria-current` on the active tab, visible focus rings, a 44px mobile control
floor and an 11px mobile text floor, plus reduced-motion/print rules. On phones
the stat strip scrolls with a visible scrollbar, edge fade and per-stat snap.
The overview drops the old jump nav:
its orientation line, daily-only «أفضل المشاركين» table (7 days, quiet days
marked «—»), participation SMA/Bollinger chips and «اتجاه آخر 7 أيام» chart,
and collapsible secondary sections with live count pills all load from the one
immediate `/api/home` fetch; heatmap labels appear only when they fit.
`/articles` puts rare filters behind «فلاتر متقدمة» with a reset, pins the
table header and gives empty results a hint and a reset link. `/monitor` groups
its filters (radio sets carry `role="group"` labels), mirrors active ones as
removable chips, sorts through real header buttons with `aria-sort`, names its
table region with a screen-reader caption, labels each saved-view delete
(«حذف العرض: <name>»), adds a «مريح/مكثف» density switch (stored under
`kwwiki.monitor.density`) and keeps the comparison bar pinned; saved views stay
on `kwwiki.monitor.views.v4`. `/users` and `/indices` add a collapsible
searchable sidebar, a compact search field, chart controls above the chart, an
`#stock-summary` strip and one loading/empty/error pill under the chart;
`/status` groups its cards into snapshot and pipeline sections and shows the
local last-check time. Control edges use the higher-contrast
`--control-border` token, disclosure chevrons are decorative `mask` boxes kept
out of the accessible name, nested subfilters open as side flyouts on desktop
and inline on mobile, the mobile sheet closes when focus leaves it, locks page
scroll while open (scrollbar-compensated, released on close or breakpoint), and
Escape closes overview/monitor trays with focus back on the summary; the
participation switch is a proper tablist. `/articles` and `/monitor` tables
are keyboard-scrollable named regions with screen-reader captions;
`/compare`'s «تبديل» is a neutral transparent control between the two tinted
pickers; the monitor's gap columns use tabular figures and its sticky rows are
offset from measured chrome heights; the selected user/index row stays
transparent (accent inline edge, not a fill).

### Time ranges

The overview, article and monitor surfaces share one `?range=` vocabulary
(`1h`, `6h`, `12h`, `1d`, `2d`, `3d`, `yesterday`, `1w`, `2w`, `1m`, `3m`, `all`) with inclusive UTC
bounds: the rolling keys end at request time, `yesterday` is the previous UTC
calendar day, and `all` starts at the first stored revision. An absent, blank,
`today` or unknown value keeps the surface default — the overview shows today, while
`/articles` and `/monitor` show everything. The overview offers all twelve keys in a «المدة» selector above the cards and writes
the choice to `?range=`; its index cards, heatmap and participation chart
switch to the window, the remaining sections stay as server-rendered and say
either «هذا القسم يعرض بيانات اليوم فقط» (data really is today-only) or
«هذا القسم لا يتغير مع المدة المختارة», and the change-based colour and
threshold controls are disabled because `range_stats` has no yesterday
columns. `/articles` filters creations by `created_ts` and keeps the window in
its pager, chips, saved filters and CSV export; `/monitor` filters rows by the
matching edit counter (`edits_1h/6h/24h/72h/yesterday/7d`; the rolling
`12h`/`2d`/`2w`/`1m`/`3m` counters are fetched lazily from
`/api/home?range=<key>&stats_only=1` once per key, and the month option always
comes from that endpoint). Full key/bounds/API details are in
[`docs/architecture.md`](docs/architecture.md#time-ranges).

`/api/home?range=<key>` returns the normal payload plus `range` and
`range_stats` (`key`, inclusive `since`/`until`, `totals`, `users` with
`edits`/`articles`/`bytes`/`net`); `stats_only=1` returns only these fields
(a few hundred bytes instead of the full payload), and the fields are absent
for the default view. `status=all|live|redirected|deleted` filters `/api/home`, `/api/series` and range stats by the page's current state (`all` default; unknown is a JSON 400 on APIs). `?view=users` returns only the four sidebar columns
(`name`, `articles_total`, `edits_total`, `edits_today`), while
`?view=user-articles&u=<name>` returns that participant's article rows; any
other `view` is a JSON 400.

`/api/series?…&to=<unix seconds>&count=<2–2000>` pages the stock candles:
`to` is the window end (default now, clamped to now, `≤ 0` or malformed → 400),
`count` defaults to 96 and the minute-rounded `to` plus `count` are part of the per-process 60 s cache key,
while `meta.generated_at` stays the server clock.

Monitor saved views live only in the browser (`localStorage`). «تصدير العروض»
downloads them as `kwwiki-monitor-views-YYYYMMDD-HHMM.json` (version 4, with an
`exported_at` stamp and each view's `range`); «استيراد العروض» restores such a
file (or migrates a version-3 one), either merging into the current list by view
name or replacing it entirely.

The stock (`/users`, `/indices`) and `/compare` «تنزيل CSV» buttons export
client-side from the rows already loaded for each page's «عرض البيانات كجدول»
disclosure, so the file and the table never diverge. Both write UTF-8 with a BOM
and CRLF, Arabic headers, and unformatted numbers (stock: two decimals;
compare: one decimal for percent rows, three for absolute rows); fields with a
comma, quote or line break are quoted. Filenames are
`kwwiki-<symbol>-<interval>-<metric>-<YYYYMMDD-HHMM>.csv` for stock and
`kwwiki-compare-<a>-<b>-<metric>-<scale>-<interval>-<YYYYMMDD-HHMM>.csv` for
compare: Arabic letters are transliterated to Latin, other non-alphanumerics
collapse to hyphens, each part is capped at 40 characters, and an empty part
falls back to its role name (`symbol`, `a`, `metric`, …). The button is disabled
until loaded rows exist and disables again whenever the table is cleared (still
loading, empty period, fetch failure).

Every page server-renders the header countdown and footer last-update/source,
then polls `/api/meta` every 60 s; the footer maps `replica+api` to «قاعدة
بيانات المسابقة وواجهة ويكيبيديا», `demo` to «بيانات تجريبية», and any other
key to itself, and a snapshot older than 15 minutes shows the
«بيانات قديمة» chip. HTML and JSON are gzip/brotli compressed (~80% smaller)
and carry `Cache-Control: no-cache`; `/healthz` gets neither.

### Not found and page metadata

Unknown paths render the Arabic 404 page (`templates/404.html`) inside the site
shell with its own title «الصفحة غير موجودة»: the attempted path is
percent-decoded, HTML-escaped and shown in an LTR monospace pill, and the page
links to the root and the site sections. `/api/*` stays machine-readable — an unmatched API
path returns `404` with `{"error":"not_found"}` and never HTML. `HEAD` keeps the
404 status and sends no body; an unmatched non-API method (for example `POST /`)
gets the HTML page with a 404 status. Every page also declares a description,
dark `theme-color`, `color-scheme`, Open Graph title/description/type and an
inline base64 SVG favicon (data URI), so no `/favicon.ico` request is made.

`/robots.txt` and `/sitemap.xml` are generated by the app, not by the Toolforge
platform: the origin's default robots file is only replaced once a build
containing the routes is live, so a pre-rollout pod still serves the platform
default. The sitemap covers the eight documents in sitemap order (`/status`
is footer-only but still a public document); `/api/*`, `/articles.csv`,
`/healthz`, `/robots.txt` and the 404 stay out, and `<lastmod>` is the snapshot
`generated_at` or absent without a snapshot. Robots allows `/` so those eight
pages stay indexable, but disallows the JSON endpoints (`/api/`), the CSV
export and the health probe: they are machine surfaces with no search value,
and keeping crawlers off them avoids indexing stale JSON or CSV snapshots.
Neither route renders the HTML shell, and both answer `HEAD` with a `200` and
no body.

## Quick start

```bash
./scripts/dev.sh
# http://127.0.0.1:8000
```

Requires `cargo-watch` (`cargo install cargo-watch`). Without a snapshot the UI
shows placeholder values («—») and empty states; it never invents numbers. To see
real data locally, run `refresh` on Toolforge and copy the SQLite file (see the
runbook).

Refresh the data (on Toolforge or a host with replica credentials):

```bash
cargo run -- refresh
# INFO kwwiki: refresh finished participants=131 events=1589 articles=317 ...
```

## Data sources

1. **Wiki Replica** (`arwiki_p`) — participant revision rows: timestamp, page,
   parent, size deltas, creation flag. Queried only by `refresh`.
2. **MediaWiki Action API** — participant list, account registration/groups,
   and cached article metadata: `<ref` count, langlinks, images, categories and
   infobox flag (six-hour TTL).
3. **SQLite** — the durable cache: `revisions`, `article_refs`, one `snapshot`
   row, `refresh_runs`. The web process reads this file only; its
   `SnapshotCache` revalidates the stored version at most once per second
   (snapshot reads inside that window are memory-only), loads a changed snapshot
   in the request that sees it, and keeps serving the last good snapshot if a
   reload or payload deserialization fails; only a deleted row yields the empty
   placeholder.

Every five minutes a Toolforge scheduled job runs `kwwiki refresh`; requests
never wait on MySQL or the wiki. See [`docs/architecture.md`](docs/architecture.md)
and [`docs/queries.md`](docs/queries.md).

## Environment

| Variable | Default | Meaning |
|---|---|---|
| `PORT` | `8000` | port when `BIND` is unset |
| `BIND` | `0.0.0.0:$PORT` | full listen address |
| `RUST_LOG` | `info` | tracing filter |
| `DB_PATH` | `data/kwwiki.db`; Toolforge `$TOOL_DATA_DIR/kwwiki/kwwiki.sqlite3` | SQLite file |
| `TOOL_REPLICA_USER` / `TOOL_REPLICA_PASSWORD` | from `~/replica.my.cnf` | replica credentials |
| `REPLICA_HOST` / `REPLICA_DB` / `REPLICA_PORT` | `arwiki.analytics.db.svc.wikimedia.cloud` / `arwiki_p` / `3306` | replica target |
| `ARWIKI_PROBE` | unset | `1` logs one `siteinfo` round trip at startup; the client is built lazily for that probe and is not stored in `AppState` |

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

Crawl surface smoke check against the live site:

```bash
curl -sS https://quarry-documentation.toolforge.org/robots.txt
curl -sS https://quarry-documentation.toolforge.org/sitemap.xml | grep -c '<url>'  # 8
```

## What is here

- `src/main.rs` — `web` and `refresh` subcommands, SQLite open, gzip/brotli + `Cache-Control` middleware, listener.
- `src/web/` — the web surface split by responsibility: `mod.rs` (state, snapshot cache, query structs, router and the public surface that keeps `web::{AppState, SnapshotCache, router, *Template, *Query}` stable), `pages.rs` (seven pages and `/articles.csv`), `api.rs` (lazy `/api/*` JSON), `meta.rs` (crawl surface, `/healthz`, 404, `/status`), `format.rs` (Arabic/number/CSV formatting) and `tests/` (one test module per surface, shared fixtures in `support.rs`).
- `src/refresh.rs`, `src/replica.rs`, `src/arwiki/` — the refresh pipeline; `arwiki/` is `mod.rs` (client root and re-exports), `http.rs` (request/JSON plumbing), `participants.rs` (participants and account metadata) and `articles.rs` (`siteinfo` and article metadata).
- `src/model/` — snapshot types and aggregation: `snapshot.rs` (rows/events), `build.rs` (per-user windows including `edits_month`, wiki-group and daily aggregates, and the seven-day `daily_top` leaders), `range.rs` (`RangeKey` windows), `home.rs` (`HomeContent`), with `mod.rs` as the only public import path.
- `src/db/` — SQLite store: `mod.rs` (handle, NFS pragmas, path), `schema.rs` (`SCHEMA_VERSION`, DDL/migrations), `events.rs`, `ranges.rs`, `metadata.rs` (article-ref cache) and `snapshots.rs`.
- `src/series/` — lazy OHLC aggregation: `mod.rs` (types and re-exports `compute`, `Candle`, `VolumePoint`, `SeriesMeta`, `SeriesResponse`), `aggregate.rs` (bucketing) and `tests.rs`.
- `templates/` — Arabic-only RTL pages; inline progressive scripts.
- `static/app.css` — dark tokens, Cairo, layout, status/loading states.
- `docs/` — architecture, queries, analysis design, UI rules, runbook.
- `skills/`, `AGENTS.md`, `agents/` — operating instructions for coding agents.

`ARABIC_WIKIPEDIA_GRAND_PLAN.md` at the repo root is the research snapshot; do
not edit it.

## Credits

- **Developer:** لوقا — <https://ar.wikipedia.org/wiki/مستخدم:لوقا>
- **Bot:** LokasBot — <https://ar.wikipedia.org/wiki/مستخدم:LokasBot>
- **X:** [@lokas7755](https://x.com/lokas7755)
- **Repository:** <https://github.com/loka1/kwwiki>

## License

kwwiki is free software, licensed under the **GNU General Public License v3.0
or later** (`GPL-3.0-or-later`). The full text is in [`LICENSE`](LICENSE); the
same identifier, description, repository and homepage are declared in
`Cargo.toml` and mirrored in the GitHub repository metadata (description,
topics, GPL-3.0 license).

## Docs

- [`docs/architecture.md`](docs/architecture.md)
- [`docs/queries.md`](docs/queries.md)
- [`docs/analysis-plan.md`](docs/analysis-plan.md)
- [`docs/design.md`](docs/design.md)
- [`docs/runbook.md`](docs/runbook.md)
