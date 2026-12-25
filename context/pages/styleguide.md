Last verified: 2026-12-25

# Styleguide (`/admin/styleguide`)

Every component of the public site on one page, rendered with **sample data**
in any theme. It's the visual check for design and theme changes, and it's
where a new section type first shows up.

| | |
|---|---|
| URL | `/admin/styleguide`, or `/admin/styleguide?theme=<id>`. Needs an admin session; without one it redirects (303) to `/admin` |
| Handler | `styleguide` (plus the `styleguide_login` fallback, rank 2) in `src/routes/pages.rs` |
| Template | `templates/pages/styleguide.html.tera` extends `layouts/base.html.tera`, `noindex` |
| Partials | `partials/nav`, `partials/hero`, every `sections/<type>` (theme override first), `partials/contact`, `partials/footer`, `partials/work-modal` |
| CSS | theme tokens, `base.css`, `pill-slider.css`, `pages/home/home.css`, `sections/<type>/style.css` for every type in the fixture, `pages/styleguide/styleguide.css`, theme overrides |
| JS | `pages/styleguide/styleguide.js`: the home page's `initFilters()` and `initWorkModal()`, plus auto-submit for the theme dropdown |

## Layout

```
Styleguide bar: [Theme ▼] (GET form, auto-submits; <noscript> Apply button) · Back to admin
nav
Colour tokens: swatch + name for --color-bg … --color-success
Buttons & type: primary, secondary, danger, link · eyebrow, section label/title/lead
Pill slider demo
Hero
"Section type: <label>" + the rendered section, for each section in the fixture
Contact · footer · (work modal, opened from the sample cards)
```

## Data it reads

- **`seed/styleguide.json`**, compiled into the binary with `include_str!`
  and normalised. This is **not live content**. It holds one or more sections
  of every registered type, including works with a carousel (3 images), with
  a single image, and with no image. Its images are the SVG samples in
  `static/shared/img/`, so they have no `srcset`.
- The theme comes from `?theme=<id>`. An unknown or missing id falls back to
  the active theme. The dropdown lists every loaded theme. **Viewing a
  theme here doesn't apply it.**
- `SECTION_TYPES` (for the labels) and the image index (so uploaded URLs
  would resolve if used).

## Behaviour

- Filters, modal and carousel behave exactly as on the home page. The modal
  pushes `/work/<sample-slug>`. Those URLs don't exist in live content, so
  reloading one gives a 404. That's expected.
- Because the sections loop over the fixture, a new section type appears
  automatically once its fixture entry exists. `tests/registry.rs` requires
  one.

## Tests

- `tests/http.rs`: `admin_api_requires_login` (redirect without a session)
  and `theme_switch_changes_public_tokens` (`?theme=dark-studio` returns 200).
- `src/routes/pages.rs`: `styleguide_fixture_is_valid_and_covers_every_type`.
- `tests/registry.rs`: every type has a `"section_type": "<key>"` entry in
  `seed/styleguide.json`.
- `e2e/tests/admin.spec.mjs`: "styleguide renders every section type".

## Gotchas

- To check a design change, look at every theme: `?theme=dark-studio` and
  `?theme=light-gallery`.
- No Playwright visual snapshots are recorded yet. The check is manual.
