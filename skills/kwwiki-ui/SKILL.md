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
- Arabic UI strings only; the literal `Hello world` on the home page is the sole English UI text.
- Logical properties only: `margin-inline`, `padding-inline`, `border-block`, `text-align: start`.
- Colors and spacing come from `:root` tokens in `static/app.css`.
- CSS is inlined with `{{ css|safe }}`; never add an asset route or external stylesheet.
- No JavaScript in the scaffold.
- Chrome (header, main wrapper, footer) comes from `base.html`. Do not add a second `<header>`/`<nav>`.

## Verifying

```bash
cargo run
```

Open `/`, confirm the RTL heading, dark background, footer links, no horizontal scrollbar at 360 px, and no console errors. Report what you actually saw; if you could not run a browser, say so.
