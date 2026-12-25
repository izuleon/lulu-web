Last verified: 2026-12-25

# Work detail page

A shareable page for one portfolio item, so a link to a project (in WhatsApp
or Instagram) shows that project with its own title and preview image. It
shows the same content as the home-page modal.

| | |
|---|---|
| URL | `/work/<slug>`. An unknown slug gives the themed 404 |
| Handler | `work_detail` in `src/routes/pages.rs` |
| Template | `templates/pages/work-detail.html.tera` extends `layouts/base.html.tera` (`og_type` = `article`) |
| Partials | `partials/nav`, `partials/footer` |
| CSS | theme tokens, `shared/css/base.css`, `sections/works/style.css`, `pages/work-detail/work-detail.css`, theme overrides |
| JS | `pages/work-detail/work-detail.js` → `sections/works/carousel.js` (`initCarousel`) |

## Layout

```
nav (links point to /#section)
← Back to <section>          (/#<section.id>)
tag
<h1> title
carousel (2+ images) | single image (1) | nothing (0)
Client · Year
Overview (details, else summary) · Visual approach · Deliverables · [Inquire → /#contact]
← Previous project                         Next project →
footer
```

## Data it reads

- `content.find_work(slug)` gives the section and work. The work's `slug`,
  `tag`, `title`, `client`, `year`, `details`, `summary`, `approach`,
  `deliverables`, `cover_image` and `images` are used.
- `detail_images`: `images[]`, or else `[cover_image]`, or else nothing. Each
  becomes an `ImageView`. The first image is `priority` (eager).
- `section`: `id`, `title`, `label` (for the back link and the pager's
  `aria-label`).
- `prev` / `next`: neighbours **within the same section**, in admin order.
- Meta: title "work.title — brand.name", description `summary`, or `details`
  if the summary is empty. `og:image` is the cover's `og` variant (largest
  ≤ 1600 px), or else the first detail image. Canonical `/work/<slug>`.
- The page is listed in `sitemap.xml`.

## Behaviour

- Everything is server-rendered. JS only starts the Bootstrap carousel
  (no autoplay, arrow keys, the slide counter updates on `slid.bs.carousel`).
- The home-page modal pushes this URL with `history.pushState`. Reloading
  or sharing that URL lands here.

## Tests

- `tests/http.rs`: `public_pages_render` (200 for a known slug, canonical
  link, sitemap entry) and `unknown_pages_404_with_html_and_api_with_json`
  (`/work/does-not-exist` returns a 404 HTML page).
- `src/routes/pages.rs` unit test `detail_images_fallbacks`.
- `e2e/tests/home.spec.mjs`: "work detail page works without JS-driven
  modal" (h1 visible, canonical correct), and the modal test checks the
  pushed `/work/<slug>` URL.

## Gotchas

- The slug is generated from the title on the first save and then stored.
  Changing the title later keeps the URL. Editing the slug field changes
  the URL and breaks links that were already shared.
- Sections without works never link here. A work's `category` doesn't affect
  this page.
