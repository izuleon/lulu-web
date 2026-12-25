Last verified: 2026-12-25

# Architecture

## Repository layout

```
Cargo.toml              crate `hoopoe-cms` (lib + bin) and workspace with xtask/
rust-toolchain.toml     pinned Rust version (same on laptop, CI and VPS)
justfile                every dev/ops command (thin wrappers)
.env.example            every env var with its default -> copy to .env
docker-compose.yml      local Postgres 16 (+ docker/postgres-init creates hoopoe_test)
diesel.toml             Diesel CLI config (schema.rs location, migrations dir)
migrations/             SQL migrations (embedded into the binary)
seed/                   site_content.json (real content), styleguide.json (fixture)
locales/en.toml         UI strings for templates (t("key"))
templates/              Tera: layouts/ pages/ sections/ partials/ macros/ themes/
static/                 shared/ pages/<page>/ sections/<type>/ themes/<theme>/
uploads/                user images (not in git; covered by backups)
logs/                   saved error log (not in git)
src/
  main.rs               thin binary: parse CLI -> cli::run
  lib.rs                build_rocket(), crate docs, lint settings
  cli.rs                serve | migrate | seed | export-json | export-sqlite | images | admin | db
  config.rs             AppConfig from env (+ .env in dev), Secret
  error.rs              typed errors per area, AppError, ErrorCode, JSON error envelope
  response.rs           ApiResponse<T> success envelope, ApiResult<T>
  logging.rs            tracing setup (console + ERROR-only file)
  request_id.rs         per-request id + X-Request-Id header
  fairings.rs           security + cache headers
  templates.rs          Tera loader (auto-reload in dev), escape fn, t()
  models.rs             API/view models (SiteContent tree)
  auth/                 AdminSession / SameOrigin / JsonBody guards, argon2, tokens, rate limit
  db/                   pool (Db), migrations, schema.rs (generated), models/ (rows), repo/ (traits + Diesel impls)
  routes/               public.rs, admin.rs, upload.rs, pages.rs, catchers.rs
  services/             content, revisions, auth, seed, uploads, images, themes, sections, i18n
tests/                  integration tests (common/, http.rs, repo.rs, registry.rs, css_lint.rs)
e2e/                    Playwright browser tests (Node only needed here)
xtask/                  cargo xtask backup | restore | deploy | rollback | errors | errors-remote | icons
context/                these docs
```

## Lib / bin split

- `src/lib.rs` holds everything and exports `build_rocket(cfg) -> anyhow::Result<Rocket<Build>>`. Integration tests (`tests/`) and `cargo doc` depend on this.
- `src/main.rs` only parses the CLI and calls `hoopoe_cms::cli::run`. On error it logs the error (`tracing::error!`, so it is saved), prints `error: <context chain>`, and exits with code 1.
- `build_rocket` does **not** run migrations or create the admin. `cli::serve` does that first, then calls `build_rocket` and launches.

## Request flow

```text
request
  -> fairings: RequestIdFairing (assign id), Db pool
  -> guards:   AdminSession (session cookie -> DB, + same-origin check on unsafe methods)
               SameOrigin (login), JsonBody<T> (Content-Type + parse -> 415/400)
  -> handler   src/routes/*      parse input, pick a service, wrap the result
  -> service   src/services/*    normalise, validate, business rules, orchestration
  -> repo      src/db/repo/*     Diesel queries, transactions (trait impls on PgConnection)
  -> Postgres
response
  <- AppError -> JSON error (/api/*) or the catcher's HTML page (pages)
  <- fairings: X-Request-Id, security + cache headers
```

DB work runs on Rocket's blocking pool with `db.run(move |c| service::fn(c, …)).await`. Services take `&mut R` where `R: ContentRepo + …`, so you can unit test them with an in-memory fake (see the tests in `src/services/content.rs`).

### Layer rules

| Layer | Does | Never |
|---|---|---|
| Handler (`routes/`) | Extract guards/state/body, call **one** service, return `ApiResult<T>` or HTML, `tracing::info!` the action | SQL, validation rules, `unwrap` |
| Service (`services/`) | Normalise + validate (collect **all** field errors), rules (e.g. max 10 sections), call repos, return `AppError` | HTTP types (`Request`, `Status`), Diesel query DSL |
| Repo (`db/repo/`) | Diesel queries, transactions, row to model conversion, return `DbError` | Business rules, logging errors (the boundary logs once) |

### Shared types

| Type | File | Role |
|---|---|---|
| `AppError` | `src/error.rs` | Every handler's error. `From` impls for `ValidationError`, `ContentError`, `AuthError`, `DbError`, Diesel, `UploadError`, `anyhow`, io, serde_json, `JoinError`, so `?` works everywhere. See [errors.md](errors.md). |
| `ApiResponse<T>` / `ApiResult<T>` | `src/response.rs` | `{ ok: true, message?, data? }` |
| `AdminSession` | `src/auth/guard.rs` | `user_id`, `username`, `token_hash`. Taking it as a parameter = "admin only". |
| `JsonBody<T>` | `src/auth/guard.rs` | Use instead of `Json<T>` for bodies. It maps errors into the JSON contract. |
| Repo traits | `src/db/repo/mod.rs` | `ContentRepo`, `RevisionRepo`, `SettingsRepo`, `UserRepo`, `SessionRepo`, `UploadRepo` |

A typical handler (`src/routes/admin.rs` `update_content`):

```rust
#[put("/api/admin/content?<note>", data = "<body>")]
pub async fn update_content(admin: AdminSession, body: JsonBody<SiteContent>,
                            note: Option<String>, cfg: &State<AppConfig>, db: Db)
    -> ApiResult<SaveResult> {
    let meta = RevisionMeta { saved_by: admin.username.clone(), /* … */ };
    let (saved, revision_id) = db.run(move |c| content::save(c, body.into_inner(), &meta)).await?;
    Ok(ApiResponse::ok(SaveResult { revision_id, content: saved }).with_message("Content saved").json())
}
```

## Managed state and fairings (`build_rocket`)

| Managed state | Purpose |
|---|---|
| `AppConfig` | All settings (`src/config.rs`) |
| `Db` | Postgres pool `hoopoe`, size `DB_POOL_SIZE`, 5 s timeout |
| `Templates` | Tera engine. Reloads on every render when not production. |
| `ThemeState` | Valid themes scanned from `static/themes/*/theme.toml` + the active theme |
| `LoginRateLimiter` | In-memory: `LOGIN_MAX_ATTEMPTS` failures per IP per `LOGIN_WINDOW_MINUTES` |
| `UploadSettings` | Uploads dir, max bytes, max pixels |
| `Locale` | `locales/en.toml` strings |

| Fairing | What it does |
|---|---|
| `Db::fairing()` | Creates the pool |
| `RequestIdFairing` | 12-hex-char id per request, sent as the `X-Request-Id` header ([logging.md](logging.md)) |
| `SecurityHeaders` | CSP (self + jsDelivr + Google Fonts), `nosniff`, `Referrer-Policy`, `X-Frame-Options: DENY`, HSTS if `HSTS=true`. Cache: `/uploads/*` immutable 1 year, `/static/*` 1 h, `/api/*` and `/admin*` `no-store`. |
| `AdHoc` "Load active theme" (liftoff) | Reads `site_settings.active_theme` into `ThemeState` |
| `AdHoc` "Expired-session cleanup" (liftoff) | Hourly task that deletes expired sessions (uses its own connection) |

Rocket config set in code: `log_level = critical` (tracing handles output), `ip_header = X-Real-IP` (nginx must send it), limits `file` = `UPLOAD_MAX_MB`, `data-form` = that + 1 MiB, `json` = 2 MiB.

## Routes

Mounted at `/` from `routes::all()`, plus `/static` (FileServer `STATIC_DIR`) and `/uploads` (FileServer `UPLOADS_DIR`). One `default` catcher handles every error status.

| Method | Path | Guard | Handler | Purpose |
|---|---|---|---|---|
| GET | `/` (`?preview_theme=<id>`) | `Option<AdminSession>` | `pages::home` | Home page. `preview_theme` needs an admin and otherwise redirects to `/admin`. |
| GET | `/work/<slug>` | none | `pages::work_detail` | Project page with OG tags and prev/next. Unknown slug: themed 404. |
| GET | `/admin` | none | `pages::admin_page` | Admin shell (login happens in JS) |
| GET | `/admin/styleguide?<theme>` | `AdminSession` | `pages::styleguide` | Every component with fixture data (`seed/styleguide.json`) |
| GET | `/admin/styleguide` (rank 2) | none | `pages::styleguide_login` | Redirects to `/admin` when not logged in |
| GET | `/admin/history/<id>/preview` | `AdminSession` | `pages::history_preview` | A revision rendered with the public templates |
| GET | `/sitemap.xml` | none | `pages::sitemap` | Home + every `/work/<slug>` |
| GET | `/robots.txt` | none | `pages::robots` | Disallows `/admin`, `/api/` |
| GET | `/healthz` | `Option<Db>` | `public::healthz` | 200 `{db:"ok",version}` or 503 (logged as error) |
| GET | `/api/content` | none | `public::get_content` | Live `SiteContent` (placeholder if DB empty) |
| POST | `/api/admin/login` | `SameOrigin`, `JsonBody` | `admin::login` | Rate-limited. Sets the `hoopoe_session` cookie. |
| POST | `/api/admin/logout` | `Option<AdminSession>` | `admin::logout` | Deletes the session, clears the cookie, always 200 |
| GET | `/api/admin/me` | `Option<AdminSession>` | `admin::me` | `{authenticated, username?}` |
| PUT | `/api/admin/content?<note>` | `AdminSession`, `JsonBody` | `admin::update_content` | Replaces the whole document and writes a revision |
| POST | `/api/admin/change-password` | `AdminSession`, `JsonBody` | `admin::change_password` | Logs out other sessions |
| GET | `/api/admin/revisions` | `AdminSession` | `admin::list_revisions` | History list, newest first |
| POST | `/api/admin/revisions/<id>/restore` | `AdminSession`, `JsonBody` (`{}`) | `admin::restore_revision` | Restore (creates a new revision) |
| GET | `/api/admin/themes` | `AdminSession` | `admin::list_themes` | Valid themes + active |
| PUT | `/api/admin/theme` | `AdminSession`, `JsonBody` | `admin::set_theme` | Apply a theme |
| GET | `/api/admin/images` | `AdminSession` | `admin::list_images` | Thumbnail/size/dimensions per known image |
| POST | `/api/admin/upload` | `AdminSession`, multipart `file` | `upload::upload_image` | Store the original and its WebP variants |

`AdminSession` also runs the same-origin check on every non-GET/HEAD/OPTIONS request.

## Security model (short)

- **Passwords**: argon2id PHC strings in `admin_users.password_hash`, minimum 8 characters (`src/auth/password.rs`).
- **Sessions**: random token in the `hoopoe_session` cookie. The DB only stores its SHA-256 (`sessions.token_hash`). `HttpOnly`, `SameSite=Lax`, `Secure` when `COOKIE_SECURE` (default on in production). 7-day sliding expiry (`SESSION_TTL_DAYS`), extended at most hourly. Expired sessions are cleaned up hourly. Logout deletes the session. A password change deletes all *other* sessions, and `admin reset-password` deletes all of them.
- **CSRF**: `SameSite=Lax` + JSON-only bodies (`JsonBody` returns 415 otherwise) + an `Origin` / `Sec-Fetch-Site` check on unsafe methods.
- **Login rate limit**: in memory, per `X-Real-IP`. Requests without an IP share one bucket.
- **Uploads**: the type is detected from the bytes (JPG/PNG/WebP/GIF). SVG is always blocked. There are size and pixel limits. See [images.md](images.md).
- **Content**: link and image URLs are validated (no `javascript:`), and templates autoescape.

## Content model

`SiteContent` (`src/models.rs`) is the whole site as one document: `brand`, `hero`, `contact`, `footer`, and up to 10 `sections`. The admin edits and sends the whole document. In the database it is spread over normalised tables, documented in [database.md](database.md):

- `ContentRepo::load_site` assembles it with a fixed number of queries (no N+1). It returns `None` if nothing has been saved, and the caller then serves `SiteContent::placeholder()` **without writing it**.
- `ContentRepo::save_site` runs in **one transaction**: upsert the singletons, delete and re-insert all sections with their children (child rows cascade), and write a `content_revisions` snapshot plus pruning.
- `services::content::normalize` folds the legacy `modal_image(s)` fields into `images`, removes duplicate images, and generates missing slugs (`slugify(title)`, collisions get `-2`, `-3`). `validate` collects every field error.
- `work_images.position` 0 is the main modal image. 1 and up are carousel slides.

## Section registry

A section type (`about`, `works`, `services`, `text`) is defined in several places that must agree:

| Piece | Location |
|---|---|
| Rust list (valid `section_type`s, admin labels) | `src/services/sections.rs` `SECTION_TYPES` |
| JS registry (labels, defaults, editor, wireframe) | `static/sections/registry.js` |
| Public partial | `templates/sections/<type>.html.tera` (optional theme override: `templates/themes/<theme>/sections/<type>.html.tera`) |
| Admin editor / wireframe / public CSS / docs | `static/sections/<type>/editor.js`, `wireframe.js`, `style.css`, `README.md` |
| DB constraint | `sections.section_type CHECK (…)` in a migration |
| Styleguide fixture | `seed/styleguide.json` |

`tests/registry.rs` fails with a precise message if any of these is missing. The walkthrough is in [how-to-add-a-section-type.md](how-to-add-a-section-type.md).

## CLI

| Command | What it does |
|---|---|
| `hoopoe-cms` / `serve` | Migrate, ensure the admin exists, start the server |
| `migrate [--status] [--revert]` | Apply / list / revert migrations |
| `seed [--file F] [--force]` | Load content JSON (skips if content exists). Creates the admin. `--force` overwrites content and resets the admin password from `ADMIN_PASSWORD`. |
| `export-json [--out F]` | Current content as seed-shaped JSON |
| `export-sqlite DB [--out F]` | One-off read of the legacy SQLite DB (feature `legacy-sqlite`, on by default) |
| `images regenerate [--missing-only]` / `images orphans [--delete]` | See [images.md](images.md) |
| `admin reset-password [--username U] [--password P]` | New password (stdin by default). Logs out every session. |
| `db reset --yes` | Drop and re-migrate the DB. Refused when `APP_ENV=production`. |
