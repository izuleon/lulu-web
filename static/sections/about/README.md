# Section type: `about` — "Story & Highlights"

Long-form story paragraphs, optionally followed by numbered process cards
("Research → Planning → Development → Feedback").

| Piece | File |
|---|---|
| Public markup (SSR) | `templates/sections/about.html.tera` |
| Public styles | `style.css` (tokens only, no raw colours) |
| Admin editor | `editor.js` (`defaults()`, `renderEditor()`) |
| Admin wireframe | `wireframe.js` |
| Registry entries | `static/sections/registry.js`, `src/services/sections.rs` |

**Fields:** `id`, `nav_label`, `label`, `title`, `lead`, `paragraphs[]`,
`process_label`, `process_title`, `process[] {num, title, desc}`.
Stored in `sections`, `section_paragraphs`, `process_steps`.

**Behaviour:** none (no JS on the public site).

**Gotchas:** an empty `process[]` hides the whole "Our Process" block, so
the section can be a pure story section.
