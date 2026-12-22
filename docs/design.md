# Design

## Design system

The visual language is authored, not a component kit: six type sizes, one
interaction accent, flat bordered surfaces, and no decorative effects. The
rules below are assertions about `static/app.css` and the page templates.

### Tokens (`static/app.css`)

| Token | Value | Use |
|---|---|---|
| `--bg` | `#070b10` | flat page background (brand ink) |
| `--surface` | `#0e151d` | header, cards, tables, chart frames |
| `--surface-2` | `#141f2a` | filter controls, hover state, totals row |
| `--fg` | `#eaf2f7` | body text |
| `--muted` | `#93a5b6` | secondary text, footer, `.lead`, `.note` |
| `--border` | `#233447` | framed surfaces and hover edges |
| `--border-soft` | `#182534` | card and table dividers |
| `--control-border` | `#687b90` | control edges (checkbox/radio, number and search inputs, sort/filter affordances); ≥3.5:1 on `--surface-2` and ≥3.9:1 on `--surface` |
| `--chevron` | inline SVG `mask` | decorative disclosure chevron drawn by `mask`, never text |
| `--accent` | `#35d0b0` | the single interaction accent: emerald/teal links, focus, active state, brand mark |
| `--accent-soft` | `rgb(53 208 176 / 13%)` | active chip fill |
| `--success` / `--danger` | `#3ddc84` / `#ff6b6b` | semantic success/danger state and change colors only |
| `--c1` / `--c2` | `#35d0b0` / `#f6a04d` | compare chart side أ/ب lines and legend swatches |
| `--flame` | `#f6a04d` | caveat emphasis on `/compare` and the brand signal dot |
| `--chart-*` / `--heat-*` | per theme | runtime chart text/grid/axis/crosshair/up/down/accent/price-line and eight indicator series (`--chart-ind-1…8`, `--chart-ind-guide`) plus the heatmap scale, read by page scripts on `kwwiki:themechange` |
| `--radius` / `--radius-sm` | `8px` / `5px` | panels / inner cards and controls |
| `--shadow` | `none` | no elevation; 1px borders carry separation |
| `--shadow-pop` | `0 12px 32px rgb(0 0 0 / 48%), 0 1px 0 rgb(255 255 255 / 5%)` | the single sanctioned elevation: filter popovers, menus and bottom sheets |
| `--fs-xs` … `--fs-xl` | `0.6875` / `0.75` / `0.8125` / `0.875` / `1` / `1.25rem` | the type scale below |
| `--font-sans` | `Cairo, "Segoe UI", Tahoma, "Noto Sans Arabic", sans-serif` | all text and chart fonts |

`--accent` is the only interaction accent (brand emerald/teal). `--success`,
`--danger`, `--c1`, `--c2` and `--flame` are semantic state/series colors and
must not be reused as a second accent for chrome, links or controls.

### Type scale

| Token | rem | px | Use |
|---|---|---|---|
| `--fs-xs` | `0.6875` | 11 | meta lines, badges, footnotes |
| `--fs-sm` | `0.75` | 12 | dense table cells, secondary controls |
| `--fs-base` | `0.8125` | 13 | compact chrome and labels |
| `--fs-md` | `0.875` | 14 | body default (`body`) |
| `--fs-lg` | `1` | 16 | section and panel headings |
| `--fs-xl` | `1.25` | 20 | page title |

Six `:root` steps and no other size tokens; page-scoped inline styles may still
carry a nearby rem value, but new work uses the tokens. At ≤700px the shared
`body`-prefixed floor overrides any page-scoped value below 11px.

### Spacing and shape

- **4px step, 8px rhythm.** `0.25` / `0.5` / `0.75` / `1` / `1.25rem`
  (4/8/12/16/20px) carry most padding, margin and gap. Dense table and toolbar
  internals may use half-steps (`0.1`–`0.6rem`) to keep rows compact.
- **Shared radii are 8px and 5px.** `--radius` frames panels; `--radius-sm`
  frames controls, chips and inner cards. Controls the docs call «pills» are
  5px-rounded rectangles, not fully rounded pills.
- **Borders are 1px.** `--border` on controls and framed surfaces,
  `--border-soft` on dividers. The 2px accent rules that remain are interaction
  cues (focus ring, active-tab underline), not decoration.
- **`--shadow: none`.** No panel elevation; surfaces are separated by borders,
  not depth. The one exception is the filter popover/bottom sheet, which uses
  the single `--shadow-pop` layer so it reads as an overlay above the chart.
  Print drops shadows entirely.
- **Tabular numerals are the body default.** `body` sets
  `font-variant-numeric: tabular-nums`, and `.num` repeats it on numeric table
  cells. Monospace is reserved for LTR paths, URLs and timestamps.
- **Status is a dot plus text.** `.status-chip::before`,
  `.status-badge::before` and `.chart-status::before` draw a small dot in the
  state color next to the Arabic label, so state never depends on color alone.
  The footer «بيانات قديمة» chip is a danger-outlined text label.

### Removed ornaments (deliberate constraints)

The authored system excludes these; where a page-scoped pocket still uses one,
it is migration debt, not a sanctioned pattern:

- **No decorative gradients.** The only CSS `linear-gradient`s left are the
  functional skeleton and progress-loading shimmer; the heatmap's blue scale is
  a data encoding, not ornament.
- **No glows or blur.** No `text-shadow`, `drop-shadow` or backdrop blur; the
  sticky chrome is opaque.
- **No decorative icons.** The only SVGs are the brand mark (header, footer,
  favicon), data marks (sparklines, chart internals) and chart controls.
- **No oversized pill cards.** Panels stay at 8px/5px radii. Pill radii are not
  part of the system: the remaining page-scoped `999px`/`8px` overrides in
  `articles.html`, `monitor.html`, `stock.html` and `404.html` are legacy to
  replace with `--radius-sm`, not a second sanctioned style.
- **No second accent.** Success/danger/side colors mark data, never chrome.
- **No `arwikistar` footer link.** The private repository is not linked from
  the public footer; the footer links the repository, the GPL license and
  `/status` only.

`color-scheme: dark` is set in `:root`; `<meta name="color-scheme">` declares
`dark light` so the dark page still renders before the stylesheet and print
media can switch to light tokens.

### Themes

Four selectable themes share the same token names, chosen by `data-theme` on
`<html>`: `dark` (default, the values in the table above), `light`, `sepia`
(warm paper) and `contrast` (high contrast). Each theme block overrides the
`color-scheme`, surface/text/semantic tokens, `--shadow-pop`, the runtime chart
tokens (`--chart-text`, `--chart-grid`, `--chart-axis`, `--chart-crosshair`,
`--chart-crosshair-label`, `--chart-up`, `--chart-down`, `--chart-accent`,
`--chart-on-accent`, `--chart-price-line`, `--chart-ind-1…8`,
`--chart-ind-guide`) and the heatmap scale tokens (`--heat-empty`,
`--heat-neg-2/1`, `--heat-pos-1/2`, `--heat-size-1…4`, `--heat-label`,
`--heat-stroke`). Fixed `--swatch-*` tokens drive the switcher swatches.

| Theme | `color-scheme` | `--bg` | `--fg` | `--accent` | Notes |
|---|---|---|---|---|---|
| `dark` | `dark` | `#070b10` | `#eaf2f7` | `#35d0b0` | default, deep ink + emerald |
| `light` | `light` | `#f2f7f5` | `#0e1a17` | `#0b7a6b` | white surfaces, soft mint background |
| `sepia` | `light` | `#f4ecd9` | `#2a2115` | `#0d6b60` | warm paper surfaces, teal accent |
| `contrast` | `dark` | `#000000` | `#ffffff` | `#ffd400` | 12:1+ text, bright yellow accent, stronger borders |

The chosen theme is read from `localStorage["kwwiki.theme"]` (valid values only;
unknown/missing falls back to `dark`) by a tiny head script before the
stylesheet, which also sets `<meta id="meta-theme-color">` immediately so first
paint already uses the right palette and browser chrome. The visible current
theme label is rendered per `data-theme` in CSS, so it never flashes «داكن» on
a stored light/sepia/contrast theme. Switching dispatches `kwwiki:themechange`
on `document` so chart scripts re-read tokens, updates the meta color, and
stays in sync across tabs through the `storage` event. Page-script chart
colors read these tokens through `getComputedStyle`; no chart hardcodes a
dark-only palette. The trigger includes a visually hidden «المظهر:» prefix
before the visible label, so its accessible name matches the visible text.

## Page head and favicon

`templates/base.html` declares the viewport, `description`, `theme-color`
`#070b10` (id `meta-theme-color`, updated immediately by the theme script),
`color-scheme dark light`, Open Graph `website`/site_name/title/description
and an inline SVG favicon. The favicon is a base64 `data:image/svg+xml` URI —
a rounded ink tile with three ascending emerald bars and an amber signal dot
(the «مرصد المسابقة» / Contest Observatory mark) — so there is no asset route
and the browser never requests `/favicon.ico`. `<title>` is a block:
«مرصد المسابقة — تحليل مساهمات ويكيبيديا العربية الكبرى» by default,
overridden per page; the 404 page keeps «الصفحة غير موجودة».

## Global chrome

`templates/base.html` wraps the header strip and the six-tab nav in
`.site-chrome`, a `position: sticky` band (`z-index: 40`) that keeps navigation
reachable while the page scrolls; the header inside it is transparent and the
opaque `--bg`-mixed fill and 1px `--border-soft` edge live on the wrapper. The
header row starts with the `.brand` lockup (inline SVG bars+dot mark, localized
brand name «مرصد المسابقة»; tagline hidden ≤1500px and mark-only ≤520px)
linking to `/overview`,
followed by the compact metric strip and the theme/language menus. On
desktop the metric strip scrolls horizontally with a hidden scrollbar; at
≤1100px where it can overflow, a thin `--border` scrollbar (4px in WebKit), a
direction-aware inline-end edge fade and `scroll-snap-type: x proximity` on
`.header-inner` advertise it. At ≤700px the tabs remain a single horizontally
scrollable row (not a multi-row grid), keeping the sticky chrome roughly two
controls tall; every `.tab` keeps its 44px height.
`<html>` carries `scroll-padding-block-start` (7.5rem, 8rem at ≤700px) so
anchor and skip-link landings clear the sticky chrome. The active tab is
marked by both `.active` and `aria-current="page"` and drawn as `--fg` bold
text with a 2px inset accent underline plus an accent-soft hover/focus wash —
never colour alone.

The header also carries the shared theme switcher (`details.theme-switcher`,
`summary.theme-trigger`, `.theme-menu` with `data-theme-option="dark|light|sepia|contrast"`
buttons, `aria-pressed` on the active choice, and a `.theme-current` wrapper
holding one `.theme-label` per theme, shown by CSS for the active `data-theme`)
beside the language switcher. It closes on outside click/Escape like the
language menu, returns focus to its trigger after a pick, and labels come from
`src/i18n.rs` (`theme_switcher_aria`, `theme_dark/light/sepia/contrast`,
plus `brand_name` / `brand_tagline`).

The skip link is the first focusable element; it targets `main#main-content`,
which has `tabindex="-1"`. On mobile every tapped control meets a 44px
(`2.75rem`) floor: `button`, `select`, `input[type=submit]`, `summary`, the
tabs, skip link, pagination and the page action links. That includes the
`/articles` «تصدير CSV» pill (`.articles-actions .export-link`) and
`a.articles-reset` reset links, which are centred in an `inline-flex` 44px
box because the page-scoped rules would otherwise keep them at 2rem, and the
monitor's «تحديد» row checkbox (`.row-select`), which becomes a 2.75rem
`appearance: none` hit box drawing a 1rem SVG checkbox while its columns
widen to 3.25rem. The floor uses `!important` only where a page-scoped sheet
would otherwise shrink a control (native controls and page action links).
Visible text has a matching 11px floor at ≤700px: `--fs-xs` is already
`0.6875rem`, and one `body`-prefixed rule raises the page-scoped labels that
pinned 0.62–0.68rem (fold counts and hints, summary/indicator labels,
compare/status copy, saved-view and copy statuses, chart-data captions and
`#range-summary`) to `11px`, so no text renders smaller.

## Footer credits and license

`templates/base.html` renders the footer brand row first (`.footer-brand-row`:
the brand lockup linking to `/overview` beside the localized tagline), then
the status row and two credit lines. The first is
`p.footer-credits[aria-label="اعتمادات المشروع"]` with three labelled
links: «المطور: لوقا» to `https://ar.wikipedia.org/wiki/مستخدم:لوقا`, «البوت:
LokasBot» to `مستخدم:LokasBot`, and «X: @lokas7755» to
`https://x.com/lokas7755` (the X handle carries `dir="ltr"`). The second line
reads «مشروع مفتوح المصدر» and links the repository, the license
(«الترخيص: GPL-3.0» pointing at the repo's `LICENSE`), «المسابقات»
(`/`, the contest selector) and «حالة النظام» (`/status`). The private `arwikistar` repository is deliberately not linked.
All external links use `target="_blank"` with
`rel="noopener noreferrer"`. The site is `GPL-3.0-or-later`; the same license
appears in `Cargo.toml` and the repository metadata, and the full text is in
`LICENSE`. The credits are markup only: no JavaScript, storage or route is
involved.

## Crawl surface

`/robots.txt` and `/sitemap.xml` are documents, not pages: no shell, no CSS, no
inline script and no Arabic UI strings — only robots directives and absolute
URLs. Their content types are `text/plain; charset=utf-8` and
`application/xml; charset=utf-8`, so a crawler never parses the site theme or
the favicon.

They expose the same eight public documents as the site, in `SITEMAP_PATHS`
order: `/`, `/overview`, `/monitor`, `/articles`, `/users`, `/indices`,
`/compare` and the footer-only `/status`. `/status` is listed even though it has no tab
(`active_tab = ""`) because it is a public read-only document; `/articles.csv`,
the six `/api/*` endpoints, `/healthz`, `/robots.txt` and the 404 page are
excluded so a search result never lands on a machine surface or an error.
`/sitemap.xml` does not list itself, and robots keeps `Allow: /` for the eight
pages while blocking the three machine surfaces (`Disallow: /api/`,
`Disallow: /articles.csv`, `Disallow: /healthz`), so a crawler indexes
documents only.

Each URL is absolute against the fixed `SITE_ORIGIN`, carries no query string
and no locale path prefixes exist (locale is selected via `?lang=` and the `lang` cookie); the sitemap lists the canonical paths only.
and repeats the snapshot `generated_at` as `<lastmod>`. Without a live snapshot
the tag is omitted rather than invented, so the sitemap never advertises a
freshness the site does not have. There is no `changefreq` or `priority`: the
five-minute snapshot cadence would make both meaningless, and `lastmod` already
moves with every refresh.

## Components

| Class | Purpose |
|---|---|
| `.brand` / `.brand-mark` / `.brand-text` / `.brand-name` / `.brand-tagline` | shared brand lockup: inline SVG bars+dot mark, localized name «مرصد المسابقة» and tagline; appears at the start of the header bar (links to `/overview`) and in the footer brand row; tagline hides ≤1500px, mark/name shrink on mobile with a 44px hit box |
| `.theme-switcher` / `.theme-trigger` / `.theme-menu` / `.theme-opt` / `.theme-current` / `.theme-label` / `.theme-swatch` | shared header theme dropdown: trigger shows a theme swatch, current localized theme name (CSS-selected `.theme-label` for the active `data-theme`, no first-paint flash) and caret, with a visually hidden «المظهر:» prefix; the menu offers `dark`, `light`, `sepia`, `contrast` buttons (`aria-pressed`, `.active`) with per-theme swatches; shared popover chrome and outside-click/Escape behavior; options meet the 44px mobile floor |
| `.contests` / `.contests-head` | «المسابقات» index page container and its wrap-friendly heading row: the heading plus a one-line note; tokens only, logical properties |
| `.contest-list` / `.contest-card` / `.contest-main` / `.contest-status` | the list-only registry: one `<li>` per contest, each a whole-card link (`--surface-2` fill, `--border` edge, accent border on hover and a 2px accent `:focus-visible` ring) to `/overview`, with name/period stacked in `.contest-main` and a rounded `.contest-status` pill («نشطة»). There are no page-link chips — the card itself is the single link |
| `.contest-add-row` / `.contest-add` / `.contest-hint` | footer row under the list: a disabled «إضافة مسابقة» button (`--surface` fill, muted text, `cursor: not-allowed`, and the 44px mobile floor from the shared mobile `button` rule) beside a hint paragraph that links developer لوقا on arwiki; nothing on this row submits or navigates |
| `.dual-row` | two-column grid holding «نبض المجموعات»/«مشاركة المستخدمين» and the daily/quality pair; stacks under 900px |
| `.help-row` | two-column grid holding «خلاصة اليوم مقابل الأمس»/«تحتاج اهتمامًا»; stacks under 900px |
| `.feature-row` | two-column grid for «سلاسل النشاط»/«أرقام قياسية خلال المسابقة» and «وافدون جدد»/«مقالات تحتاج مراجعة»; stacks under 700px |
| `.panel-links` | row of several panel links (the review panel's refs/categories shortcuts) |
| `.streak-days` | day-count badge in a streak row (foreground text, not a flame icon) |
| `.arrival-time` / `.record-sub` | tabular clock in an arrival row; muted or linked sub-line under a record card |
| `.record-card` | compact record card inside `.quality-grid.record-grid` |
| `.progress-panel` / `.progress-figures` | competition-progress panel: three figures (day, elapsed, remaining) above the bar |
| `.progress-figure` / `.progress-value` | one progress figure card with a tabular value |
| `.progress-track` / `.progress-fill` | 4px-rounded track and accent fill whose `inline-size` is the elapsed percentage; the track's `aria-valuenow` mirrors it |
| `.progress-dates` | muted UTC window line under the progress bar |
| `.progress.is-loading` / `.progress-track.is-loading` | skeleton shimmer for the progress values/track until `/api/home` resolves |
| `.compare-wrap` / `.compare-table` | borderless metric table shared by the overview today-vs-yesterday panel and `/compare` (metric, side أ, side ب, «ب − أ» delta); `.num` aligns values to the end |
| `.review-note` | muted caveat under the needs-attention list: review hint, not a verdict |
| `.panel` / `.panel-head` / `.panel-note` | bordered card holding one secondary section |
| `.rank-list` / `.rank-item` | ranking and needs-attention lists: position, link, count, and meta line |
| `.rank-top` / `.rank-pos` / `.rank-count` / `.rank-meta` | ranking row layout: rank number, name link, trailing count, and the created/size/creator meta line |
| `.pulse-list` / `.pulse-item` / `.pulse-pct` | wiki-group rows («نبض المجموعات») with red/green percent change (`pulse-up`, `pulse-down`, `pulse-flat`) |
| `.mini-tabs` / `.mini-tab` | the participation panel's two-tab switch (`role="tablist"`, tabs carry `role="tab"`, `aria-selected`, `aria-controls` and a roving `tabindex`; arrows/Home/End move in RTL order) and the `/users` sidebar sort toggles (الاسم / التعديلات / اليوم), which are `aria-pressed` buttons and append ↑/↓ to the active label |
| `.panel-chart` | ApexCharts horizontal bar chart of the top 20 users by the selected metric; the participation panel also overlays a moving-average line and a Bollinger band via the `.participation-indicators` chips |
| `.participation-indicators` / `.ind-chip` / `.ind-swatch` | participation overlay switches (SMA 7 by default, a stored 14-period preference honored; Bollinger 20±2σ), persisted in `localStorage`, shown as `aria-pressed` chips with a coloured swatch; the hidden markup is revealed by the page script, and the chips keep working independently of the chart |
| `.participation-trend` / `#participation-trend-chart` | «اتجاه آخر 7 أيام» line chart under the participation bars, computed from the `daily` series (creations or edits per selected mode) and rebuilt on load/mode/range/toggle; `aria-label` carries the total and peak day |
| `.top-daily` / `.top-list-head` / `.top-list-title` / `.top-list-note` / `.top-daily-table` | daily-only «أفضل المشاركين»: a caption + three-column table (اليوم، أعلى محرر، أعلى منشئ مقالات) fed by `daily_top`, newest first; a quiet day shows «—» |
| `.activity-scroll` / `.activity-legend` / `#activity-chart` | «نشاط الساعة» frame (horizontal scroll on phones), edits/articles swatches, and the 300px two-series hourly bar chart (640px wide under 560px; styles inline in `home.html`) |
| `.chart-data` / `.chart-data-count` / `.chart-data-scroll` / `.chart-data-table` / `.chart-data-caption` / `.chart-data-empty` | «عرض البيانات كجدول» disclosure under the hourly and compare charts: optional count, scrollable table (`tabindex="0" role="region"` with an Arabic label so keyboard users can scroll it), caption with the UTC window, tabular numeric cells, and the empty/loading row (styles inline in `home.html` and `compare.html`) |
| `.metric-tabs` / `.metric-tab` | user chart series: edits, articles, added bytes, net bytes, edits per article |
| `.chart-types` / `.chart-type-tab` | stock chart type quick buttons (hidden now that the `#chart-type-select` dropdown is primary, kept in sync): شموع (candles), هيكن آشي (Heikin-Ashi), أعمدة (OHLC bars), خط (line), مساحة (area); exactly one price series carries data per mode and the others are cleared, the Heikin-Ashi series is derived from the raw candles ((o+h+l+c)/4 close, chained (prevOpen+prevClose)/2 open), the crosshair legend follows the plotted HA values in that mode while the disclosure table and CSV keep raw buckets, and SMA/EMA/VWAP/Bollinger/RSI/ATR/volume plus the price scale margins always read the raw candles |
| `.compare-layout` / `.compare-mode` / `.compare-pickers` / `.compare-picker` | `/compare` frame, user/index mode tabs, «حالة المقالات» selector, and the two side pickers (head, search, scrollable list); stacks in narrow widths |
| `.compare-chart` / `.compare-names` / `.compare-controls` / `.compare-note` | 340px two-line overlay chart, color/name legend line, metric/interval/scale controls and the absolute-view note (styles inline in `compare.html`) |
| `.compare-list` / `.compare-filter` | scrollable picker options and their per-side client-side search over Arabic label and English key; the selected side carries `aria-current="true"` and interval buttons expose `aria-pressed` |
| `.compare-picker-a` / `.compare-picker-b` / `.compare-slot-empty` | side-tinted picker frames (أ accent, ب orange) and the «لم يُحدَّد هذا الطرف بعد.» slot text when the shell has no usable pair |
| `.compare-swap-wrap` / `.compare-swap` / `.compare-swap-icon` | «تبديل» control between the pickers: a real anchor to the swapped canonical URL, intercepted for plain clicks to swap in place; full width under the pickers at ≤700px |
| `.compare-pickers-empty` / `.compare-empty-text` | no-pair shell: two empty side slots (single column ≤700px), the localized insufficient message and the «أعد تحميل الصفحة…» follow-up linking `/monitor` and `/status` |
| `.compare-actions` / `.compare-copy-input` / `.compare-copy-status` | action row holding «نسخ رابط المقارنة», the readonly LTR URL input revealed only as the blocked-clipboard fallback, and its aria-live status line (styles inline in `compare.html`; the button and input start `hidden` and the empty status is not displayed) |
| `.swatch` / `.swatch-c2` | side أ/ب color chip from `--c1`/`--c2` used in legends and table headers |
| `.indicator-toggles` | SMA 9/21/50, EMA 9/21/50, VWAP, Bollinger(20, 2σ, on by default), RSI 14, ATR 14, volume and log-scale checkboxes (log disabled when the series has non-positive values); the 50-period pairs start off and draw as thin `#2dd4bf` (SMA 50) and `#c084fc` (EMA 50) lines with no price line, last value or marker, computed from the raw candles so they work in every chart type and stay out of the crosshair legend; the `#advanced-indicators` panel starts expanded so the switches are visible without a click |
| `.range-tabs` / `.range-tab` | display-range presets 1h/6h/12h/اليوم/يومين/3 أيام/الأسبوع/أسبوعين/الشهر/3 أشهر/الكل (styles inline in `stock.html`); written to `?r=` and independent of the candle interval: finite ranges request `count = ceil(duration/interval)` clamped to 2–2000, `all` requests 2000, no range keeps 96 |
| `.copy-view` / `.copy-fallback` / `.copy-status` | «نسخ رابط العرض» button copying the canonical `u/i/r/m/e` view URL (`e` is the panned window end), readonly fallback input, and aria-live status text |
| `.fit-button` | “ملاءمة” refits every loaded bar without changing «الفترة»/«الفاصل», then recomputes the summary cards and caption for the loaded window |
| `.csv-button` | «تنزيل CSV» on the stock and compare pages; disabled styling (muted color/border, `cursor: not-allowed`) until the disclosure table has loaded rows (styles inline in `stock.html` and `compare.html`) |
| `.stock-layout` | two-column stock view: right sidebar + chart, stacks under 1000px |
| `.stock-view-switch` | in-page `/users` ↔ `/indices` context switch above the stock layout: a labelled `role="group"` («طريقة العرض») of two plain `.mini-tab` anchors with 44px targets, the current side carrying `.active` and `aria-current="page"` and a `--accent-soft` fill; the page script rewrites the hrefs with the current `r`/`i` and drops the view-specific `u`/`m` (styles inline in `stock.html`) |
| `.stock-sidebar` / `.stock-sidebar-body` / `.stock-link` | scrollable symbol list with active item; its search is a compact 2.25rem control using `--control-border` capped at 18rem (full width under 620px) rather than a banner; on `/users` it can be sorted by name or by edit counts from `/api/home`, on `/indices` it carries المحتوى/المجتمع/الجودة group labels |
| `.stock-summary` / `.summary-cards` / `.summary-card` / `.summary-value` / `.summary-caption` | `#stock-summary` strip above the stock chart: «إجمالي التعديلات» (summed volume), «المقالات المنشأة» (cumulative close − open over the visible buckets) and «متوسط التعديلات لكل فترة», with an aria-live caption naming the range, interval and bucket count; the time controls sit above it |
| `.stock-sidebar-toggle` / `.is-collapsed` / `.stock-filter-empty` | mobile drawer at ≤1000px: the list starts collapsed, a toggle shows the symbol count and `aria-expanded`, unfolds in place (never overlays the chart) and folds again after a pick with focus returning to the toggle; the search hides non-matches and shows «لا توجد نتائج مطابقة.» |
| `.chart-status` | one status pill under the chart: `is-loading` (accent pulse), `is-empty` (dashed) or `is-error` (danger border); empty text distinguishes no symbols from a selected symbol with no points |
| `.tool-group` / `.tool-label` / `.tool-current` | grouped chart toolbar (النطاق/المؤشر/العرض) and its aria-live line spelling out «المعروض: … · الفاصل: …», so time controls never rely on button styling alone |
| `.faq-panel` / `.faq-grid` / `.faq-item` | shared «الأسئلة الشائعة» at the bottom of `/users` and `/indices` (`#stock-faq`): ten native `<details>`/`<summary>` accordions that open and close independently with no JavaScript; 44px summary targets, a CSS `+`/`−` marker, one column below 900px and two above, answers in `--muted` (styles inline in `stock.html`) |
| `#articles-faq` / `.faq-grid` / `.faq-item` | «الأسئلة الشائعة» below the `/articles` table and pager: eight native `<details>`/`<summary>` items explaining the page for non-technical readers — what the list is and its 100-per-page pagination, «ويكيات أخرى» as the count of other-language editions, the «صور/تصنيفات/مراجع/الحجم» counts and byte size, «الفاصل عن المقالة السابقة» and «أول مقالة» when a creator has no earlier article, the range strip plus «فلاتر متقدمة»/«التصفيات المحفوظة»/«إعادة ضبط», the CSV export of every matching row up to 10,000, why a field may read «—», and the replica+API five-minute snapshot with a `/status` link. It repeats the stock FAQ's visual language (44px summaries, `+`/`−` marker, one column on phones, two ≥900px) scoped by the page id because those rules live inline in `stock.html`; no JavaScript, no shared state, and the only ids are `articles-faq` and `articles-faq-title` (styles inline in `articles.html`) |
| `.stock-search` | inline filter above the symbol list |
| `.stock-stats` / `.stock-stat` | per-user summary cards refreshed from `/api/user` (edits, articles, added/net bytes, today's edits, average gap, 7-day moving average, last edit) |
| `.interval-tabs` / `.interval-tab` | period quick buttons (hidden; the `#interval-select` dropdown is primary and both stay synced) 1د/5د/10د/15د/«ساعة»/«ساعتان»/يوم/أسبوع/شهر; the 5-minute tab is active by default and the choice is kept in `?i=`. `/compare` adds ساعتان (2h) alongside the other intervals; both pages resolve `?i=` as an own property only, so inherited keys fall back to 5د |
| `.candle-chart` | 440px Lightweight Charts container for candlesticks, Heikin-Ashi, OHLC bars, line, or area plus volume and indicator overlays (520px at ≥1700px); bar spacing and price-scale margins adapt to the interval, viewport and enabled overlays; the fit divides the pane width by the loaded bar count without an 8px floor (down to 1px), so all 96 buckets are visible at 360px while desktop bars stay wide, and `minBarSpacing: 1` keeps zoom-out able to reach the whole series; window and fullscreen resizes re-apply the pinned logical range instead of refitting, so zoom/pan survives them; hosts the absolutely positioned legend. The box itself is the keyboard stop (`tabindex="0"`, `aria-keyshortcuts="ArrowLeft ArrowRight + - Home"`, `aria-describedby="chart-keys-hint"`): ArrowLeft/ArrowRight pan the pinned logical range by 10% of its width (at least one bar), `+`/`=` zoom in (0.7), `-`/`_` zoom out (1.4) through the same `zoomChart` as the toolbar buttons, and Home runs the full «ملاءمة» path (clears the preset, refits, recomputes the summary) rather than a bare `fitContent`; keydown is bound to the container only and `preventDefault` fires only for handled keys, so page scrolling elsewhere is untouched |
| `.chart-selects` | four native labelled selects above the chart — الفترة، الفاصل، نوع الرسم، أدوات الرسم — synchronized both ways with the existing button groups; each change reloads once and the 44px mobile floor applies. The «المؤشر» and «مؤشرات إضافية (اختياري)» menus are `.tb-popover`/`.tb-panel` popovers inside `.chart-toolbar.chart-topbar`: `.chart-topbar` is `position: relative; z-index: 20` so the toolbar's `backdrop-filter` stacking context paints the open panel above the later `.chart-area-row`/chart frame instead of under it; at ≤720px the panel becomes static in-flow. Popovers use `--surface` and `--shadow-pop` (no undefined `--shadow-1`/`--bg-raised`). |
| `.drawing-layer` | absolutely positioned SVG over `#candle-chart` for trend lines and rectangles; anchors are `(time, price)` and reproject on zoom/pan/visible-range/resize, with a dashed two-click preview, Enter/Space placement, arrow-key cursor movement (zero-length shapes rejected), Esc cancellation, «تراجع»/Ctrl+Z removing the newest drawing or price line (remaining price lines renumber), and «مسح الكل» clearing drawings plus price lines; drawings are cleared when the series or metric changes |
| `.chart-actions` / `.chart-tool` | «أدوات الرسم» cluster: «أقدم»/«أحدث» window paging, logical-range zoom in/out, magnet crosshair toggle, fullscreen on the `.chart-frame` wrapper (so the relocated `#tv-attr-logo` overlay is not clipped; Escape exits), a PNG snapshot of the canvas composited on the page background (the chart itself is transparent) with the SVG drawings blitted on top at the canvas scale, and the «خط سعر» price-line tool with «مسح الخطوط»; toggle buttons expose `aria-pressed` and the fullscreen label flips to «خروج من الشاشة». «خط سعر» arms click-to-place: each plot click converts `param.point.y` with the active price series (`coordinateToPrice`) into a dashed amber (`#f59e0b`, `lineWidth: 1`, `LineStyle.Dashed`) horizontal price line titled «خط N» with a visible axis label; mode stays on for multiple lines, `#candle-chart.line-mode` shows a crosshair, Escape or a second press disarms it, and the clear button (disabled at zero) counts the placed lines. Lines are tracked by price and re-created on the series that currently carries data when the chart type switches (candles/Heikin-Ashi on the candlestick series, bars, line, area), so they survive type, interval and range changes |
| `.chart-frame` / `.chart-attribution` | positioned wrapper around a Lightweight Charts `role="img"` box and its attribution overlay (inset 0, `z-index: 3`, `pointer-events: none` except the link); the shared `kwwikiChartAttribution` helper in `base.html` lifts the library-injected TradingView link out of the image subtree into the overlay, where it stays visible in the bottom corner and keyboard reachable with the 2px focus ring. Its original parent's `appendChild`/`removeChild` are bridged to the overlay so Lightweight Charts' logo rebuild on theme-change `applyOptions` (dark/light text-color threshold) removes and re-adds the link without a `removeChild` error; `kwwikiChartApplyOptions(container, fn)` wraps such calls and re-checks the overlay afterwards. |
| `.load-bar` | fixed 3px top sweep while `/api/series` loads (disabled under reduced motion) |
| `.chart-load-pill` | in-chart status pill «جارٍ تحميل البيانات…» |
| `.chart-keys-hint` | compact muted line under the chart («لوحة المفاتيح: الأسهم للتنقل، +/− للتكبير، Home للملاءمة.») and the `aria-describedby` target for the focusable chart box; hidden when the chart library fails and the box loses its tab stop |
| `.chart-legend` / `.legend-hint` / `.legend-body` | crosshair legend frame, its «حرّك المؤشر على الشموع» hint, and the hidden value block |
| `.legend-line` / `.legend-cell` / `.legend-key` / `.legend-val` / `.legend-time` | time + selected metric, OHLC and volume cells in LTR-tabular numbers; a second line holds Bollinger/RSI/ATR cells shown only when those toggles are on |
| `.legend-range` | visible-range «أعلى قيمة»/«أدنى قيمة» row, filled from loaded candles before the first paint |
| `.article-status` | shared article-state pill for live/redirected/deleted rows and panels: `is-live` success, `is-redirected` flame, `is-deleted` danger, border/text token colors, rounded 999px, `--fs-xs` |
| `.filter-chips` / `.filter-chip` / `.chip-label` / `.chip-value` / `.chip-x` | active-filter chip row above `/articles` and under the monitor updated line: wrapping flex list of 4px-radius links/buttons on `--surface` with a `--border-soft` edge; the label is muted, the value wraps, and the × turns danger on hover/focus (styles in `app.css`; articles renders them server-side, monitor builds them in script) |
| `.chip-action` / `.chip-clear` / `.chip-status` | «نسخ رابط التصفية» pill, «مسح الكل» pill with a danger hover border, and the aria-live copy status text; the blocked-clipboard fallback reuses `.copy-fallback` (styles inline in `articles.html`) |
| `.articles-summary` / `.summary-item` / `.summary-label` / `.summary-value` | filtered-result strip on `/articles`: count, total bytes, average known refs, average known «الفاصل عن المقالة السابقة» (بين المقالات; styles inline in `articles.html`) |
| `.export-link` / `.export-note` | «تصدير CSV» pill beside `/articles` filters and its cap/encoding note; at ≤700px the pill is a centred `inline-flex` 44px target rather than the 2rem toolbar height |
| `.articles-table` | article table: on `/articles` 13 columns (rank, title, «الحالة», creator, date, other wikis, images, categories, infobox, «الفاصل عن المقالة السابقة», bytes, edits, refs), on `/overview` the title/creator/date/bytes/refs recent form, and on `/users` title/bytes/refs. «الحالة» renders the shared `.article-status.is-live/.is-redirected/.is-deleted` pill («قائمة» / «محوّلة» / «محذوفة»). «معلومات» renders «نعم» when present, «لا» when the fetched page is known to have none, and «—» when not collected; the «الفاصل عن المقالة السابقة» column is the gap بين المقالات and shows «أول مقالة» for a creator's first creation. Empty states via `.empty-cell`: «لا نتائج مطابقة للتصفية» / «لا مقالات بعد» on `/articles`, «لا مقالات بعد.» on `/overview`, «لا بيانات لعرض المقالات.» with no `/users` selection, and «لا مقالات مسجلة لهذا المستخدم بعد.» for a selected user with no creation; the `/articles` `<thead>` is sticky inside the scrolling wrapper and rows highlight on hover/focus-within |
| `.articles-advanced` / `.filter-menu.advanced` | rare `/articles` filters (creator, minimum size/refs/images/categories, three metadata flags) behind a `<details class="filter">` whose summary count is the active advanced count; it starts open when any is set; «تطبيق» submits the shared form and «إعادة ضبط» links plain `/articles` only while a query is active |
| `.articles-empty` / `.articles-empty-title` / `.articles-empty-hint` | empty-result block in the single empty cell: title, hint («جرّب توسيع الفترة…» / «ستظهر القائمة بعد أول تحديث…») and a reset link when filters are active; `:has(.empty-cell)` drops the table headers so it fits 360px |
| `.scroll-hint.articles-hint` / `.articles-hint-icon` | touch-only «اسحب الجدول أفقيًا لعرض بقية الأعمدة.» hint, shown ≤700px and only when rows exist |
| `.articles-saved` / `.saved-save` / `.saved-list` / `.saved-apply` / `.saved-name` / `.saved-count` / `.saved-del` / `.saved-empty` / `.saved-error` / `.saved-status` | «التصفيات المحفوظة» tray on `/articles` (styles inline in `articles.html`): the name field + «حفظ التصفية» button, applied-entry links with the active-filter count, × delete, the empty line, a storage-write error line and the aria-live save/delete status |
| `.triple-row` | auto-fitting ranking grid (creators, editors, today, bytes) |
| `.quality-grid` / `.quality-card` | article-quality cards on the overview page |
| `.skeleton` / `.skeleton-short` | shimmering placeholder bar (and 55%-width variant) for data panels |
| `.load-placeholder` / `.load-note` | stacked skeleton + «جارٍ تحميل البيانات…» caption inside charts and lists |
| `.recent-panel` | panel wrapping an articles table on `/overview` (recent articles) and `/users` (that user's latest articles) |
| `.panel-link` | small panel-head/link-row link: «كل المقالات», `/users` user page and contributions links, and «إزالة التصفية» |
| `.pagination` | الأولى/السابقة/التالية/الأخيرة controls plus a windowed page-number list (first, last, and pages within ±2), with active/disabled states; every link keeps the active `/articles` filters |
| `.pager-meta` / `.pager-jump` | position lines («عرض x–y من n» and «الصفحة p من n») and a no-JS page-number form that submits `GET /articles?page=…` with the active filters carried as hidden fields |
| `.monitor-controls` / `.search-box` | filter row above the monitor table (user scope الكل/حسب القواعد/الأكثر تغيرًا/الأكثر نشاطًا/الأقل نشاطًا with the contest-group subfilter under «حسب القواعد», wiki group, «الفترة» range, «حالة المقالات» status, pace, minimum last-hour edits, size, 24-hour change, search) and the `/articles` filter form (search, creator, minimum size/refs/images/categories, metadata flags, sort, direction, page size) |
| `.filter-cluster` / `.filter-cluster-label` | labelled control group used by the monitor trays (بحث، الفترة، المجموعات، مؤشرات) and the stock/compare toolbars (النطاق، الفاصل، المؤشر، المؤشرات الفنية، العرض / النوع، المقياس، الفترة، طريقة العرض، أدوات); each wraps its own controls, gains a hairline separator between clusters at ≥701px, and expands to full width while one of its menus is open |
| `.filter-chips` / `.filter-chip` / `.filter-chips-label` / `.filter-chip-clear` | script-rendered active-filter strip under the monitor updated line (hidden when empty): one removable pill per search/scope/group/size/change/wiki-group/pace/period/minimum-edit filter, a «فلاتر نشطة» label and «مسح الكل» |
| `.density-toggle` / `#monitor-table.dense` | «مريح/مكثف» row-density switch (`aria-pressed`) that shrinks table padding/font and the selection checkbox; the choice persists in `localStorage` under `kwwiki.monitor.density` |
| `.table-wrap` | horizontal/vertical scroll container with rounded border |
| `.monitor-table` | sortable table with 19 data columns after a leading «تحديد» selection column: sticky grouped header rows with `scope="col|colgroup"`, a sticky user-name column (the second cell, `nth-child(2)`, since selection comes first; capped at 9rem and wrapping names ≤700px so a metric column stays readable), totals footer; المستخدم/المجموعة are the always-rendered base columns, followed by the toggleable pace 1 / edits 5 / articles 5 / gaps 2 / summary 4 groups. The gap group is «متوسط الفاصل (تعديل)» (بين التعديلات) and «متوسط الفاصل (مقالة)» (بين المقالات); both header rows pin at a runtime `--m-page-offset` (the site-chrome overlap, raised to the bottom of a visible compare bar + 4px); the second adds the measured first-row height `--m-head-h` (`calc(var(--m-page-offset) + var(--m-head-h))`), and a `::before` band painted in `--surface-2` masks the vacated offset so no row digits peek through. The table sits in a `role="region" tabindex="0"` wrap with an sr-only `<caption>` |
| `.sort-btn` | real button inside each sortable `th[data-key]`: transparent, inherits the header font, keeps the whole cell clickable, gets the 2px focus ring, and is the target of the `aria-sort` toggle (ascending/descending; name/group ascending by default, numeric descending) |
| `.select-col` / `.select-cell` / `.row-select` / `.row-selected` | leading «تحديد» checkbox column (fixed 2.8rem, centered, not sticky) and the picked-row highlight; at ≤700px the column widens to 3.25rem and `.row-select` is a 2.75rem `appearance: none` tap target drawing a 1rem alpha-masked box with theme-token backgrounds (`--control-border` unchecked, `--accent` checked + tick); its focus ring is drawn on the parent `.select-cell` because the mask clips the control's own outline; never a data column, column-toggle group, CSV field or saved-view field |
| `.compare-bar` / `.compare-hint` / `.compare-note` / `.compare-action` | inline selection strip above the monitor table (styles inline in `monitor.html`): one-pick hint, the two-pick «قارن المحددين» pill linking to `/compare?mode=user&a=…&b=…`, and the monitor's own `.compare-note` two-pick-limit message; hidden at zero picks and sticky at `calc(var(--m-chrome-h) + 0.35rem)` so the picks stay reachable over a long table; while visible its bottom edge + 4px feeds the table's `--m-page-offset`, so the sticky header clears the bar instead of painting over it |
| `.monitor-columns` | «الأعمدة» tray in the action row (styles inline in `monitor.html`) |
| `.monitor-views` / `.view-save` / `.view-list` / `.view-apply` / `.view-default` / `.view-del` / `.view-empty` / `.view-io` / `.view-mode` / `.view-error` | «العروض المحفوظة» tray: name input + save button, saved-view list with apply/delete and the «افتراضي» marker, the export/import buttons with their hidden file input, the merge/replace radiogroup, and the `role="alert"` import-error line (styles inline in `monitor.html`) |
| `.pace-badge` / `.pace-up` / `.pace-flat` / `.pace-quiet` | derived «وتيرة» pill: صاعدة (accent), مستقرة (surface), هادئة (muted outline) |
| `.copy-area` | fixed textarea fallback for clipboard-blocked TSV/name copies; Escape or blur removes it |
| `.hide-edits` / `.hide-articles` / `.hide-gaps` / `.hide-summary` / `.hide-pace` | classes on `#monitor-table` hiding one column group (5/5/2/4/1 columns) |
| `.cols-hidden` | `min-inline-size: max-content` so a narrowed table does not stretch |
| `.change-up` / `.change-down` | green/red values for 24-hour change |
| `.heatmap` / `.heatmap-head` / `.heatmap-controls` | «خريطة الحرارة» section with the inline filter tray (search input, filter pills, summary bar) |
| `.filter` | `<details>` trigger: `--surface` fill, 1px `--border-soft` edge, 6px radius, no shadow, 2.25rem floor; summary holds a muted `.filter-label`, a clamped `.filter-value`, an optional `.filter-badge` and a masked decorative chevron (empty `::after`, `--chevron` mask, rotates when open). Open, it keeps its toolbar slot and floats an anchored popover; disabled triggers dim (the home script refuses to open them) |
| `.filter-menu` | popover option panel: `position: absolute` below its trigger (17–22rem, `z-index: 50`) as the baseline, upgraded at ≥701px with CSS anchor positioning to `position: fixed` on `--filter-trigger` with `--filter-flip` / `--filter-up` / `--filter-up-flip` fallbacks (the `toggle` script clamps any remaining overflow 8px inside the viewport): `--surface`, 1px `--border`, 6px radius, the single `--shadow-pop`, single-column list, `max-block-size: min(60vh, 340px)` with its own scroll and a 120ms fade/rise. On ≤700px it becomes a fixed bottom sheet (12px insets, `z-index: 60`). `data-single` is enforced by page script (checkbox rows behave like radios) |
| `.filter-search` | inline search pill at the start of the «خريطة الحرارة» tray; shares `.search-box` chrome, focus ring and borderless inner input/select |
| `.range-bar` / `.range-label` / `.range-select` / `.range-status` / `.range-today-note` | home «المدة» and «حالة المقالات» selectors above the cards (styles inline in `home.html`): labels + native `<select>`s, an aria-live status line that reports the window or loading/error, a status line that reports the active article state/count and which sections it scopes, and the muted note under each section that a range does not re-scope — «هذا القسم يعرض بيانات اليوم فقط» where the data really is today-only, «هذا القسم لا يتغير مع المدة المختارة» for the other fixed sections |
| `.page-intro` | muted orientation paragraph above the range selector: what the overview contains and that the duration control re-scopes the figures |
| `details.fold` / `.fold-title` / `.fold-hint` / `.fold-count` | native collapsible section: open in the server markup (works without JS), collapsed by script at ≤760px, with heading, one-line subtitle and an item-count pill |
| `.head-count` | same count pill inside a panel heading (أحدث المقالات); `data-count` badges are filled after paint and read «—» + «لا عناصر» when empty |
| `.filter-badge` / `.saved-count` | counter inside a filter trigger or saved-view summary: 1.5rem min width, `--surface-2` fill and `--border-soft` edge; gains the accent edge and text when it counts an active filter and stays hidden at zero |
| `.articles-range` / `.range-caption` / `.range-option` | server-rendered «الفترة» GET form above `/articles`: pill buttons (1h/6h/12h/1d/2d/3d/yesterday/1w/2w/1m/3m/all) with an active state and `aria-current="true"`, every other filter carried as hidden fields |
| `.filter-field` / `.filter-number` | labelled number row inside a tray (minimum today's edits, change threshold, monitor minimum hourly edits); the input stays on `--surface-2` with a 4px radius |
| `.filter-hint` | muted helper text inside a tray or menu; `[hidden]` removes it |
| `.filter-bar` / `.filter-count` / `.filter-actions` / `.filter-action` | active-filter summary («لا فلاتر نشطة» / counted «فلتر واحد نشط» …) with «مسح» and «إغلاق»; sticky at the panel bottom when inside `.filter-menu` |
| `.subfilter` | nested disclosure (e.g. «المجموعات» with group checkboxes built from `groups`, «حد التعديلات اليوم», «حد التغير») inside its parent panel; on desktop it opens its menu as a side flyout, on mobile inline. `hidden` when its parent scope does not apply |
| `.section-divider` | horizontal rule between the daily cards and «خريطة الحرارة» |
| `.heatmap-chart` | ApexCharts treemap under «خريطة الحرارة»: of **today** by default, or of the selected `?range` window (tiles then come from `range_stats.users`, so zero-edit users drop out); tile area = selected metric, color = change vs yesterday (green/red) or relative size (blue gradient), with change coloring unavailable in a range. Labels scale 10–26px with tile area (weight 600 from 16px); each SVG label carries `data-heat-fit="full|name|none"`. Below 52×30, when the tile is too short for the label size, or when the name cannot fit at 10px the box stays blank (`none`); the count is shown only when the whole «name · count» string fits, and a name-only label is recentred on its tile. Only `visibility`/`opacity` change, so the label text stays intact for the exact-text tile pairing and every tile keeps its `aria-label`/`title`. |
| `.heatmap-note` | muted explanation of tile size and color |
| `.site-chrome` | sticky wrapper around the header strip and the tab nav; its runtime height feeds `--m-chrome-h` so the monitor selection bar can pin below it |
| `.tabs` / `.tab` | six-tab nav whose first tab «نظرة عامة» targets `/overview`: a single scrollable strip at every width (44px rows at ≤700px); the active tab is `--fg` bold with a 2px inset accent underline plus `.active` + `aria-current="page"`. The root contests index (`/`) and the footer-only `/status` carry no tab, so `active_tab` stays empty there |
| `.skip-link` | first focusable «تخطَّ إلى المحتوى» link, fixed above the chrome, 44px tall, sliding in on focus and targeting `main#main-content` |
| `.site-header` / `.header-bar` | top band holding the brand lockup, compact metrics strip and theme/language menus |
| `.header-status` / `.refresh-count` | header countdown cell («التحديث القادم بعد mm:ss»), tabular and separated by a hairline |
| `.meta-status` / `.meta-item` / `.meta-time` | footer status row (styles in `static/app.css`): last update (LTR), localized source label (`replica+api` / `demo`, other keys verbatim) and waiting text; `aria-live="polite"` |
| `.meta-chip` | danger-outlined «بيانات قديمة» chip, shown only when `stale` |
| `.status` / `.status-head` / `.status-intro` / `.status-back` / `.status-chip` / `.status-group` / `.status-group-title` / `.status-grid` / `.status-grid-pipeline` / `.status-card` / `.status-value` / `.status-note` / `.status-badge` / `.status-footer` / `.status-countdown` / `.status-check` / `.status-links` / `.status-error` | `/status` frame (styles inline in `status.html`): back link, freshness chip (`.fresh`/`.stale`/`.wait`), two titled groups — «اللقطة الحالية» with an auto-fitting `minmax(11rem, 1fr)` grid and «التحديث والفحص» with an auto-fitting `minmax(11rem, 1fr)` grid that collapses to one column ≤700px — nine cards in total, tabular values, the last-run badge (`.ok`/`.error`/`.none`), the ninth card «آخر نسخة احتياطية» (UTC stamp + «1.1 م.ب» size or «لا توجد نسخة بعد», with an `.ok` «حديثة» or `.error` «تحتاج نسخة» dot badge according to the 26-hour window), the 1-second auto-refresh countdown, «آخر فحص للصفحة HH:MM:SS» in local time (updated on every render), `/` and `/api/status` links, and a poll-error line that stays `hidden` until a request fails. The chip and badge each carry a colored dot via `::before`, so status is not colour-only |
| `.header-inner` | header metric strip (countdown + stats) that scrolls horizontally when it overflows; ≤1100px adds a visible 4px `--border` scrollbar, `scroll-padding-inline: 0.75rem`, a direction-aware mask fade and `scroll-snap-type: x proximity` with each `.stat` snapping to `start`; the whole strip is a focusable labelled `role="group"` (`aria-label="شريط الإحصاءات"`, `tabindex="0"`) with an inset focus ring (`outline-offset: -2px`) |
| `.wrap` | full-width content column; 1.25rem side padding, 1.75rem at ≥1700px |
| `.site-footer` | bottom band: footer brand row, status row, developer/bot/X credits, then repository, GPL license, «المسابقات» and `/status` links |
| `.nf` / `.nf-code` / `.nf-path` / `.nf-links` | 404 page frame (max 40rem): oversized accent «404», heading and explanation, the attempted path in an LTR monospace pill that wraps anywhere, and the six section pills; links stretch full width under 420px (styles inline in `404.html`) |
| `.lead` | muted page lead paragraph (articles, users, indices, monitor, compare) |
| `.note` | muted footnote (articles, users, indices, monitor, compare) |
| `.stats` / `.stat` | compact header metric strip; `.stat-label`, `.stat-value`; separated by hairline borders; at ≤700px the strip snaps each card to `start` and `.stat-label` is pinned to 11px |
| `.quick-links` / `.quick-grid` / `.quick-card` | overview-page cards linking to /monitor, /articles, /users, /indices |
| `.rank-name` | ranking username link to `/users?u=<encoded name>` (positions 1–5) or, in the needs-attention list, the article link to arwiki (positions 1–8) |
| `.top-row` | two-column grid: «ملخص اليوم» cards beside the «المؤشرات» cards; stacks under 1100px |
| `.index-cards` / `.index-card` | stock-style index cards with today-scoped names («مقالات أُنشئت اليوم», «تعديلات اليوم», «تعديلات اليوم على المقالات القائمة», «مستخدمون نشطون اليوم»): name, value, colored change labelled «مقارنة بالأمس», sparkline; 2 columns, 1 under 520px |
| `.spark` | inline SVG polyline; green for `up`, red for `down` |
| `.scroll-hint` | touch-only hint above a horizontally scrollable table; `.monitor-hint` appears only after runtime overflow detection (`.show-hint`) and hides on the first horizontal scroll, `.articles-hint` when rows exist at ≤700px |

## Filter system

Every dropdown on the site is one contract, styled only in `static/app.css`.
Page templates own the markup and the state fields; page-scoped `<style>`
blocks may tune layout (for example the saved-filter tray) but must not invent
a second dropdown chrome or recolor these controls.

### Trigger

```html
<details class="filter" id="f-users">
  <summary>
    <span class="filter-label">المستخدمون</span>
    <span class="filter-value" id="v-users">الكل</span>
    <span class="filter-badge" id="c-users" hidden></span>
  </summary>
  <div class="filter-menu"> … rows … </div>
</details>
```

- `<details>` is `inline-flex`, `--surface`, one 1px `--border-soft`, 6px
  `--radius`, `--shadow: none`, `min-block-size: 2.25rem`.
- `summary` shows four parts in order: label (`--muted`, `--fs-xs`), value
  (`--fg`, 600, clamped to two lines), optional `.filter-badge`, and a
  decorative chevron. The chevron is an empty `::after` box painted through
  `mask: var(--chevron)` and rotated 180° when open — no glyph text, so it never
  enters the summary's accessible name; hover brightens it to `--fg`.
- Hover raises the border to `--border`; open raises the border, turns the
  value accent and puts the frame around the panel.
- `aria-disabled="true"` dims the trigger to 45%, mutes the chevron and keeps
  it in the layout; the home script refuses to open a disabled tray. `[hidden]` on
  the trigger, label, value or badge means `display: none`.

### Panel

- Desktop opening is a popover, not an in-flow tray: `.filter` is
  `position: relative` and `.filter-menu` sits absolutely below the trigger
  (`inset-block-start: calc(100% + 0.35rem)`, `inset-inline-start: 0`) at
  17–22rem wide, so the toolbar never reflows. This absolute placement is the
  baseline, including for engines without anchor support.
- At ≥701px, inside
  `@supports (position-anchor: --filter-trigger) and (position-try-fallbacks:
  --filter-flip)`, the panel upgrades to CSS anchor positioning: the `summary`
  owns `anchor-name: --filter-trigger`, `.filter` scopes it, and
  `.filter-menu` becomes `position: fixed` at `calc(anchor(end) + 0.35rem)` /
  `anchor(start)`. Three `@position-try` fallbacks are tried in order:
  `--filter-flip` aligns to `anchor(end)` on the inline axis, `--filter-up`
  sets `inset-block-end: calc(anchor(start) + 0.35rem)` so a panel near the
  bottom edge opens above the trigger, and `--filter-up-flip` does both. The
  fixed overlay also escapes parent `overflow` clipping.
- The base script also clamps on `toggle` (capture, desktop only, one frame
  later): it resets `translate`, measures the open panel, and shifts it by
  dx/dy so all four edges stay 8px inside the viewport. This is the placement
  fallback for engines without anchor support; with anchor positioning the
  try-fallbacks normally leave nothing to clamp. The ≤700px sheet is left
  alone.
- The panel supplies its own 1px `--border` frame, 6px radius on all
  corners and the single soft `--shadow-pop` elevation (no second shadow).
  `z-index: 50` keeps it above tables and the sticky chrome (`40`), the mobile
  sheet steps to `60`, sticky captions/head inside the panel use `1` and the
  sticky `.filter-bar` uses `2`.
- Single-column option list with `padding-block-start: 0.35rem`; sticky
  captions cover that pad when scrolled. `max-block-size:
  min(60vh, 340px)` with `overflow-y: auto`, `overscroll-behavior: contain`
  and a thin scrollbar. A 120ms opacity/2px-rise transition marks the open,
  disabled under reduced motion.
- On the home and monitor trays, one tray is open at a time: the page script
  closes every other `details.filter` on `toggle`. The two `/articles` trays
  (advanced and saved) are independent, but every tray closes on an outside
  click.

### Option rows, fields and grouping

- A row is `<label class="check">` (or any label inside `.filter-menu`):
  `flex`, 2rem floor, transparent, 2px transparent inline-start rail (drawn as
  a `::before` inside the row). Hover fills `--surface-2`; a checked input
  tints the row with `--accent-soft`, turns the rail accent (row height only)
  and the text 600.
- Checkbox/radio is a custom 1rem box (`appearance: none`) with a 1px
  `--border` edge; checked fills `--accent` with a white tick/dot. The input's
  own outline is suppressed and the row draws a 2px accent ring through
  `:has(input:focus-visible)`. Disabled inputs dim the row to 45%.
- `data-single` on a menu makes checkbox rows behave like radios: the page
  script unchecks siblings on `change` (CSS cannot enforce this). The home
  scope/metric/change/color menus use real `<input type="radio">` rows, so
  native single-choice semantics apply and `data-single` only covers any
  checkbox rows left in a single-choice menu.
- `.filter-caption`, `.filter-menu h3/h4` and `.filter-section-label` are
  full-row muted captions; `.filter-menu hr` is a full-row divider;
- `.check-group` stacks rows in one column (opt into `[data-columns="2|3"]`
  for a grid) and carries `role="group"` with an Arabic `aria-label` around the
  radio/checkbox set; the saved-view import mode is a `role="radiogroup"`.
- `.subfilter` is a nested `<details>` inside the panel: 2rem summary, its own
  masked chevron and a 1px `--border-soft` inset block with `--radius-sm`. On
  desktop (≥701px, inside the anchor-positioning `@supports` block) its
  `.filter-menu` opens as a viewport-fixed side flyout beside the parent panel,
  with flip/up `@position-try` fallbacks and a chevron that points at the side
  it landed on; on narrower viewports the menu stays inline under the summary
  and the flyout rules are off. It hides when its parent scope is not the rules
  scope (`.subfilter[hidden]`).
- `.filter-field` + `.filter-number` is the labelled numeric row (5rem input,
  start-aligned tabular value); `.filter-hint` is the muted helper line.
  `.filter-menu-head` pins a search/heading to the panel top, and
  `.filter-bar` pins the count + actions to the panel bottom.
- `.filter-bar` outside a panel is the tray footer: `.filter-count` (muted,
  accent when active), `.filter-actions` and `.filter-action` buttons
  (2.25rem, `--surface-2`, 1px `--border-soft`; disabled dims).

### Badges, chips and search

- `.filter-badge` (and `.saved-count`) is a small tabular counter in the
  trigger; `.active` gives it the accent edge/text. Pages hide it at zero.
- `.filter-chips` is the active-filter strip: `.chip-label` muted,
  `.chip-value` wrapping, `.chip-x` becomes danger on hover/focus;
  `.filter-chip-clear` / `.chip-action` are the «مسح الكل» and copy actions.
- `.search-box` / `.filter-search` reuse the same panel line: 2.25rem,
  `--surface`, 1px `--border-soft`, 6px radius, focus-within accent border and
  an outer 2px accent ring; the inner input/select is borderless. Inside a
  menu the search field becomes a full-row `--surface-2` field.

### Mobile and state rules

- At ≤700px the popover becomes a fixed bottom sheet: anchor positioning is
  off (`anchor-name: none`, `position-anchor: none`,
  `position-try-fallbacks: none`), inset 12px (`0.75rem`) on both axes,
  `inline-size: calc(100vw - 1.5rem)` with `max-inline-size:
  calc(100% - 1.5rem)` — the percentage resolves against the fixed
  containing block, so a classic scrollbar cannot push the sheet past the
  layout viewport — `max-block-size: 70vh`, `z-index: 60`, 6px radius, same
  `--shadow-pop`, 140ms transition and 44px (`2.75rem`) rows/actions/search
  fields. It never overflows horizontally.
- Crossing 700px in either direction closes every open `details.filter` and
  `details.subfilter` (the `matchMedia` `change` listener in `base.html`), so
  no panel survives the resize with a stale anchor or inset; reopening builds
  a fresh desktop popover or mobile sheet.
- On the mobile sheet, focus leaving the open panel dismisses it: the base
  `focusin` listener closes any open `details.filter`/`details.subfilter` that
  does not contain the newly focused element, so tabbing past the sheet cannot
  leave an orphan tray covering the page.
- While any `details.filter`/`details.subfilter` is open at ≤700px, the page
  behind the sheet is locked: `base.html` adds `html.sheet-open`, whose rule
  sets `overflow: hidden` on `html` and `body` so a touch drag inside the sheet
  cannot scroll the document. The measured scrollbar gap is written to
  `--sheet-scrollbar` and padded into the body's inline-end, so a classic
  scrollbar disappearing does not shift the layout. The `toggle` listener
  re-syncs the lock for every tray, so it releases when the last sheet closes,
  and crossing the 700px breakpoint in either direction removes both the class
  and the property.
- **Injected sheet close row.** At ≤700px an open tray whose `.filter-menu` has
  no authored close gets `.filter-sheet-head` inserted as its first child
  (`ensureSheetClose` in `base.html`): one `button.filter-close.filter-action`
  with the text «إغلاق» and `aria-label` «إغلاق فلتر: <summary label>»
  (falling back to «إغلاق الفلتر» when the summary has no text). The guard
  skips a menu that already starts with `.filter-sheet-head` or owns a direct
  `.filter-close`/`#filter-close`, or a direct `.filter-bar` containing either
  one or the text «إغلاق», so an authored control is never duplicated. Home's
  `#filter-close` is a page-level toolbar button outside the trays: it neither
  suppresses nor duplicates the per-tray row, and keeps closing every tray.
  It stays `disabled` while no `.heatmap-controls details[open]` exists,
  re-syncs on every tray `toggle`, close and page load, and returns focus to
  the last open `summary` after the click has disabled it.
  Clicking the injected button collapses any open nested `details.subfilter`
  inside that tray first, closes the tray, re-syncs `html.sheet-open` (which
  unlocks the page once the last sheet closes) and focuses the tray's
  `summary`. The `focusin` dismissal skips `.filter-sheet-head` (and
  `.filter-bar`) so the handler runs before the sheet can be torn down. The
  row is removed when the tray closes and on the 700px breakpoint change in
  either direction (which also closes every open tray), is never injected on
  desktop, and is seeded on load for trays that are already open.
- The row is sticky in flow at the top of a bottom sheet (negative-block-start
  offset equal to the menu padding, `z-index: 3`, `--surface` background,
  bottom `--border-soft` rule) with a 44px (`2.75rem`) button;
  `:has(> .filter-sheet-head)` raises the menu's `scroll-padding-block-start`
  to 3.5rem and pins the section captions below the row. Inside a nested
  `.subfilter` menu, which is inline and does not scroll, the row is
  `position: static` and reads as a compact band.
- Escape closes the deepest open tray and returns focus to its `summary` on
  home (`.heatmap-controls`); the monitor's document handler does the same for
  its filters, skipping `defaultPrevented` events and trays without layout
  boxes (hidden inline subfilters), closing a nested subfilter before its
  parent and focusing the closed `summary`. On `/articles` each open tray
  closes and focuses its `summary` when focus was inside it. The home «إغلاق»
  button closes them all and focuses the open `summary`. Trays also close on
  an outside click and when another opens. Stock/compare do not use trays —
  their controls are `filter-cluster` groups of tabs/checks.
- These rules are the whole dropdown contract; see the component table for
  the class inventory.

### Page semantics

**Overview («خريطة الحرارة»).** After the search pill, controls appear in this
order: المستخدمون، حجم المقالة، المقياس والتغير، اللون، then `.filter-bar`.

| Control | Options | Badge / value |
|---|---|---|
| بحث | free text over the user name | none; trims and repaints after a 220ms debounce |
| المستخدمون | single scope: الكل / حسب القواعد / الأكثر تغيرًا / الأكثر نشاطًا / الأقل نشاطًا | badge = 1 for a non-default scope **plus** the number of selected groups (groups only exist under «حسب القواعد»); the «المجموعات» subfilter shows only then, and «حد التعديلات اليوم» is a third subfilter with its own badge |
| حجم المقالة | كبير / صغير, median split | badge = number selected (0–2) |
| المقياس والتغير | single metric (تعديلات / إضافة بايتات / صافي / مقالات, default مقالات) and a nested single «حد التغير» (الكل / المرتفعون / المنخفضون) with a threshold % | metric badge = 1 when not the default; change badge = 1 when mode ≠ الكل |
| اللون | single حسب التغير / حجم نسبي | badge = 1 when not the default |

The footer count is a counted Arabic phrase («فلتر واحد نشط», «فلتران
نشطان», «n فلاتر نشطة»), `.active` when n > 0. «مسح» resets scope الكل,
metric عدد المقالات, change الكل, clears search and both numbers, restores the
default color for the current view and is disabled at zero filters. While a
`?range=` window is active the change-dependent controls are unavailable:
scope «الأكثر تغيرًا» is disabled, color is forced to relative size, the
change/threshold controls get `aria-disabled` and refuse to open, and their
values read «غير متاح»; «مسح» restores the range's own defaults.

**Articles toolbar.** Two forms cooperate:

- The «الفترة» `<form class="filter-cluster articles-range">` submits
  `GET /articles` with `range=1h|6h|12h|1d|2d|3d|yesterday|1w|2w|1m|3m|all`; the active
  pill carries `.is-active` + `aria-current="true"`, and every other active
  filter is repeated as hidden fields so a range click preserves it.
- The main `<form id="articles-filter-form">` holds search, sort, direction,
  page size and the advanced fields (creator, minimum bytes/refs/images/
  categories, three metadata flags). Controls live in the toolbar but attach
  with `form="articles-filter-form"`; `.filter-action` «تطبيق» submits it.
- Counts: `active_count` adds range + search + each advanced field + sort +
  direction + page size; the advanced summary shows its own count and opens
  on load when non-zero; `.filter-count` reads «الفلاتر النشطة: n» or «لا
  فلاتر نشطة». «إعادة ضبط» (and the empty-state link) appears only when a
  query is active.
- Server-rendered `.filter-chip` links each drop exactly one filter while
  carrying the rest; «نسخ رابط التصفية» copies the query and «مسح الكل»
  links plain `/articles`. «التصفيات المحفوظة» is a separate tray.
- Without JavaScript the range pills and «تطبيق» still submit normally.

**Monitor.** Four labelled clusters (`role="group"` +
`aria-labelledby`): بحث، الفترة، المجموعات، مؤشرات; each menu stretches its
cluster, and one tray opens at a time.

- الفترة: single range (short and wide window captions), plus «أدنى
  تعديلات/ساعة» numeric row; badge = 1 for a non-default range, 1 for a
  positive minimum.
- المجموعات: single user scope (الكل/حسب القواعد/الأكثر تغيرًا/الأكثر
  نشاطًا/الأقل نشاطًا) with the contest-group subfilter under «حسب القواعد»;
  the wiki-group tray lists only labelled groups, with «الكل»/«مسح» actions.
  Scope badge = 1 for a non-default scope + selected contest groups; wiki
  badge = number of selected groups.
- مؤشرات: size (multiple), change (single) and pace (single); badges count
  selected sizes, 1 for a non-default change, 1 for a non-default pace.
- The script renders `.filter-chips` under the updated line only when
  something is active: «فلاتر نشطة» label, «مسح الكل», then one button per
  search/scope/group/size/change/wiki-group/pace/period/minimum-edit filter.
  Each chip carries an «إزالة فلتر …: …» aria-label and removes only its own
  filter; clear-all resets every control.

**Stock and compare.** These do not use dropdown trays. They group controls
with `.filter-cluster` + `.filter-cluster-label` (a hairline separator between
clusters at ≥701px, full-width stacking below):

- Stock (`/users`, `/indices`): النطاق، الفاصل، المؤشر (users only)،
  المؤشرات الفنية، العرض + «ملاءمة». Tabs are `aria-pressed` buttons;
  `.tool-current` is an aria-live line spelling out the current view.
  Above the toolbar, `.stock-view-switch` («طريقة العرض») links the two views
  with canonical `/users` and `/indices` anchors; the current view is marked
  `.active` + `aria-current="page"`. It is a labelled group, not a second
  navigation landmark, and the script adds the current `r`/`i` while dropping
  the view-specific `u`/`m`, so switching preserves the window without
  duplicating the site tab bar.
- The users sidebar ranks participants with «المقالات» selected by default
  (descending): each row shows `articles · edits` for the chart's current
  window, and the legend spells out the order. The window counts come from
  `/api/home?range=<key>` (stock's `1M` maps to the API's `1m`); with no range
  selected the chart shows the whole series, so the stored totals are used.
  Switching range or interval reloads the counts and re-applies the active
  sort; «التعديلات»، «اليوم» and «الاسم»
  remain available.
- Below the chart layout, `#stock-faq` («الأسئلة الشائعة») is the same shared
  block on both views: ten plain-language questions covering the two views and
  their data source, what an «مؤشر» aggregates here, candle anatomy, المدة vs
  الفاصل, the technical overlays and their caveat, the view switch, the
  sidebar search, the five-minute refresh, the «لا توجد بيانات كافية» state,
  and the fact that numbers are derived and may lag (`/status`). It is native
  `<details>` markup with no page script, stays at the very bottom above the
  footer, and declares no ids beyond its own `stock-faq`/`stock-faq-title`.
- Compare: النوع (user/index), المقياس (users only), الفترة، طريقة العرض,
  أدوات (fit and CSV). Same cluster geometry, no tray chrome.

## External assets

Three chart files load from jsDelivr and Cairo from Google Fonts: one
stylesheet from `fonts.googleapis.com` plus the woff2 files it references on
`fonts.gstatic.com`. ApexCharts (`apexcharts.min.js`,
`apexcharts.css`) is used by `/overview` only, Lightweight Charts by the stock
(`/users`, `/indices`) and compare pages. Each jsDelivr tag is pinned to an
exact version and carries `integrity="sha384-…"` (base64 SHA-384 of the decoded
response body) plus `crossorigin="anonymous"` — SRI needs a CORS fetch, and
jsDelivr answers `access-control-allow-origin: *` on all three files. The
Google Fonts stylesheet and the woff2 responses carry no SRI: the CSS is
generated per user agent and names font URLs that are not in our markup, so
Cairo stays pinned by the `family=Cairo:wght@400;500;600;700` request instead.
The templates keep their offline fallback text so a blocked or failed asset
degrades to a message instead of an empty chart.

| Asset | URL | Version | `sha384-` |
|---|---|---|---|
| ApexCharts JS | `https://cdn.jsdelivr.net/npm/apexcharts@4.7.0/dist/apexcharts.min.js` | 4.7.0 | `Hf0cGsweCbozkRP14s5KIue6STJYKaoipB/i1gTdbX+umKD59qA/Szk42FPMuKtB` |
| ApexCharts CSS | `https://cdn.jsdelivr.net/npm/apexcharts@4.7.0/dist/apexcharts.css` | 4.7.0 | `GF1s8jF32zLD57ceFeeUbNlkqBeskIzefks9OiUhn+m5GiKoRcZwv97Mdfhv30dy` |
| Lightweight Charts | `https://cdn.jsdelivr.net/npm/lightweight-charts@4.2.0/dist/lightweight-charts.standalone.production.js` | 4.2.0 | `OK7vELvjHdhUFi31JYioPIcRHTROLdcDa6ZsNWgvgLaKj+9JqhU0Ad8g4wz3CXjA` |
| Cairo stylesheet | `https://fonts.googleapis.com/css2?family=Cairo:wght@400;500;600;700&display=swap` | 400–700 | — (Google generates the CSS per user agent; no SRI) |
| Cairo woff2 | `https://fonts.gstatic.com/…` (URLs returned by that stylesheet) | — | — (font files are referenced from the generated CSS; no SRI) |

Refreshing a jsDelivr hash after a version bump: `curl --compressed -sSL <url> |
openssl dgst -sha384 -binary | openssl base64 -A`, then prefix `sha384-`. The
`--compressed` flag matters — hash the decoded body the browser sees, not the
wire bytes. Never pin a moving tag (`@4`, `@4.2`), and if a tag fails its hash
in a browser revert that tag (and its hash) rather than leave the page broken.
The Google Fonts stylesheet and its woff2 files have no hash to refresh.

## Rules

- **Multi-language UI (ar/en/fr/de).** Default is Arabic (`ar`, RTL). `?lang=ar|en|fr|de` selects the locale (also persisted in a `lang` cookie, `Path=/; Max-Age=31536000; SameSite=Lax`); invalid values fall back to `ar`. No path prefixes. `en`/`fr`/`de` render LTR. Cairo remains the only font. Machine keys and API/query parameter names remain stable. The shared header carries a flag-icon language dropdown (`.lang-switcher` / `.lang-trigger` / `.lang-menu`) on every page, including `/` and all subpages.
- **Logical properties only.** Use `margin-inline`, `padding-inline`, `border-block`, `text-align: start`. `left`/`right`/`margin-left` are bugs in RTL.
- **Tokens, not literals.** No colors outside `:root`; spacing and type come from
  the authored scale (4px step, six sizes) rather than ad-hoc values.
- **CSS is inlined** by the templates; there is no asset route. External stylesheets are the Cairo request to `fonts.googleapis.com` (its woff2 files come from `fonts.gstatic.com`) and ApexCharts' stylesheet on `/overview`; scripts are ApexCharts `4.7.0` (overview heatmap, participation, hourly activity) and Lightweight Charts `4.2.0` (stock and compare pages), both from jsDelivr. The jsDelivr tags are exact versions, each carrying `integrity="sha384-…"` + `crossorigin="anonymous"` (hashes in §External assets); the Google Fonts stylesheet and woff2 files are pinned by the family request but carry no SRI. Cairo is the only font.
- **Inline app JavaScript** in `templates/home.html`, `templates/monitor.html`,
  `templates/articles.html` (active-filter chips render server-side; the script
  implements «نسخ رابط التصفية» and its readonly fallback plus the saved-filter
  tray), `templates/stock.html`, `templates/compare.html`, and
  `templates/status.html` (the 60-second `/api/status` refresh and its
  countdown) powers charts, filters, sorting, saved views, row selection for
  comparison, keyboard navigation, period switches and the status cards;
  release pages do not include the `/__dev/version` poller (debug builds only).
- **Dropdown chrome is shared, never per page.** Every `.filter*`, `.search-box`,
  `.filter-cluster*`, `.filter-chip`, `.filter-badge` rule lives in
  `static/app.css`; page owners write markup and attach script state, and may
  only add layout scoped to their own container. Do not fork a second dropdown
  look in a template `<style>` block.
- **Four themes, shared switcher.** `dark` (default), `light`, `sepia` and
  `contrast` are selected through `data-theme` on `<html>` and the header
  `.theme-switcher`; the choice persists in `localStorage["kwwiki.theme"]`.
  Themes override tokens only — never per-page colors. Charts read the
  `--chart-*` / `--heat-*` tokens and update on `kwwiki:themechange`. Print
  always forces light tokens.
- **Responsive contract:** no horizontal document scrollbar at 360, 768, 1024, 1366, 1920, or 2560px; no visible text below 11px at touch widths; an open mobile filter sheet locks page scroll; monitored tables scroll inside `.table-wrap` with a hint on touch widths; chart containers resize with the viewport (ApexCharts auto-resize, Lightweight Charts `autoSize`).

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

- **Skip link + landmark.** `base.html` starts with `.skip-link` («تخطَّ إلى المحتوى») targeting `main#main-content`, which carries `tabindex="-1"` so focus moves there. The link is the first tab stop, is 44px tall, and the sticky chrome is cleared with `scroll-padding-block-start`.
- **Current page.** Every nav tab sets `aria-current="page"` when active and is drawn with `--fg` bold text plus a 2px inset accent underline — not colour alone; pagination does the same for the current page. Links inside body copy (FAQ answers, hints, captions, notes) are underlined so colour is never the only cue. Horizontally scrollable tables are focusable labelled regions.
- **Focus.** `:focus-visible` is a 2px `--accent` ring, at 2px offset by default, on keyboard targets (links, buttons, tabs, filter summaries, stock links, pagination, saved-view controls and the skip link). The sticky header strip is a target too, but a labelled group: `.header-inner` carries `role="group"`, `aria-label="شريط الإحصاءات"` and `tabindex="0"`, and draws its ring inset (`outline-offset: -2px`) so it stays inside the band instead of spilling over the page; page/table containers that would clip an outer ring (`main#main-content`, a focused monitor row, tray option rows) use the same inset variant, while ordinary controls keep the 2px outward offset. Custom search/filter wrappers show a `:focus-within` ring.
- **Scrollable table regions.** `/articles` and `/monitor` wrap their tables in `.table-wrap` with `role="region"`, an Arabic `aria-label` (جدول المقالات / جدول المستخدمين) and `tabindex="0"`, and each table carries a visually hidden `<caption>`; header cells use `scope="col|colgroup"`, so keyboard users can scroll a wide table and assistive tech announces both the region and its purpose. Monitor sortable headers add `aria-sort` to the active column and expose the real `.sort-btn` inside the `th`.
- **Chart images.** A chart box that carries `role="img"` must have no focusable descendants: a control inside an image role is a nested-interactive violation and its subtree is not announced as controls. The Lightweight Charts containers therefore keep `role="img"` plus a summary `aria-label` on the chart box alone, while the library's injected TradingView link is moved by `kwwikiChartAttribution` into a sibling `.chart-attribution` overlay inside `.chart-frame` (inset 0, `pointer-events: none` except the link); the link remains tabbable and keeps its 2px `--accent` focus ring. Because the library rebuilds that link inside `applyOptions` when `layout.textColor` crosses its dark/light luminance threshold, the helper bridges the original parent's `appendChild`/`removeChild` for `#tv-attr-logo` to the overlay (and `kwwikiChartApplyOptions` wraps theme/font/magnet `applyOptions` calls), so theme switching on `/users`, `/indices` and `/compare` never throws `NotFoundError: removeChild`. Do not add links, buttons or `tabindex` elements inside a `role="img"` chart. The one permitted tab stop is the stock chart box itself: it takes `tabindex="0"` with `aria-keyshortcuts="ArrowLeft ArrowRight + - Home"` and `aria-describedby="chart-keys-hint"`, keeps the same `role="img"`/`aria-label` summary, and handles arrows/`+`/`-`/Home in a container-scoped `keydown` (never a document listener) that cancels the default only for keys it acts on; the failure path removes those attributes and hides the hint.
- **Neutral swap.** «تبديل» between the compare pickers is a transparent, muted anchor with a 1px `--border` edge; hover keeps the transparent fill and shifts the border to `--muted` with `--fg` text. It deliberately takes neither side colour (side أ accent, side ب orange), so it reads as a neutral action between the two tinted pickers; plain clicks swap in place while modifier/middle clicks follow the server-rendered swapped href.
- **Tabular gaps and measured sticky offsets.** The monitor's two gap columns (`col-gaps`) are `.num` cells with tabular numerals, so «متوسط الفاصل (تعديل)» and «متوسط الفاصل (مقالة)» line up across rows. Both sticky header rows sit at a runtime `--m-page-offset` equal to the site-chrome overlap (raised to the bottom of a visible compare bar + 4px); the second adds the runtime-measured `--m-head-h`, because font and density changes move the first row, and a `--surface-2` band masks the vacated offset. The comparison bar itself pins at `calc(var(--m-chrome-h) + 0.35rem)`.
- **Transparent active row.** The selected `.stock-link` keeps a transparent background and is marked by the 2px accent inline-start border plus `--fg`/600 text; the compare picker adds `--surface-2` to fit its framed slot. Selection never shifts row height or turns the row into a filled button.
- **Mobile targets.** At ≤700px every tapped control has a 44px (`2.75rem`) block-size floor: native buttons/selects/submit inputs/summaries plus the tabs, skip link, action links, pagination, filter rows/actions and the search fields; the `/articles` «تصدير CSV» pill and reset links are centred `inline-flex` 44px targets, and each monitor row checkbox is a 2.75rem `appearance: none` hit box around a 1rem glyph (its column widens to 3.25rem). An open filter tray is full width, and at ≤520px the labelled numeric row
  stretches with its input full width. Visible text is never below 11px — the shared rule raises the page-scoped sub-11px labels.
- **Tray keyboard and focus return.** The overview and the monitor keep one tray open at a time; every tray closes on an outside click, the mobile sheet locks page scroll while open (`html.sheet-open`, scrollbar-compensated), and Escape closes the open tray and returns focus to its `summary` on the overview, the monitor and `/articles` (the overview and monitor close the deepest one; the overview «إغلاق» button closes them all and focuses the open `summary`). Option rows are labels with real checkbox/radio inputs, the row shows the accent focus ring through `:has(input:focus-visible)`, and the panel scrolls itself rather than moving the page.
- **Dropdown semantics.** Filter triggers are `<details>/<summary>`, so the browser exposes expanded/collapsed natively — do not add a second `aria-expanded` to them. The stock drawer toggle is the exception (`aria-expanded` + `aria-controls`). The participation tab switch is a real `role="tablist"` with `role="tab"`, `aria-selected`, `aria-controls` and a roving `tabindex` (Arrow keys and Home/End move between tabs; entering a tab activates it). Other tab-like groups (stock range/metric/interval/display, users sort) are `aria-pressed` buttons; active range pills and stock links use `aria-current="true"`, and nav/pagination use `aria-current="page"`. The overview trays use `aria-disabled="true"` and refuse to open.
- **Reduced motion.** Three `prefers-reduced-motion: reduce` blocks make animation/transition durations 0.01 ms and iteration 1, disable smooth scrolling and the skip-link transition, freeze skeletons and progress shimmer, turn the load bar into a static full-width fill, and drop filter/search transitions.
- **Print.** `@media print` switches to light tokens (`color-scheme: light`, no shadows) for every theme selector, hides `.site-chrome` (header + tabs), footer, skip link, controls, pagination, scroll hints, loading indicators and buttons, and releases `.table-wrap` so the data prints unclipped.
- **Keyboard.** The stock chart box is one tab stop: ArrowLeft/ArrowRight pan the logical range by 10% of its width, `+`/`=` and `-`/`_` zoom through `zoomChart`, and Home refits the whole series (clearing the range preset) and recomputes the summary — all container-scoped, so page scrolling and the fullscreen/line-mode Escape handling are untouched. Monitor rows are focusable one at a time: arrows move, Enter opens the user, `c` copies the row; each row's «تحديد» checkbox is a real labelled checkbox (`aria-label="تحديد <name> للمقارنة"`) that never triggers the row link, and the saved-view name field saves on Enter and Escape dismisses the clipboard fallback. The stock sidebar keeps one roving list focus — Up/Down wrap through visible symbols, Home/End jump to the edges, Down from the search field enters the list, and Escape clears the filter — and a pick folds the mobile drawer with focus back on its toggle. Heatmap tiles use a roving tabindex — one tile is the tab stop, arrow keys move to the nearest tile in that direction, and Home/End jump to the first/last tile. The participation tablist keeps one tab stop: ArrowLeft moves to the next tab in RTL reading order, ArrowRight to the previous, and Home/End to the first/last, with `aria-selected` and the roving `tabindex` updated together. The hourly chart box and the group-pulse summary are focusable `role="group"` regions whose `aria-label` carries the same summary as their visible data.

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
- **`/status`:** nine cards in two titled groups — «اللقطة الحالية» (age and
  time, participants, articles, schema) and «التحديث والفحص» (last refresh,
  data source, latest imported revision + replica lag, `/healthz`, last
  backup archive) — are
  server-rendered from the same `StatusData`
  as `/api/status`, then re-fetched every 60 s and re-rendered in place without
  a reload; a 1-second countdown reads «التحديث التلقائي بعد mm:ss» / «جارٍ
  التحديث…». The chip and age use the status surface's **300 s** window
  (`age_s >= 300`), not the shell's 15-minute chip; the age is recomputed
  client-side from `generated_at` and the browser clock. No snapshot means
  «بانتظار أول تحديث», `—` for the counts and age, and «لا يوجد سجل تحديث»
  until a run is recorded (the schema version still renders, and a recorded run
  can still be shown). «تأخر النسخة» reads «متزامن» up to 120 s of skew,
  «متأخر N دقيقة» under an hour, «متأخر N ساعة وM دقيقة» under a day (zero
  minutes dropped), and «متأخر N يوم وM ساعة» from a day up (zero hours
  dropped), using the shared `time::arabic_count` noun forms. «آخر نسخة
  احتياطية» shows the newest archive's UTC stamp and a binary-unit size —
  «512 بايت», «2 ك.ب», «1.1 م.ب», «1.5 ج.ب», one decimal with a whole `.0`
  trimmed — or «لا توجد نسخة بعد» with `—` for the size when the directory is
  missing or empty. A failed poll
  unhides the soft «تعذّر تحديث الحالة، وستُعاد المحاولة تلقائيًا.» line and
  schedules the next poll; the rendered values stay. `refresh.status` is
  labelled «ناجح»/«فاشل», and its free-form detail is never sent. The footer
  line «آخر فحص للصفحة HH:MM:SS» is stamped in the browser's local time on the
  initial render and after each successful re-render; the chip and last-run
  badge carry a colored dot so their state is not colour-only.
- **`/status` nav:** the page is reachable from the footer «حالة النظام» link,
  not from the six-tab nav, so `active_tab` is empty and no tab is marked
  current.
- **Overview orientation and folds:** a muted `.page-intro` orients the reader
  once, above the duration bar; there is no jump nav. Secondary blocks are native
  `<details class="fold">` open in the server markup; with script they collapse
  at ≤760px and otherwise stay open, and the range selector/charts keep working
  inside them. Count pills are recomputed after paint from `data-count` and
  read «—» with an aria-label of «لا عناصر» when nothing is listed. The
  daily-only «أفضل المشاركين» table and the participation trend load with the
  first `/api/home` response.
- **Data sections:** the overview's progress, «خلاصة اليوم مقابل الأمس» panel,
  needs-attention, «خريطة الحرارة», pulse, participation (bars, indicators and
  seven-day trend), rankings, hourly activity, «أفضل المشاركين» and the two
  feature rows (streaks/records, arrivals/review flags) start as
  `.skeleton`/`.load-placeholder` blocks and are filled by the one `/api/home`
  fetch that fires immediately on script start — visibility observers only
  re-call the guarded loader and never hold the first paint. The monitor table
  keeps its `IntersectionObserver` and loads `/api/monitor` when it approaches
  the viewport. A failed fetch replaces each panel with one error message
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
  back to a selectable textarea when the clipboard is blocked. Filters are
  grouped into labelled clusters (بحث/الفترة/المجموعات/مؤشرات) and the active
  ones render as removable `.filter-chip` buttons under the updated line with
  «مسح الكل»; «مريح/مكثف» switches row density and persists in `localStorage`
  under `kwwiki.monitor.density` (default «مريح»). The first sticky header row
  sits at `--m-page-offset` (the chrome overlap, raised to clear a visible
  compare bar), the second at `calc(var(--m-page-offset) + var(--m-head-h))`
  with `--m-head-h` measured at runtime, and a `--surface-2` band masks the
  vacated offset; the comparison bar itself is sticky at
  `calc(var(--m-chrome-h) + 0.35rem)`, so all stay usable while the long table
  scrolls. The
  wave is presentation-only: the saved-view schema is **unchanged** and stays
  `kwwiki.monitor.views.v4` (no version bump).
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
  `.compare-note` explains why. «تبديل» follows its server-rendered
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
  the legend hides during the request; one `.chart-status` pill under the chart
  carries `is-loading` (accent pulse), `is-empty` (dashed) or `is-error`
  (danger border) and reports «جارٍ تحميل البيانات…», an empty period, or a
  fetch failure, while the canvas stays mounted so controls keep working. Every
  range/interval/metric/fit click calls `syncUrl()` (canonical `u/i/r/m`)
  **before** `load()`, so the address bar, copy link and picker targets never
  describe a different view. `load()` bumps a request sequence even on a cache
  hit, and the `/api/user` cards use their own sequence, so a slower response
  for a previous selection is dropped instead of overwriting the current chart
  or summary. At ≤1000px the symbol list is a drawer that starts collapsed,
  shows its count, unfolds in place and folds after a pick with focus returned
  to the toggle; its search hides non-matches and Up/Down/Home/End/Escape work
  the visible list. Range presets switch to the preset interval
  and reuse the in-page cache when available (otherwise refetch); the copied
  view link includes `u`/`i`/`r`/`m`/`e`; `R` clears the cache, refreshes the
  unpinned window to now, and refetches unless
  focus is in an input. Unknown `?i=`/`?r=` values (including inherited keys
  such as `constructor`) are checked as own properties only and fall back to
  the 5-minute interval and the full-range view, so no English identifier can
  leak into the picker labels; «ملاءمة» recomputes the summary cards and
  caption for the loaded window. «تنزيل CSV» is disabled until the
  disclosure table has rows and disables again whenever that table is
  cleared. With no participants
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
