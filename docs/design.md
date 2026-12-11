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
| `--flame` | `#f0883e` | streak flame and streak day count |
| `--radius` / `--radius-sm` | `14px` / `10px` | panels / inner cards |
| `--shadow` | `0 12px 32px rgb(0 0 0 / 30%)` | panel elevation |
| `--font-sans` | `Cairo, "Segoe UI", Tahoma, "Noto Sans Arabic", sans-serif` | all text and chart fonts |

`color-scheme: dark` is set in `:root` and in `<meta name="color-scheme">`.

## Components

| Class | Purpose |
|---|---|
| `.dual-row` | two-column grid holding «نبض المجموعات»/«مشاركة المستخدمين» and the daily/quality pair; stacks under 900px |
| `.help-row` | two-column grid holding «خلاصة اليوم مقابل الأمس»/«تحتاج اهتمامًا»; stacks under 900px |
| `.feature-row` | two-column grid for «سلاسل النشاط»/«أرقام قياسية اليوم» and «وافدون جدد»/«مقالات تحتاج مراجعة»; stacks under 700px |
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
| `.compare-wrap` / `.compare-table` | borderless today-vs-yesterday table (metric, today, yesterday, percent change); `.num` aligns values to the end |
| `.review-note` | muted caveat under the needs-attention list: review hint, not a verdict |
| `.panel` / `.panel-head` / `.panel-note` | bordered card holding one secondary section |
| `.rank-list` / `.rank-item` | ranking and needs-attention lists: position, link, count, and meta line |
| `.rank-top` / `.rank-pos` / `.rank-count` / `.rank-meta` | ranking row layout: rank number, name link, trailing count, and the created/size/creator meta line |
| `.pulse-list` / `.pulse-item` / `.pulse-pct` | wiki-group rows («نبض المجموعات») with red/green percent change (`pulse-up`, `pulse-down`, `pulse-flat`) |
| `.mini-tabs` / `.mini-tab` | two-tab switch inside the participation panel; also the `/users` sidebar sort toggles (الاسم / التعديلات / اليوم), which append ↑/↓ to the active label |
| `.panel-chart` | ApexCharts horizontal bar chart of the top 20 users by the selected metric |
| `.metric-tabs` / `.metric-tab` | user chart series: edits, articles, added bytes, net bytes, edits per article |
| `.chart-types` / `.chart-type-tab` | stock chart type: شموع / خط / مساحة (candles, line, area) |
| `.indicator-toggles` | SMA 9/21, EMA 9/21, VWAP, Bollinger(20, 2σ, on by default), RSI 14, ATR 14, volume and log-scale checkboxes (log disabled when the series has non-positive values) |
| `.range-tabs` / `.range-tab` | display-range presets 1h/اليوم/3 أيام/الأسبوع/الشهر/الكل (styles inline in `stock.html`); written to `?r=` and mapped to the closest interval |
| `.copy-view` / `.copy-fallback` / `.copy-status` | «نسخ رابط العرض» button, readonly fallback input, and aria-live status text |
| `.fit-button` | “ملاءمة” resets the time scale and clears the range preset |
| `.stock-layout` | two-column stock view: right sidebar + chart, stacks under 1000px |
| `.stock-sidebar` / `.stock-link` | scrollable symbol list with active item; on `/users` it can be sorted by name or by edit counts from `/api/home`, on `/indices` it carries المحتوى/المجتمع/الجودة group labels |
| `.stock-search` | inline filter above the symbol list |
| `.stock-stats` / `.stock-stat` | per-user summary cards refreshed from `/api/user` (edits, articles, added/net bytes, today's edits, average gap, 7-day moving average, last edit) |
| `.interval-tabs` / `.interval-tab` | 1m–1M period switch; the 5-minute tab is active by default and the choice is kept in `?i=` |
| `.candle-chart` | 440px Lightweight Charts container for candles, line, or area plus volume and indicator overlays (520px at ≥1700px); bar spacing and price-scale margins adapt to the interval, viewport and enabled overlays; hosts the absolutely positioned legend |
| `.load-bar` | fixed 3px top sweep while `/api/series` loads (disabled under reduced motion) |
| `.chart-load-pill` | in-chart status pill «جارٍ تحميل البيانات…» |
| `.chart-legend` / `.legend-hint` / `.legend-body` | crosshair legend frame, its «حرّك المؤشر على الشموع» hint, and the hidden value block |
| `.legend-line` / `.legend-cell` / `.legend-key` / `.legend-val` / `.legend-time` | time + selected metric, OHLC and volume cells in LTR-tabular numbers; a second line holds Bollinger/RSI/ATR cells shown only when those toggles are on |
| `.legend-range` | visible-range «أعلى قيمة»/«أدنى قيمة» row, filled from loaded candles before the first paint |
| `.articles-table` | article table: on `/articles` 12 columns (rank, title, creator, date, other wikis, images, categories, infobox, previous-article gap, bytes, edits, refs), on `/` the title/creator/date/bytes/refs recent form, and on `/users` title/bytes/refs; empty states via `.empty-cell`: «لا نتائج مطابقة للتصفية» / «لا مقالات بعد» on `/articles`, «لا مقالات بعد.» on `/`, «لا مقالات مسجلة لهذا المستخدم بعد.» on `/users` |
| `.triple-row` | auto-fitting ranking grid (creators, editors, today, bytes) |
| `.quality-grid` / `.quality-card` | article-quality cards on the home page |
| `.skeleton` / `.skeleton-short` | shimmering placeholder bar (and 55%-width variant) for lazy panels |
| `.load-placeholder` / `.load-note` | stacked skeleton + «جارٍ تحميل البيانات…» caption inside charts and lists |
| `.recent-panel` | panel wrapping an articles table on `/` (recent articles) and `/users` (that user's latest articles) |
| `.panel-link` | small panel-head/link-row link: «كل المقالات», `/users` user page and contributions links, and «إزالة التصفية» |
| `.pagination` | الأولى/السابقة/التالية/الأخيرة controls plus a windowed page-number list (first, last, and pages within ±2), with active/disabled states; every link keeps the active `/articles` filters |
| `.pager-meta` / `.pager-jump` | position lines («عرض x–y من n» and «الصفحة p من n») and a no-JS page-number form that submits `GET /articles?page=…` with the active filters carried as hidden fields |
| `.monitor-controls` / `.search-box` | filter row above the monitor table and the `/articles` filter form (search, creator, minimum size/refs/images/categories, metadata flags, sort, direction, page size) |
| `.table-wrap` | horizontal/vertical scroll container with rounded border |
| `.monitor-table` | 18-column sortable table: sticky grouped header rows, sticky first column, totals footer; the first two columns (المستخدم/المجموعة) are fixed |
| `.monitor-columns` | «الأعمدة» tray in the action row (styles inline in `monitor.html`) |
| `.hide-edits` / `.hide-articles` / `.hide-gaps` / `.hide-summary` | classes on `#monitor-table` hiding one column group (5/5/2/4 columns) |
| `.cols-hidden` | `min-inline-size: max-content` so a narrowed table does not stretch |
| `.change-up` / `.change-down` | green/red values for 24-hour change |
| `.heatmap` / `.heatmap-head` / `.heatmap-controls` | heatmap section with the inline filter tray (search input, filter pills, summary bar) |
| `.filter` | `<details>` pill: summary shows label + current value; panel holds checkboxes or number fields |
| `.filter-menu` | absolute option panel; `data-single` enforces one checked option |
| `.filter-search` | inline search pill at the start of the heatmap tray |
| `.filter-field` / `.filter-number` | labelled number row inside a tray (minimum today's edits, change threshold) |
| `.filter-hint` | muted helper text inside a tray or menu |
| `.filter-bar` / `.filter-count` / `.filter-actions` / `.filter-action` | active-filter summary («لا فلاتر نشطة» / «n فلاتر نشطة») with «مسح الكل» and «إغلاق» |
| `.subfilter` | nested «المجموعات» details with group checkboxes built from the `groups` payload, shown only for «حسب القواعد» |
| `.section-divider` | horizontal rule between the daily cards and the heatmap |
| `.heatmap-chart` | ApexCharts treemap of **today**: tile area = selected metric, color = change vs yesterday (green/red) or relative size (blue gradient); tile labels scale 10–26px with tile area (weight 600 on large tiles) and are hidden when the tile or label does not fit |
| `.heatmap-note` | muted explanation of tile size and color |
| `.site-header` | top band holding the compact metrics strip; no site name |
| `.header-status` / `.refresh-count` | header countdown cell («التحديث القادم بعد mm:ss»), tabular and separated by a hairline |
| `.meta-status` / `.meta-item` / `.meta-time` | footer status row (inline styles in `base.html`): last update (LTR), source and waiting text; `aria-live="polite"` |
| `.meta-chip` | danger-outlined «بيانات قديمة» chip, shown only when `stale` |
| `.header-inner` | full-width header row; stats wrap on 701–1200px and scroll horizontally on phones |
| `.wrap` | full-width content column; 1.25rem side padding, 1.75rem at ≥1700px |
| `.site-footer` | bottom band with repo and arwikistar links |
| `.lead` | muted page lead paragraph (articles, users, indices, monitor) |
| `.note` | muted footnote (articles, users, indices, monitor) |
| `.stats` / `.stat` | compact header metric strip; `.stat-label`, `.stat-value`; separated by hairline borders |
| `.quick-links` / `.quick-grid` / `.quick-card` | home page cards linking to /monitor, /articles, /users, /indices |
| `.rank-name` | ranking username link to `/users?u=<encoded name>` (positions 1–5) or, in the needs-attention list, the article link to arwiki (positions 1–8) |
| `.top-row` | two-column grid: «ملخص اليوم» cards beside the «المؤشرات» cards; stacks under 1100px |
| `.index-cards` / `.index-card` | stock-style index cards: name, value, colored change, sparkline; 2 columns, 1 under 520px |
| `.spark` | inline SVG polyline; green for `up`, red for `down` |
| `.scroll-hint` | touch-only hint above a horizontally scrollable table (`.monitor-hint` ≤1500px, `.articles-hint` ≤700px) |

## Rules

- **Arabic-only.** `<html lang="ar" dir="rtl">`; no language switch, no `?lang=` parameter, no LTR variant. The only English text is Latin project names/URLs.
- **Logical properties only.** Use `margin-inline`, `padding-inline`, `border-block`, `text-align: start`. `left`/`right`/`margin-left` are bugs in RTL.
- **Tokens, not literals.** No colors or spacing values outside `:root` except `0`, `1px`, and the type scale already present.
- **CSS is inlined** by the templates; there is no asset route. External stylesheets are Cairo (Google Fonts) and ApexCharts' stylesheet on `/`; scripts are ApexCharts 4 (home heatmap, participation) and Lightweight Charts 4.2 (stock pages), both from jsDelivr. Cairo is the only font.
- **Inline app JavaScript** in `templates/home.html`, `templates/monitor.html`, and `templates/stock.html` powers charts, filters, sorting, and period switches; release pages do not include the `/__dev/version` poller (debug builds only).
- **Dark only**; no light theme and no toggle.
- **Responsive contract:** no horizontal document scrollbar at 360, 768, 1024, 1366, 1920, or 2560px; monitored tables scroll inside `.table-wrap` with a hint on touch widths; chart containers resize with the viewport (ApexCharts auto-resize, Lightweight Charts `autoSize`).


## Live data states

- **Header countdown:** server-rendered «التحديث القادم بعد mm:ss» is ticked
  every second from `generated_at + 300`, then shows «جارٍ التحديث…» when
  overdue and «بانتظار أول تحديث» without a snapshot. `/api/meta` is polled
  every 60 s (10 s retry while a snapshot exists) and also refreshes the footer.
- **Footer status:** `.meta-status` lists «آخر تحديث» (LTR ISO time) and the
  source, or «بانتظار أول تحديث»; the «بيانات قديمة» chip appears once the
  snapshot is older than 15 minutes. The shell derives "has snapshot" from a
  non-empty, non-`demo` source.
- **Lazy sections:** progress, compare, needs-attention, heatmap, pulse,
  participation, rankings, the two feature rows (streaks/records, arrivals/review
  flags) and the monitor table show `.skeleton` or `.load-placeholder` blocks
  until their `IntersectionObserver` fires; one `/api/home` fetch then fills
  every overview section. A failed fetch replaces each panel with one error
  message (`.empty-cell` on tables/lists, `.chart-status` on charts). Heatmap
  filters repaint locally and show «لا نتائج مطابقة للفلاتر» instead of an empty
  chart.
- **Monitor:** while `/api/monitor` is in flight the «تحديث» button is disabled
  and the updated line appends «جارٍ التحديث…»; failure shows «تعذّر التحديث»
  and keeps existing rows. Column toggles persist in `localStorage`;
  «تنزيل CSV» warns «البيانات لم تُحمَّل بعد» before the first load.
- **Stock pages:** the top `.load-bar` and `.chart-load-pill` mark loading and
  the legend hides during the request; `#chart-status` reports «جارٍ تحميل
  البيانات…», an empty period, or a fetch failure, while the canvas stays
  mounted so controls keep working. Range presets switch to the preset interval
  and reuse the in-page cache when available (otherwise refetch); the copied
  view link includes `u`/`i`/`r`; `R` clears the cache and refetches unless
  focus is in an input. The `/users` sidebar sort counts and
  latest-articles panel stay empty until `/api/home` resolves, and an unknown
  user shows the panel's empty row.
- Real rows can contain `—` for a metadata value that has not been collected
  yet; do not style it as a zero.
