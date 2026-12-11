# Design

## Tokens (`static/app.css`)

| Token | Value | Use |
|---|---|---|
| `--bg` | `#0d1117` | page background |
| `--surface` | `#161b22` | header and footer bands |
| `--fg` | `#e6edf3` | body text |
| `--muted` | `#9aa7b4` | secondary text, footer, `.hello` |
| `--border` | `#30363d` | header/footer borders |
| `--accent` | `#58a6ff` | brand and links |

`color-scheme: dark` is set in `:root` and in `<meta name="color-scheme">`.

## Components

| Class | Purpose |
|---|---|
| `.site-header` | top band, single line, contains `.brand` |
| `.brand` | `kwwiki` wordmark in `--accent` |
| `.wrap` | content column, `max-width: 56rem`, centered with `margin-inline` |
| `.site-footer` | bottom band with repo and arwikistar links |
| `.hello` | monospace demo line (`Hello world`) |

## Rules

- **Arabic-only.** `<html lang="ar" dir="rtl">`; no language switch, no `?lang=` parameter, no LTR variant. The only English UI text is the literal `Hello world` on the home page and Latin project names/URLs.
- **Logical properties only.** Use `margin-inline`, `padding-inline`, `border-block`, `text-align: start`. `left`/`right`/`margin-left` are bugs in RTL.
- **Tokens, not literals.** No colors or spacing values outside `:root` except `0`, `1px`, and the type scale already present.
- **No external assets.** CSS is inlined by `HomeTemplate`; there is no asset route, no external stylesheet, no font download.
- **JavaScript only for dev reload.** Release pages ship none; debug builds include the poller for `/__dev/version` shown above. Do not add application JavaScript without an explicit request.
- **Dark only**; no light theme and no toggle.
- Verify at 360 px width: no horizontal scrollbar, heading and footer fully visible.
