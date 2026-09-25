# wallenv design system

## Brief
wallenv is a personal desktop tool used for a few seconds at a time: find a key, add a key,
link a folder. It should feel like opening a good leather wallet, quiet and solid. It should
not look like a SaaS dashboard.

## The one thing that shouts
**The masked value.** Each secret is shown as a row of small dots, one per character (up to
32), so you can tell keys apart by their shape. When you reveal a value, the dots decode
into the characters with a short scramble (~350 ms). The animation stands for what happens
behind it: the value is decrypted.

## Style
- Warm near-black surfaces with a single gold accent. The accent marks only the primary action,
  the current selection and focus. Status colors (danger/ok) appear only for status.
- No glassmorphism, no gradients except the icon, no drop shadows except on the drawer and
  dialogs, and a small radius (6/10 px).
- Lines instead of cards: the variable list is a ruled ledger with no boxes.

## Type
| Role | Family | Why |
|---|---|---|
| Display (view titles, drawer and section headings) | Cormorant Garamond 500/600 (bundled woff2) | High-contrast book serif, like the stamp on a leather wallet. Headings only, never labels or data |
| UI | Segoe UI Variable (system) | Native on Windows 11, zero weight |
| Names, values, paths | Cascadia Mono → Consolas | Functional mono only |

## Tokens
All colors live in `app/src/tokens.css`. `styles.css` has no color literals.
Main pairs, measured on `--bg` #0e0c0a (and on the darkest surface, `--surface-3`):
- `--fg` #ede5d8: 15.6:1 (12.9)
- `--mut` #a0968a: 6.7:1 (5.6)
- `--faint` #8e8478: 5.3:1 (4.4). Only for kbd hints and counts, never for body text.
- `--acc` #d9b46e: 9.9:1 (8.2)
- `--acc-dim` #9a7c4c: 5.0:1 (dots)
- `--acc-fg` #1a1309 on `--acc`: 9.4:1

## Motion
- The reveal scramble: the one authored moment.
- The drawer slides in from the right (180 ms ease-out). Buttons press down 1 px.
- Views appear instantly: this is a tool, so there are no entrance sequences.
- With `prefers-reduced-motion`, all of it becomes instant.

## Icons
Phosphor, regular weight, inlined by `app/scripts/build-icons.cjs` into `icons.js`. This is the only icon set.

## States
- Form errors appear inline, at the top of the drawer, with `role=alert`.
- Transient results go to toasts.
- A linked project shows a link icon in the sidebar. There are no status dots, except the Claude Code install status.
