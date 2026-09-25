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
| Display (view titles, lock screen) | Instrument Serif (bundled woff2) | Editorial, unexpected in dev tools |
| UI | Segoe UI Variable (system) | Native on Windows 11, zero weight |
| Names, values, paths | Cascadia Mono → Consolas | Functional mono only |

## Tokens
All colors live in `app/src/tokens.css`. `styles.css` has no color literals.
Main pairs, measured against `--bg` #0e0c0a:
- `--fg` #ede5d8: 15.9:1
- `--mut` #a0968a: 7.0:1
- `--acc` #d9b46e: 10.0:1
- `--acc-fg` #1a1309 on `--acc`: 9.6:1

## Motion
- The reveal scramble.
- The drawer slides in from the right (180 ms ease-out).
- Rows fade in once on view change (staggered 12 ms, capped).
- With `prefers-reduced-motion`, all of it becomes instant.

## Icons
Lucide paths, inlined as SVG (`icons.js`). This is the only icon set.
