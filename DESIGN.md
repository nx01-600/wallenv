# wallenv design system

## Brief
wallenv is a personal desktop tool used for a few seconds at a time: find a key, add a key, link a folder.
It should feel quiet, solid and trustworthy, and get out of the way.

## The one thing that shouts
**The masked value is a key.** Each secret is drawn as a key silhouette.
- The cuts come from the variable **name**, never from the value, so the drawing says nothing about the secret.
- The length follows the value: one cut per two characters, up to 26.
- A variable without a value has no key. It shows "Add value" instead.
- When you reveal a value, the key gives way to its characters with a short scramble (~350 ms), and the value
  takes the space of the note.

The lock screen shows the same key, large, under the wordmark.

## Style
- Typographic and monochrome: one sans family, bold titles, near-black neutral surfaces.
- Panels are told apart by tone. The only lines are the ones that rule the variable list.
- Words before icons. Icons stay only where a word does not fit: reveal, copy, edit, close, add project, search.
- One line per variable: name, key, note, date. The actions replace the date on hover or keyboard focus.
- Gold has a single meaning: a variable is waiting for its value. It never marks selection, focus or buttons.
- The primary action is ink on paper (dark text on off-white). There is one per screen.
- No pills, no side stripes, no gradients, no glow. Shadows only on the drawer, dialogs and toasts.
- The radius is small (6 px controls, 10 px dialogs).

## Type
| Role | Family | Size |
|---|---|---|
| Everything (UI, headings) | Geist, variable (bundled woff2) | Lock wordmark 64/700, view title 30/700, drawer 20/700, section 14/600, body 14/400, meta 13 |
| Names, values, paths | Geist Mono, variable (bundled woff2) | 13.5/500 names, 13 values, 12.5 paths |

The scale is fixed pixels (no fluid type). Tracking goes from -0.02em to -0.04em on titles.

## Tokens
All colors and fonts live in `app/src/tokens.css`. `styles.css` has no color literals.
Main pairs, measured on `--bg` (and on the lightest surface, `--surface-3`):
- `--fg` #f0f0ee: 16.5:1 (12.9)
- `--fg-2` #c4c4c2: 10.8:1 (8.4)
- `--mut` #9a9a98: 6.7:1 (5.2)
- `--faint` #868684: 5.2:1 (4.0)
- `--key` #6f6f6d: 3.7:1 (2.9) A graphic, not text (the 3:1 rule applies).
- `--wait` #d8b36a: 9.5:1 (7.4)
- `--danger` #ec8a78: 7.6:1 (5.9)
- `--ink` on `--paper`: 16.5:1

## Motion
- The reveal scramble: the one authored moment.
- The drawer slides in from the right (220 ms, exponential ease-out). Buttons press down 1 px.
- Views appear instantly: this is a tool, so there are no entrance sequences.
- Rows changed from outside (CLI, Claude) light up for 2.4 s.
- With `prefers-reduced-motion`, all of it becomes instant.

## Icons
Phosphor, regular weight, inlined by `app/scripts/build-icons.cjs` into `icons.js`. This is the only icon set.

The app icon is the wallet in silver on near-black. Edit `app/assets/icon.svg`, then run `npx tauri icon assets/icon.svg` in `app/`.

## States
- Form errors appear inline, at the top of the drawer, with `role=alert`.
- Transient results go to toasts.
- A project with a variable waiting for its value shows a gold dot in the sidebar.
