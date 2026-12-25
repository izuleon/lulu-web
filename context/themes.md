Last verified: 2026-12-25

# Themes

You change the whole look by **picking a different theme folder**, without
touching templates or JS. A theme is a folder in `static/themes/<id>/`. Two
themes ship with the repo: `dark-studio` (the default and original look) and
`light-gallery` (which proves that swapping works).

How it fits together:

```
static/themes/<id>/tokens.css   CSS custom properties (the ONLY place visual values live)
        ↓
static/shared/css/base.css      maps tokens onto Bootstrap's --bs-* variables, once
        ↓
base.css, page CSS, section CSS, Bootstrap components   use var(--…) only
        ↓
static/themes/<id>/overrides.css   optional tweaks, loaded last
```

Loader: `src/services/themes.rs`. Layout injection:
`templates/layouts/base.html.tera` (and the admin shell).

## Theme folder

| File | Required | Purpose |
|---|---|---|
| `theme.toml` | yes | Manifest (below) |
| `tokens.css` | yes | Defines every required token in `:root` |
| `overrides.css` | no | Component tweaks tokens can't express. Loaded after page CSS |
| preview image | no (both shipped themes have one) | Shown in the admin theme picker. Named in `theme.toml` |

### `theme.toml`

```toml
name = "Dark Studio"                 # required, display name
description = "Near-black canvas…"   # optional
author = "Hoopoe Pictures"           # optional
color_scheme = "dark"                # required: "dark" | "light" → <html data-bs-theme>
preview = "preview.svg"              # optional, file inside the theme folder
fonts = [                            # optional, stylesheet URLs, one <link> each
  "https://fonts.googleapis.com/css2?family=Inter:wght@300;400;500;600;700&display=swap",
]
```

The folder name is the theme **id**, which is what `site_settings.active_theme`
stores. Font URLs must be allowed by the CSP in `src/fairings.rs`. Google
Fonts and jsDelivr already are.

## Token contract

`REQUIRED_TOKENS` in `src/services/themes.rs` lists the tokens every
`tokens.css` must define. The loader checks for the text `--name:`. The values
in the table are from `static/themes/dark-studio/tokens.css`.

| Group | Tokens |
|---|---|
| Surfaces | `--color-bg`, `--color-surface` (cards), `--color-surface-alt` (nested cards), `--color-surface-raised` (modals), `--color-input`, `--color-media-bg` (letterbox behind images), `--color-header-bg` |
| Lines | `--color-border`, `--color-border-strong` (hovered cards), `--color-border-focus` |
| Text | `--color-text`, `--color-text-soft` (hero description, modal body), `--color-text-muted` |
| Accent and states | `--color-accent` (primary buttons, pill slider), `--color-accent-contrast` (text on accent), `--color-danger`, `--color-success` |
| Overlays | `--color-overlay`, `--color-overlay-border` (carousel controls, slide counter), `--color-indicator`, `--color-indicator-active`, `--color-banner-bg`, `--color-banner-text` (preview banner) |
| Admin wireframes | `--color-wireframe-bg`, `--color-wireframe`, `--color-wireframe-border`, `--color-wireframe-text` |
| Type | `--font-body`, `--font-display`, `--weight-display`, `--tracking-display` |
| Shape | `--radius-card`, `--radius-panel`, `--radius-modal`, `--radius-media`, `--radius-pill` |
| Spacing | `--space-section`, `--space-hero-top` |
| Motion | `--transition-fast`, `--ease-slide`, `--duration-slide` |

Name tokens by **role**, not appearance (`--color-accent`, not `--white`). A
theme may define extra tokens for its own `overrides.css`. If shared CSS needs
a new token, add it to `REQUIRED_TOKENS` **and** to every shipped theme. The
loader rejects a theme that lacks it.

The Bootstrap mapping (`--bs-body-bg`, `--bs-body-color`,
`--bs-body-font-family`, `--bs-border-color`, `--bs-modal-bg`, …) is at the top
of `static/shared/css/base.css`. Change it only there.

## Loading and validation

At startup, `ThemeState::load` scans `static/themes/*/`. A folder that lacks
`theme.toml` or `tokens.css`, has an invalid manifest, or misses required
tokens is **logged at `error` and skipped**, and the site keeps running. At
liftoff, the stored `site_settings.active_theme` is applied. If that theme is
missing, the site falls back to `dark-studio` and logs an error. If no theme
loads at all, a built-in fallback still points at `dark-studio`'s
`tokens.css`.

Themes are scanned once, so **restart the app** after adding or renaming a
theme folder. CSS edits inside an existing theme show up after a hard
refresh, because `/static/*` is sent with `max-age=3600`.

## Template overrides (layout changes per theme)

If `templates/themes/<id>/sections/<type>.html.tera` exists, it replaces
`templates/sections/<type>.html.tera` while that theme is active
(`render_section` in `src/routes/pages.rs`). Copy the default partial as the
starting point and keep the same context variables: `sec`, `sec_idx`,
`images`, `works_json`, `theme`. A partial that uses `responsive_image` must
import `macros/image.html.tera` itself, because sections are rendered on their
own. Only section partials can be overridden. Pages, partials and the layout
can't. See `templates/themes/README.md`.

## Switching and previewing

- **Admin, Theme tab** (`static/pages/admin/themes.js`): lists the themes
  with their preview images. **Apply** calls `PUT /api/admin/theme
  {"theme":"<id>"}`, which stores the theme in `site_settings.active_theme`
  and live-swaps the admin's own stylesheets. Unknown ids return
  `400 VALIDATION_FAILED`.
- **Preview without applying:** `/?preview_theme=<id>`. It needs an admin
  session; without one it redirects to `/admin`, and an unknown id returns
  404. The page shows a "Previewing theme … not applied" banner and is
  `noindex`.
- **Styleguide:** `/admin/styleguide?theme=<id>` renders every component with
  sample data in any theme, and has a theme dropdown. See
  [pages/styleguide.md](./pages/styleguide.md).

## Creating a new theme

1. Copy a folder: `static/themes/light-gallery` to `static/themes/<new-id>`.
   Use lowercase letters and dashes for the id.
2. Edit `theme.toml`: `name`, `description`, `author`, `color_scheme`, and
   `fonts` (any Google Fonts stylesheet URL).
3. Edit `tokens.css`. Change values only, and keep every token name. Set
   `--font-body` / `--font-display` to the families your `fonts` URL loads.
4. Optionally put tweaks in `overrides.css`, and replace `preview.svg` (or
   point `preview` at a PNG).
5. Restart (`just dev`), open `/admin/styleguide?theme=<new-id>`, and check
   every block, including the modal, carousel and pill slider. Check light
   overlays: on light themes, Bootstrap's white carousel arrows need
   `filter: invert(1)` (see `light-gallery/overrides.css`). Also check text
   contrast.
6. Open `/?preview_theme=<new-id>` to see the real content, and `/admin` after
   applying the theme.
7. Run `just lint` (rustfmt, clippy and the CSS lint) and `cargo test`.
   `tests/registry.rs::shipped_themes_are_valid_and_complete` fails if any
   folder under `static/themes/` doesn't load. Run `just e2e`.

## CSS lint

`just lint-css` runs `cargo test --test css_lint` (`tests/css_lint.rs`). It is
part of `just lint`, and of CI through `cargo test`. For every `.css` file
under `static/` **except `static/themes/`**, after stripping comments, it
fails on:

- `rgb()`, `rgba()`, `hsl()` or `hsla()` in a value;
- a hex colour (`#fff`, `#ffff`, `#ffffff`, `#ffffffff`);
- `font-family` (or `--bs-body-font-family`) without `var(--font-…)` or `inherit`;
- the named colours `white` / `black` in `color`, `background` or `border`
  properties.

The failure message lists `file:line: problem: line`. Fix it by using an
existing token, or by adding a new one (see "Token contract" above).
`overrides.css` sits inside `static/themes/` and isn't linted, but prefer
tokens there too.
