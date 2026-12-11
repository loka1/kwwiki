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

One binary. No database, no client-side fetching, no asset route: the stylesheet is compiled into the binary with `include_str!` and inlined into the page inside `<style>`.

**Live reload (debug only).** `scripts/dev.sh` runs `cargo-watch` over `src/`, `templates/`, `static/`, `Cargo.toml`, and `rust-toolchain.toml`; a change rebuilds and restarts `cargo run`. Debug builds expose `GET /__dev/version`, which returns the process start time, and inject a small poller into `base.html`: every 800 ms it fetches that route and calls `location.reload()` when the value changes (restart) or when the server comes back after being down. Release builds expose only `/` and inject no script.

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

## Module map

| File | Responsibility |
|---|---|
| `src/main.rs` | `tracing` setup, `PORT`/`BIND`, `TcpListener`, `axum::serve`, Ctrl-C shutdown |
| `src/lib.rs` | exposes `web` so `main.rs` and tests share the router |
| `src/web.rs` | `router()` (`/`, plus `/__dev/version` in debug), `HomeTemplate`, `home`, `dev_version`, tests |
| `templates/base.html` | document shell, Arabic RTL, header/footer, inlined CSS, debug reload poller |
| `templates/home.html` | the only page: `مرحبًا بالعالم` + `Hello world` |
| `static/app.css` | dark tokens and layout, logical properties only |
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
- Server-rendered HTML only; no JavaScript in the scaffold.
- Arabic-only UI (`lang="ar"`, `dir="rtl"`), no language switch.
- Exact route surface is a design constraint: `/` today. Unknown paths return axum's default 404.
