# Section type: `works` — "Filterable Showcase"

Category pills, a grid of portfolio cards, a detail modal with a carousel,
and a shareable full page per item at `/work/<slug>`.

| Piece | File |
|---|---|
| Public markup (SSR) | `templates/sections/works.html.tera`, `templates/partials/work-modal.html.tera`, `templates/pages/work-detail.html.tera` |
| Public styles | `style.css` |
| Public behaviour | `filter.js` (pills), `modal.js` (modal + `pushState`), `carousel.js` |
| Admin editor | `editor.js` (works + categories editor) |
| Admin wireframe | `wireframe.js` |
| Registry entries | `static/sections/registry.js`, `src/services/sections.rs` |

**Fields:** `id`, `nav_label`, `label`, `title`, `lead`,
`work_categories[] {id, label}`, `works[] {slug, title, category, tag,
summary, cover_image, images[], details, approach, deliverables, client,
year}` (see `WorkItem` in `src/models.rs`). Stored in `sections`, `work_categories`,
`works`, `work_images`.

**Behaviour:**
* Cards are real links to `/work/<slug>`; JS intercepts the click and
  opens the modal instead, updating the URL so it can be shared. Without JS
  the link just works.
* The modal reads its data from the `works-data-N` JSON `<script>` block
  rendered by the server (escaped for `<`, `>`, `&`).
* Two or more images → carousel; one → single image.

**Gotchas:**
* `slug` is generated from the title when empty; collisions get `-2`, `-3`.
  Changing a slug breaks old shared links.
* A work whose `category` has no matching `work_categories.id` only shows
  under "All Projects".
* The pill slider must never be re-created on re-render (see
  `static/shared/components/pill-slider.js`).
