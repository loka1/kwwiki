# Design

## Tokens (`static/app.css`)

| Token | Value | Use |
|---|---|---|
| `--bg` | `#0a0e13` | page background with two soft radial glows |
| `--surface` | `#111923` | header, cards, tables, chart frames |
| `--surface-2` | `#17212d` | filter pills, hover state, totals row |
| `--fg` | `#e9eff7` | body text |
| `--muted` | `#92a3b8` | secondary text, footer, `.lead`, `.note` |
| `--border` | `#223041` | stronger borders (pills, buttons) |
| `--border-soft` | `#1a2532` | card and table dividers |
| `--accent` | `#4f9cf9` | links, active pills, accents |
| `--accent-soft` | `rgb(79 156 249 / 12%)` | active pill fill |
| `--success` / `--danger` | `#2ecc71` / `#ff5c5c` | green/red changes |
| `--c1` / `--c2` | `#4f9cf9` / `#f0883e` | compare chart side أ/ب lines and legend swatches |
| `--flame` | `#f0883e` | streak flame and streak day count |
| `--radius` / `--radius-sm` | `14px` / `10px` | panels / inner cards |
| `--shadow` | `0 12px 32px rgb(0 0 0 / 30%)` | panel elevation |
| `--font-sans` | `Cairo, "Segoe UI", Tahoma, "Noto Sans Arabic", sans-serif` | all text and chart fonts |

`color-scheme: dark` is set in `:root`; `<meta name="color-scheme">` declares
`dark light` so the dark page still renders before the stylesheet and print
media can switch to light tokens.

## Page head and favicon

`templates/base.html` declares the viewport, `description`, `theme-color`
`#0a0e13`, `color-scheme dark light`, Open Graph `website`/title/description
and an inline SVG favicon. The favicon is a base64 `data:image/svg+xml` URI — a
rounded dark tile with a blue «K» path — so there is no asset route and the
browser never requests `/favicon.ico`. `<title>` is a block: «تحليل مساهمات
المسابقة» by default, overridden by the 404 page with «الصفحة غير موجودة».

## Footer credits and license

`templates/base.html` renders two credit lines above the status links. The
first is `p.footer-credits[aria-label="اعتمادات المشروع"]` with three labelled
links: «المطور: لوقا» to `https://ar.wikipedia.org/wiki/مستخدم:لوقا`, «البوت:
LokasBot» to `مستخدم:LokasBot`, and «X: @lokas7755» to
`https://x.com/lokas7755` (the X handle carries `dir="ltr"`). The second line
reads «مشروع مفتوح المصدر» and links the repository, `arwikistar`, the license
(«الترخيص: GPL-3.0» pointing at the repo's `LICENSE`) and «حالة النظام»
(`/status`). All external links use `target="_blank"` with
`rel="noopener noreferrer"`. The site is `GPL-3.0-or-later`; the same license
appears in `Cargo.toml` and the repository metadata, and the full text is in
`LICENSE`. The credits are markup only: no JavaScript, storage or route is
involved.

## Crawl surface

`/robots.txt` and `/sitemap.xml` are documents, not pages: no shell, no CSS, no
inline script and no Arabic UI strings — only robots directives and absolute
URLs. Their content types are `text/plain; charset=utf-8` and
`application/xml; charset=utf-8`, so a crawler never parses the dark theme or
the favicon.

They expose the same seven public documents as the site, in navigation order:
`/`, `/monitor`, `/articles`, `/users`, `/indices`, `/compare` and the
footer-only `/status`. `/status` is listed even though it has no tab
(`active_tab = ""`) because it is a public read-only document; `/articles.csv`,
the six `/api/*` endpoints, `/healthz`, `/robots.txt` and the 404 page are
excluded so a search result never lands on a machine surface or an error.
`/sitemap.xml` does not list itself, and robots keeps `Allow: /` for the seven
pages while blocking the three machine surfaces (`Disallow: /api/`,
`Disallow: /articles.csv`, `Disallow: /healthz`), so a crawler indexes
documents only.

Each URL is absolute against the fixed `SITE_ORIGIN`, carries no query string
and no `?lang=` (the Arabic-only rule means no alternate-language URL exists),
and repeats the snapshot `generated_at` as `<lastmod>`. Without a live snapshot
the tag is omitted rather than invented, so the sitemap never advertises a
freshness the site does not have. There is no `changefreq` or `priority`: the
five-minute snapshot cadence would make both meaningless, and `lastmod` already
moves with every refresh.

## Components

| Class | Purpose |
|---|---|
| `.dual-row` | two-column grid holding «نبض المجموعات»/«مشاركة المستخدمين» and the daily/quality pair; stacks under 900px |
| `.help-row` | two-column grid holding «خلاصة اليوم مقابل الأمس»/«تحتاج اهتمامًا»; stacks under 900px |
| `.feature-row` | two-column grid for «سلاسل النشاط»/«أرقام قياسية خلال المسابقة» and «وافدون جدد»/«مقالات تحتاج مراجعة»; stacks under 700px |
| `.panel-icon` | small accent SVG beside a feature-panel heading |
| `.panel-links` | row of several panel links (the review panel's refs/categories shortcuts) |
| `.streak-days` / `.streak-flame` | flame + day-count badge in a streak row (`--flame`) |
| `.arrival-time` / `.record-sub` | tabular clock in an arrival row; muted or linked sub-line under a record card |
| `.record-card` | compact record card inside `.quality-grid.record-grid` |
| `.progress-panel` / `.progress-figures` | competition-progress panel: three figures (day, elapsed, remaining) above the bar |
| `.progress-figure` / `.progress-value` | one progress figure card with a tabular value |
| `.progress-track` / `.progress-fill` | pill track and accent→success fill whose `inline-size` is the elapsed percentage; the track's `aria-valuenow` mirrors it |
| `.progress-dates` | muted UTC window line under the progress bar |
| `.progress.is-loading` / `.progress-track.is-loading` | skeleton shimmer for the progress values/track until `/api/home` resolves |
| `.compare-wrap` / `.compare-table` | borderless metric table shared by the home today-vs-yesterday panel and `/compare` (metric, side أ, side ب, «ب − أ» delta); `.num` aligns values to the end |
| `.review-note` | muted caveat under the needs-attention list: review hint, not a verdict |
| `.panel` / `.panel-head` / `.panel-note` | bordered card holding one secondary section |
| `.rank-list` / `.rank-item` | ranking and needs-attention lists: position, link, count, and meta line |
| `.rank-top` / `.rank-pos` / `.rank-count` / `.rank-meta` | ranking row layout: rank number, name link, trailing count, and the created/size/creator meta line |
| `.pulse-list` / `.pulse-item` / `.pulse-pct` | wiki-group rows («نبض المجموعات») with red/green percent change (`pulse-up`, `pulse-down`, `pulse-flat`) |
| `.mini-tabs` / `.mini-tab` | two-tab switch inside the participation panel; also the `/users` sidebar sort toggles (الاسم / التعديلات / اليوم), which append ↑/↓ to the active label |
| `.panel-chart` | ApexCharts horizontal bar chart of the top 20 users by the selected metric |
| `.activity-scroll` / `.activity-legend` / `#activity-chart` | «نشاط الساعة» frame (horizontal scroll on phones), edits/articles swatches, and the 300px two-series hourly bar chart (640px wide under 560px; styles inline in `home.html`) |
| `.chart-data` / `.chart-data-count` / `.chart-data-scroll` / `.chart-data-table` / `.chart-data-caption` / `.chart-data-empty` | «عرض البيانات كجدول» disclosure under the hourly and compare charts: optional count, scrollable table, caption with the UTC window, tabular numeric cells, and the empty/loading row (styles inline in `home.html` and `compare.html`) |
| `.metric-tabs` / `.metric-tab` | user chart series: edits, articles, added bytes, net bytes, edits per article |
| `.chart-types` / `.chart-type-tab` | stock chart type: شموع / خط / مساحة (candles, line, area) |
| `.compare-layout` / `.compare-mode` / `.compare-pickers` / `.compare-picker` | `/compare` frame, user/index mode tabs, and the two side pickers (head, search, scrollable list); stacks in narrow widths |
| `.compare-chart` / `.compare-names` / `.compare-controls` / `.compare-note` | 340px two-line overlay chart, color/name legend line, metric/interval/scale controls and the absolute-view note (styles inline in `compare.html`) |
| `.compare-list` / `.compare-filter` | scrollable picker options and their per-side client-side search |
| `.compare-actions` / `.compare-copy-input` / `.compare-copy-status` | action row holding «تبديل الطرفين» and «نسخ رابط المقارنة», the readonly LTR URL input revealed only as the blocked-clipboard fallback, and its aria-live status line (styles inline in `compare.html`; the button and input start `hidden` and the empty status is not displayed) |
| `.swatch` / `.swatch-c2` | side أ/ب color chip from `--c1`/`--c2` used in legends and table headers |
| `.indicator-toggles` | SMA 9/21, EMA 9/21, VWAP, Bollinger(20, 2σ, on by default), RSI 14, ATR 14, volume and log-scale checkboxes (log disabled when the series has non-positive values) |
| `.range-tabs` / `.range-tab` | display-range presets 1h/اليوم/3 أيام/الأسبوع/الشهر/الكل (styles inline in `stock.html`); written to `?r=`, each maps to a fixed interval and bar cap — 1h→1m×60, 1d→15m×96, 3d→1h×72, 1w→2h×84, 1M→1d×30, all→1d with all loaded bars |
| `.copy-view` / `.copy-fallback` / `.copy-status` | «نسخ رابط العرض» button copying the canonical `u/i/r/m` view URL, readonly fallback input, and aria-live status text |
| `.fit-button` | “ملاءمة” resets the time scale and clears the range preset |
| `.csv-button` | «تنزيل CSV» on the stock and compare pages; disabled styling (muted color/border, `cursor: not-allowed`) until the disclosure table has loaded rows (styles inline in `stock.html` and `compare.html`) |
| `.stock-layout` | two-column stock view: right sidebar + chart, stacks under 1000px |
| `.stock-sidebar` / `.stock-link` | scrollable symbol list with active item; on `/users` it can be sorted by name or by edit counts from `/api/home`, on `/indices` it carries المحتوى/المجتمع/الجودة group labels |
| `.stock-search` | inline filter above the symbol list |
| `.stock-stats` / `.stock-stat` | per-user summary cards refreshed from `/api/user` (edits, articles, added/net bytes, today's edits, average gap, 7-day moving average, last edit) |
| `.interval-tabs` / `.interval-tab` | period switch 1د/5د/10د/15د/1س/2س/يوم/أسبوع/شهر; the 5-minute tab is active by default and the choice is kept in `?i=`. `/compare` uses the same control without the 2h tab |
| `.candle-chart` | 440px Lightweight Charts container for candles, line, or area plus volume and indicator overlays (520px at ≥1700px); bar spacing and price-scale margins adapt to the interval, viewport and enabled overlays; hosts the absolutely positioned legend |
| `.load-bar` | fixed 3px top sweep while `/api/series` loads (disabled under reduced motion) |
| `.chart-load-pill` | in-chart status pill «جارٍ تحميل البيانات…» |
| `.chart-legend` / `.legend-hint` / `.legend-body` | crosshair legend frame, its «حرّك المؤشر على الشموع» hint, and the hidden value block |
| `.legend-line` / `.legend-cell` / `.legend-key` / `.legend-val` / `.legend-time` | time + selected metric, OHLC and volume cells in LTR-tabular numbers; a second line holds Bollinger/RSI/ATR cells shown only when those toggles are on |
| `.legend-range` | visible-range «أعلى قيمة»/«أدنى قيمة» row, filled from loaded candles before the first paint |
| `.filter-chips` / `.filter-chip` / `.chip-label` / `.chip-value` / `.chip-x` | active-filter chip row above `/articles`: wrapping flex list, accent-soft pill links whose × turns danger on hover/focus, label in `--muted` and value wrapping inside the pill (styles inline in `articles.html`) |
| `.chip-action` / `.chip-clear` / `.chip-status` | «نسخ رابط التصفية» pill, «مسح الكل» pill with a danger hover border, and the aria-live copy status text; the blocked-clipboard fallback reuses `.copy-fallback` (styles inline in `articles.html`) |
| `.articles-summary` / `.summary-item` / `.summary-label` / `.summary-value` | filtered-result strip on `/articles`: count, total bytes, average known refs, average known «الفاصل عن المقالة السابقة» (بين المقالات; styles inline in `articles.html`) |
| `.export-link` / `.export-note` | «تصدير CSV» pill beside `/articles` filters and its cap/encoding note |
| `.articles-table` | article table: on `/articles` 12 columns (rank, title, creator, date, other wikis, images, categories, infobox, «الفاصل عن المقالة السابقة», bytes, edits, refs), on `/` the title/creator/date/bytes/refs recent form, and on `/users` title/bytes/refs. «معلومات» renders «نعم» when present, «لا» when the fetched page is known to have none, and «—» when not collected; the «الفاصل عن المقالة السابقة» column is the gap بين المقالات and shows «أول مقالة» for a creator's first creation. Empty states via `.empty-cell`: «لا نتائج مطابقة للتصفية» / «لا مقالات بعد» on `/articles`, «لا مقالات بعد.» on `/`, «لا بيانات لعرض المقالات.» with no `/users` selection, and «لا مقالات مسجلة لهذا المستخدم بعد.» for a selected user with no creation |
| `.articles-saved` / `.saved-save` / `.saved-list` / `.saved-apply` / `.saved-name` / `.saved-count` / `.saved-del` / `.saved-empty` / `.saved-error` / `.saved-status` | «التصفيات المحفوظة» tray on `/articles` (styles inline in `articles.html`): the name field + «حفظ التصفية» button, applied-entry links with the active-filter count, × delete, the empty line, a storage-write error line and the aria-live save/delete status |
| `.triple-row` | auto-fitting ranking grid (creators, editors, today, bytes) |
| `.quality-grid` / `.quality-card` | article-quality cards on the home page |
| `.skeleton` / `.skeleton-short` | shimmering placeholder bar (and 55%-width variant) for lazy panels |
| `.load-placeholder` / `.load-note` | stacked skeleton + «جارٍ تحميل البيانات…» caption inside charts and lists |
| `.recent-panel` | panel wrapping an articles table on `/` (recent articles) and `/users` (that user's latest articles) |
| `.panel-link` | small panel-head/link-row link: «كل المقالات», `/users` user page and contributions links, and «إزالة التصفية» |
| `.pagination` | الأولى/السابقة/التالية/الأخيرة controls plus a windowed page-number list (first, last, and pages within ±2), with active/disabled states; every link keeps the active `/articles` filters |
| `.pager-meta` / `.pager-jump` | position lines («عرض x–y من n» and «الصفحة p من n») and a no-JS page-number form that submits `GET /articles?page=…` with the active filters carried as hidden fields |
| `.monitor-controls` / `.search-box` | filter row above the monitor table (user scope الكل/حسب القواعد/الأكثر تغيرًا/الأكثر نشاطًا/الأقل نشاطًا with the contest-group subfilter under «حسب القواعد», wiki group, «الفترة» range, pace, minimum last-hour edits, size, 24-hour change, search) and the `/articles` filter form (search, creator, minimum size/refs/images/categories, metadata flags, sort, direction, page size) |
| `.table-wrap` | horizontal/vertical scroll container with rounded border |
| `.monitor-table` | sortable table with 19 data columns after a leading «تحديد» selection column: sticky grouped header rows, a sticky user-name column (the second cell, `nth-child(2)`, since selection comes first), totals footer; المستخدم/المجموعة are the always-rendered base columns, followed by the toggleable pace 1 / edits 5 / articles 5 / gaps 2 / summary 4 groups. The gap group is «متوسط الفاصل (تعديل)» (بين التعديلات) and «متوسط الفاصل (مقالة)» (بين المقالات) |
| `.select-col` / `.select-cell` / `.row-select` / `.row-selected` | leading «تحديد» checkbox column (fixed 2.8rem, centered, not sticky) and the picked-row highlight; never a data column, column-toggle group, CSV field or saved-view field |
| `.compare-bar` / `.compare-hint` / `.compare-note` / `.compare-action` | inline selection strip above the monitor table (styles inline in `monitor.html`): one-pick hint, the two-pick «قارن المحددين» pill linking to `/compare?mode=user&a=…&b=…`, and the monitor's own `.compare-note` two-pick-limit message; hidden at zero picks |
| `.monitor-columns` | «الأعمدة» tray in the action row (styles inline in `monitor.html`) |
| `.monitor-views` / `.view-save` / `.view-list` / `.view-apply` / `.view-default` / `.view-del` / `.view-empty` / `.view-io` / `.view-mode` / `.view-error` | «العروض المحفوظة» tray: name input + save button, saved-view list with apply/delete and the «افتراضي» marker, the export/import buttons with their hidden file input, the merge/replace radiogroup, and the `role="alert"` import-error line (styles inline in `monitor.html`) |
| `.pace-badge` / `.pace-up` / `.pace-flat` / `.pace-quiet` | derived «وتيرة» pill: صاعدة (accent), مستقرة (surface), هادئة (muted outline) |
| `.copy-area` | fixed textarea fallback for clipboard-blocked TSV/name copies; Escape or blur removes it |
| `.hide-edits` / `.hide-articles` / `.hide-gaps` / `.hide-summary` / `.hide-pace` | classes on `#monitor-table` hiding one column group (5/5/2/4/1 columns) |
| `.cols-hidden` | `min-inline-size: max-content` so a narrowed table does not stretch |
| `.change-up` / `.change-down` | green/red values for 24-hour change |
| `.heatmap` / `.heatmap-head` / `.heatmap-controls` | «خريطة الحرارة» section with the inline filter tray (search input, filter pills, summary bar) |
| `.filter` | `<details>` pill: summary shows label + current value; panel holds checkboxes or number fields |
| `.filter-menu` | absolute option panel; `data-single` enforces one checked option |
| `.filter-search` | inline search pill at the start of the «خريطة الحرارة» tray |
| `.range-bar` / `.range-label` / `.range-select` / `.range-status` / `.range-today-note` | home «المدة» selector above the cards (styles inline in `home.html`): label + native `<select>`, an aria-live status line that reports the window or loading/error, and the muted «هذا القسم يعرض بيانات اليوم فقط» note shown under each section that a range does not re-scope |
| `.articles-range` / `.range-caption` / `.range-option` | server-rendered «الفترة» strip above `/articles`: GET form of pill buttons (1h/6h/1d/3d/yesterday/1w/1m/all) with an active accent state and every other filter carried as hidden fields (styles inline in `articles.html`) |
| `.filter-field` / `.filter-number` | labelled number row inside a tray (minimum today's edits, change threshold) |
| `.filter-hint` | muted helper text inside a tray or menu |
| `.filter-bar` / `.filter-count` / `.filter-actions` / `.filter-action` | active-filter summary («لا فلاتر نشطة» / «n فلاتر نشطة») with «مسح الكل» and «إغلاق» |
| `.subfilter` | nested «المجموعات» details with group checkboxes built from the `groups` payload, shown only for «حسب القواعد» |
| `.section-divider` | horizontal rule between the daily cards and «خريطة الحرارة» |
| `.heatmap-chart` | ApexCharts treemap under «خريطة الحرارة»: of **today** by default, or of the selected `?range` window (tiles then come from `range_stats.users`, so zero-edit users drop out); tile area = selected metric, color = change vs yesterday (green/red) or relative size (blue gradient), with change coloring unavailable in a range; tile labels scale 10–26px with tile area (weight 600 on large tiles) and are hidden when the tile or label does not fit |
| `.heatmap-note` | muted explanation of tile size and color |
| `.site-header` | top band holding the compact metrics strip; no site name |
| `.header-status` / `.refresh-count` | header countdown cell («التحديث القادم بعد mm:ss»), tabular and separated by a hairline |
| `.meta-status` / `.meta-item` / `.meta-time` | footer status row (inline styles in `base.html`): last update (LTR), Arabic source label (`replica+api` → «قاعدة بيانات المسابقة وواجهة ويكيبيديا», `demo` → «بيانات تجريبية», other keys verbatim) and waiting text; `aria-live="polite"` |
| `.meta-chip` | danger-outlined «بيانات قديمة» chip, shown only when `stale` |
| `.status` / `.status-head` / `.status-intro` / `.status-chip` / `.status-grid` / `.status-card` / `.status-value` / `.status-note` / `.status-badge` / `.status-footer` / `.status-countdown` / `.status-links` / `.status-error` | `/status` frame (styles inline in `status.html`): freshness chip (`.fresh`/`.stale`/`.wait`), auto-fitting `minmax(11rem, 1fr)` card grid, tabular values and muted notes, the last-run badge (`.ok`/`.error`/`.none`), the 1-second auto-refresh countdown, `/` and `/api/status` links, and a poll-error line that stays `hidden` until a request fails |
| `.header-inner` | full-width header row; stats wrap on 701–1200px and scroll horizontally on phones |
| `.wrap` | full-width content column; 1.25rem side padding, 1.75rem at ≥1700px |
| `.site-footer` | bottom band: footer status row, developer/bot/X credits, then repo, arwikistar, GPL license and `/status` links |
| `.nf` / `.nf-code` / `.nf-path` / `.nf-links` | 404 page frame (max 40rem): oversized accent «404», heading and explanation, the attempted path in an LTR monospace pill that wraps anywhere, and the six section pills; links stretch full width under 420px (styles inline in `404.html`) |
| `.lead` | muted page lead paragraph (articles, users, indices, monitor, compare) |
| `.note` | muted footnote (articles, users, indices, monitor, compare) |
| `.stats` / `.stat` | compact header metric strip; `.stat-label`, `.stat-value`; separated by hairline borders |
| `.quick-links` / `.quick-grid` / `.quick-card` | home page cards linking to /monitor, /articles, /users, /indices |
| `.rank-name` | ranking username link to `/users?u=<encoded name>` (positions 1–5) or, in the needs-attention list, the article link to arwiki (positions 1–8) |
| `.top-row` | two-column grid: «ملخص اليوم» cards beside the «المؤشرات» cards; stacks under 1100px |
| `.index-cards` / `.index-card` | stock-style index cards with today-scoped names («مقالات أُنشئت اليوم», «تعديلات اليوم», «تعديلات اليوم على المقالات القائمة», «مستخدمون نشطون اليوم»): name, value, colored change labelled «مقارنة بالأمس», sparkline; 2 columns, 1 under 520px |
| `.spark` | inline SVG polyline; green for `up`, red for `down` |
| `.scroll-hint` | touch-only hint above a horizontally scrollable table (`.monitor-hint` ≤1500px, `.articles-hint` ≤700px) |

## Rules

- **Arabic-only.** `<html lang="ar" dir="rtl">`; no language switch, no `?lang=` parameter, no LTR variant. The only English text is Latin project names/URLs.
- **Logical properties only.** Use `margin-inline`, `padding-inline`, `border-block`, `text-align: start`. `left`/`right`/`margin-left` are bugs in RTL.
- **Tokens, not literals.** No colors or spacing values outside `:root` except `0`, `1px`, and the type scale already present.
- **CSS is inlined** by the templates; there is no asset route. External stylesheets are Cairo (Google Fonts) and ApexCharts' stylesheet on `/`; scripts are ApexCharts 4 (home heatmap, participation, hourly activity) and Lightweight Charts 4.2 (stock and compare pages), both from jsDelivr. Cairo is the only font.
- **Inline app JavaScript** in `templates/home.html`, `templates/monitor.html`,
  `templates/articles.html` (active-filter chips render server-side; the script
  implements «نسخ رابط التصفية» and its readonly fallback plus the saved-filter
  tray), `templates/stock.html`, `templates/compare.html`, and
  `templates/status.html` (the 60-second `/api/status` refresh and its
  countdown) powers charts, filters, sorting, saved views, row selection for
  comparison, keyboard navigation, period switches and the status cards;
  release pages do not include the `/__dev/version` poller (debug builds only).
- **Dark only**; no light theme and no toggle.
- **Responsive contract:** no horizontal document scrollbar at 360, 768, 1024, 1366, 1920, or 2560px; monitored tables scroll inside `.table-wrap` with a hint on touch widths; chart containers resize with the viewport (ApexCharts auto-resize, Lightweight Charts `autoSize`).

## Copy conventions

- **Counted nouns.** Use the four Arabic forms 1 / 2 / 3–10 / 11+ and never a
  bare number before a singular: `مقالة واحدة`, `مقالتان`, `3 مقالات`,
  `203 مقالة`; likewise `تعديل واحد`, `تعديلان`, `تعديلات`, `تعديلًا`; `صف
  واحد`, `صفين`, `صفوف`, `صفًا`; `مستخدم واحد`, `مستخدمان`, `مستخدمين`,
  `مستخدمًا`. The `/articles` pager applies the article forms to its total
  («عرض 1–100 من 203 مقالة»), and the monitor's CSV status reads «0 صفوف» or
  the matching counted phrase, never a wrong bucket such as «11 صفوف» (11+
  takes «صفًا»).
- **Pace labels agree with the feminine noun «وتيرة»:** «صاعدة», «مستقرة»,
  «هادئة» (not «صاعد/مستقر/هادئ»). Elapsed-time text also uses counted forms
  (`منذ دقيقة`, `منذ ساعتين`, `منذ 3 أيام`, `منذ 40 يومًا`).
- **Gap labels stay distinct.** The article column is «الفاصل عن المقالة
  السابقة» (per creation; «أول مقالة» when none), the article summary is
  «متوسط الفاصل بين المقالات», the monitor columns are «متوسط الفاصل
  (تعديل)» (بين التعديلات) and «متوسط الفاصل (مقالة)» (بين المقالات), and the
  stock summary is «متوسط الفاصل بين التعديلات». Do not shorten both monitor
  gaps to the same «متوسط الفاصل» label.
- **CSV headers are Arabic and stable.** `/articles.csv` uses exactly:
  العنوان، المنشئ، تاريخ الإنشاء، الحجم (بايت)، التعديلات، المراجع، الويكيات
  الأخرى، الصور، التصنيفات، معلومات، الفاصل عن المقالة السابقة (ثانية)، معرف
  الصفحة، الرابط. The monitor CSV keeps المستخدم/المجموعة plus the visible
  column groups' Arabic headers (its «الفترة» is a filter, not an exported
  column); stock and compare exports also use Arabic headers.
- **Participant terminology.** A participant is «مشارك» in competition prose
  and comparison surfaces: «المشاركون الجدد», «قارن مشاركين», «لا يوجد
  مشاركون صالحون للمقارنة…», and the `/monitor` lead «نشاط المشاركين». Keep
  «مستخدم» where the text is about the wiki account or an account control:
  the `/users` page and its empty state, «مستخدمون نشطون اليوم», the monitor's
  «المستخدم» column and «يمكن تحديد مستخدمين اثنين فقط للمقارنة.», and
  MediaWiki page/URL text («مستخدم:…», «صفحة المستخدم»).

## Not found

Unknown paths and unsupported non-API methods render `404.html` inside the
normal shell (header countdown, nav, footer) with `active_tab = ""` and the title
«الصفحة غير موجودة». The attempted path is percent-decoded, HTML-escaped and
displayed inside `code.nf-path` with `dir="ltr"` (URLs are left-to-right) and
`overflow-wrap: anywhere`; the six pills link to «الرئيسية» and every section,
and become equal-width under 420px. `/api/*` is exempt: an unmatched API path
returns JSON `{"error":"not_found"}`, any `HEAD` returns an empty 404 body, and
other unmatched non-API methods receive this same HTML page. The layout keeps
the no-horizontal-scroll contract at 360px.

## Accessibility

- **Skip link + landmark.** `base.html` starts with `.skip-link` («تخطَّ إلى المحتوى») targeting `main#main-content`, which carries `tabindex="-1"` so focus moves there.
- **Current page.** Every nav tab sets `aria-current="page"` when active; pagination does the same for the current page.
- **Focus.** A global `:focus-visible` ring (2px `--accent`, 2px offset) covers links, buttons, tabs, filter summaries, stock links, pagination, pager buttons, monitor rows, and the saved-view controls; custom search/filter wrappers show a `:focus-within` ring.
- **Reduced motion.** `prefers-reduced-motion: reduce` collapses all animation/transition durations to 0.01 ms, disables smooth scrolling and the skip-link transition, freezes skeletons, and turns the load bar into a static full-width fill.
- **Print.** `@media print` switches to light tokens, hides the header, nav, footer, controls, pagination, scroll hints, loading indicators and buttons, and releases `.table-wrap` so the data prints unclipped.
- **Keyboard.** Monitor rows are focusable one at a time: arrows move, Enter opens the user, `c` copies the row; each row's «تحديد» checkbox is a real labelled checkbox (`aria-label="تحديد <name> للمقارنة"`) that never triggers the row link, and the saved-view name field saves on Enter and Escape dismisses the clipboard fallback. Heatmap tiles use a roving tabindex — one tile is the tab stop, arrow keys move to the nearest tile in that direction, and Home/End jump to the first/last tile. The hourly chart box and the group-pulse summary are focusable `role="group"` regions whose `aria-label` carries the same summary as their visible data.

## Live data states

- **Header countdown:** server-rendered «التحديث القادم بعد mm:ss» is ticked
  every second from `generated_at + 300`, then shows «جارٍ التحديث…» when
  overdue and «بانتظار أول تحديث» without a snapshot. `/api/meta` is polled
  every 60 s (10 s retry while a snapshot exists) and also refreshes the footer.
- **Footer status:** `.meta-status` lists «آخر تحديث» (LTR ISO time) and the
  Arabic source label — `replica+api` → «قاعدة بيانات المسابقة وواجهة
  ويكيبيديا», `demo` → «بيانات تجريبية», any other key verbatim — or
  «بانتظار أول تحديث»; the «بيانات قديمة» chip appears once the snapshot is
  older than 15 minutes. The shell derives "has snapshot" from a non-empty,
  non-`demo` source.
- **`/status`:** the six cards are server-rendered from the same `StatusData`
  as `/api/status`, then re-fetched every 60 s and re-rendered in place without
  a reload; a 1-second countdown reads «التحديث التلقائي بعد mm:ss» / «جارٍ
  التحديث…». The chip and age use the status surface's **300 s** window
  (`age_s >= 300`), not the shell's 15-minute chip; the age is recomputed
  client-side from `generated_at` and the browser clock. No snapshot means
  «بانتظار أول تحديث», `—` for the counts and age, and «لا يوجد سجل تحديث»
  until a run is recorded (the schema version still renders, and a recorded run
  can still be shown). A failed poll
  unhides the soft «تعذّر تحديث الحالة، وستُعاد المحاولة تلقائيًا.» line and
  schedules the next poll; the rendered values stay. `refresh.status` is
  labelled «ناجح»/«فاشل», and its free-form detail is never sent.
- **`/status` nav:** the page is reachable from the footer «حالة النظام» link,
  not from the six-tab nav, so `active_tab` is empty and no tab is marked
  current.
- **Lazy sections:** progress, the «خلاصة اليوم مقابل الأمس» panel,
  needs-attention, «خريطة الحرارة», pulse, participation, rankings, hourly activity, the
  two feature rows (streaks/records, arrivals/review flags) and the monitor
  table show `.skeleton` or `.load-placeholder` blocks until their
  `IntersectionObserver` fires; one `/api/home` fetch then fills every overview
  section. A failed fetch replaces each panel with one error message
  (`.empty-cell` on tables/lists, `.chart-status` on charts). Heatmap filters
  repaint locally and show «لا نتائج مطابقة للفلاتر» instead of an empty chart.
  The hourly box starts with the skeleton and a loading `aria-label`, then
  either draws the 48 bars or shows «لا نشاط مسجل في آخر 48 ساعة.» in the box
  and its table; error text replaces both.
- **Monitor:** while `/api/monitor` is in flight the «تحديث» button is disabled
  and the updated line appends «جارٍ التحديث…»; failure shows «تعذّر التحديث»
  and keeps existing rows. Column toggles persist in `localStorage`; saved
  views store search, preset, every column checkbox, the user scope and contest
  groups, size/change buckets, the selected wiki groups, the «الفترة» range,
  the pace bucket and the minimum last-hour edits, plus a default id, under
  `kwwiki.monitor.views.v4` (v1–v3 views load with missing population filters
  taken from the preset, group/pace/minimum-edit filters off and an absent
  period as «الكل», then are rewritten as v4 on read; local storage
  unavailable or malformed JSON falls back to no views). The scope list is الكل/حسب القواعد/«الأكثر تغيرًا»
  (stored key `observer`)/«الأكثر نشاطًا»/«الأقل نشاطًا»; there is no watchlist
  scope, and any stored value outside that allow-list (including `watch`) loads
  as «الكل».
  «تصدير العروض» downloads a pretty-printed `{version: 4, exported_at, views}`
  document named `kwwiki-monitor-views-YYYYMMDD-HHMM.json` (no default id), and
  «استيراد العروض» merges such a file by view name or replaces the whole list;
  a v3 file is accepted and migrated with `range: all`, while any other
  version, malformed structure or invalid view leaves the stored views
  untouched and prints one message in `.view-error`.
  Row selection for comparison is separate from all of that: the leading
  «تحديد» checkbox column is not a column group, CSV field or saved-view field,
  the selection is capped at two names (a third check is undone and the bar
  prints «يمكن تحديد مستخدمين اثنين فقط للمقارنة.»), one pick shows «اختر
  مستخدمًا آخر للمقارنة», and two show «قارن المحددين» →
  `/compare?mode=user&a=<first>&b=<second>` in pick order. Picks are keyed by
  name and re-applied on render, so sorting and «تحديث» keep them; presets, a
  user-scope change and applying a saved view clear them. The user-name cell is
  the sticky one (`nth-child(2)`); the selection cells scroll normally.
  The group menu lists only distinct
  `wiki_groups` keys that have Arabic labels, never raw English keys; its
  «الكل»/«مسح» actions and active-count badge sit in the filter tray. «تنزيل
  CSV» warns «البيانات لم تُحمَّل بعد» before the first load, and TSV copy falls
  back to a selectable textarea when the clipboard is blocked.
- **`/compare`:** the page starts loading both sides at once, shows the
  `.load-bar`/`.chart-load-pill`, and hides the legend until data arrives. With
  no usable pair the shell renders the `insufficient` message («لا يوجد
  مشاركون صالحون للمقارنة في البيانات المحمّلة بعد؛ ستظهر المقارنة بعد أول
  تحديث.» for participants, «لا توجد مؤشرات صالحة للمقارنة بعد؛ ستظهر المقارنة
  بعد أول تحديث.» for indices). Once series load, one missing side shows «لا توجد
  بيانات كافية للطرف أ («…») بعد؛ يُعرض الطرف ب وحده.» (or the mirrored ب/أ
  sentence) and still draws the other; both missing shows «لا توجد بيانات كافية
  للمقارنة بعد؛ لم تُسجَّل أي تعديلات لأي من الطرفين.». When either first close
  is ≤0, the percent tab is disabled, the view becomes absolute, and
  `.compare-note` explains why. «تبديل الطرفين» follows its server-rendered
  swapped `mode/a/b/i/m` href without JavaScript; with the script running a
  plain click swaps keys, names and data in place — picker heads, active rows,
  legend keys, chart colors (side أ keeps `--c1`, side ب keeps `--c2`, so the
  entities trade colors), the server-rendered participant table (columns
  flipped, delta phrases/sign mirrored) and the client-rendered summary/data
  table (deltas change sign) — then rewrites the address bar and every picker
  and swap `href` to the swapped canonical URL, while modifier and middle
  clicks open that href in a new tab. «نسخ رابط المقارنة» is hidden until the
  script initializes; it copies the absolute canonical `/compare` URL (the
  Clipboard API only on a secure context) and otherwise reveals a readonly
  input with the URL selected and tries `execCommand("copy")`, reporting
  « · نُسخ الرابط» or « · انسخ الرابط يدويًا» in its aria-live status.
  «تنزيل CSV» stays disabled until the
  comparison table has rows and disables again on an empty or failed reload.
- **`/articles.csv`:** generated on request from the snapshot, so it reflects
  the same data as the table; it never paginates, and the row cap is visible
  only through `X-Truncated`/`X-Total-Rows`. Formula-like text (`=`, `+`, `-`,
  `@`, tab, CR at the start) is prefixed with `'` inside its quoted field.
- **`/articles` saved filters:** «التصفيات المحفوظة» lives only in
  `localStorage` under `kwwiki.articles.filters.v1` as
  `{version: 1, filters: [{id, name, filters}]}`, where `filters` is the
  current query string minus `page` (including `range`). Saving takes the name field (empty →
  «تصفية N», capped at 40 characters), replaces an entry with the same name
  (keeping its id), and moves it to the top; Enter in the field saves. Each row
  is a link to `/articles?<filters>&page=1` plus a × delete and shows the
  number of non-default filters, and the summary badge shows the list length.
  The stored list is only rendered — **no saved filter is auto-applied on
  page load**, so a plain `/articles` visit stays unfiltered. Malformed JSON or
  an invalid entry is dropped; a failed write shows «تعذّر الحفظ في هذا
  المتصفح.» and leaves the list in memory. Escape or an outside click closes
  the tray.
- **Stock pages:** the top `.load-bar` and `.chart-load-pill` mark loading and
  the legend hides during the request; `#chart-status` reports «جارٍ تحميل
  البيانات…», an empty period, or a fetch failure, while the canvas stays
  mounted so controls keep working. Range presets switch to the preset interval
  and reuse the in-page cache when available (otherwise refetch); the copied
  view link includes `u`/`i`/`r`/`m`; `R` clears the cache and refetches unless
  focus is in an input. «تنزيل CSV» is disabled until the disclosure table has
  rows and disables again whenever that table is cleared. With no participants
  the `/users` sidebar and chart read «لا يوجد مستخدمون في هذه اللقطة بعد؛
  ستظهر القائمة بعد أول تحديث.», a selected user with no chart points shows
  «لا توجد بيانات كافية لهذا المستخدم بعد؛ ستظهر بعد أول تحديث.», and an
  unknown `?u=` is canonicalized to the first listed user (the URL is
  rewritten); a failed `/api/user` leaves the server-rendered summary cards
  unchanged. The latest-articles panel stays empty until `/api/home` resolves
  and then shows «لا بيانات لعرض المقالات.» with no selection or «لا مقالات
  مسجلة لهذا المستخدم بعد.» for a selected user with no creation.
- Real rows can contain `—` for a metadata value that has not been collected
  yet; do not style it as a zero.
