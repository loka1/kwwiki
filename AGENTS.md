# Agent guide — kwwiki

Operating manual for coding agents. Read this before touching code.

## What this repo is

Scaffold of a contribution-analysis site for the Arabic Wikipedia Grand Competition. Current scope is intentionally tiny:

- **Five pages in release:** `/` (نظرة عامة), `/monitor` (مراقبة المسابقة), `/articles` (المقالات), `/users` (المستخدمون), and `/indices` (المؤشرات), sharing `templates/base.html`. Debug builds also serve `/__dev/version` for live reload.
- **No database, no analysis code, no docs route, no asset route.** Release builds ship no JavaScript; debug builds inject the reload poller described below.
- Private GitHub repo: `loka1/kwwiki`.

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

- **Arabic-only UI.** No `?lang=`, no English toggle, no LTR variant. English is allowed only for project names, URLs, and symbol names (usernames/indices).
- **Do not add routes, handlers, pages, state, or a database unless the request explicitly asks for them.** The only allowed extra route is the debug-gated `/__dev/version` (`#[cfg(debug_assertions)]`) and its poller in `base.html` behind `{% if live_reload %}`; keep both out of release behavior. After adding a requested route, update `docs/architecture.md` and the smoke test.
- **Two external scripts are allowed:** ApexCharts 4 on the overview page, and Lightweight Charts 4.2 on the user/index pages, both from jsDelivr and both pinned to a major/version. Keep their offline fallback text. Do not add other CDN assets.
- **CSS lives in `static/app.css`** and is inlined by `HomeTemplate` through `include_str!`. Do not add an asset route or an external stylesheet.
- **Logical CSS properties only** (`margin-inline`, `padding-inline`, `border-block`, `text-align: start`). `left`/`right` are bugs in RTL.
- **Header metrics, daily cards, and index cards live in `data/home.json`.** Do not hardcode those numbers in templates. The overview panels below them (heatmap, groups, rankings) are rendered by the inline demo script.
- **Use tokens from `:root`**; do not invent colors outside the token table.
- **API query parameters come from `docs/queries.md`.** Do not redesign a query inline.
- **Analysis thresholds come from `docs/analysis-plan.md`.** Do not tune them without updating that doc and its calibration caveat.
- **`ARABIC_WIKIPEDIA_GRAND_PLAN.md` is research input.** Never edit it; it is committed as-is.
- **No secrets in the repo.** No tokens, cookies, or personal data in fixtures.
- Tests belong next to the code they cover (unit tests in `src/web.rs` for the router).

## Module map

| Path | Responsibility |
|---|---|
| `src/main.rs` | runtime setup, `PORT`/`BIND`, listener, shutdown |
| `src/lib.rs` | `pub mod web` |
| `src/web.rs` | router, `HomeTemplate`, home handler, smoke test |
| `templates/base.html` | RTL shell, header/footer, inlined CSS |
| `templates/home.html` | the only page |
| `static/app.css` | dark tokens + layout |
| `docs/` | architecture, queries, analysis design, design, runbook |
| `scripts/probe.sh` | one `usercontribs` query, prints counts and tags |
| `data/ai_phrases.txt` | seed phrase list for the planned analysis |

## Skills index

| Skill | Use for |
|---|---|
| `skills/kwwiki-dev` | build, run, test, module layout, where code goes |
| `skills/kwwiki-ui` | Arabic RTL skin, templates, tokens, browser verification |
| `skills/kwwiki-queries` | calling the MediaWiki Action API politely, probe script |

## Agents

| Agent | Use for |
|---|---|
| `agents/rust-reviewer.md` | reviewing Rust diffs: correctness, scope, clippy, tests |
| `agents/ui-reviewer.md` | reviewing the page: RTL, tokens, overflow, Arabic-only |

## Style

- Boring, explicit Rust; no clever abstractions for one call site.
- Templates stay logic-free; computation belongs in Rust.
- Prefer deleting code over adding layers.
