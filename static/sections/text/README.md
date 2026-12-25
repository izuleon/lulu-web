# Section type: `text` — "Text Block"

The simplest section: eyebrow label, heading, lead and paragraphs. Good
starting point to copy when adding a new section type
(`context/how-to-add-a-section-type.md`).

| Piece | File |
|---|---|
| Public markup (SSR) | `templates/sections/text.html.tera` |
| Public styles | `style.css` |
| Admin editor | `editor.js` |
| Admin wireframe | `wireframe.js` |
| Registry entries | `static/sections/registry.js`, `src/services/sections.rs` |

**Fields:** `id`, `nav_label`, `label`, `title`, `lead`, `paragraphs[]`.
Stored in `sections`, `section_paragraphs`.

**Behaviour:** none.
