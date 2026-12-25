Last verified: 2026-12-25

# Admin (`/admin`)

The CMS: one admin user edits all content, uploads images, sees and restores
history, and picks the theme. Unlike the public pages, this is a
**client-side app**. The server sends a markup shell, and ES modules do the
rest through the JSON API.

| | |
|---|---|
| URL | `/admin` (always 200; the JS decides whether to show login or the dashboard). Also `/admin/history/<id>/preview` (admin session) |
| Handler | `admin_page` in `src/routes/pages.rs`. The API is in `src/routes/admin.rs` and `src/routes/upload.rs` |
| Template | `templates/pages/admin.html.tera`: standalone (doesn't extend the base layout), `noindex, nofollow`, no inline JS |
| CSS | theme tokens, `shared/css/base.css`, `shared/components/pill-slider.css`, `pages/admin/admin.css`, theme overrides |
| JS | `pages/admin/admin.js` (entry) plus the modules below, and `static/sections/registry.js` with each section's `editor.js` / `wireframe.js` |

## Layout

```
Login view:  username (default "admin") · password · Sign In · error line
Dashboard:
  top bar: HOOPOE PICTURES CMS · View Site ↗ · Styleguide ↗ ·
           "Unsaved changes" · change note · Save Changes · Password · Logout
  tabs (pill slider): Brand & Hero · <one per section> · Contact & Footer · History · Theme
           "n / 10 sections" · + Add Section
  editor area: wireframe preview → fields for the active tab
Modals: Add section (from the registry) · Change password · toast
```

## Data and API

| Action | Call |
|---|---|
| Session check | `GET /api/admin/me` → `{ authenticated, username }` |
| Log in / out | `POST /api/admin/login`, `POST /api/admin/logout` |
| Load content | `GET /api/content` |
| Save | `PUT /api/admin/content?note=…` with the whole `SiteContent`. Returns the stored content (generated slugs) and the revision id |
| Upload | `POST /api/admin/upload` (multipart `file`) → `{ url, image }` |
| Image info | `GET /api/admin/images` → `url → ImageView` (480 px thumbnail, dimensions, size) |
| History | `GET /api/admin/revisions`, `POST /api/admin/revisions/<id>/restore`, preview page `/admin/history/<id>/preview` |
| Themes | `GET /api/admin/themes`, `PUT /api/admin/theme {"theme": id}` |
| Password | `POST /api/admin/change-password` (logs out the other sessions) |

All responses use the envelope described in
[ui-and-design.md](../ui-and-design.md#api-envelope-staticsharedjsapijs).
State-changing calls need the session cookie, a JSON body (or multipart for
uploads) and a same-origin `Origin`.

## JS modules (`static/pages/admin/`)

`admin.js` wires everything up. `auth.js` handles login and logout.
`state.js` holds the single state object. `fields.js` builds the form
fields. `editor.js` handles tabs, forms, add/move/remove, uploads and save.
`history.js`, `themes.js`, `uploads.js` and `password-modal.js` cover the
rest. `static-sections/hero.js` and `contact.js` are the fixed top and bottom
editors. The full table is in
[ui-and-design.md](../ui-and-design.md#admin-editor-architecture-staticpagesadmin).

## Behaviour

- **Edits stay in memory until Save.** Typing writes to `state.content` via
  `data-path` and shows "Unsaved changes". Leaving the page warns you.
  Ctrl/Cmd+S saves. The optional change note is stored with the revision.
- **Validation errors**: a `400 VALIDATION_FAILED` comes with field paths.
  The editor switches to the owning tab, marks the inputs and focuses the
  first one.
- **Session expiry**: on `UNAUTHORIZED` / `SESSION_EXPIRED`, the login view
  appears. After you log in again, unsaved edits are kept.
- **Failed save (network)**: a copy goes to `localStorage`. On the next load
  you're offered a restore.
- **Sections**: max 10. "Add section" options come from the registry. Move
  left and right, or remove.
- **Uploads** are written immediately (see [images.md](../images.md)) and fill
  the field. Content refers to them only after Save.
- **History tab**: lists revisions (who, when, note, counts). **Preview**
  opens the revision rendered with the public templates and a "not the live
  site" banner. **Restore** makes it the live content; that's saved as a new
  revision, so it can be undone. The number of revisions kept is
  `CONTENT_REVISIONS_KEEP` (default 100).
- **Theme tab**: apply a theme (the admin restyles itself immediately), and
  links to `/?preview_theme=<id>` and `/admin/styleguide?theme=<id>`.
- **Login rate limit**: `LOGIN_MAX_ATTEMPTS` failures per IP per
  `LOGIN_WINDOW_MINUTES` returns `429`. Behind nginx this needs `X-Real-IP`
  ([deployment.md](../deployment.md)).
- **Forgot password**: run `hoopoe-cms admin reset-password` over SSH.

## Tests

- `tests/http.rs`: `admin_api_requires_login` (401 JSON for every admin
  endpoint, styleguide and theme preview redirect),
  `login_logout_and_bad_credentials`, `login_is_rate_limited`,
  `save_validates_and_creates_revisions`, `restore_brings_back_old_content`
  (including the history preview page), `cross_origin_and_non_json_writes_are_rejected`,
  `wrong_current_password_keeps_session`, `theme_switch_changes_public_tokens`,
  and `upload_stores_original_and_variants`.
- `e2e/tests/admin.spec.mjs`: wrong password shows an error; edit, save and
  see the change on the public site; validation errors point at the field;
  sections can be added from the registry modal; history lists saves and
  can restore; the theme can be switched and previewed; the styleguide renders
  every section type. `console.spec.mjs` checks `/admin` for console errors
  and missing assets.

## Gotchas

- `#adminTabs` contains the slider and `#adminTabButtons`. Only re-render the
  buttons (pill slider gotcha).
- The save sends **every** field of every section, whatever its type.
  `newSection()` in `registry.js` must list every field.
- The admin shell doesn't use `layouts/base.html.tera`. If you change the
  Bootstrap version or SRI hashes, update both templates.
