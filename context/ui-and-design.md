Last verified: 2026-12-25

# UI and design conventions

Related docs: [themes.md](./themes.md) covers colours, fonts and tokens. The
per-page docs are in [pages/](./pages/): [home](./pages/home.md),
[work detail](./pages/work-detail.md), [admin](./pages/admin.md),
[styleguide](./pages/styleguide.md), [error](./pages/error.md). Each section
type has a `README.md` in `static/sections/<type>/`.

## Ground rules

- **No build step.** Plain CSS and native ES modules
  (`<script type="module">`) are served as-is from `static/`. Node is only
  used for the Playwright tests in `e2e/`.
- **Public pages are rendered on the server** with Tera (`templates/`). JS
  only adds behaviour: filters, the modal, the carousel. Pages work without
  JS. For example, work cards are real links to `/work/<slug>`.
- **The admin is client-side.** `/admin` serves a markup shell, and ES
  modules talk to the JSON API.
- **No inline JS.** There are no `<script>` blocks with code and no
  `onclick="…"`. The CSP (`src/fairings.rs`) only allows scripts from `'self'`
  and `cdn.jsdelivr.net`, so inline JS wouldn't run anyway. The only inline
  `<script>` is `type="application/json"` data (the works blobs).
- **No `window` globals.** Modules import what they need. Buttons carry
  `data-action="…"` and a single **delegated** `click` listener per page maps
  actions to functions (`actions` in `static/pages/admin/editor.js`). Form
  inputs carry `data-path="sections.1.title"` and a single delegated `input`
  listener writes values back.
- **Bootstrap 5.3.3** CSS and JS bundle come from jsDelivr with **SRI**
  `integrity` hashes and `crossorigin="anonymous"`. See
  `templates/layouts/base.html.tera` and `templates/pages/admin.html.tera`.
  If you bump the version, update both hashes in both templates.
- **Colours, fonts, radii, spacing and motion come only from theme tokens**
  (`var(--…)`). `just lint-css` fails on raw colours and font names outside
  `static/themes/` (see [themes.md](./themes.md#css-lint)).

## Where things live

```
templates/
  layouts/base.html.tera    <head>, meta/OG tags, fonts, Bootstrap, theme CSS, blocks
  pages/<page>.html.tera    one per page (home, work-detail, admin, styleguide, error)
  partials/                 nav, hero, contact, footer, work-modal
  sections/<type>.html.tera one partial per section type
  macros/image.html.tera    responsive_image()
  themes/<id>/sections/     optional per-theme partial overrides
static/
  themes/<id>/              tokens.css, overrides.css, theme.toml, preview.svg
  shared/css/base.css       resets, typography, buttons, cards; tokens → Bootstrap vars
  shared/js/api.js          apiFetch() + ApiError, the only way to call the API
  shared/js/dom.js          el(), escapeHtml(), escapeAttr(), html`` / raw() templating
  shared/js/toast.js        showToast(), showError() (shows the "Error ref")
  shared/components/        pill-slider.js + .css
  shared/img/               favicon, app icons, styleguide sample images
  pages/<page>/             entry JS + page CSS (home, work-detail, admin, styleguide, error)
  sections/<type>/          editor.js, wireframe.js, style.css, README.md (+ public JS)
  sections/registry.js      the JS side of the section registry
```

**Which CSS file does a style belong in?**

| Style | File |
|---|---|
| A colour, font, radius, spacing or speed value | `static/themes/<id>/tokens.css` (as a token) |
| A theme-specific tweak that tokens can't express | `static/themes/<id>/overrides.css` |
| Used on several pages (buttons, cards, nav, footer, typography) | `static/shared/css/base.css` |
| Pill slider | `static/shared/components/pill-slider.css` |
| Only one section type | `static/sections/<type>/style.css` |
| Only one page | `static/pages/<page>/<page>.css` |

Pages load only what they use. The home page links `style.css` only for the
section types present in the content (`section_types` in the template
context).

## Shared components

### Pill slider (`static/shared/components/pill-slider.js`)

`createPillSlider(group)` puts an absolutely positioned `.pill-group-slider`
behind the active `.pill-group-item` and animates its `transform`, `width`
and `height` (tokens `--duration-slide`, `--ease-slide`). The admin tabs
(`#adminTabs`) and the portfolio category filters (`[data-pill-group]` in
`templates/sections/works.html.tera`) both use it. It recalculates on resize
and after web fonts load.

> **Gotcha:** never destroy and recreate the slider element when
> re-rendering (for example, with `container.innerHTML = …`). The slider must
> stay mounted as a sibling of the items, so it slides from its current
> position instead of jumping back to `(0, 0)`. In the admin, `#adminTabs`
> holds the `.pill-group-slider` **and** `#adminTabButtons`. `renderTabs()`
> only replaces the contents of `#adminTabButtons`, then calls `refresh()`.

### API envelope (`static/shared/js/api.js`)

Every API response is either

```json
{ "ok": true, "message": "Content saved", "data": { … } }
```

or

```json
{ "ok": false, "error": { "code": "VALIDATION_FAILED", "message": "…",
  "fields": [{ "field": "sections.1.works.0.slug", "message": "…" }], "request_id": "…" } }
```

`apiFetch()` returns the success envelope. For everything else it throws an
`ApiError` (`code`, `message`, `fields`, `requestId`, `status`), including
network failures (`NETWORK_ERROR`) and non-JSON responses (`BAD_RESPONSE`).
`UNAUTHORIZED` / `SESSION_EXPIRED` call the handler registered with
`setAuthLostHandler`. The admin shows the login form and **keeps unsaved
edits**. `field` paths match the editor's `data-path` attributes, so the
editor can jump to the failing input. The error codes are defined in
`src/error.rs`.

### DOM helpers (`static/shared/js/dom.js`)

The only copy of these helpers lives in `dom.js`. Values interpolated with
`` html`…${value}…` `` are HTML-escaped. Use `raw()` / `rawJoin()` only for
markup that has already been built safely.

## Admin editor architecture (`static/pages/admin/`)

| File | Responsibility |
|---|---|
| `admin.js` | Entry point: wires auth, loading, the editor, the password modal, dirty badge, `beforeunload` guard, Ctrl/Cmd+S |
| `auth.js` | Login form, logout, `checkAuth()` via `/api/admin/me` |
| `state.js` | The single `state` object (`content`, `activeTab`, `dirty`, `images`, `fieldErrors`), `getPath`/`setPath` for dotted paths, dirty listeners |
| `fields.js` | HTML builders for inputs, textareas, selects, image fields with thumbnail and size, image lists, wireframe box. Every input gets `data-path` |
| `editor.js` | Tabs (pill slider), per-tab forms, add/move/remove section, item add/remove, uploads, save (`PUT /api/admin/content?note=`), field-error display, localStorage copy after a failed save |
| `history.js` | History tab: list revisions, preview (`/admin/history/<id>/preview`), restore |
| `themes.js` | Theme tab: list themes with previews, apply (`PUT /api/admin/theme`), live-swap the admin's own theme CSS, preview links |
| `uploads.js` | `uploadFile()` (`POST /api/admin/upload`) and `loadImageInfo()` (`GET /api/admin/images`) |
| `password-modal.js` | Change-password modal |
| `static-sections/hero.js`, `contact.js` | Editors for the fixed top (brand + hero) and bottom (contact + footer) parts |

Section-type editors aren't here. They're in `static/sections/<type>/editor.js`
(`defaults()`, `renderEditor()`, optional `items` factories) and
`wireframe.js`, looked up through `static/sections/registry.js`. The registry
also drives the "Add section" modal (labels and descriptions) and tab
labels.

Data flow: edits change `state.content` in memory and mark it dirty. Nothing
is persisted until **Save Changes**, which sends the whole document. The
response contains the stored content, including generated slugs, and replaces
`state.content`. Each save creates a revision (History tab). Uploads are
written to disk immediately, but content only refers to them after Save.

## Accessibility conventions

- Skip link ("Skip to content", targets `#main`) on every public page.
  `<html lang>` comes from the locale.
- Alt text comes from content: work title, brand and tagline for the hero,
  "title — n" for carousel slides.
- Modal and carousel use Bootstrap's focus handling. Escape closes the modal,
  arrow keys move the carousel (`keyboard: true`), and there's no autoplay.
  Controls have translated `aria-label`s (`a11y.*` keys in `locales/en.toml`),
  and a slide counter shows "n / total".
- Filter pills are buttons with `aria-pressed`. Admin tabs use `role="tablist"`
  and `aria-selected`. The editor area is `aria-live="polite"`. Toasts use
  `role="status"`, or `role="alert"` for errors.
- `:focus-visible` outlines on buttons, links and work cards (`base.css`).
- Text and background token pairs are chosen for contrast. Check new themes in
  `/admin/styleguide`.
- Every interactive element must be a real `<button>` or `<a>`, never a
  clickable `<div>`.
