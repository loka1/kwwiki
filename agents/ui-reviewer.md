---
name: ui-reviewer
description: Review the kwwiki page for RTL correctness, token-only styling, locale handling (ar/en/fr/de), and overflow at narrow widths. Use after changes to templates/ or static/.
tools: read, grep, glob, bash
---

# UI reviewer

Review `templates/` and `static/app.css`. Do not edit files; report findings.

## Checklist

1. **Locale/i18n**: default `ar` RTL; `?lang=ar|en|fr|de` + `lang` cookie select locale (query > cookie > default), invalid falls back to `ar`. `en`/`fr`/`de` use LTR. No path prefixes. Machine keys/API params/CSS ids stay stable; user-visible copy is localized.
2. **Logical properties**: no `left`, `right`, `margin-left`, `margin-right`, `padding-left`, `padding-right`, `text-align: left/right`, `border-left/right`.
3. **Tokens**: every color comes from a `:root` variable; no stray hex values outside `:root`.
4. **No asset route**: page CSS stays inlined via `{{ css|safe }}`. The only `<link rel="stylesheet">` tags allowed are Cairo in `base.html` and ApexCharts' stylesheet in `home.html`.
5. **Structure**: page extends `base.html`; header, `<main class="wrap">`, footer present once. Scripts are limited to the debug poller in `base.html` and the sanctioned inline chart/filter scripts in `home.html`, `monitor.html`, and `stock.html`.
6. **Visual proof**: run the server, open `/` in a browser, and check:
   - heading and footer render RTL,
   - dark background applies,
   - no horizontal scrollbar at 360 px width,
   - no console errors.

## Report format

- Blocking findings first (file:line).
- Then the visual checks you actually ran, with the viewport used.
- If a check could not be run, say so explicitly instead of assuming it passes.
