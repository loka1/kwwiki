# Architecture

## Current request flow

```mermaid
flowchart LR
  client[Browser] --> axum["axum router<br/>src/web.rs"]
  axum --> home["home handler"]
  home --> tpl["Askama<br/>templates/home.html"]
  tpl --> base["templates/base.html<br/>lang=ar dir=rtl"]
  home --> css["static/app.css<br/>include_str!"]
  css --> base
  base --> html[HTML response]
```

One binary. No database, no JavaScript, no client-side fetching, no asset route: the stylesheet is compiled into the binary with `include_str!` and inlined into the page inside `<style>`.

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | `tracing` setup, `PORT`/`BIND`, `TcpListener`, `axum::serve`, Ctrl-C shutdown |
| `src/lib.rs` | exposes `web` so `main.rs` and tests share the router |
| `src/web.rs` | `router()` (only `/`), `HomeTemplate`, `home` handler, smoke test |
| `templates/base.html` | document shell, Arabic RTL, header/footer, inlined CSS |
| `templates/home.html` | the only page: `مرحبًا بالعالم` + `Hello world` |
| `static/app.css` | dark tokens and layout, logical properties only |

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
- Server-rendered HTML only; no JavaScript in the scaffold.
- Arabic-only UI (`lang="ar"`, `dir="rtl"`), no language switch.
- Exact route surface is a design constraint: `/` today. Unknown paths return axum's default 404.
