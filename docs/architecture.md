# Architecture

## Current request flow

```mermaid
flowchart LR
  client[Browser] --> axum["axum router<br/>src/web.rs"]
  axum --> home["home handler"]
  axum --> monitor["monitor handler"]
  monitor --> mtpl["templates/monitor.html"]
  home --> content["src/content.rs<br/>data/home.json"]
  content --> tpl["Askama<br/>templates/home.html"]
  tpl --> base["templates/base.html<br/>lang=ar dir=rtl"]
  home --> css["static/app.css<br/>include_str!"]
  css --> base
  base --> html[HTML response]
```

One binary. Pages still render static demo data, and there is no client-side fetching or asset route: the stylesheet is compiled into the binary with `include_str!` and inlined into the page inside `<style>`. Startup additionally opens SQLite and builds an arwiki Action API client, both held in `web::AppState` for future ingestion (no page reads them yet).

The overview page also loads **ApexCharts 4** from jsDelivr (`cdn.jsdelivr.net/npm/apexcharts@4`) and renders the «الحرارة المسابقة» treemap in the browser: one tile per user, tile area = today's value of the selected metric (edits, added bytes, net bytes, articles), tile color = today-vs-yesterday percent change (green up, red down) or the relative size (blue gradient). Filters are custom checkbox dropdowns (`<details>`), not native selects: the summary shows the label and current value, the panel lists checkbox options, single-choice panels (`data-single`: scope, metric, color) uncheck their siblings, and «حسب القواعد» reveals a nested group submenu (multi-select checkboxes). User scope options: all, rules + groups, empty watchlist, contest observer, top/low; size: big/small checkboxes; metric: edits, added bytes, net bytes, articles; color: change or relative size. The data is deterministic demo data; there is no download control. If the CDN is unreachable the section shows a short failure message instead of a chart.

The top row pairs the «ملخص اليوم» cards with four stock-style «المؤشرات» cards (created articles, edits, edits to existing articles, contributing editors), each showing a value, a green/red percent change, and an inline SVG sparkline; all values come from `data/home.json`.

Below the treemap, two panels share one row: «نبض المجموعات» lists the demo groups with today-vs-yesterday percent change colored green/red, and «مشاركة المستخدمين» is an ApexCharts horizontal bar chart of the top 10 users with two tabs (created articles, edit count). Both use the same deterministic demo data.

The `/users` and `/indices` pages are TradingView-style stock views: a right-hand sidebar lists users (from the article demo creators) or indices (from `data/home.json`), and the main panel renders a **Lightweight Charts 4.2** (Apache-2.0) candlestick series with a volume histogram. Interval buttons switch 1 m / 5 m / 10 m / 15 m / 1 h / day / week / month; selecting a symbol updates the heading, active sidebar item, chart data, and `?u=` URL without reloading. User charts add a series selector (edits, articles, edits per article), SMA 9 / SMA 21 line overlays, a volume toggle, and a fit button; the line-series setup is ready for more indicators. Data is deterministic demo data. The home page closes with «أقسام الموقع» cards linking every page, and every ranking username links to `/users?u=<name>`.

The `/monitor` page is a filterable, sortable table (18 columns, grouped header): edit and article counts over 1 h, 6 h, 24 h, 7 days, and since the start (30 days), average gap between edits and between articles, 7-day moving average, last edit, 24 h change, and share of 24 h edits. Filters reuse the checkbox-dropdown component (user scope + groups, size, change) plus a username search; every header sorts, the first column and header rows are sticky, and a totals row sums the visible rows. Same deterministic demo data; no server-side ingestion yet.

**Live reload (debug only).** `scripts/dev.sh` runs `cargo-watch` over `src/`, `templates/`, `static/`, `data/`, `Cargo.toml`, and `rust-toolchain`; a change rebuilds and restarts `cargo run`. Debug builds expose `GET /__dev/version`, which returns the process start time, and inject a small poller into `base.html`: every 800 ms it fetches that route and calls `location.reload()` when the value changes (restart) or when the server comes back after being down. Release builds expose `/`, `/monitor`, `/articles`, `/users`, `/indices`, and `/healthz`; only the `/__dev/version` poller is debug-only. Chart pages load their pinned CDN libraries in release too.

```mermaid
flowchart LR
  edit[file edit] --> watch["scripts/dev.sh<br/>cargo-watch"]
  watch --> build["cargo run"]
  build --> server[axum]
  page[browser page] --> poll["reload poller<br/>debug only"]
  poll --> version["/__dev/version"]
  version --> server
  poll --> reload[location.reload]
```

## Startup wiring

```mermaid
flowchart LR
  main["src/main.rs"] --> db["src/db.rs<br/>SQLite"]
  main --> arwiki["src/arwiki.rs<br/>Action API client"]
  db --> state["web::AppState"]
  arwiki --> state
  state --> router["web::router(state)"]
  router --> pages["static demo pages"]
```

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | `tracing` setup, `PORT`/`BIND`, SQLite + arwiki startup, `TcpListener`, `axum::serve`, Ctrl-C shutdown |
| `src/lib.rs` | exposes `arwiki`, `articles`, `content`, `db`, and `web` so `main.rs` and tests share them |
| `src/content.rs` | `HomeContent` + `home()`, embedded with `include_str!` and parsed once at startup via `LazyLock` |
| `src/articles.rs` | 30-entry demo article list + page size |
| `data/home.json` | editable `today_title`, header `stats`, `today_stats`, and `indices` cards |
| `src/web.rs` | `AppState` (SQLite + arwiki), `router(state)` (five pages + `/healthz`; `/__dev/version` in debug), templates, handlers, tests |
| `src/db.rs` | SQLite store: NFS-safe pragmas, `meta` schema, `schema_version`, `DB_PATH` resolution |
| `src/arwiki.rs` | MediaWiki Action API client (`siteinfo` probe, User-Agent, timeouts) |
| `templates/base.html` | document shell, Arabic RTL, header/footer, inlined CSS, debug reload poller |
| `templates/home.html` | نظرة عامة: header/today/index cards, heatmap, pulse, participation, rankings, quick links |
| `templates/monitor.html` | مراقبة المسابقة: filterable/sortable 18-column table with totals |
| `templates/articles.html` | المقالات page: server-rendered table with pagination |
| `templates/stock.html` | المستخدمون / المؤشرات pages: sidebar + candlestick chart |
| `scripts/dev.sh` | `cargo-watch` dev loop (rebuild + restart on edit) |

## Planned flow (not implemented)

```mermaid
flowchart LR
  api[MediaWiki Action API<br/>ar.wikipedia.org] --> refresh["refresh<br/>participants, contribs, creations"]
  refresh --> store[(SQLite<br/>data/)]
  store --> analysis["analysis<br/>gaps, size, repetition, AI markers"]
  analysis --> store
  store --> web["axum routes<br/>/participants, /participants/:name, /articles"]
  web --> tpl[Askama templates]
```

The query contract for the ingestion step is fixed in [`queries.md`](queries.md); the metric and scoring design is in [`analysis-plan.md`](analysis-plan.md). Neither exists in code yet. Adding either requires an explicit request and an update to this page.

## Conventions

- axum 0.8 + Askama 0.16 (`WebTemplate` from `askama_web`), same stack as [arwikistar](https://github.com/loka1/arwikistar).
- Server-rendered HTML; JavaScript is limited to the chart pages (CDN libraries plus inline init), the reload poller in debug, and small UI interactions.
- Arabic-only UI (`lang="ar"`, `dir="rtl"`), no language switch.
- Exact route surface is a design constraint: `/`, `/monitor`, `/articles`, `/users`, `/indices`, and `/healthz` (plus `/__dev/version` in debug). Unknown paths return axum's default 404.
