# wallenv design system

## Brief
wallenv is a personal desktop tool used for a few seconds at a time: find a key, add a key,
link a folder. It should feel quiet,
solid and trustworthy, like the native tools it sits next to.

## The one thing that shouts
**The masked value.** Each secret is shown as a row of small dots, one per two characters
(up to 26), so you can tell keys apart by their length. When you reveal a value, the dots decode
into the characters with a short scramble (~350 ms). The animation stands for what happens
behind it: the value is decrypted.

## Style
- A professional desktop tool, in the family of Linear, Raycast and Windows 11 apps: one sans
  family, a fixed and compact type scale, neutral near-black surfaces.
- The gold accent marks only the primary action, the current selection and focus. Values,
  references and dots stay neutral. Status colors (danger/ok) appear only for status.
- No display serif, no italics for effect, no gradients, no glow. Drop shadows appear only on
  the drawer, dialogs and toasts. The radius is small (6/10 px).
- Lines instead of cards: the variable list is a ruled ledger with no boxes.

## Type
| Role | Family | Size |
|---|---|---|
| Everything (UI, headings) | Geist, variable (bundled woff2) | View title 24/600, drawer 18/600, section 14/600, body 14/400, meta 12-13 |
| Names, values, paths | Geist Mono, variable (bundled woff2) | 13/500 |

The scale is fixed rem-like pixels (no fluid type) and the tracking is -0.02em on titles.

## Tokens
All colors and fonts live in `app/src/tokens.css`. `styles.css` has no color literals.
Main pairs, measured on `--bg` #0e0e10 (and on the lightest surface, `--surface-3`):
- `--fg` #ececef: 16.4:1 (13.4)
- `--mut` #9b9ba4: 7.0:1 (5.8)
- `--faint` #85858e: 5.3:1 (4.3). Only for kbd hints and counts.
- `--dots` #6e6e78: 3.8:1. A graphic, not text (the 3:1 rule applies).
- `--acc` #d8b36a: 9.7:1
- `--acc-fg` #17130a on `--acc`: 9.3:1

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
