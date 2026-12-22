# Architecture

## Request flow

```mermaid
flowchart LR
  client[Browser] --> axum["axum router<br/>src/web/mod.rs"]
  axum --> pages["eight SSR pages<br/>+ /articles.csv"]
  axum --> api["lazy JSON<br/>/api/home, /api/monitor, /api/series,<br/>/api/user, /api/meta, /api/status"]
  axum --> nf["fallback<br/>HTML 404; JSON 404 on /api/*"]
  axum --> crawl["/robots.txt<br/>allow pages, block /api/<br/>/sitemap.xml<br/>urlset"]
  base["base.html shell<br/>1 s countdown"] --> api
  cache["SnapshotCache<br/>1 s version window"] --> axum
  cache --> crawl
  db[(SQLite<br/>snapshot + revisions)] --> cache
  pages --> base["Askama + base.html<br/>inlined CSS"]
  api --> db
```

One release binary. Each page (and the `/articles.csv` download) renders from
an immutable snapshot in `web::SnapshotCache`. The process loads the stored
snapshot at startup and starts its revalidation window with it, so the first
request already serves real data. When no snapshot exists at startup the window
starts expired, so the first request checks the version once instead of holding
the empty placeholder for a second. `SnapshotCache::get` then trusts a version
check for one second (`VERSION_REVALIDATE_EVERY`): every `SnapshotCache::get`
inside that window returns the cached `Arc` without touching SQLite, and the first
request after it reads the stored `snapshot.version` once — at most one indexed
version read per second per process after its startup load. The JSON is
deserialized only when the version actually changed, and the reload completes in
that same request, so a snapshot written between requests is picked up as soon
as the window expires rather than at the next five-minute refresh. The attempt
is stamped before the query, so a failed version read (or a failed payload load)
is retried once per window instead of on every request and the cached snapshot
is served meanwhile.
The tradeoff is a version lag of at most one second: a request inside the
window can render the previous snapshot version, which is invisible in practice
because the data itself is rewritten only every five minutes.
`Db::try_snapshot_version` distinguishes an absent row (`Ok(None)`, served as
the empty placeholder snapshot) from a failed read: on a read error the cache
logs a warning and keeps serving the last good snapshot, and a version whose
payload fails to deserialize is not installed. The failed version is retried at
the next one-second check (the cached version is left untouched), so the site
keeps the last good data until a load succeeds instead of blanking. Only a row
that no longer exists replaces the cached copy with the empty snapshot. The
same guarantee applies at runtime; at process start a corrupt or unreadable
payload still starts empty and is logged. Handlers read SQLite only —
no wiki or replica query runs in a request; `/api/series` computation, the
`/api/home` snapshot/range payload, and the `/status` + `/api/status`
snapshot/backup/refresh reads move to blocking threads so SQLite and NFS work
never holds a Tokio worker (see Lazy endpoints).

The crawl surface is two fixed documents that never render the shell.
`/robots.txt` is a constant file: `Allow: /` keeps the eight pages indexable and
three `Disallow:` lines (`/api/`, `/articles.csv`, `/healthz`) keep crawlers off
the machine surfaces; it ends in a `Sitemap:` pointer. `/sitemap.xml` writes one
`<url>` per entry of `SITEMAP_PATHS`, all against the constant `SITE_ORIGIN`.
The sitemap reads `SnapshotCache` only to stamp `lastmod` with the live
`generated_at`, so it shares the same one-second revalidation window as every
page (usually no SQLite read at all) and runs no wiki query; when no snapshot is
live it omits the tag entirely. Both
routes go through axum's `get`, which answers `HEAD` with a `200` and an empty
body; neither is in the `/api/*` JSON branch and neither is part of the 404
fallback.

Two tower-http layers wrap the router in `src/main.rs`: a `CompressionLayer`
(gzip + brotli) for bodies ≥512 bytes that skips already-encoded responses,
images, event streams, non-2xx statuses and `/healthz`, and a `cache_control`
middleware that stamps `Cache-Control: no-cache` on every response except
`/healthz`, and a `page_etag` middleware that answers `If-None-Match` with
`304` for the seven snapshot pages (`/`, `/overview`, `/monitor`, `/articles`,
`/users`, `/indices`, `/compare`). The validator hashes a build fingerprint (FNV-1a over `src/`, `templates/`,
`static/app.css`, `data/home.json`, `Cargo.toml`, `Cargo.lock` and `build.rs`),
the snapshot generation time, its stale bit, the resolved UI locale, and the full URI, so it is identical across
replicas of one commit while a deploy, a different query, or a different locale never reuses a stale
page. Localized page responses emit `Vary: cookie`; a valid explicit `?lang=` also sets the `lang` cookie (`Path=/; Max-Age=31536000; SameSite=Lax`).
`/articles` with a rolling `range` is excluded because its rows follow
wall-clock time; `/status` and `/api/*` keep `no-cache` without an ETag. HTML and JSON bodies measure roughly 80% smaller on the wire;
the headers apply to the snapshot pages and all `/api/*` endpoints.

A router middleware (`security_headers` in `src/web/mod.rs`) adds five
conservative headers to every response — pages, `/api/*`, `/articles.csv`, the
crawl files, `/healthz` and both fallbacks: `X-Content-Type-Options: nosniff`,
`Referrer-Policy: strict-origin-when-cross-origin`, `X-Frame-Options:
SAMEORIGIN`, `Permissions-Policy: camera=(), microphone=(), geolocation=()` and
`Cross-Origin-Opener-Policy: same-origin`. It inserts a header only when the
response does not already carry it, so a handler's own value wins and
`Content-Type` is never touched. There is deliberately no
`Content-Security-Policy` (pages inline their CSS and script and load
ApexCharts/Lightweight Charts from jsDelivr) and no
`Strict-Transport-Security` (Toolforge terminates TLS in front of the process,
so the scheme it sees is not authoritative). At the Toolforge edge
`Permissions-Policy` is replaced with `browsing-topics=()`, so the app's
camera/microphone/geolocation policy does not reach clients; the edge also adds
its own HSTS and a report-only CSP, while the four other app headers pass
through unchanged.

Unmatched paths and methods go through `not_found`, wired as both
`Router::fallback` and `method_not_allowed_fallback`. A path equal to `/api` or
starting with `/api/` stays machine-readable: `404` with
`Content-Type: application/json` and the exact body
`{"error":"not_found"}`. Every other path, and every unsupported non-API method
(for example `POST /`), renders `NotFoundTemplate` from `templates/404.html`
extended from the base shell with `active_tab = ""` and the title «الصفحة غير
موجودة». `display_path` percent-decodes the attempted URI (malformed escapes
stay literal), Askama escapes it for HTML, and the template shows it in an LTR
monospace pill above links back to the root and the site sections. The page renders from
`SnapshotCache` and the editable labels, so its header countdown, footer status
and nav match any other page. `HEAD` is handled first and returns `404` with an
empty body for both the HTML and JSON branches. The router's 404 is a non-2xx
response, so the compression predicate skips it; `Cache-Control: no-cache`
still applies.

The head of `templates/base.html` is shared by every page: viewport, a
`description`, `theme-color` `#070b10` (`id="meta-theme-color"`, updated
immediately by the boot script), `color-scheme dark light`, Open Graph
`website`/`site_name`/title/description, an inline base64 SVG favicon (bars +
signal dot mark) as a `data:` URI, a tiny boot script that applies the stored
theme (`localStorage["kwwiki.theme"]`, valid values
`dark|light|sepia|contrast`, fallback `dark`) as `data-theme` on `<html>` before
first paint, and a `<title>` block — «مرصد المسابقة — تحليل مساهمات ويكيبيديا
العربية الكبرى» by default, overridden per page and with «الصفحة غير موجودة» on
the 404 page. The brand lockup («مرصد المسابقة», localized via
`brand_name`/`brand_tagline`) appears in the header and footer. There is no asset
route and no `/favicon.ico` handler; the data URI means the browser never
requests one.

The shell (`templates/base.html`) also renders the shared header theme switcher
(`details.theme-switcher`, four `data-theme-option` buttons with `aria-pressed`,
localized labels from `src/i18n.rs`; the visible current label is selected by
CSS from `data-theme`, with a visually hidden aria prefix). Its script applies
the stored theme, persists choices in `localStorage["kwwiki.theme"]`, keeps tabs
in sync via the `storage` event, updates `meta-theme-color`, and dispatches
`kwwiki:themechange` on `document` so page charts re-read the `--chart-*` /
`--heat-*` tokens. Print media forces the light token set for every theme.

The shell (`templates/base.html`) server-renders the header countdown and the
footer update line, then the inline script ticks the countdown every second and
re-polls `/api/meta` every 60 s; a failed poll retries after 10 s while a
snapshot is present. The countdown is anchored to `generated_at + 300 s`, so it
shows «التحديث القادم بعد mm:ss», switches to «جارٍ التحديث…» when overdue, and
«بانتظار أول تحديث» without a snapshot. A snapshot older than 15 minutes
(three missed runs) is flagged `stale`; the footer then shows the «بيانات قديمة»
chip.

The header strip and six-tab nav sit inside `.site-chrome`, a sticky opaque band
whose runtime height is exposed as `--m-chrome-h` (the monitor selection bar
pins below it). The header starts with the brand lockup (tagline hidden ≤1500px,
mark-only ≤520px) followed by the stats strip and theme/language menus. At
≤1100px where the stats strip can overflow it shows a thin scrollbar, a
direction-aware inline-end mask fade and per-stat scroll snap. At ≤700px the
tabs stay one horizontally scrollable 44px row (keeping the chrome roughly two
controls tall), while every tapped control gets a 44px floor (including
`/articles`' export/reset targets, menu options and the monitor row checkbox)
and visible text is floored at 11px. `<html>` sets `scroll-padding-block-start`
(8rem at ≤700px) so anchor and skip-link landings clear the chrome. While a
mobile filter sheet is open, `base.html` adds `html.sheet-open` to lock page
scroll (with scrollbar compensation) and releases it on close or breakpoint
change; Escape closes the deepest home/monitor filter and returns focus to its
`summary`. The skip link targets `main#main-content`; the active tab carries
`aria-current="page"`. The visual/token contract is in `docs/design.md`.

The contests index ships no page script and renders only the shell and the
registry list. The overview and the monitor table have different load paths. The overview
starts its one memoized `/api/home` fetch as soon as the inline script runs, so
the charts and the daily leaderboard leave their skeletons without waiting for
a scroll; later `IntersectionObserver` hooks (`.progress-panel`, `.heatmap`,
`.dual-row`, `.help-row`, `.triple-row`, `#sec-top`) re-call the same guarded
loader and are no-ops after the first fetch. The monitor table stays **lazy**:
its HTML ships the headings, filters and controls, then an
`IntersectionObserver` fetches `/api/monitor` with `rootMargin: 200px`.
`/users` and `/indices` fetch `/api/series`
for the selected symbol/interval/metric and paged window (`to`/`count`); `/users` also fetches `/api/user` for
the summary cards and `/api/home` once for the sidebar sort counts and the
latest-articles table. `/compare` fetches `/api/series` twice in parallel (one
per side) and memoizes each response by mode/symbol/interval/metric while the
page stays open. All are cached in the page.

## Pages

**`/` (contests index).** A static selector, not the dashboard: the
«المسابقات» heading, a one-line note and one card per registered competition
from the static registry (`src/content.rs`: `Contest`, `contests()`), each card
showing the contest name, period and status «نشطة» and linking `/overview`.
Below the list is a disabled «إضافة مسابقة» button and a hint that links
developer لوقا on arwiki. The page renders the shell only — no snapshot
metrics, cards or charts — and there is no schema, no route and no runtime
write path: adding a contest is a code/registry edit. It is not a nav tab; the
nav's «نظرة عامة» tab and the `/status` back link both target `/overview`.

**`/overview` (dashboard).** The dashboard keeps the former home content and
scripts. Its header metrics, today cards and index cards render from
the snapshot; the four index cards are today-scoped («مقالات أُنشئت اليوم»,
«تعديلات اليوم», «تعديلات اليوم على المقالات القائمة», «مستخدمون نشطون اليوم»)
and label their signed change «مقارنة بالأمس». A «المدة» selector above the
cards switches the overview to `1h`/`6h`/`12h`/`1d`/`2d`/`3d`/`yesterday`/`1w`/`2w`/`1m`/`3m`/`all`;
the four index cards, heatmap and participation chart then read the window's
`range_stats`, while the today-only sections keep their server-rendered
snapshot and say «هذا القسم يعرض بيانات اليوم فقط» and the other fixed
sections say «هذا القسم لا يتغير مع المدة المختارة» (full contract under
[Time ranges](#time-ranges)). The rest loads from `/api/home` immediately. «تقدم المسابقة» derives the
day number, elapsed percent and remaining days from `window_start`,
`window_end` (the refresh's run start clamped to `COMPETITION_END`, 2027-01-30) and the
fixed deadline. «خلاصة اليوم مقابل الأمس» compares the last two `daily` rows on
edits, created articles, active editors and added bytes, showing `—` when
yesterday has no row. «تحتاج اهتمامًا» lists up to eight created articles with a
known ref count, fewest refs first then smallest size, as a human-review hint,
not an automated verdict. «نبض المجموعات» lists the real MediaWiki groups
aggregated from each participant's `wiki_groups`. «أفضل المشاركين» is daily-only:
a table of up to seven rows from the snapshot's `daily_top` (newest first), one row per
UTC day with that day's top editor and edit count and its top article creator
and creation count. A quiet day stays in the list with «—» in both leader cells,
and equal counts break ties by name. The participation panel pairs its ranked
bars with two indicator chips — a moving-average overlay (7-period by default;
a stored 14-period preference is honored) and a Bollinger 20-period ±2σ band,
persisted in `localStorage` —
and a «اتجاه آخر 7 أيام» chart drawn from the `daily` series; the trend
re-renders on load, participation-tab switches, range changes and indicator
toggles rather than keeping its loading placeholder.

Above the cards, a muted orientation line explains what the page contains.
The «حالة المقالات» selector next to «المدة» sends `?status=all|live|redirected|deleted`
to `/api/home` (the value is also persisted in the URL as `?status=` and kept
when the range changes). The API returns only matching rows in `articles` plus
`article_status_counts`; the recent-articles table, «تحتاج اهتمامًا», the
review-flags list, quality cards, streaks and records use that filtered list
and show the shared status pill, while non-article activity sections stay
unchanged. The selector note says exactly which sections it scopes.
Secondary blocks — اليوم مقابل الأمس والمراجعة, سلاسل النشاط والأرقام القياسية,
الوافدون الجدد والمراجعات and لوحات التصنيف — are native
`<details class="fold">` open in the server markup, so they work without
JavaScript; with the script they collapse at ≤760px and reopen on wider
viewports. Fold headers and the recent-articles heading carry count pills
(`data-count`) filled after paint with the number of rendered, non-placeholder
items; an empty list shows «—» and an «لا عناصر» aria-label.

Two feature rows follow, also fed by `/api/home`: «سلاسل النشاط» ranks
consecutive days with at least one created article (min two days; a streak
counts as current only when its latest creation is on the snapshot's latest
data day, not merely the day before), «أرقام قياسية خلال المسابقة» shows the window's
peak daily articles/edits/editors/bytes plus the longest article and highest
ref count, «وافدون جدد» lists participants whose
first stored contribution falls on the last data day, and «مقالات تحتاج
مراجعة» lists articles with a known zero ref or category count. Because the
articles page has no zero/max metadata filter, that panel's links open
`/articles?sort=refs&dir=asc` and `/articles?sort=categories&dir=asc`.

An inline filter tray sits above the «خريطة الحرارة»: user-name search, scope
(all/rules/changed/top/low; «الأكثر تغيرًا» is the `changed` option, taking the
top three by absolute percent change of the selected metric today vs yesterday,
while «الأكثر نشاطًا» and «الأقل نشاطًا» take the top three by the selected
metric), a wiki-group subfilter shown for «حسب القواعد» and built from the
`groups` payload, size big/small against the median,
the area metric, change-vs-size coloring, a minimum today's-edit count and an
up/down change threshold. Each filter trigger carries its own active-count
badge and the tray reports the counted active-filter total with «مسح» and
«إغلاق»;
«مسح» restores the defaults and is disabled at zero filters. Filtering repaints
the treemap client-side; it never refetches.
Treemap tiles share one roving tab stop: after each repaint exactly one tile
carries `tabindex="0"` and every other tile `-1`; focusing a tile makes it the
stop, arrow keys move to the nearest tile in that physical direction inside the
current row/column band, and Home/End jump to the first/last tile. The stop is
recomputed after a resize or repaint. Tile labels are size-aware: each SVG
label is searched back to its tile, then marked `data-heat-fit="full|name|none"`.
A tile under 52×30, one too short for the chosen label size, or one whose name
cannot fit at the 10px floor hides the whole label (`none`); the count is shown
only when the whole «name · count» string fits (`full`); otherwise the label
keeps the name and recentres it over the tile (`name`). Only
`visibility`/`opacity` change, never the text or `display`, so the exact-text
tile pairing, `aria-label` and `title` survive.
Labels scale 10–26px by tile area and use weight 600 from 16px.

The «نشاط الساعة» panel after the quality cards reads the `hours` array from the
same `/api/home` payload: 48 ascending UTC buckets (`t` = hour start in Unix
seconds), ending with the current partial hour. `edits` counts every stored
revision for that hour and therefore includes creations, `articles` counts only
rows with `creation = 1`, and `editors` counts distinct users. The ApexCharts
bar chart draws edits and articles over the 48 categories, labels every third
hour (date at UTC midnight), annotates the newest bucket «الآن», and sits in a
horizontal `.activity-scroll`; below 560px the chart keeps a 640px inline size
so bars stay wider than a sliver. A «عرض البيانات كجدول» disclosure mirrors the
chart with the newest hour first (columns الساعة UTC/تعديلات/مقالات/محررون).
The chart box is focusable (`role="group"`, `tabindex="0"`) and its
`aria-label` reports the window totals, peak hour and current hour; it starts
with «جارٍ تحميل البيانات», shows «لا نشاط مسجل في آخر 48 ساعة.» with an empty
table row when every bucket is zero, and shares the single `/api/home` error
message on failure. A failing hourly SQL query is logged and yields an empty
`hours` array, which renders that same empty state instead of failing the whole
payload.

Every data panel ships a loading placeholder (`progress.is-loading` or
`.skeleton` blocks) and `aria-busy="true"`, and a failed `/api/home` replaces
each panel with one shared error message. `aria-busy` is cleared as each panel
paints; a pending range request keeps the heatmap/participation placeholders
instead of painting today's numbers under the wrong duration. Each remaining
section then carries one of the two range notes — «هذا القسم يعرض بيانات اليوم
فقط» for the truly today-only ones or «هذا القسم لا يتغير مع المدة المختارة»
for the fixed ones.

**`/monitor`.** The 19-data-column table (preceded by a leading «تحديد»
selection column) filters by user scope
(all/rules/«الأكثر تغيرًا»/top/low; the visible «الأكثر تغيرًا» option keeps the
stored key `observer`, and no watchlist scope is offered), the contest group
subfilter (`accepted|new|admin|reviewer`, shown only under «حسب القواعد»), wiki
group (distinct `wiki_groups` keys across loaded rows, labelled in Arabic), a
«الفترة» period filter, pace bucket (صاعدة/مستقرة/هادئة), a minimum
last-hour edit count (`edits_1h`, 0 = off), size bucket, 24-hour change and
name, and sorts by any column through a real `.sort-btn` inside each sortable
`th[data-key]`. The active header toggles ascending/descending and carries
`aria-sort`; name/group start ascending while numeric columns start descending.
The table is a named scroll region (`role="region"`, `aria-label`, `tabindex="0"`)
with a screen-reader `<caption>` and `scope="col|colgroup"` header cells.
«الأكثر نشاطًا» and «الأقل نشاطًا» keep the top
five by `edits_24h`; «الأكثر تغيرًا» keeps the top five by absolute
`change_24h`. An article-status `<select>` (`all|live|redirected|deleted`)
sends `/api/monitor?status=…`; the API recomputes each row's article-column
counts (`articles_total`, today/yesterday, 1h/6h/24h/7d) from snapshot
articles of that status and drops users with none, while edit columns stay
all-status. Filters compose; the footer totals and count
reflect the filtered set. The leading «تحديد» selection column and the base
المستخدم/المجموعة columns are never toggleable; «الأعمدة» toggles
five groups — «الوتيرة» (1), edits (5), articles (5), gaps (2) and summary (4)
— persisted in `localStorage` under `kwwiki.monitor.columns`. The «وتيرة» cell
is derived client-side: last-hour edits divided by the 24-hour hourly average,
with ≥1.5 «صاعدة», ≤0.5 «هادئة», and the rest «مستقرة»; a zero 24-hour base
shows «صاعدة» when the last hour has activity and «هادئة» otherwise.

«الفترة» is a single-select filter over one row counter per option:
`1h`→`edits_1h`, `6h`→`edits_6h`, `1d`→`edits_24h`, `3d`→`edits_72h`,
`yesterday`→`edits_yesterday`, `1w`→`edits_7d`, and `all`→`edits_total`
(no filter). The rolling `12h`/`2d`/`2w`/`1m`/`3m` options have no snapshot
column: the page lazily fetches `/api/home?range=<key>` once per key and uses
that per-user edit count instead, so the 30-day option includes users with no
seven-day activity. A non-`all` selection keeps only rows with a positive count
in that field, composes with every other filter, and feeds the
totals/CSV/«نسخ أسماء المعروضين». `edits_72h` and `edits_yesterday` ship in
`/api/monitor`; the page repairs a legacy snapshot whose 72-hour counts are all
zero but whose seven-day counts are not from `/api/home?range=3d`. The
snapshot-backed counters therefore lag by up to one refresh, unlike the request-time
range statistics above.

Each row starts with a «تحديد» checkbox that is not a data column: it is absent
from «الأعمدة», «تنزيل CSV» and saved views. At most two users can be picked; a
third check is undone and the inline bar prints «يمكن تحديد مستخدمين اثنين فقط
للمقارنة.». With one pick the bar shows «اختر مستخدمًا آخر للمقارنة»; with two it
reveals «قارن المحددين», an inline link to
`/compare?mode=user&a=<first>&b=<second>` in pick order. Picked rows carry
`.row-selected`, and the selection is keyed by user name, so re-sorting and
«تحديث» keep it. Presets, a user-scope change and applying a saved view call
`clearSelection()`. The sticky user-name cell is `nth-child(2)` (tbody `td`,
header first-row `th`, footer `th`) because the selection column precedes it;
the selection cells themselves are not sticky.

The filter tray is grouped into labelled clusters — بحث، الفترة، المجموعات،
مؤشرات — each expanding to full width while one of its menus is open, and the
active filters are mirrored as removable `.filter-chip` buttons under the
updated line plus «مسح الكل»; clicking a chip clears just that filter and
re-renders. A «مريح/مكثف» density switch (`aria-pressed`) adds/removes
`#monitor-table.dense`, persists in `localStorage` under
`kwwiki.monitor.density` and defaults to «مريح»; both sticky header rows sit
at a runtime `--m-page-offset` (the site-chrome overlap, raised to the bottom
of a visible compare bar + 4px), the second adding the runtime-measured
`--m-head-h` so font/density changes cannot leave a gap, with a `--surface-2`
band masking the vacated offset. The selection bar is sticky at
`calc(var(--m-chrome-h) + 0.35rem)`, keeping «قارن المحددين» reachable while a
long table scrolls.
Grouped radio rows live in `.check-group` elements with `role="group"` and an
Arabic label (the import mode is a `role="radiogroup"`), and every saved-view
delete button carries a per-view `aria-label` («حذف العرض: <name>») beside its
title. This is presentation-only: saved views keep the same
`kwwiki.monitor.views.v4` schema and no migration or version bump ships with
the wave.

«العروض المحفوظة» stores named views (search text, active preset, the
per-group column checkboxes, the user scope and its contest groups,
size/change buckets, the selected wiki groups, the «الفترة» range, the pace
bucket and the minimum last-hour edits) plus a default id in `localStorage` key
`kwwiki.monitor.views.v4`; views saved under `.v3`, `.v2` or `.v1` still load
(missing population filters fall back to the preset, missing
group/pace/minimum-edit filters default to off, and an older view without a
period opens on «الكل») and are rewritten as v4 on read. The default view is
applied on page load, saving with an existing name overwrites it, and «×»
deletes. A stored scope outside the allow-list (including the removed `watch`)
loads as «الكل». «تصدير العروض» downloads the whole list as pretty-printed
JSON named `kwwiki-monitor-views-YYYYMMDD-HHMM.json` (local time):
`{version: 4, exported_at: <ISO timestamp>, views: [...]}` where each view
carries `id`, `name`, `search`, `preset`, `columns`, `scope`, `scopeGroups`,
`size`, `change`, the wiki groups under `wikiGroups`, `pace`, `range` and
`min1h`. The default id is not part of the payload. The default view applied at startup
keeps the explicit `kwwiki.monitor.columns` state, so a column choice survives a
reload; clicking a view still applies that view's saved columns. A view never
stores the «تحديد» picks; applying a view clears them. «استيراد العروض» reads a picked
`.json` file as UTF-8 and requires `version` to be `4` or `3` (v3 files migrate
with `range: all`) and `views` to be an array; every entry must be an object
with a non-blank `name` and correctly typed optional fields (`id`, `search`,
`scope`, `change`, `preset` strings or `null`; `columns` an object whose values
are all booleans; `scopeGroups` and `size` string arrays or `null`;
`wikiGroups` and `groups` string arrays; `pace` one of `all|up|flat|quiet`;
`range` one of the documented keys; `min1h` a finite number ≥ 0). A malformed
or unsupported file changes nothing and shows one Arabic message in the tray's
`role="alert"` line («ملف JSON غير صالح…», «بنية الملف غير صحيحة…», «إصدار
الملف غير مدعوم؛ المطلوب الإصدار 4 (أو 3 للترحيل).» or «عرض غير صالح في
الملف…»). `wikiGroups` is the exported name for the internal `groups` field
and wins when both are present; other unknown fields are dropped and each view
is normalized exactly like a stored one. «دمج بالأسماء» (default) replaces an
existing view with the same name in place (keeping its id), reassigns an
incoming id that collides with a different view, and appends the rest;
«استبدال الكل» swaps the whole list, reassigning duplicate incoming ids.
Import never selects a default view: the current default id survives only if
that view still exists afterwards, otherwise it is cleared. «تنزيل CSV» exports the currently
filtered and sorted rows with exactly the visible column groups (so «الوتيرة»
appears only while its group is on) and never the «تحديد» column — the CSV
begins with المستخدم/المجموعة — UTF-8 BOM, CRLF, Arabic headers and raw
cells (counts without thousands separators, `moving_7d` to one decimal, last
edit as `YYYY-MM-DD HH:MM UTC`, pace as its Arabic label) under a
`monitor-YYYYMMDD-HHMM.csv` local-time filename; before rows load it appends
«البيانات لم تُحمَّل بعد» to the status line instead of downloading.
«نسخ أسماء المعروضين» copies the filtered names. Rows are
keyboard-navigable: arrow keys move focus,
Enter follows the user link, and `c` copies the focused row as tab-separated
text through the clipboard API with a selectable textarea fallback. «تحديث»
force-refetches `/api/monitor`; the presets «الأكثر نشاطًا اليوم», «جدد» and
«بلا نشاط اليوم» set scope/group/size filters in one click and reset the wiki
group, pace and minimum-edit filters to their neutral values. The line above the
table shows the last `generated_at` (server-rendered from the snapshot, then
refreshed from the endpoint).

**Stock pages (`/users`, `/indices`).** Both pages carry the «حالة المقالات»
selector (`?status=all|live|redirected|deleted`, default `all`) in the chart
controls. It is passed to `/api/series` (which filters stored events by the
page's current `article_refs` status; pages with no status row count as live),
to `/api/home?view=users` and `view=user-articles`, to `/api/home?range=…&stats_only=1`
for sidebar range counts, and to `/api/user` summary cards; cache keys include
the status. User-article rows render the shared status pill. Both default to
the 5-minute interval over `/api/series`; dropdowns and the matching button rows select `?i=`
(1m/5m/10m/15m/1h/2h/1d/1w/1M), `?r=` (1h/6h/12h/1d/2d/3d/1w/2w/1M/3m/all) and
the chart type (candles/Heikin-Ashi/bars/line/area). Range and interval are
independent: a finite range requests `count = ceil(rangeSeconds / intervalSeconds)`
clamped to 2–2000, `all` requests 2000, and no range keeps the 96-bucket
default. «ملاءمة» refits the loaded window without changing «الفترة» or «الفاصل».
Candle windows are explicit: the pages can ask for older/newer history by
sending `to` (Unix seconds) and `count` (2–2000, default 96) with the
mode/symbol/interval/metric, so a range preset never forces the candle
interval; `to` defaults to now, a future `to` clamps to now, and each distinct
window is cached separately. The «أقدم»/«أحدث» buttons shift `to` by the range
(or by the loaded bucket span) and persist it as `?e=` when off-now. Drawing
tools overlay horizontal price lines, trend lines and rectangles on an SVG
layer, reprojected after zoom/pan/resize; `مسح الكل` clears both drawings and
price lines. Candles, line
and area are shared, with SMA 9/21, EMA 9/21, VWAP, Bollinger(20, 2σ) on by
default, optional RSI(14)/ATR(14), volume and log-scale toggles. The chart box
carries a crosshair legend (time, selected metric, open/high/low/close, volume,
plus Bollinger/RSI/ATR cells that appear only when enabled) and a
visible-range high/low row. «نسخ رابط العرض» copies the canonical `u/i/r/m/e`
URL (`e` is the panned window end) (with a readonly fallback input); `m` is the user metric — `articles`
(default), `edits`, `bytes`, `net` or `perArticle` — and index pages omit it
because the symbol is the metric. Both pages open on «المقالات المنشأة»
(`articles`); the time and indicator controls sit above the chart and the
sidebar search is a compact 2.25rem control capped at 18rem. An
`#stock-summary` strip above the chart reports the active range's total edits
(summed `volume`), created articles (last close minus the close/open balance
before the first visible bucket on the cumulative `articles` series) and average
edits per bucket. The summary always needs `articles`, so when the chart shows
another metric the page issues one extra
`/api/series?metric=articles` request for the same symbol/interval and caches
it; if that auxiliary request fails the article count reads «—» and the caption
adds «تعذّر جلب عدّاد المقالات». `R` refetches the current series unless a
field is focused. A failed fetch hides the legend and leaves
`#chart-status` with the error; the same pill carries `is-loading`,
`is-empty` or `is-error` (accent pulse / dashed / danger border), while a thin
top `#load-bar` and the in-chart pill mark loading and the legend is hidden
during the request. A «تنزيل CSV»
button beside «نسخ رابط العرض» exports exactly the rows built for the
«عرض البيانات كجدول» disclosure, so the file and table never diverge: seven
columns (الوقت UTC، افتتاح، أعلى، أدنى، إغلاق، the active metric's close value،
الحجم) with raw numbers rounded to two decimals, a blank volume when the bucket
has none, and no indicator values. The file is UTF-8 with a BOM and CRLF, quotes
fields containing comma/quote/line break, and is named
`kwwiki-<symbol>-<interval>-<metric>-<YYYYMMDD-HHMM>.csv` in UTC. Filename parts
transliterate Arabic letters to Latin, drop unmapped Arabic characters, collapse
other non-alphanumerics to hyphens, trim, cap at 40 characters, and fall back to
`symbol`/`interval`/`metric` when empty. The button starts disabled and is
disabled again whenever the table is cleared (loading, empty period, failure);
it enables only after loaded candles produce at least one row.

Time-control changes are ordered and reflected immediately: every
range/interval/metric/«ملاءمة» click calls `syncUrl()` (canonical
`u/i/r/m/e`) before `load()`, so the address bar, copy link and picker targets
describe the view being fetched. `load()` increments a request sequence even
when it serves from the in-page cache, and the `/api/user` summary cards keep
their own sequence; a response for a superseded symbol/interval/metric is
dropped. `syncUrl()` also rewrites the URL on the initial `apply()`, and an
unknown `?u=` is canonicalized to the selected fallback before any fetch. At
≤1000px the sidebar is a drawer: it starts collapsed, its toggle shows the
symbol count and `aria-expanded`, it unfolds in place rather than overlaying
the chart, and a pick folds it again with focus returned to the toggle. The
search hides non-matches with «لا توجد نتائج مطابقة.», while Up/Down wrap
through the visible links, Home/End jump to the edges, Down from the search
field enters the list and Escape clears the filter. A roving tabindex keeps only
one sidebar row in the tab order, so Tab reaches the chart controls without
walking every participant; arrows/Home/End move the roving stop.

**`/users`.** A stock-style page over the participant list: searchable sidebar
plus three sort toggles — name (Arabic collation), total edits, today's edits —
whose counts (`edits_total`, `edits_today`) come from the scoped
`/api/home?view=users` payload (four projected fields per participant);
numeric sorts start descending, name ascending. The selected user's
«صفحة المستخدم» and «مساهماته» links point at arwiki and follow the selection,
as do the `/api/user` summary cards, the `/api/series?mode=user` chart and the
«أحدث مقالات المستخدم» panel: it fetches that creator's rows from
`/api/home?view=user-articles&u=<name>`, caches them per participant, and shows
the newest eight. With no participants the sidebar reads
«لا يوجد مستخدمون في هذه اللقطة بعد؛ ستظهر القائمة بعد أول تحديث.»; a
selected user with no chart points shows «لا توجد بيانات كافية لهذا المستخدم
بعد؛ ستظهر بعد أول تحديث.», and an unknown `?u=` is rewritten to the first
listed user (a failed `/api/user` leaves the server-rendered summary cards
unchanged). The latest-articles panel shows «لا بيانات لعرض المقالات.» with no
selection and «لا مقالات مسجلة لهذا المستخدم بعد.» when the selected user has
no creation.

**`/indices`.** Eleven cumulative indices from `/api/series?mode=index`, each
with a one-line description under the chart title from a client-side map. The
sidebar is grouped into المحتوى (articles, edits, existing, bytes, net),
المجتمع (editors, articlesPerEditor, newEditors) and الجودة (perArticle,
creationShare, avgBytes); a group with no visible member is hidden. Search
still filters the list.

**`/compare`.** Overlays two participants (`mode=user`) or two indices
(`mode=index`) on one line chart. `a`/`b` are canonicalized server-side: an
exact key match, then a Unicode case-insensitive match; a blank or unknown side
falls back to the default — the first two accepted participants (filled from
the remaining users when fewer than two exist) or `articles` and `edits` for
indices. If `b` resolves to `a`, the other default (then any other candidate)
is used, so the two sides never show the same symbol. With no usable pair the
shell renders `insufficient`: user mode reads «لا يوجد مشاركون صالحون
للمقارنة في البيانات المحمّلة بعد؛ ستظهر المقارنة بعد أول تحديث.» and index
mode «لا توجد مؤشرات صالحة للمقارنة بعد؛ ستظهر المقارنة بعد أول تحديث.».
Once series arrive, both sides empty shows «لا توجد بيانات كافية للمقارنة بعد؛
لم تُسجَّل أي تعديلات لأي من الطرفين.», while one empty side reads «لا توجد
بيانات كافية للطرف أ («…») بعد؛ يُعرض الطرف ب وحده.» (or the mirrored ب/أ
sentence). `m=articles|edits|bytes|net`
selects the user metric (default `articles`, ignored for indices), `i` accepts
1m/5m/10m/15m/1h/2h/1d/1w/1M (default 5m), and
`status=all|live|redirected|deleted` filters both series fetches by article
status. The «حالة المقالات» selector updates the canonical URL and
picker/swap links and reloads the chart; the server-rendered participant
summary stays snapshot-level. The page issues two `/api/series`
fetches in parallel and caches each response per mode/symbol/interval/metric/status.
The default view normalizes each side to percent change from its own first
visible close; «قيمة مطلقة» switches to raw values. If either baseline is zero
or negative the percent view is disabled, the chart stays absolute, and a note
explains why. The «ملخص السلسلة» table shows first value, current value,
change %, high and low with a «ب − أ» delta column; user mode adds a server-
rendered «ملخص المشاركين» table (articles, edits, added bytes, refs when
collected, average gap, last edit). Picker links preserve the current interval
and metric, changing a side to the other side's symbol swaps the two, and the
canonical `mode/a/b/i/m` URL is written back with `history.replaceState`. Each
picker search is a case-insensitive substring over both the English key
(`data-key`, e.g. `articles`) and the visible Arabic label, so typing «مقالات»
finds an index even though its key is Latin. Whenever the interval or metric
changes — and on the initial load — the page syncs the canonical URL and every
picker `href` *before* issuing the two `/api/series` fetches, so the address bar
and the side links keep the current view even if a request fails.

The two pickers are tinted side slots (`.compare-picker-a` / `.compare-picker-b`)
with a «تبديل» anchor between them, and a missing side reads «لم يُحدَّد هذا
الطرف بعد.». With no usable pair the shell renders `.compare-pickers-empty`
(single-column at ≤700px), the localized insufficient message and an extra
«أعد تحميل الصفحة…» line linking `/monitor` and `/status`.

The «تبديل» anchor's server-rendered `href` is already
the swapped comparison (`mode`, `b`/`a` reversed into `a`/`b`, `i`, and `m`
for user mode), so it swaps the view with JavaScript disabled. With the script
running, a plain left click is intercepted and swaps in place without a
reload: keys and names trade places, `paintSides` updates both picker heads,
the active picker rows, the legend keys, the participant-table headers and the
data-table side headers; the server-rendered «ملخص المشاركين» flips its أ/ب
cells in place and mirrors its delta cell (phrase «أطول بـ»↔«أقصر بـ»,
«أحدث بـ»↔«أقدم بـ», or a leading `+`/`-`, plus the up/down color); the
client-rendered «ملخص السلسلة» and the «عرض البيانات كجدول» rows are rebuilt
from the swapped data, so the `ب − أ` deltas change sign. The chart keeps side
أ on `--c1` and side ب on `--c2`, so the two entities trade line colors, and
a load still in flight for the old order is discarded by its request sequence
while a fresh one runs for the swapped keys. `history.replaceState` then
rewrites the address bar, and every picker `href` plus the swap `href` are
regenerated as the canonical `mode/a/b/i/m` URL. Modifier and middle clicks
are left alone, so the swapped view can still open in a new tab.

«نسخ رابط المقارنة» is `hidden` in the server markup and is revealed only
when the script initializes, so a no-JS page never shows a control that cannot
copy. It copies the absolute canonical `/compare?mode=…&a=…&b=…&i=…[&m=…]`
URL for the current in-memory pair and time controls — the same URL the swap
link and the address bar carry. The Clipboard API is used only when
`navigator.clipboard.writeText` exists and the context is secure; otherwise (or
when `writeText` rejects) the readonly input is revealed with the URL, focused
and selected, `document.execCommand("copy")` is attempted, and the
`role="status"` line reads « · نُسخ الرابط» on success or
« · انسخ الرابط يدويًا» when the user must copy by hand.

A «تنزيل CSV» button exports the same rows as the comparison disclosure: four
columns (الوقت UTC، الطرف أ، الطرف ب، الفرق) over the union of both sides'
timestamps, blank where a side has no value, relative-mode values with one
decimal (percent points, no `%` sign) and absolute values rounded to three
decimals. It uses the same UTF-8 BOM + CRLF and quoting, and the filename
`kwwiki-compare-<a>-<b>-<metric>-<scale>-<interval>-<YYYYMMDD-HHMM>.csv`,
reusing the stock page's transliteration, hyphen collapsing, 40-character cap
and `a`/`b`/`metric`/`scale`/`interval` fallbacks. The button is disabled until
the table has rows and disables again on an empty/failed reload. The stock
pages link here as `/compare?mode=…&a=<current symbol>`, and the shell
carries a persistent «مقارنة» nav tab (`active_tab = "compare"`).

**`/articles`.** Server-side filter of the snapshot before pagination: `range`
(creation window; `all`, absent or unknown means no filter), `status`
(`live`, `redirected` or `deleted`; `all`, absent or unknown means no filter),
`q` (case-insensitive substring over title or creator), `creator` (substring),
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
filter, which is why the overview review panel links to ascending `refs` and
`categories` sorts instead.

The toolbar uses two cooperating GET forms: a «الفترة» strip of eight pill
buttons (each submits `range=<key>` and repeats every other active filter as a
hidden field, with `.is-active` + `aria-current="true"` on the current one) and
the main filter form. The primary row keeps search/sort/direction/page-size and
the rare filters — creator, minimum size/refs/images/categories and the three
metadata flags — sit behind a «فلاتر متقدمة» `<details>` whose badge counts the
active advanced fields and which starts open when any is set. The toolbar
count adds range + status + search + advanced fields + sort + direction + page size;
«تطبيق» submits, and a «إعادة ضبط» link returns to plain `/articles` while a
query is active. The result table's
`<thead>` is sticky inside `.table-wrap`, rows highlight on hover/focus-within,
and an empty result renders a centered `.articles-empty` block (title, one-line
hint, and a reset link when filters are active) while `:has(.empty-cell)` drops
the headers so the message fits 360px. A touch-only «اسحب الجدول أفقيًا…» hint
appears ≤700px only when rows exist.

A server-rendered «الفترة» strip above the filters is a GET form of
`range` buttons (`1h`, `6h`, `12h`, `1d` labelled «اليوم», `2d`, `3d`, `yesterday`,
`1w`, `2w`, `1m`, `3m`, `all`), each carrying every other active filter as a hidden field and
resetting to page 1. The active button gets `is-active` and
`aria-current="true"`; `all` is active when no `range` is present. The window
filters creations by `created_ts` using the shared inclusive bounds above, so
a filtered table, its summary, the pager and the CSV export always contain the
same creation set.

When the canonical filter suffix is non-empty, `/articles` renders an
active-filter chip row (`role="group"`, «التصفية النشطة») above the table: one
chip per non-default parameter in the order `range`, `q`, `creator`,
`min_bytes`, `min_refs`, `has_langlinks`, `has_infobox`, `min_images`,
`min_categories`, `has_refs`, `sort`, `dir`, `per_page`, `status`, each showing an Arabic
label, the value and «×». A chip is a link that removes only its own parameter while keeping
every other value (defaults omitted) and always returns to `?page=1`; the sort
chip shows the Arabic sort name, the direction chip appears only when it
differs from that sort's natural direction, and the `per_page` chip only when
it is not 100. «نسخ رابط التصفية» copies the absolute URL of the current page
(`/articles?page=<n>` plus the same suffix) through the clipboard API on a
secure context; otherwise it reveals a readonly input, focuses and selects it,
and tries `document.execCommand("copy")`. The aria-live status reads
« · نُسخ الرابط» on success and « · انسخ الرابط يدويًا» when the user must copy
by hand. «مسح الكل» links to plain `/articles`.

The filtered summary strip shows the count, summed bytes, average known refs
and average known «الفاصل عن المقالة السابقة» (بين المقالات; `—` when no row
has the value). The «تصدير CSV» link points at `/articles.csv` with the same
percent-encoded filter and sort suffix minus paging, so the download and the
table always select and order identically. The CSV is UTF-8 with a BOM and CRLF
line endings, has 14
Arabic headers (العنوان، الحالة، المنشئ، تاريخ الإنشاء، الحجم (بايت)، التعديلات،
المراجع، الويكيات الأخرى، الصور، التصنيفات، معلومات، الفاصل عن المقالة
السابقة (ثانية)، معرف الصفحة، الرابط), quotes fields containing comma/quote/line break, prefixes a
field that starts with `=`, `+`, `-`, `@`, tab or CR with `'` (inside the
quotes) so spreadsheet software cannot evaluate a title as a formula, leaves
uncollected metadata blank rather than `0`, caps the body at 10,000 rows
(`CSV_MAX_ROWS`), and reports `X-Truncated: 1|0` plus `X-Total-Rows` for the
full filtered count. The attachment filename is `articles-YYYYMMDD-HHMM.csv` in
UTC.

Metadata columns — «ويكيات أخرى» (langlinks), «صور» (images), «تصنيفات»
(categories), «معلومات» (infobox) and «الفاصل عن المقالة السابقة» (the gap
بين المقالات — to the same creator's previous creation) — come from the Action
API metadata cache (`prop=info|revisions|langlinks|images|categories`). Unknown
counts render `—`; infobox renders «نعم» when present, «لا» when the fetched
page is known to have none, and «—» when it has not been collected; a first
article shows «أول مقالة».

The current page state (`status`) is refreshed through recipe 5b
(`prop=info`) on every refresh and drives the «الحالة» column and filter on
`/articles`, the overview article sections, the stock users/indices pages,
their user-article panels, `/api/home`, `/api/series` and range statistics.
«الحالة» renders «قائمة» / «محوّلة» / «محذوفة» with the shared
`.article-status.is-*` pill; deleted and redirected rows stay visible and keep
their arwiki link.

«التصفيات المحفوظة» is a client-only tray in the articles action row: it keeps
named copies of the current query string (everything except `page`, so a
`range` is saved with the rest) in
`localStorage` under `kwwiki.articles.filters.v1` as
`{version: 1, filters: [{id, name, filters}]}`. Saving uses the name field
(empty → «تصفية N», capped at 40 characters), replaces an entry with the same
name and moves it to the front; each row links to
`/articles?<filters>&page=1`, shows its count of non-default filters, and
deletes with ×. The stored list is only rendered — **no saved filter is
applied on page load** — and the state is browser-local; malformed JSON drops
invalid entries, while a failed write shows an error line and keeps the list in
memory. There is no server-side saved state.

**`/status`.** Read-only operator page, reachable from the footer («حالة
النظام») and deliberately not one of the six nav tabs (`active_tab = ""`). A
«↩ العودة إلى النظرة العامة» link sits above the frame, and nine cards render
server-side from the same `StatusData`/shell meta in two titled groups:
«اللقطة الحالية» (snapshot age and ISO time, participants, article creations,
schema version) and «التحديث والفحص» (last refresh run with Arabic
«ناجح»/«فاشل», finish time and duration; newest ingested revision time and the
replica lag; data source; `/healthz` link; newest backup archive). A
freshness chip reads «بيانات حديثة» / «بيانات قديمة» / «بانتظار أول تحديث»;
the chip and the last-run badge each prepend a colored dot, so state is not
colour-only. The status surface marks a snapshot stale at **300 s** (`age_s >=
300`), deliberately stricter than the shell's 900 s footer chip; with no
snapshot the chip waits, the counts and ages render `—`, and the JSON `refresh`
is null (the card reads «لا يوجد سجل تحديث») until the first `refresh_runs`
row. `generated_at` is the refresh run's start, so `age_s` measures snapshot
freshness only. The newest revision row (`MAX(ts)`, served by the `revisions_ts`
index) is shown as «أحدث تعديل مستورد» and compared with `generated_at` as
`replica_lag_s = max(0, generated_at - latest_revision_at)`: the card reads
«متزامن» for a lag of two minutes or less (commit/clock skew), «متأخر N دقيقة»
under an hour, «متأخر N ساعة وM دقيقة» under a day (zero minutes dropped) and
«متأخر N يوم وM ساعة» from a day up (zero hours dropped). This lag is the
ingestion frontier, not the age of the snapshot: a
five-minute-old snapshot can still be caught up, and a just-written snapshot
can carry a lagging replica. Without a snapshot or without any revision row,
both fields are null, the card shows `—`, and no lag is implied. The ninth
card is «آخر نسخة احتياطية»: it reads the newest `kwwiki-*.sqlite3` name from
the archive directory — `KW_BACKUP_DIR` when set, otherwise the `backups`
sibling of the live database (`$TOOL_DATA_DIR/kwwiki/backups` on Toolforge,
`data/backups` locally) — and shows the UTC stamp encoded in the file name plus
its human-readable size («1.1 م.ب» style, one decimal, `.0` trimmed). Archive
names are fixed-width, so name order is age order; malformed names and
non-files are skipped. A missing, empty or unreadable directory is not an
error: the card reads «لا توجد نسخة بعد» and the page still renders. The card
carries a dot badge «حديثة» (success) inside the 26-hour window or «تحتاج
نسخة» (danger) when no archive exists or the newest one is older than 26
hours — the daily 03:10 UTC job plus two hours of grace — while the time and
size stay visible in both states; `backup_stale` in `/api/status` is the same
boolean, and the 60-second poll mirrors the threshold from
`last_backup_at`/`backup_stale`. The page script re-fetches `/api/status`
every 60 s, re-renders the same cards, ticks a 1-second «التحديث التلقائي بعد
mm:ss» countdown, stamps «آخر فحص للصفحة HH:MM:SS» in the browser's local time
on the initial render and after each successful re-render, and shows a soft
error line if a poll fails, then keeps the next scheduled poll. Neither
response exposes `refresh_runs.detail`, and both `/status` and `/api/status`
are HEAD-safe (200 with an empty body).

## Time ranges

The overview, article and monitor surfaces share one `?range=` vocabulary
(`RangeKey` in `src/model/range.rs`, re-exported as `model::RangeKey`). Keys are
UTC windows and both ends are inclusive.

| Key | Visible label | Bounds (`now` = request time) |
|---|---|---|
| `1h` | آخر ساعة | `now - 3600 … now` |
| `6h` | آخر 6 ساعات | `now - 6 × 3600 … now` |
| `12h` | 12 ساعة | `now - 12 × 3600 … now` |
| `1d` | اليوم / آخر 24 ساعة | `now - 86400 … now` |
| `2d` | يومان | `now - 2 × 86400 … now` |
| `3d` | 3 أيام | `now - 3 × 86400 … now` |
| `yesterday` | أمس | previous UTC calendar day: `midnight(now) - 86400 … midnight(now) - 1` |
| `1w` | أسبوع | `now - 7 × 86400 … now` |
| `2w` | أسبوعان | `now - 14 × 86400 … now` |
| `1m` | شهر | `now - 30 × 86400 … now` |
| `3m` | 3 أشهر | `now - 90 × 86400 … now` |
| `all` | الكل | `first stored revision … now`; an empty store collapses to `now … now` |

`RangeKey::parse` trims the value and accepts exactly those keys; `RangeKey::key`
returns the same canonical spelling, so every key round-trips through
`parse`. An absent,
blank, `today` or unknown value returns `None`, which means “keep this
surface's default”; a malformed link can never produce an empty or surprising
window. Each surface owns its default:

| Surface | Default | Window applies to |
|---|---|---|
| `/overview` | today (`?range=` absent; the selector's value is `""`) | index cards, heatmap and participation chart; the remaining sections keep their server snapshot and carry a range note |
| `/articles`, `/articles.csv` | `all` (no filter) | creations by `created_ts` |
| `/monitor` | `all` (no filter) | a per-row edit counter, filtered client-side |
| `/api/home` | no range fields at all | adds `range` and `range_stats` when a valid key is sent |

The overview selector offers `1h`, `6h`, `12h`, `1d`, `2d`, `3d`, `yesterday`, `1w`,
`2w`, `1m`, `3m`, `all` plus the default اليوم; every key round-trips through
`?range=` and the API's `range_stats`. The overview persists the choice
with `history.replaceState` as `?range=<key>` (the default removes the query)
and caches each window's `range_stats` per key for the page's lifetime. While a range is
active the four index cards show that window's edits, created articles, added
bytes and signed net bytes with the note «مقارنة: <range>»; the heatmap and
participation chart repaint from the window's per-user rows. Those rows only
exist for users with activity in the window, so zero-edit participants drop
out. `range_stats` carries no yesterday columns, so the «التغير» colour and
threshold are unavailable: colour is forced to relative size, «الأكثر تغيرًا»
falls back to «الكل», and the controls are disabled until the today view is
restored. The remaining sections are not swapped. The truly today-scoped ones — the
today cards, «نبض المجموعات» and «خلاصة اليوم مقابل الأمس» — show «هذا القسم
يعرض بيانات اليوم فقط» while a range is active; the fixed ones — «سلاسل
النشاط», «أرقام قياسية خلال المسابقة», «وافدون جدد», the four ranking panels
and «نشاط المسابقة اليومي» — show «هذا القسم لا يتغير مع المدة المختارة». The
selector's status line reports the range name and its UTC window,
then returns to «يعرض بيانات اليوم الافتراضية.» on the default view.

`/api/home?range=<key>&status=<key>` returns the ordinary payload plus:

```json
{
  "range": "3d",
  "range_stats": {
    "key": "3d",
    "since": 1801000000,
    "until": 1801259200,
    "totals": {"edits": 0, "articles": 0, "bytes": 0, "net": 0},
    "users": [
      {"name": "…", "edits": 0, "articles": 0, "bytes": 0, "net": 0}
    ]
  }
}
```

`since`/`until` are Unix seconds and match the table above. `users` is grouped
from `revisions` (`ts >= since AND ts <= until`) ordered by edits descending
then name, and `totals` is the sum of those rows, so a header and its table
cannot disagree. `articles` counts creations, which are also edits; `bytes`
sums positive deltas only; `net` is signed. A status filter joins
`article_refs` and keeps only revisions whose page currently has that status
(unknown pages count as live); the default `all` keeps every row. Both fields
are absent for an
absent, blank, `today` or unknown `range`, so the default payload keeps its
previous shape. `all` looks up `MIN(ts)` first; if that query or the range query
fails the handler logs it and serves a zero/empty window rather than failing
the whole payload. Range statistics are computed per request from SQLite, not
read from the snapshot, and therefore do not wait for the next five-minute
refresh. The monitor's fixed 1h/6h/24h/72h/yesterday/7d counters instead come
from the snapshot and are anchored to the refresh's build time (the run start
clamped to the competition end); an all-zero 72-hour column is backfilled from
`/api/home?range=3d`, while rolling `12h`/`2d`/`2w`/`1m`/`3m` always use the
range endpoint.

The stock chart preset `?r=` (`1h|6h|12h|1d|2d|3d|1w|2w|1M|3m|all`) is a separate
vocabulary: it fixes only the requested history (translated to `count`), never
the candle interval, and is not a `RangeKey` SQL window. Do not merge the two or
add `1M` to `RangeKey`.

## Crawl surface

Two routes exist only for crawlers; neither renders the shell, the nav or an
Askama template.

| Route | Body |
|---|---|
| `/robots.txt` | `User-agent: *`, `Allow: /`, `Disallow: /api/`, `Disallow: /articles.csv`, `Disallow: /healthz`, a blank line and `Sitemap: https://quarry-documentation.toolforge.org/sitemap.xml`; `text/plain; charset=utf-8` |
| `/sitemap.xml` | sitemap.org 0.9 `urlset` with one `<url>` per public document; `application/xml; charset=utf-8` |

`SITE_ORIGIN` and `SITEMAP_PATHS` are constants in `src/web/meta.rs`. The sitemap
lists the eight public documents in sitemap order — `/`, `/overview`, `/monitor`,
`/articles`, `/users`, `/indices`, `/compare`, `/status` — so the footer-only
`/status` is still a public document. `/api/*`, `/articles.csv`, `/healthz`,
`/robots.txt`, the 404 fallback and `/sitemap.xml` itself are excluded: none is
an indexable document. Robots keeps `Allow: /` for the eight pages and blocks
the three machine surfaces with `Disallow: /api/`, `Disallow: /articles.csv`
and `Disallow: /healthz`, so a crawler cannot index JSON, the CSV export or the
health probe; the sitemap remains a discovery hint, not an access rule.

Every value written into the sitemap is a constant or an integer timestamp, so
the handler concatenates XML without escaping. The body starts with the XML
declaration and the `urlset` namespace, and each `<lastmod>` is
`time::format_iso(generated_at)` of the live snapshot (ISO 8601 UTC, `…Z`).
`Snapshot::is_live()` is false for an empty or `demo` source, so with no
snapshot every `<lastmod>` is omitted and the sitemap still parses; the eight
`<loc>` entries are always written.

Both routes use axum's `get`, so `HEAD` answers `200` with an empty body. They
carry `Cache-Control: no-cache` like the rest of the site and stay outside both
the Askama shell and the `/api/*` JSON branch. The bodies are tiny (robots
about 150 bytes; sitemap about 0.9 KB with a snapshot); the shared compression
layer applies to them under the same predicate as every other response. Tests
pin the robots body line by line, the eight locs, the namespace, the shared
`lastmod`, the no-snapshot form, HEAD safety and the exclusions.

The Toolforge platform answers `/robots.txt` with its own default until a build
containing these routes is live, so the app's file replaces the platform default
only after the first rollout of such a build.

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
   `2026-12-10T00:00:00Z` to `min(now, 2027-01-30T23:59:59Z)`. The stored
   window is inclusive at both ends (`ts >= start AND ts <= end`), while the
   replica query is half-open; `replica_window` therefore passes `end + 1 s`
   (`20270131000000` for the competition end), so a revision written at
   exactly 23:59:59 is fetched. The actor filter comes from the participant
   list, so the scan is small.
4. Upsert revisions into SQLite (`rev_id` primary key; deletions are not
   reconciled, which is acceptable for this competition window).
5. Classify every created page with recipe 5b (`prop=info`, ≤50 titles per
   request): `missing` → deleted, `redirect` → redirected, otherwise live.
   Matching is by normalized title so a moved page's redirect is classified
   correctly. Statuses are stored in `article_refs` without resetting metadata
   freshness; deleted pages keep a `missing_at` tombstone, and the record still
   appears in `metadata_map` so the snapshot can filter it. A failed status
   batch logs a warning and keeps cached statuses.
6. Fetch article metadata for creations whose `article_refs` row is missing,
   incomplete, or older than six hours: one
   `prop=info|revisions|langlinks|images|categories` request per ≤50 titles with
   `lllimit/imlimit/cllimit=max`, `rvslots=main` and the usual `maxlag=5` +
   150 ms spacing. The ref count matches `<ref` only when the next character
   is a tag boundary (`>`, `/`, space, tab, carriage return or newline), so
   `<ref>`, `<ref name=…>` and `<ref/>` count while the `<references>` /
   `<references/>` list placeholder does not. The batch also yields infobox
   detection and the three list counts. Pages the API reports with
   `pageid: null` (deleted between the replica pass and the query) are
   tombstoned via `missing_at`: fresh
   tombstones are skipped, and one older than seven days is retried once,
   clearing the tombstone on success or restamping it if the page is still
   missing. In the same cycle, every page id the batch reported missing is
   marked deleted in the metadata map the snapshot is built from (live pages
   and ids absent from the cache are untouched), so a tombstoned page cannot
   publish stale refs/langlinks/images/categories while its `deleted` status
   remains filterable. List continuation is
   **not** followed, so counts are capped at the API list limit.

   The same batch also retries *orphans*: a never-filled `article_refs` row
   that dropped out of the snapshot's creation set would otherwise never be
   revisited, because `metadata_needed` only looks at current articles.
   `stale_orphan_refs` queues such rows once they are at least 24 h old
   (`ORPHAN_RETRY_S`), using the title of their newest `revisions` row; a row
   with no stored title cannot be looked up and is skipped. The sweep only
   queues — the API decides whether the page still exists. A live page is
   refilled and leaves the sweep; only an API-confirmed `pageid: null` (plus
   its metadata tombstone) tombstones it. Ids in the current creation set are
   never swept, so the pass cannot tombstone a live article.
7. Build one `Snapshot` (per-user windows/gaps, today/yesterday, daily series,
   wiki-group aggregates, article rows with `prev_gap_s` and `status`) and
   write it to the `snapshot` table. Creation gaps are keyed by revision id,
   never page id: a page with a second parent-less revision is its own
   creation event and keeps its own gap instead of inheriting or overwriting
   the first event's value.

If the replica or participant fetch fails, the job exits non-zero and the old
snapshot stays live. A failed metadata batch only keeps the previous cached
values. The footer shows the snapshot timestamp and an Arabic source label:
`replica+api` → «قاعدة بيانات المسابقة وواجهة ويكيبيديا», `demo` →
«بيانات تجريبية», and any other key verbatim.

## SQLite schema (version 5)

| Table | Contents |
|---|---|
| `revisions` | `rev_id`, user, unix timestamp, page id/title, parent id, size, previous size, delta, creation/minor flags; indexes `revisions_user_ts (user, ts)`, `revisions_ts (ts)` for the hourly range scan, `revisions_page (page_id)` |
| `article_refs` | page id, nullable `<ref` count, `langlinks`, `images`, `categories`, `infobox`, nullable `missing_at` tombstone, nullable `redirected` flag, `updated_at`; metadata refreshed after six hours, status refreshed every run (recipe 5b), and never-filled rows that dropped out of the creation set are retried after 24 h |
| `snapshot` | one row: monotonically increasing `version`, `generated_at`, `source`, JSON payload |
| `refresh_runs` | start/finish, status, source, detail for the cron log |
| `meta` | `schema_version` and small key/value state |

Version 3 added the nullable metadata columns; version 4 adds the nullable
`missing_at` tombstone; version 5 adds the nullable `redirected` status flag.
The authoritative constant is `SCHEMA_VERSION` in
`src/db/schema.rs` (re-exported as `db::SCHEMA_VERSION`); bump it there.
`CREATE TABLE IF NOT EXISTS` cannot add columns, so
startup checks `PRAGMA table_info(article_refs)` and runs one `ALTER TABLE ...
ADD COLUMN` per missing column before stamping `schema_version=4`. The migration
is idempotent and runs in both `web` and `refresh` (each opens the DB through
`Db::open`). `metadata_needed` skips tombstones younger than seven days
(`MISSING_RETRY_S`) and retries an older one once; `save_metadata` clears the
tombstone on success, while a still-missing page is restamped. Separately,
`stale_orphan_refs` retries never-filled rows that are at least 24 h old
(`ORPHAN_RETRY_S`) and not in the current creation set; the refresh also
prunes the ids reported missing from the metadata map before building that
cycle's snapshot.

The snapshot is the page contract; `revisions` powers the lazy candlestick
endpoint and the hourly activity panel. Old revision rows are kept: the window
is short and a full re-query would be more expensive than the storage.
`Db::hourly_activity` does not read the snapshot: it runs one range scan over
`revisions_ts` for the requested window, groups rows by `ts - ts % 3600`,
counts edits/creations/distinct users, zero-fills missing hours in memory and
caps the window at 168 hours; `/api/home` asks for the last 48.

## Snapshot model

- `users[]` carries the contest status and a UI `group`, the raw
  `wiki_groups` from `usprop=groups`, the windowed counters (1h/6h/24h/72h/7d
  and rolling 30-day `edits_month` edits, 24h `edits_prev_24h`, per-window
  creations) and today/yesterday aggregates. Those counters are anchored to the
  build time `refresh` passes to `build_snapshot` (the run start clamped to
  `COMPETITION_END`), not to the request, so a page can show a value up to
  one refresh interval old. Request-time windows (`all`, `1m`, `3d`) still come
  from `Db::range_activity`; they are not snapshot fields, and the monitor uses
  them only to backfill a stale month or 72-hour counter.
- `generated_at` is the refresh run's start, not the window end:
  `build_snapshot` fills it with the same clamped build time as the counters,
  then `refresh` overwrites it with `started`. Once the deadline passes, the
  data windows stay frozen at `COMPETITION_END` (`today` = 2027-01-30,
  `window_end` = `1801353599`) while every five-minute run advances
  `generated_at`, so staleness, `/api/meta`, the `/api/status` age and the
  header countdown stay fresh instead of reporting a permanently frozen
  dashboard.
- `daily_top[]` is the overview leaderboard: the last seven UTC days clamped to the
  competition window, newest first. Each entry is `{date, edits:{name,count},
  articles:{name,count}}`; a quiet day keeps its `date` with an empty entry
  (`name: ""`, `count: 0`), and equal counts break ties on the lexicographically
  smaller name so a rebuild is stable. The field is `#[serde(default)]`, so
  snapshots written before it existed deserialize an empty list.
- `groups[]` is no longer contest status: it aggregates real MediaWiki groups
  across participants. Implicit `*`/`user` are skipped; known groups appear in
  `WIKI_GROUP_LABELS` precedence (إداريون، بيروقراطيون، مراجعون، …) with summed
  today/yesterday edits and created articles, and any remaining group follows
  alphabetically under its raw key. This is the «نبض المجموعات» and «خريطة الحرارة»
  wiki-group subfilter source.
- The UI `group` used by the monitor group filter has its own precedence:
  `sysop` → admin, then `editor|reviewer|rollbacker|patroller` → reviewer, then
  status `new`, else accepted.
- `articles[]` carries the metadata columns (`langlinks`, `images`,
  `categories`, `infobox`) as optionals plus `prev_gap_s`, the seconds since the
  same creator's previous creation (first article = none), keyed by `rev_id`:
  a recreated page contributes two creation events and each keeps its own gap.
  It holds one row per
  **creation event** (`rev_parent_id = 0`), not one per page id, so its length
  can exceed the number of rows in `article_refs`: a page that has a second
  parent-less revision is listed twice while the metadata cache keeps one row
  per page id. The observed 603 listed creations versus 602 distinct page ids is
  exactly this case; the metadata batch dedupes page ids before querying the
  API.

## Lazy endpoints

| Route | Returns |
|---|---|
| `/api/meta` | `generated_at`, `source`, `participants_total`, `articles_total`, `stale` — the header/footer status contract; `stale` uses the shell's 900 s window |
| `/api/status` | `now`, optional `generated_at`/`age_s`, `stale`, `latest_revision_at` (newest stored revision; null only when no revision exists) and `replica_lag_s` (`max(0, generated_at - latest_revision_at)`; null when either the snapshot or the revision frontier is missing, so revisions without a snapshot still yield a non-null `latest_revision_at`), `articles_total`, `participants_total`, `schema_version`, optional `last_backup_at`/`last_backup_size` (newest `kwwiki-*.sqlite3` archive's UTC stamp and byte size; both null when the backup directory is missing, empty or unreadable), `backup_stale` (true with no archive or when `now - last_backup_at > 93,600` s — the daily 03:10 UTC job plus two hours of grace), and the last `refresh` (`finished_at`, `status`, `duration_s`) without its free-form detail; `stale` is true with no snapshot or `age_s >= 300`, and `/status` renders from the same struct |
| `/api/home` | snapshot timestamp/source, `window_start`/`window_end`, users (with `wiki_groups` and the rolling `edits_month`), wiki groups, daily rows, `daily_top` (up to seven newest-first day leaders with `date`, `edits` and `articles` name/count pairs), article rows (with metadata + `prev_gap_s`), and `hours` (48 ascending UTC buckets: `t`, `edits`, `articles`, `editors`) used by the progress panel, today-vs-yesterday table, needs-attention list, «خريطة الحرارة», pulse, participation, rankings, daily chart, hourly activity panel, quality panel, streaks, records, arrivals, review-flag list, recent-articles table, user sidebar sort and user latest-articles panel. `?view=users` returns only `generated_at`, `source` and the projection `users[{name,articles_total,edits_total,edits_today}]`; `?view=user-articles&u=<name>` returns one participant's article rows. The users/indices page uses both to skip groups/daily/hours and the full article list; any other `view` is a JSON 400. `?range=<key>` additionally returns `range` and `range_stats` (plus `stats_only=1` for generated_at/range/range_stats only) (key, inclusive `since`/`until`, `totals`, per-user rows), computed from `revisions` per request; absent/blank/`today`/unknown keeps the plain payload |
| `/api/monitor` | `generated_at`, `source` and the full participant rows used by the table's windows, gaps, summary and pace cells (the «آخر تحديث» line) |
| `/api/series?mode=user\|index&symbol=…&interval=…&metric=…&to=…&count=…` | up to `count` OHLC candles + volume from `revisions`, computed in `spawn_blocking` along with its cache key/lookup so the SQLite mutex is never held on a Tokio worker; intervals 1m/5m/10m/15m/1h/2h/1d/1w/1M (edits, articles, bytes, net, ratios, and the cumulative `newEditors`, `creationShare`, `avgBytes` indices). `to` is the window end in Unix seconds (default now, clamped to now, `to ≤ 0` or malformed → 400) and `count` is 2–2000 (default 96, out of range or malformed → 400); the bucket count shrinks when the stored history is shorter, and `meta.generated_at` stays the server clock. Results are cached for 60 s (max 256 entries / 120k retained candles, user entries evicted before index entries), keyed per process by database identity + snapshot version + mode/symbol/interval/metric + the minute-rounded `to`/`count`, so a refresh invalidates the entry and different windows never share candles; each Toolforge replica has its own cache and compute lock (no cross-replica cache). an invalid `mode`/`interval`/`metric` is a 400 `{"error":"bad_request"}`, `mode=index` ignores `symbol`, an unknown user symbol returns an empty series without touching `revisions`, and a failed computation is a 500 `{"error":"internal"}` |

| `/api/user?u=…` | one participant row for the stock-page summary cards; an unknown or absent `u` is 404 `{"error":"not_found"}` |

All six return JSON, never HTML, and read only SQLite (the snapshot or revision
rows). `/api/monitor`, `/api/meta` and `/api/status` are parameterless;
`/api/home` accepts `range`, `/api/series` accepts
`mode`/`symbol`/`interval`/`metric`/`to`/`count`, and `/api/user` accepts `u`. They carry `Cache-Control: no-cache`
and are gzip/brotli compressed when the client accepts it. `/api/meta` is polled by the shell every 60 s and
`/api/status` by `/status` every 60 s; the overview fetches `/api/home`
immediately and the monitor table on visibility, and `/api/series` refetches
after a symbol/interval/metric change.

The query-taking `/api/*` endpoints share one parameter contract
(`/api/monitor`, `/api/meta` and `/api/status` accept no parameters): a
malformed query string (bad percent-encoding) or a repeated key such as
`?range=1d&range=1w` returns `400` with `{"error":"bad_request"}`, never HTML
and never a silent default. `/api/series` additionally rejects an unknown
`mode`/`interval`/`metric` with the same 400: `mode=user|index`, intervals
`1m/5m/10m/15m/1h/2h/1d/1w/1M`, and metrics
`edits/articles/bytes/net/creationShare/avgBytes/perArticle` in user mode, or
all of those plus `existing/editors/newEditors/articlesPerEditor` in index
mode. `mode=index`
ignores and normalizes `symbol`, so it is not required to name a participant.
`to`/`count` are resolved after the mode/interval/metric gates but before the
unknown-symbol shortcut, so a malformed window is a 400 for any symbol: `to`
must be a positive integer and `count` must be an integer in 2–2000; a `to`
past the server clock is clamped to now rather than rejected, and an absent
`to`/`count` uses now/96.
This joins the existing failure codes: 404 `{"error":"not_found"}` for an
unknown `/api/user` `u`, and 500 `{"error":"internal"}` for a failed series
computation.

`/api/user` and `/api/series` are the fallible JSON endpoints: the former
answers 404, the latter 500 `{"error":"internal"}` when its query fails or the
blocking task panics/is cancelled. The detail (SQLite/error text, task panic)
is logged against the request and never serialized, so a database error cannot
leak a path or SQL fragment to the client. The series cache is process-wide so
it survives `AppState` clones, but its key includes the connection's address,
so two stores (tests, or a second `Db`) never share an entry; the
snapshot version in the key makes a refresh compute fresh candles immediately,
and the minute-rounded `to` plus `count` in the key keeps differently paged windows in
separate entries (defaults are normalized to now/96 before hashing).
`SERIES_CACHE_TTL_S = 60` bounds reuse of an old payload; at
`SERIES_CACHE_MAX = 256` / `SERIES_CACHE_MAX_POINTS = 120_000` the store evicts
a user entry first, then the oldest index entry, bounding both key churn and
retained candles.

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | tracing, SQLite open, `web` vs `refresh` subcommand, compression + `Cache-Control` middleware, listener, shutdown; `ARWIKI_PROBE=1` builds an `ArwikiClient` only for its one startup `siteinfo` probe (no client is stored in `AppState`) |
| `src/lib.rs` | modules: `arwiki`, `articles`, `content`, `db`, `model`, `refresh`, `replica`, `series`, `time`, `web` |
| `src/model/mod.rs` | model module root: declares `build`, `home`, `range`, `snapshot` private and `tests` under `#[cfg(test)]`; re-exports `build_snapshot`, `ui_group`, `RangeKey`/`RangeActivity`/`RangeTotals`/`RangeUser` and every snapshot type; defines `COMPETITION_START`/`COMPETITION_END` |
| `src/model/snapshot.rs` | serializable `Snapshot`, `UserRow`, `ArticleRow`, `ArticleMeta`, `DailyRow`, `DayTop`/`DayTopEntry`, `HourRow`, `GroupRow`, `Event`, `Participant`, `UserMeta`; `Snapshot::{is_live, top}` |
| `src/model/build.rs` | `build_snapshot` (API rows → users/articles/daily/groups) and `ui_group` precedence (admin → reviewer → new → accepted) |
| `src/model/range.rs` | `RangeKey` parse/label/UTC bounds and the `RangeActivity`/`RangeTotals`/`RangeUser` shapes |
| `src/model/home.rs` | `Snapshot::home_content` (`data/home.json` labels plus snapshot numbers) |
| `src/model/tests.rs` | `#[cfg(test)]` snapshot/aggregation tests |
| `src/refresh.rs` | the five-minute pipeline (API + replica → SQLite → snapshot) |
| `src/replica.rs` | MySQL connection (env or `~/replica.my.cnf`), participant revision query (half-open window) |
| `src/time.rs` | UTC clock/format helpers, `format_num` thousands separators, and the single `arabic_count` counted-noun formatter shared by `model::home` and `web::{format,meta,pages}` |
| `src/arwiki/mod.rs` | Action API root: `ArwikiClient` (`API_URL`, `ApiResult`, client construction), private `http`/`participants`/`articles` modules, and the stable re-exports `ArwikiClient`, `ApiResult`, `ArticleMetaBatch`, `General`, `parse_participants` |
| `src/arwiki/http.rs` | shared request/JSON plumbing (`Deserialize`, `.query(params)`, error mapping) |
| `src/arwiki/participants.rs` | participant wikitext (`parse_participants`) and account metadata (`list=users`: edit count, registration, `wiki_groups`) |
| `src/arwiki/articles.rs` | `siteinfo`/`General`, `ArticleMetaBatch`, and article metadata (refs, langlinks, images, categories, infobox; missing-page ids) |
| `src/series/mod.rs` | series root: private `aggregate` and `tests`; re-exports `compute`/`compute_window`, defines `DEFAULT_SERIES_COUNT` (96) and `Candle`, `VolumePoint`, `SeriesMeta`, `SeriesResponse` |
| `src/series/aggregate.rs` | `compute` (now/96 wrapper), `compute_window` (explicit window end/count) and `compute_at`: bucketing of stored revisions into OHLC candles and volume points |
| `src/series/tests.rs` | `#[cfg(test)]` interval and bucket tests |
| `src/db/mod.rs` | store module root: `Db` (one mutex-guarded connection), `DbResult`, `open`/`in_memory`/`open_with_retry`, NFS pragmas (`TRUNCATE`, `synchronous=FULL`, 5 s `busy_timeout`), `path_from_env`; re-exports `SCHEMA_VERSION` and the metadata TTL constants |
| `src/db/schema.rs` | `SCHEMA_VERSION` (`"4"`), DDL, idempotent column migrations, `schema_version()` |
| `src/db/events.rs` | revision upserts, `events_window`, `hourly_activity`, refresh-run log |
| `src/db/ranges.rs` | `range_activity` and `first_event_ts` window queries |
| `src/db/metadata.rs` | `article_refs` cache: `metadata_needed`, `stale_orphan_refs`, `mark_missing`, `save_metadata`, `metadata_map`, `REFS_MAX_AGE_S`/`MISSING_RETRY_S`/`ORPHAN_RETRY_S` |
| `src/db/snapshots.rs` | `save_snapshot`, `load_snapshot`, `snapshot_version`, and `try_snapshot_version` (absent row vs read failure) |
| `src/db/test_support.rs` | `#[cfg(test)]` shared `db` fixtures |
| `src/web/mod.rs` | `AppState`, `SnapshotCache` (one-second version revalidation, last-good fallback), `MetaStatus`, query structs, `router`, and the public re-exports/view models (`NotFoundTemplate`, page templates, `PageQuery`/`RangeQuery`/`SymbolQuery`/`CompareQuery`/`SeriesQuery`) that keep `web::…` paths stable |
| `src/web/pages.rs` | eight server-rendered pages, `/articles.csv`, and their Askama/view-model types |
| `src/web/api.rs` | lazy JSON endpoints: `/api/home`, `/api/monitor`, `/api/series`, `/api/user`, `/api/meta`, `/api/status` |
| `src/web/meta.rs` | crawl surface (`/robots.txt`, `/sitemap.xml`), `/healthz`, the 404 fallback, `/status` page/data and the debug reload version |
| `src/web/format.rs` | formatting helpers: gap phrases through `time::arabic_count`, numbers, CSV cells and percent-encoding |
| `src/web/tests/` | `#[cfg(test)]` router/page tests, split one module per surface with shared fixtures in `support.rs` |
| `src/content.rs` | page labels + placeholder values (`data/home.json`) and the static contest registry (`Contest`, `contests()`) |
| `src/articles.rs` | default `/articles` page size (100); `per_page` also accepts 25/50/200 |
| `templates/` | base shell (skip link, nav, footer); contests index, home/overview, monitor, articles, compare, stock pages + inline scripts |
| `static/app.css` | dark tokens, Cairo, layout, status/loading text |

The module roots (`src/model`, `src/db`, `src/web`, `src/arwiki`, `src/series`)
keep the public paths stable: every child is private and callers import only
`kwwiki::model::{Snapshot, UserRow, Event, RangeKey, build_snapshot, ui_group, …}`,
`kwwiki::db::{Db, DbResult, SCHEMA_VERSION, path_from_env, REFS_MAX_AGE_S, …}`
and `kwwiki::web::{router, AppState, SnapshotCache, *Template, *Query}`;
`kwwiki::arwiki::{ArwikiClient, ApiResult, ArticleMetaBatch, General,
parse_participants}` and `kwwiki::series::{compute, Candle, VolumePoint,
SeriesMeta, SeriesResponse}` are likewise re-exported from their roots. Do not
reach into `model::snapshot::…` or `db::events::…` (or
`arwiki::articles::…`/`series::aggregate::…`); those paths are internal and
may move. `src/refresh.rs` and `src/replica.rs` remain single files because
their size does not justify a split; the directory split is only for `arwiki`
and `series`. `SCHEMA_VERSION` is defined in `src/db/schema.rs` (not `db/mod.rs`)
and re-exported as `db::SCHEMA_VERSION`; bump it there when the DDL or
migrations change. The inlined stylesheet path is `../../static/app.css` from
`pages.rs` and `meta.rs`.

## Deployment

`.github/workflows/deploy.yml` runs tests/clippy/build on every push to `main`,
then triggers the Toolforge component. `toolforge.yaml` defines the `web`
webservice (`command: web`, port 8000, `mount: all`, `/healthz`,
`replicas: 2`). The scheduled job references the published build image
(`--image tools-harbor.wmcloud.org/tool-quarry-documentation/web:latest`) and
writes the shared DB.

Two replicas make the component rollout rolling: the replacement pod starts
while the old one still answers, so `/healthz` and the pages stay available
during the swap. Measured before and after: the single-replica rollout produced
about 67 s of 503 responses; after `replicas: 2`, a forced rebuild showed about
4 s of connection churn and no 503s.

## Conventions

- **Rendered markup is pinned by tests.** `src/web/tests/` asserts substrings of
  the rendered HTML (tab labels and hrefs, `id="m-search"`, `>التعديلات</th>`,
  `apexcharts@4`, the empty-state lines, `!contains("?lang=")`). Treat those
  fragments as a contract: keep the ids, labels, table headers and asset pins
  stable when changing a template, and when a change intentionally alters one,
  update the matching assertion in the same commit. Do not delete or weaken a
  test to make a markup edit pass.
- axum 0.8 + Askama 0.16 (`WebTemplate` from `askama_web`).
- Multi-language UI (`ar/en/fr/de`; default `ar` RTL, others LTR) with a header flag language switcher and `?lang=`/`lang` cookie resolution.
- Server-rendered HTML; JavaScript is inline per page and progressive. No asset
  route: templates, CSS and the checked-in JSON are embedded with `include_str!`.
  With the module split, `static/app.css` is included as
  `../../static/app.css` from `src/web/pages.rs` and `src/web/meta.rs`.
- Cairo is the only font; chart options set the same family.
- The release route surface is the eight pages (`/`, `/overview`, `/monitor`, `/articles`,
  `/users`, `/indices`, `/compare`, and the footer-only `/status`), the
  `/articles.csv` download, `/healthz`, the crawl surface (`/robots.txt`,
  `/sitemap.xml`), and the six `/api/*` endpoints (`meta`,
  `status`, `home`, `monitor`, `series`, `user`); debug adds
  `/__dev/version`. Range query values come from `RangeKey`
  (`src/model/range.rs`, re-exported as `model::RangeKey`);
  do not invent per-surface aliases or a second window parser.
- **One Arabic counted-noun formatter.** `time::arabic_count` handles the
  1/2/3–10/11+ agreement and formats the number through `format_num`, which
  inserts thousands separators; `model::home` and `web::{format,meta,pages}`
  all call it. The old `Db::edits_by_user` and `Db::last_refresh_run` helpers
  were removed as dead code: range windows live in `db::ranges`, and the status
  reader is `web::meta::last_refresh_run`.
- **Credits and license.** The footer credits the developer (لوقا), the bot
  (LokasBot) and X (@lokas7755), and links the repository, the `GPL-3.0` license
  and `/status`. The private `arwikistar` repository is deliberately not linked
  from the public footer. The license is `GPL-3.0-or-later`, with the
  full text in `LICENSE` and matching Cargo/package metadata; keep all three in
  sync. Everything else hits the fallback: HTML 404 with the site
  shell, JSON 404 for `/api/*`, an empty body for `HEAD`, and the HTML 404 for
  unsupported methods.
