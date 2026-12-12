---
name: kwwiki-ui
description: Restyle or extend the kwwiki page while keeping the Arabic-only RTL dark skin consistent. Use when editing templates/ or static/app.css.
---

# kwwiki UI

`docs/design.md` is the source of truth.

## Before writing markup

1. Read `docs/design.md`.
2. Copy the shape of `templates/home.html` (extends `base.html`, fills `content` only).
3. Verify in a browser at desktop and 360 px width.

## Golden rules

- `<html lang="ar" dir="rtl">`; no language toggle, no LTR variant, no `?lang=`.
- Arabic UI strings only; Latin project names/URLs are the only English text.
- Logical properties only: `margin-inline`, `padding-inline`, `border-block`, `text-align: start`.
- Colors and spacing come from `:root` tokens in `static/app.css`.
- CSS is inlined with `{{ css|safe }}`; Google Fonts Cairo is the only external stylesheet; never add an asset route or another stylesheet.
- **Cairo is the only font:** text inherits `--font-sans`, charts set `fontFamily: "Cairo, sans-serif"`. Do not add another family.
- Inline app JavaScript exists in `templates/home.html` (immediate `/api/home` load, range selector, heatmap filters, participation tablist with SMA/Bollinger overlays and seven-day trend, daily top list, charts, rankings), `templates/monitor.html` (filters, search, header sorting with `aria-sort`, totals, saved views), `templates/stock.html` (chart controls and `#stock-summary`), plus the chips/saved filters on `/articles`, the pickers on `/compare`, and the status poller; keep it progressive and UI-local.
- Accessibility follows `docs/design.md`: named table regions with sr-only captions and `scope`, radio sets in `role="group"`, a real tablist for the participation switch, masked decorative chevrons, the `--control-border` token for control edges, and the mobile sheet closing when focus leaves it.
- Chrome (header, main wrapper, footer) comes from `base.html`. Do not add a second `<header>`/`<nav>`.

## Verifying

```bash
cargo run
```

Open `/`, confirm the RTL heading, Cairo loaded (`document.fonts.check('16px "Cairo"')`), dark background, footer links, no horizontal scrollbar at 360 px, and no console errors. Check one table page and one chart page at 360 px after font changes. Report what you actually saw; if you could not run a browser, say so.
