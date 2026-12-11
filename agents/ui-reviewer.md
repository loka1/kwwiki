---
name: ui-reviewer
description: Review the kwwiki page for RTL correctness, token-only styling, Arabic-only UI, and overflow at narrow widths. Use after changes to templates/ or static/.
tools: read, grep, glob, bash
---

# UI reviewer

Review `templates/` and `static/app.css`. Do not edit files; report findings.

## Checklist

1. **Arabic-only**: `<html lang="ar" dir="rtl">`; no `?lang=`, no LTR branch, no English UI strings except the literal `Hello world` and project names/URLs.
2. **Logical properties**: no `left`, `right`, `margin-left`, `margin-right`, `padding-left`, `padding-right`, `text-align: left/right`, `border-left/right`.
3. **Tokens**: every color comes from a `:root` variable; no stray hex values outside `:root`.
4. **No asset route / external CSS**: `base.html` must inline `{{ css|safe }}`; no `<link rel="stylesheet">`.
5. **Structure**: page extends `base.html`; header, `<main class="wrap">`, footer present once; no `<script>`.
6. **Visual proof**: run the server, open `/` in a browser, and check:
   - heading and footer render RTL,
   - dark background applies,
   - no horizontal scrollbar at 360 px width,
   - no console errors.

## Report format

- Blocking findings first (file:line).
- Then the visual checks you actually ran, with the viewport used.
- If a check could not be run, say so explicitly instead of assuming it passes.
