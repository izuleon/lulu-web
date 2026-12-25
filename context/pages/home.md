Last verified: 2026-12-25

# Home page

The public landing page. It's one long page: hero, the dynamic sections in
admin order, then contact.

| | |
|---|---|
| URL | `/`. Admins can also use `/?preview_theme=<id>` (see [themes.md](../themes.md)) |
| Handler | `home` → `render_home` in `src/routes/pages.rs` |
| Template | `templates/pages/home.html.tera` extends `layouts/base.html.tera` |
| Partials | `partials/nav`, `partials/hero`, `sections/<type>` (one per section, rendered separately; theme override first), `partials/contact`, `partials/footer`, `partials/work-modal` |
| CSS | theme `tokens.css`, `shared/css/base.css`, `shared/components/pill-slider.css`, `pages/home/home.css`, `sections/<type>/style.css` **only for the types present**, theme `overrides.css` |
| JS | `pages/home/home.js` → `sections/works/filter.js`, `sections/works/modal.js` (→ `carousel.js`) |

## Layout

```
┌ nav: brand name/sub · one link per section (nav_label or title) · Contact ┐
│ hero: eyebrow, title (2 lines), tagline, description, 2 CTAs │ portrait 4:5 │
│ section 1 … section N   (about / works / services / text partials)        │
│ contact: label, title, lead, CTA, location · phone · email · Instagram     │
└ footer: footer text                                                           ┘
  + hidden #workModal (filled by JS)
```

When `hero.image` is empty, the hero text spans the full width
(`col-lg-12`); otherwise the split is `col-lg-7` / `col-lg-5`.

## Data it reads

Everything comes from `content::load_or_placeholder`. On an empty DB it
serves built-in placeholder content and **never writes it** to the DB.

- `brand` (`name`, `sub`), `hero.*`, `sections[]` (see each
  `static/sections/<type>/README.md`), `contact.*`, `footer`.
- The `images` map (`ImageIndex::views_for`): `srcset`, dimensions and `og` per
  image URL. The hero image renders with `priority=true` (eager,
  `fetchpriority="high"`); every other image is lazy.
- Meta: `<title>` = "brand.name — hero.tagline", description =
  `hero.description`, `og:image` = the hero image's `og` variant,
  canonical `/`.
- Each works section embeds `<script type="application/json"
  id="works-data-N">` with the modal data (title, tag, client, year, texts,
  `ImageView`s). `<`, `>` and `&` are escaped so the blob can't close the tag.

## Behaviour

- **The HTML is complete without JS.** Cards are links to `/work/<slug>`.
- **Filters** (`filter.js`): category pills with the sliding indicator. A
  click toggles `.d-none` on `.work-col` by `data-category`; `all` shows
  everything. Pills set `aria-pressed`.
- **Modal** (`modal.js`): a click on a card (not with Ctrl/Cmd/Shift or the
  middle button) opens `#workModal`, fills it from the JSON blob and pushes
  `/work/<slug>`. Closing it calls `history.back()`, and browser Back closes
  it. 2+ images → carousel (`carousel.js`: no autoplay, arrow keys, "n /
  total" counter); 1 image → single picture. "Open full page" links to
  `/work/<slug>`. "Inquire" closes the modal and then scrolls to `#contact`.
- `/admin/history/<id>/preview` renders this same template with an old
  revision, a banner and `noindex` (see [admin.md](./admin.md)).

## Page weight

Desktop at 1280 px wide, cold cache, measured with
`node e2e/weigh.mjs http://127.0.0.1:8000/`. The script also prints a
390 px mobile run.

| | Transferred | Requests |
|---|---|---|
| Before the rebuild (JS-rendered, original PNG/JPEG files) | **6.49 MB** | 17 |
| After (server-rendered, WebP variants, lazy loading) | **0.35 MB** | 29 |

The request count went up (ES modules, per-section CSS), but each request is
small. Images are covered in [images.md](../images.md). No Lighthouse score
has been recorded yet.

## Tests

- `tests/http.rs`: `public_pages_render` (200, HTML, brand, `lang`, card links
  to `/work/<slug>`, `og:title`, sitemap, robots),
  `empty_db_serves_placeholder_without_writing`, `security_headers_are_set`,
  `html_in_content_is_escaped`, and `theme_switch_changes_public_tokens`.
- `e2e/tests/home.spec.mjs`: renders server-side (nav, hero, contact, cards,
  every `<img>` has `alt`, the skip link is the first Tab stop), pills filter
  the grid, and a card opens the modal with a shareable URL that Escape
  closes. `console.spec.mjs` checks for no console errors or missing assets
  on `/`. `admin.spec.mjs` checks that an edit shows up on `/`.

## Gotchas

- Never re-create the pill slider element (see
  [ui-and-design.md](../ui-and-design.md#pill-slider-staticsharedcomponentspill-sliderjs)).
- Section CSS is linked only for types that are present. If you style a
  section from `home.css`, it applies to every page that loads `home.css`
  (the styleguide does too).
