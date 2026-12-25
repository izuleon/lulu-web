# Section type: `services` — "Card Grid"

A grid of numbered cards (title + short description).

| Piece | File |
|---|---|
| Public markup (SSR) | `templates/sections/services.html.tera` |
| Public styles | `style.css` |
| Admin editor | `editor.js` |
| Admin wireframe | `wireframe.js` |
| Registry entries | `static/sections/registry.js`, `src/services/sections.rs` |

**Fields:** `id`, `nav_label`, `label`, `title`, `lead`,
`services[] {num, title, desc}`. Stored in `sections`, `services`.

**Behaviour:** none.

**Gotchas:** `num` is free text ("01", "A", …); it is not renumbered when
cards are reordered.
