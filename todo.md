# TODO — make hoopoe-cms a proper website

Where things stand now:

- Everything lives in `src/main.rs` (~490 lines): routes, DB setup, auth, uploads, seed data.
- SQLite through `rusqlite`. All site content is **one JSON blob** in `site_content.content_json`. The admin password is stored as **plaintext** in `admin_settings`.
- Sessions are an in-memory `HashSet`, so every restart logs everyone out.
- There's no logging, no tests, no `lib.rs` (so `cargo test` and `cargo doc` have nothing useful to work on), and no CI.
- The docs live in `context/`, which is **gitignored**. `uploads/` is untracked. Backups are done by hand.

Work through the phases in order. Each one leaves the site working.

---

## Phase 0 — Groundwork (do this first, everything else depends on it)

- [ ] Split the crate into a **library and a thin binary**:
  - [ ] `src/lib.rs`: exports `build_rocket(config) -> Rocket<Build>` and all the modules
  - [ ] `src/main.rs`: only parses the CLI and calls into the lib
  - [ ] This is what lets integration tests in `tests/` and `cargo doc` see the code
- [ ] Module layout (suggested):
  ```
  src/
    lib.rs
    main.rs
    config.rs          # typed config loaded from env / Rocket.toml
    error.rs           # AppError + Responder impl
    response.rs        # ApiResponse<T>
    auth/              # session guard, password hashing
    db/                # pool, schema.rs (diesel), models, repositories
    routes/            # public.rs, admin.rs, upload.rs
    services/          # business logic (content, uploads)
    cli.rs             # serve / migrate / seed / backup subcommands
  ```
- [ ] Add a `config.rs` with a typed `AppConfig`: `DATABASE_URL`, `UPLOADS_DIR`, `STATIC_DIR`, `LOG_LEVEL`, `LOG_FORMAT`, the session secret, and so on. Remove the hard-coded `DB_PATH` and `UPLOADS_DIR` constants.
- [ ] Add a `.env.example` and load it with `dotenvy` in dev.
- [ ] Add `rustfmt.toml` and a clippy config, and make `cargo clippy -- -D warnings` pass.
- [ ] Remove `context/` from `.gitignore` so the project docs are versioned with the code. See **Phase 8** for rewriting them.

## Phase 1 — Framework with "base classes" (shared traits and types)

Rust has no classes. The equivalent is a small set of shared types and traits that every route and repository uses.

- [ ] **`AppError`** as the shared error type for every handler. The full design is in **Phase 1b**.
  - [ ] Every handler returns `Result<Json<T>, AppError>`. This removes the dozen copy-pasted `(Status, Json(MessageResponse{..}))` blocks.
- [ ] **`ApiResponse<T>`**: one response envelope (`{ ok, message?, data? }`) shared by all endpoints
- [ ] **`AdminSession` request guard** (`FromRequest`): replaces the repeated `is_authenticated(...)` block in `change_password`, `update_content` and `upload_image`. A handler then just takes `_admin: AdminSession`.
- [ ] **`Repository` trait pattern** in `db/`, e.g. `ContentRepo`, `SettingsRepo`, `SessionRepo`, each with a Diesel implementation. Handlers go through services → repos and never touch SQL directly.
- [ ] **Service layer**: move validation (max 10 sections, password length, allowed upload extensions) out of the handlers so it can be unit-tested without HTTP
- [ ] Rustdoc (`///`) comments on every public type and function, plus a `//!` crate-level overview in `lib.rs`

## Phase 1b — Proper error handling

Right now errors are handled in several inconsistent ways, and some of them are bugs:

- `panic!` / `unwrap_or_else(|e| panic!(..))` at startup, and `state.db.lock().unwrap()` in handlers. A poisoned mutex crashes every later request.
- Errors are silently swallowed: `let _ = fs::create_dir_all(..)`, and `.ok()` on DB queries turns *any* DB error into "no row".
- ⚠️ **Data-loss bug:** in `init_db`, if reading `site_content` fails for any reason (locked DB, I/O error), `existing` becomes `None` and **`default_content()` overwrites the real content**.
- ⚠️ **Security bug:** `get_admin_password` falls back to `"hoopoe-admin"` on *any* DB error, so a DB failure makes the default password work.
- Internal details leak to the client, e.g. `"Failed to save content to SQLite: <raw error>"` in API responses.
- Malformed JSON or a missing body gets Rocket's default **HTML** 422/404 page instead of a JSON error the admin UI can show.

### Error type design
- [ ] **Library code uses typed errors (`thiserror`)**, one enum per area:
  - `ConfigError`: missing or invalid env var (says which one)
  - `DbError`: pool, connection, query, migration
  - `AuthError`: invalid credentials, session expired or missing, rate-limited
  - `ValidationError`: a list of `{ field, message }`, so *all* problems come back at once and not just the first
  - `UploadError`: unsupported type, too large, failed to persist
  - `ContentError`: e.g. too many sections, unknown `section_type`
- [ ] **`AppError`** wraps those with `#[from]`, so `?` works everywhere:
  ```rust
  pub enum AppError {
      Validation(ValidationError), // 400
      Unauthorized(AuthError),     // 401
      Forbidden,                   // 403
      NotFound(&'static str),      // 404
      Conflict(String),            // 409 (e.g. unique violation)
      PayloadTooLarge,             // 413
      UnsupportedMedia(String),    // 415
      RateLimited,                 // 429
      Internal(anyhow::Error),     // 500 — details logged, never returned
  }
  ```
- [ ] **Binary, CLI and `xtask` use `anyhow`** with `.context("what we were trying to do")` on every fallible call, so CLI failures read like `failed to seed DB: failed to read seed/site_content.json: No such file`
- [ ] `main` returns `anyhow::Result<()>`. Startup failures (bad config, DB unreachable, migration failed) print one clear message and exit with a non-zero code. No panic backtraces for expected failures.
- [ ] Map Diesel errors explicitly: `NotFound` → 404, `UniqueViolation` → 409, `ForeignKeyViolation` → 400, anything else → 500

### HTTP error contract
- [ ] One JSON error shape for every API error:
  ```json
  {
    "ok": false,
    "error": {
      "code": "VALIDATION_FAILED",
      "message": "Some fields are invalid.",
      "fields": [{ "field": "sections", "message": "Maximum of 10 sections." }],
      "request_id": "c0ffee…"
    }
  }
  ```
- [ ] **Stable, machine-readable `code`s** (`UNAUTHORIZED`, `SESSION_EXPIRED`, `VALIDATION_FAILED`, `NOT_FOUND`, `PAYLOAD_TOO_LARGE`, `UNSUPPORTED_MEDIA_TYPE`, `RATE_LIMITED`, `INTERNAL_ERROR`), defined in one place and documented
- [ ] **No internal detail in responses.** 5xx always returns a generic message plus `request_id`, and the real cause goes into the log under that same request ID.
- [ ] **Rocket catchers** registered for 400, 401, 404, 413, 422 and 500:
  - JSON error shape for `/api/*` (so a malformed JSON body gives `VALIDATION_FAILED`, not an HTML page)
  - a plain HTML error page for normal pages
- [ ] Rocket's JSON and form guards: map deserialization failures to `VALIDATION_FAILED`, and include the serde message only if it's safe

### Rules (enforce with lints)
- [ ] No `unwrap()`, `expect()` or `panic!` in non-test code. Add `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]` in `lib.rs`, and `#[allow]` them in `#[cfg(test)]`.
  - Allowed exception: `expect` on truly impossible cases, with a comment explaining why.
- [ ] No silently ignored results: no `let _ = fallible()` or `.ok()` on real errors. Either handle the error, propagate it with `?`, or log it with a comment explaining why it's safe to ignore.
- [ ] Tell "not found" apart from "failed": use `.optional()` (Diesel) instead of `.ok()`. This fixes the two ⚠️ bugs above.
- [ ] Add `.context(...)` / `map_err` at layer boundaries, so the log shows *what* failed and *why*
- [ ] Errors are **logged once**, at the boundary (the `AppError` responder), not at every layer they pass through
- [ ] Password, session token and file contents never appear in error messages or logs

### Frontend (`static/admin.html`)
- [ ] One `apiFetch()` helper that parses the error shape and shows `error.message`, highlights `error.fields`, and on `UNAUTHORIZED`/`SESSION_EXPIRED` sends the user back to login
- [ ] Network failures and non-JSON responses show a friendly "Couldn't reach the server, your changes are not saved" message, and unsaved edits are kept
- [ ] Show the `request_id` in the error toast ("Error ref: c0ffee…") so a bug report can be matched to a log line

### Tests
- [ ] Unit test: every `AppError` variant maps to the right status and `code`
- [ ] Unit test: a 500 response body never contains the inner error text
- [ ] Integration tests: malformed JSON → 400/422 JSON body, unknown `/api/x` → 404 JSON, oversized upload → 413, expired session → 401 `SESSION_EXPIRED`
- [ ] Regression tests for the two ⚠️ bugs: a DB error at startup must **not** overwrite content, and a DB error during login must **not** accept the default password

## Phase 2 — Proper logging

**Rule: only `ERROR` level is saved.** The saved log should contain nothing but real problems, so a human can open it and immediately see what's wrong. `warn`, `info`, `debug` and `trace` are console-only while developing and are never written to disk.

- [ ] Add `tracing`, `tracing-subscriber` (with the `env-filter` and `json` features) and `tracing-appender`
- [ ] Initialise it once in `main` with **two layers**:
  - **Saved error log (file layer):** hard-filtered to `LevelFilter::ERROR`, so no env var can make it save more. It writes to `logs/error.log` with daily rotation (`tracing-appender`), keeps the last N days (e.g. 30, set by `LOG_RETENTION_DAYS`), and uses a non-blocking writer.
  - **Console (stdout layer):** for watching live while developing. The level comes from `RUST_LOG` (default `info` in dev). In **prod it defaults to `error`/off**, because systemd/journald saves stdout and would otherwise store the other levels too.
- [ ] Each line in the error log is human-readable and complete on its own:
  - timestamp (local time), request ID, method and path, the error message with its full `.context()` chain, and the source file and line
  - one line per error (or a pretty multi-line block); format chosen by `LOG_FORMAT=pretty|json`, default `pretty`
- [ ] Turn Rocket's own logging down (`log_level = "critical"`) so its output doesn't bypass the filter, and let tracing handle output
- [ ] **Request-ID fairing:** generate a request ID per request (also returned in an `X-Request-Id` header) and attach it to a tracing span, so any error logged during that request carries it. Per-request access lines are **not** saved (they're `info`). nginx's access log already covers that.
- [ ] What gets logged at which level:
  - `error` (**saved**): 5xx / `AppError::Internal`, DB unreachable, migration failure, failed upload persist, failed content save, backup failure, startup failure (see Phase 1b)
  - `warn` (console only): 4xx client errors, failed logins (with IP, **never** the password), rate-limit hits
  - `info` (console only): startup config (secrets redacted), content saves, uploads, migrations and seed runs
- [ ] Every `AppError` gets logged once: 5xx → `error` (saved), 4xx → `warn` (not saved)
- [ ] Repeated failed logins: if a security trail is needed later, use a DB table (`login_attempts`) rather than saving `warn` logs. Keep the error log focused on errors only.
- [ ] `logs/` goes in `.gitignore`. Create the directory at startup, and fail with a clear message if it isn't writable.
- [ ] Commands for reading the log: `just errors` (last 100 lines of today's error log, locally) and `just errors-remote` (same over SSH from the VPS using `vps.config.yaml`). Optionally, `cargo xtask backup` also copies `logs/`.
- [ ] Tests: logging a `warn`/`info` event writes nothing to the error-log writer, and an `error` event does. Use an in-memory writer in the test.

## Phase 3 — Move to PostgreSQL with Diesel

### 3a. Setup
- [ ] Dependencies: `diesel` (with the `postgres`, `chrono`, `uuid` and `r2d2` features), `diesel_migrations`, and **`rocket_sync_db_pools` with `diesel_postgres_pool`**. ✅ Decided: sync Diesel, because it's simpler and has the most docs and examples.
  - Handlers run DB work with `conn.run(|c| …).await`, so blocking DB calls stay off the async executor
- [ ] Add `diesel.toml` and install `diesel_cli` (`cargo install diesel_cli --no-default-features --features postgres`)
- [ ] Add `docker-compose.yml` with a `postgres:16` service for local dev, plus a separate `hoopoe_test` DB for tests
- [ ] Remove `rusqlite` once migration is done

### 3b. Schema (migrations in `migrations/`)
✅ Decided: **normalised tables now** (no JSON blob). Every list has a `position` column for ordering, child rows use `ON DELETE CASCADE`, and every table has `created_at`/`updated_at`.

- [ ] Singleton tables (exactly one row, enforced with `id INT PRIMARY KEY CHECK (id = 1)`):
  - `site_settings`: `brand_name`, `brand_sub`, `footer`, `active_theme` (see the themes section in Phase 7b)
  - `hero`: `eyebrow`, `title_line1`, `title_line2`, `tagline`, `description`, `primary_cta_text`, `primary_cta_link`, `secondary_cta_text`, `secondary_cta_link`, `image`
  - `contact`: `label`, `title`, `lead`, `cta_text`, `cta_link`, `location`, `phone_display`, `phone_link`, `email`, `instagram_handle`, `instagram_link`
- [ ] Section tables:
  - `sections`: `id`, `anchor_id` (unique, e.g. `work`), `section_type` (`CHECK IN ('about','works','services','text')` or a Postgres enum), `nav_label`, `label`, `title`, `lead`, `process_label`, `process_title`, `position`
  - `section_paragraphs`: `section_id` → `sections`, `position`, `body`
  - `process_steps`: `section_id`, `position`, `num`, `title`, `description`
  - `services`: `section_id`, `position`, `num`, `title`, `description`
  - `work_categories`: `section_id`, `position`, `key`, `label` (unique `(section_id, key)`)
  - `works`: `id`, `section_id`, `position`, **`slug` (unique, for `/work/<slug>`)**, `category_key`, `tag`, `title`, `summary`, `details`, `approach`, `deliverables`, `year`, `client`, `cover_image`
  - `work_images`: `work_id`, `position`, `url`. This replaces `modal_image` + `modal_images`: position 0 is the main modal image and the rest are carousel slides.
- [ ] The max of 10 sections is enforced in the service layer, with an integration test (optionally also a DB trigger)
- [ ] `ContentRepo` API:
  - `load_site() -> SiteContent`: assembles the full page from all tables (a few queries, not N+1)
  - `save_site(SiteContent)`: replaces everything in **one transaction** (upsert the singletons, then sync sections and children by id). This lets the current admin UI keep sending the whole document with no frontend rewrite needed yet.
  - Later: per-item endpoints (`PATCH /api/admin/works/<id>`, …) if the admin gets per-item editing
- [ ] `models.rs` splits into **DB models** (`Queryable`/`Insertable` structs per table, in `db/models/`) and **API/view models** (the existing `SiteContent` tree, still used for the admin JSON and the templates), with `From` conversions between them
- [ ] `content_revisions(id, snapshot JSONB, saved_at, saved_by, note)`, written in the **same transaction** as every `save_site`. The live content stays in normalised tables; the JSONB copy only stores history. See **Content history / undo** below.
- [ ] **Design for a second language later** (✅ decided: English only for now, but no rewrite needed to add Indonesian):
  - all user-facing text lives in content tables or locale files, **never hard-coded in templates**
  - template UI strings ("Client", "Year", "Deliverables", "Close", …) go through a Tera `t("key")` function backed by `locales/en.toml`
  - a `site_settings.default_locale = 'en'` column and `<html lang="{{ locale }}">` in the base layout
  - the planned route for a second language is a `/id/...` prefix, with English at the root, so current URLs never change. Write this into `decisions.md`.
  - the planned schema for later is `*_translations` tables (e.g. `works_translations(work_id, locale, title, summary, …)`). Keep text columns grouped per table so moving them over is mechanical, and keep `slug` non-unique-ready (`UNIQUE (slug)` now → `UNIQUE (locale, slug)` later).
- [ ] `admin_users(id, username, password_hash, created_at, updated_at)`, with passwords **hashed with argon2**. This replaces plaintext `admin_settings`. ✅ Decided: **one admin for now** (seeded from env). The table allows more later, but there's no user-management UI.
- [ ] `sessions(token, user_id, created_at, expires_at)`, so sessions survive restarts and expire
- [ ] `uploads(id, original_filename, stored_path, mime, width, height, size_bytes, created_at)` + `upload_variants(upload_id, format, width, path, size_bytes)`. These are required for image optimisation (Phase 7c), and also let you detect orphaned files.
- [ ] Run migrations at startup with `embed_migrations!`, and also expose them as `hoopoe-cms migrate`

### Content history / undo
✅ Decided: in scope.
- [ ] Every successful save writes a `content_revisions` row with the full `SiteContent` snapshot, who saved it, and an optional note (the admin can type "changed hero photo")
- [ ] Retention: keep the last N revisions (`CONTENT_REVISIONS_KEEP`, default 100). Prune older ones in the same transaction.
- [ ] Admin "History" panel: list revisions (time, note, number of sections/works), **preview** a revision rendered with the public templates (`/admin/history/<id>/preview`), and **restore** it
- [ ] Restore = `save_site(snapshot)` in one transaction, which itself creates a new revision, so a restore can also be undone
- [ ] Restore checks the snapshot against the current schema and validation. If an image a revision references was deleted, it warns rather than fails.
- [ ] Tests: save creates a revision, restore brings the content back exactly, restore creates a new revision, pruning keeps N, preview needs an admin session

### 3c. Current SQLite DB as the seed
- [ ] Write a one-off exporter (a `hoopoe-cms export-sqlite data/hoopoe.db` subcommand, or an `xtask`) that reads `site_content.content_json` and writes `seed/site_content.json`
- [ ] Commit `seed/site_content.json`. It's real content, not a secret. **Do not** commit the plaintext password.
- [ ] `hoopoe-cms seed` subcommand:
  - reads `seed/site_content.json` (same shape as today's blob, so it stays human-readable) and inserts it into the normalised tables through `ContentRepo::save_site`, in one transaction
  - generates a `slug` for every work item from its title (e.g. `ek-lime-factory-calendar`) and de-duplicates collisions
  - converts `modal_image` + `modal_images` into ordered `work_images` rows (dropping duplicates)
  - skips if content already exists (idempotent)
- [ ] Round-trip test: seed from JSON → `load_site()` → the result equals the original JSON (after the slug and image changes). This proves nothing gets lost in normalisation, including the two hidden projects with empty images.
- [ ] `hoopoe-cms export-json` subcommand: dumps the current DB content back to the same JSON shape (handy for refreshing the seed from prod, and for diffs)
  - creates the admin user from `ADMIN_USERNAME` / `ADMIN_PASSWORD` env vars, hashed
  - add a `--force` flag to overwrite
- [ ] Production cutover checklist: back up `data/hoopoe.db` → install Postgres on the VPS → migrate → seed from the **latest** prod SQLite export → switch `DATABASE_URL` → smoke test → keep the SQLite file around for a while
- [ ] Update `.gitignore` (`.env`, `backups/`, `logs/`)

## Phase 4 — Proper unit and integration tests

- [ ] **Unit tests** (`#[cfg(test)] mod tests` next to the code):
  - content validation (0–10 sections, required fields)
  - password rules and argon2 hash/verify round-trip
  - upload extension and MIME whitelist, filename generation (no path traversal)
  - serde round-trip of `SiteContent`, including `#[serde(default)]` fields
  - config parsing
- [ ] **Repository tests** against a real Postgres test DB (including `save_site` → `load_site` round-trip, reordering sections, deleting a section cascades to its works and images, unique slug violation → `Conflict`):
  - each test runs inside a transaction that gets rolled back (`conn.begin_test_transaction()`), or uses a fresh schema per test
  - consider `testcontainers` so `cargo test` can start its own Postgres
- [ ] **HTTP integration tests** in `tests/` using `rocket::local::asynchronous::Client`:
  - `GET /api/content` returns the seeded content
  - login with a wrong password → 401, right password → cookie gets set
  - `PUT /api/admin/content` without a session → 401, with 11 sections → 400, valid → 200 and the change persists
  - upload: rejected extension → 400, valid image → file exists and the URL is returned
  - change password: wrong current password → 401, too short → 400
  - logout invalidates the session
- [ ] **Doc tests** in rustdoc examples where they make sense (e.g. `ApiResponse::ok(...)`)
- [ ] Shared test helpers in `tests/common/mod.rs`: `test_client()`, `login_as_admin()`, `seed_minimal()`
- [ ] Optional: `cargo llvm-cov` for coverage

## Phase 5 — `cargo test` and `cargo doc` work out of the box

- [ ] `cargo test` passes on a fresh clone after just `docker compose up -d db`. Document exactly that.
- [ ] Tests needing a DB read `TEST_DATABASE_URL`. If it's unset, either start testcontainers or skip with a clear message, but never fail confusingly.
- [ ] `cargo doc --no-deps --open` builds with **no warnings**. Add `#![warn(missing_docs)]` and `#![deny(rustdoc::broken_intra_doc_links)]` to `lib.rs`.
- [ ] **CI** (GitHub Actions, `.github/workflows/ci.yml`): `fmt --check`, `clippy -D warnings`, `test` (with a Postgres service container), `doc`, and a separate **Playwright** job (Phase 7b), run on every push and PR

## Phase 6 — Backup command (remote → local)

- [ ] One command, e.g. `cargo xtask backup` (cross-platform, works on Windows) or `just backup`
  - [ ] reads host, user, ssh key and remote dir from `vps.config.yaml` (already exists, already gitignored)
  - [ ] runs `pg_dump -Fc` on the server over SSH and streams it to `backups/<timestamp>/db.dump`
  - [ ] copies the whole remote `uploads/` to `backups/<timestamp>/uploads/` (`tar czf - uploads | ssh …` piping works on Windows without rsync; use rsync if it's available)
  - [ ] writes `backups/<timestamp>/manifest.json`: timestamp, git commit on the server, file count, sizes, checksum
  - [ ] logs progress, and exits non-zero on any failure
- [ ] **Restore** command (`cargo xtask restore backups/<timestamp>`): `pg_restore --clean` into **local** Postgres and copy uploads into local `uploads/`. That gives you "prod data on my machine" in one step.
- [ ] Optional: `--keep N` to prune old local backups
- [ ] Optional: a nightly cron/systemd timer on the VPS for server-side dumps too
- [ ] Add `backups/` to `.gitignore`

## Phase 7 — Easy for a human to work on without an agent

- [ ] **`README.md`** at the repo root:
  - what this is and its architecture in one paragraph
  - prerequisites (Rust, Docker, diesel_cli, just)
  - local setup in ≤5 commands: `cp .env.example .env` → `docker compose up -d db` → `just migrate` → `just seed` → `just dev`
  - how to run tests and docs, how to deploy, how to back up and restore
- [ ] **`justfile`** (works on Windows/macOS/Linux) as the single list of commands:
  `dev`, `test`, `e2e`, `rollback`, `images-regenerate`, `doc`, `fmt`, `lint`, `lint-css`, `migrate`, `migration-new NAME`, `seed`, `export-json`, `backup`, `restore DIR`, `errors`, `errors-remote`, `deploy`
- [ ] Tracked docs in `context/`: rewritten for the new architecture in **Phase 8**
- [ ] `CONTRIBUTING.md`: code layout rules (handler → service → repo), error and logging conventions, how to add a migration
- [ ] Scripted, repeatable deploy **that builds on the VPS** (✅ decided) to replace the manual steps in `context/deployment.md`. `just deploy` does this over SSH using `vps.config.yaml`:
  1. `git fetch` + checkout the target branch/commit
  2. `cargo build --release` **while the old binary keeps serving** (no downtime during the build)
  3. copy the current binary to `target/release/hoopoe-cms.prev` (for rollback)
  4. stop service → `hoopoe-cms migrate` → start service
  5. poll `GET /healthz` until it's OK, or fail loudly and print the last error-log lines
- [ ] `just rollback`: restore `hoopoe-cms.prev` and restart (migrations must be backwards-compatible for one release, and that rule goes in CONTRIBUTING)
- [ ] Make building on a small VPS reliable: add a 2 GB swap file (documented one-time setup), set `CARGO_BUILD_JOBS=1` if RAM is ≤1 GB, use a release profile with `codegen-units` tuned to avoid out-of-memory errors, and keep the `target/` directory between deploys so builds are incremental
- [ ] The deploy aborts before stopping the service if the build fails, so the site never goes down because of a broken build
- [ ] Optional: `cargo watch -x run` / `bacon` for auto-reload while developing

## Phase 7b — Per-page frontend design

Right now each page is one big HTML file with all of its JS inline:

- `static/index.html` is 421 lines, about 280 of them an inline `<script>`.
- `static/admin.html` is 770 lines, about 630 of them an inline `<script>`.
- Each section type (`about`, `works`, `services`, `text`) is spread across 3–4 places: the public renderer in `index.html`, the editor form and wireframe in `admin.html`, CSS in `styles.css`, and the model in `models.rs`.
- Helpers like `el()`, `escapeHtml()`/`escapeAttr()` and the pill slider are duplicated between the two pages.
- The public page is rendered entirely by JS after `fetch('/api/content')`, so search engines and link previews (WhatsApp, Instagram) see an empty page.

Goal: **one folder per page and one folder per section type**, so a human can find and change everything about one thing in one place. Keep the **no build step** rule (native ES modules, plain CSS).

### Decision: how the public page renders
✅ Decided: **server-side templates** with `rocket_dyn_templates` + **Tera**. There's one template per page and one partial per section type. The HTML arrives already filled in, which helps SEO and link previews, and the page still works if JS fails. JS is only used for the filters, modal and carousel.
- [ ] The admin page stays client-side (ES modules)

### Target structure
```
templates/                       # server-rendered HTML (Tera)
  layouts/base.html.tera         # <head>, Bootstrap, fonts, active theme CSS, nav/footer slots
  pages/home.html.tera           # public landing page
  pages/work-detail.html.tera    # /work/<slug> page per project
  pages/styleguide.html.tera     # /admin/styleguide (admin only)
  pages/error.html.tera          # 404 / 500
  sections/about.html.tera       # one partial per section type
  sections/works.html.tera
  sections/services.html.tera
  sections/text.html.tera
  partials/nav.html.tera, footer.html.tera, contact.html.tera, hero.html.tera

static/
  themes/                        # ONE FOLDER PER THEME (see "Theme swapping" below)
    dark-studio/                 # current look, the default theme
      theme.toml                 # name, description, author, preview image, font URLs
      tokens.css                 # colours, fonts, radii, spacing as CSS variables
      overrides.css              # optional: theme-specific component tweaks
      preview.png                # shown in the admin theme picker
    light-gallery/               # example second theme to prove swapping works
  shared/
    css/base.css                 # resets, typography, shared utilities (uses tokens only)
    js/api.js                    # apiFetch() + error shape handling (Phase 1b)
    js/dom.js                    # el(), escapeHtml(), escapeAttr() — one copy only
    js/toast.js
    components/pill-slider.js    # shared by admin tabs + portfolio filters
    components/pill-slider.css
  pages/
    home/home.css, home.js       # page entry: imports the section modules it needs
    admin/
      admin.html                 # shell markup only, no inline JS
      admin.css
      admin.js                   # entry: wires up auth → load → editor
      auth.js                    # login / logout / checkAuth
      editor.js                  # tab list, add/remove/move section, save
      password-modal.js
      static-sections/           # brand+hero editor, contact+footer editor
  sections/                      # ONE FOLDER PER SECTION TYPE
    about/
      public.js                  # client behaviour on the public page (if any)
      editor.js                  # admin form for this section type
      wireframe.js               # admin layout preview
      style.css                  # public styles for this section only
      README.md                  # what it looks like, fields, gotchas
    works/   (+ modal.js, carousel.js, filter.js)
    services/
    text/
    registry.js                  # { about: {label, editor, wireframe, defaults}, ... }
```

### Tasks
- [ ] Create `static/themes/dark-studio/tokens.css` with the current palette from `ui-and-design.md` (`--color-bg: #0f0f0f`, `--color-surface: #161616`, …), and replace **every** hard-coded colour, font and radius in the CSS with the variables (see the themes section below)
- [ ] Pull duplicated helpers into `static/shared/js/` and remove the copies from both pages
- [ ] Turn the pill slider into a shared component used by both admin tabs and portfolio filters. Keep the "never recreate the slider element" rule documented in the component file.
- [ ] Split `admin.html`'s inline script into the `pages/admin/*.js` modules (`<script type="module" src="…">`). Don't put any functions on `window`; use `addEventListener`/event delegation instead of inline `onclick="…"`.
- [ ] Split each section type into its own `static/sections/<type>/` folder (public renderer or template partial, editor, wireframe, CSS)
- [ ] **Section registry** (`sections/registry.js`, plus a Rust-side list of valid `section_type`s): the admin "Add section" modal, tab labels, default values and the editor/wireframe lookups all read from it. Adding a section type then means adding one folder plus one registry line (plus the model and template on the Rust side).
- [ ] Split `styles.css` into `shared/css/base.css`, the per-page CSS and the per-section `style.css`. Each page loads only what it uses.
- [ ] Rust side: `routes/pages.rs` with one handler per page (`home`, `admin`, `work_detail`, `styleguide`, error catchers) that loads content via the service layer and renders its template. Remove `GET /api/content` from the public page's critical path (keep the endpoint for the admin).
- [ ] Port the current JS renderers (`renderSection`, `openModal` markup) into Tera partials, with output identical to today's (compare screenshots before and after)
- [ ] **`/work/<slug>` detail page** for each portfolio item: shareable links, its own `<title>`/OpenGraph tags (cover image as `og:image`), and prev/next links within the section. The home-page modal keeps working, and its "open full page" link plus `history.pushState` update the URL to `/work/<slug>`. Unknown slug → themed 404.
- [ ] `sitemap.xml` and `robots.txt` generated from content (home + every `/work/<slug>`)
- [ ] Per-page `<title>`, meta description and OpenGraph/Twitter tags filled from content (`hero`, `brand`)
- [ ] Move `porto.html` (the original prototype) to `context/reference/porto.html` so it's clearly not a live page
- [ ] Accessibility pass per page: alt text from content, keyboard focus in the modal and carousel, colour contrast checked against the tokens

### Theme swapping
Goal: the whole look can change by **picking a different theme folder**, without touching templates or JS. A new theme means copying one folder and editing variables.

- [ ] **Design tokens are the only place visual values live.** Colours, fonts, font sizes, radii, spacing, shadows and transition speeds are CSS custom properties in `themes/<name>/tokens.css`. Templates and `base.css`, page and section CSS use only `var(--…)`.
  - [ ] Name tokens by role, not appearance: `--color-bg`, `--color-surface`, `--color-text`, `--color-text-muted`, `--color-accent`, `--color-border`, `--font-body`, `--font-display`, `--radius-card`, `--space-section`, …
  - [ ] Map tokens onto Bootstrap's CSS variables (`--bs-body-bg`, `--bs-body-color`, `--bs-border-color`, …) in one place, so Bootstrap components follow the theme too
  - [ ] Lint check (a `just lint-css` script or test): fails if any CSS outside `static/themes/` contains a raw hex/rgb colour or a font name
- [ ] **Theme manifest** `theme.toml`: `name`, `description`, `author`, `color_scheme = "dark" | "light"` (sets `data-bs-theme`), font `<link>` URLs, preview image
- [ ] **Theme loader** (Rust, `services/themes.rs`): scans `static/themes/*/theme.toml` at startup, validates them (required files exist, required tokens present), and logs an `error` for broken themes and skips them
- [ ] **Active theme** stored in `site_settings.active_theme`. The base layout injects `/static/themes/<active>/tokens.css` (+ `overrides.css`), the theme's fonts and `data-bs-theme`. If the stored theme is missing, it falls back to `dark-studio` and logs an error.
- [ ] **Admin theme picker**: a "Theme" tab in `/admin` listing themes with their preview images, an "apply" button (`PUT /api/admin/theme`), and a **preview without applying** (`/?preview_theme=<name>`, admin session only)
- [ ] Optional template overrides: if `themes/<name>/templates/sections/works.html.tera` exists, it's used instead of the default partial (the loader checks the theme folder first). This allows layout changes per theme, not just colours.
- [ ] Ship a second theme (`light-gallery`) to prove swapping works end to end, including the admin, the modal and carousel, and the pill slider
- [ ] `/admin/styleguide` shows every component in the active theme, plus a theme switcher for side-by-side checks
- [ ] Tests: the theme loader rejects a theme missing `tokens.css` or required tokens; `GET /` includes the active theme's CSS; switching the theme via the API changes the rendered `<link>`; preview mode needs an admin session

### Admin styleguide page
- [ ] `/admin/styleguide` (admin session only) renders every section type, the hero, contact, footer, buttons, cards, the pill slider, the modal and the carousel, using **sample data** (a fixture, not live content)
- [ ] Driven by the section registry, so a new section type shows up automatically
- [ ] Used as the visual check for design and theme changes, and as the target for Playwright screenshots

### Tests and checks
- [ ] Integration test per page: `GET /` returns 200 and the HTML contains the seeded hero title and each section's `id`. Also: `/work/<slug>` (200 for a known slug, 404 for unknown), `/admin`, `/admin/styleguide` (401/redirect without a session), and the 404 page.
- [ ] Template test: every `section_type` in the registry has a matching partial, editor and wireframe (fails if you add a type but forget a piece)
- [ ] **Playwright browser tests** (in `e2e/`, Node only needed for these tests, not for running the site):
  - home: filters slide and filter cards, the modal opens with the right content, the carousel moves, "open full page" goes to `/work/<slug>`
  - work detail page renders, and prev/next work
  - admin: log in, edit the hero title, save, reload the public page and see the change; upload an image; wrong password shows an error
  - theme: switch the theme in the admin and the public page uses the new tokens
  - visual snapshots of `/admin/styleguide` per theme, to catch unintended design changes
  - runs against a server started with a fresh seeded test DB; `just e2e` runs them locally; separate CI job

### Per-page design docs
- [ ] One doc per page in `context/pages/`:
  - `home.md`, `work-detail.md`, `admin.md`, `styleguide.md`, `errors.md`
  - each covers: purpose, URL, a layout sketch or screenshot (`context/pages/img/`), which content fields it reads, which files make it up (template, CSS, JS), interactions, and gotchas
- [ ] One `README.md` per section type folder: screenshot, fields table (field → where it shows up), admin editor notes, gotchas

## Phase 7c — Image optimisation

✅ Decided: optimise uploads automatically. Some current images are around 6 MB PNGs, which is very slow on mobile.

- [ ] On upload (in `services/uploads.rs`, run with `spawn_blocking` so the server isn't blocked):
  - keep the **original** untouched (`uploads/originals/<uuid>.<ext>`)
  - fix the EXIF orientation, then **strip EXIF metadata** (removes camera GPS location and other private data)
  - generate **WebP** variants at fixed widths (e.g. 480, 960, 1600, 2400; never upscale) into `uploads/variants/<uuid>-<width>.webp`
  - record the original and its variants in the `uploads` / `upload_variants` tables (Phase 3b)
  - limits: max upload size (`limits.file`, e.g. 25 MB) and max pixel dimensions (to prevent decompression bombs). Clear errors via `AppError::PayloadTooLarge` / `UnsupportedMedia`.
- [ ] Crates: `image` for decoding and resizing (Lanczos3 filter), and `webp` (libwebp) for **lossy** WebP at quality ~80, because `image` alone only encodes lossless WebP
- [ ] GIFs (animated) are kept as-is with no variants. SVG stays blocked (see "Also worth fixing").
- [ ] Content stores the **upload reference** (URL of the original); templates resolve variants from it
- [ ] Tera macro `responsive_image(src, alt, sizes)` renders `<picture>` with a WebP `srcset` + the original as fallback, plus `width`/`height` (prevents layout shift) and `loading="lazy"` (except for the hero image, which gets `fetchpriority="high"`)
- [ ] Use it everywhere: hero, work cards, modal, carousel, `/work/<slug>`. Use the largest variant (≤1600) for `og:image`.
- [ ] Admin: show a thumbnail (the 480 variant) and the original's dimensions and size in the editor
- [ ] Backfill: `hoopoe-cms images regenerate [--missing-only]` processes every existing file in `uploads/` (all the ported Canva images) and fills the tables. It can be re-run safely, e.g. after changing the widths or quality.
- [ ] `hoopoe-cms images orphans [--delete]`: lists (or removes) files and rows not referenced by any content or revision
- [ ] Caching: serve `uploads/` with long `Cache-Control: public, max-age=31536000, immutable` (filenames are UUIDs, so they never change), set in Rocket or nginx
- [ ] Backups (Phase 6) copy originals **and** variants (faster restore), and the restore docs note that variants can always be regenerated
- [ ] Tests: a large PNG produces the right variant widths and no upscaling, EXIF is stripped from variants, orientation is fixed, an oversized or too-many-pixels image is rejected, the `responsive_image` macro output, and `regenerate` is idempotent
- [ ] Before/after check: record the home page weight and Lighthouse score in `context/pages/home.md` (before and after)

## Phase 8 — Rewrite `context/` docs for the new architecture

The `context/` docs describe the **old** setup: one `main.rs`, SQLite/`rusqlite`, plaintext password in `admin_settings`, manual backups. After Phases 0–7 most of it is wrong. Update the docs **in the same PR as each phase** so they never drift. This list is the final state to reach.

Ground rules for every doc:
- Write for a human who has never seen the repo and has no agent. Say *why*, not just *what*.
- Every command must be copy-pasteable and tested on Windows (PowerShell) and Linux.
- Point to file paths (`src/routes/admin.rs`) rather than copying code that will go stale.
- Each doc starts with a "Last verified: YYYY-MM-DD" line.

### `context/README.md` — entry point
- [ ] Stack: Rocket + **PostgreSQL + Diesel** + `tracing`. Remove SQLite/`rusqlite`.
- [ ] Quick start using the `justfile`: `cp .env.example .env` → `docker compose up -d db` → `just migrate` → `just seed` → `just dev`
- [ ] Admin login now comes from `ADMIN_USERNAME` / `ADMIN_PASSWORD` in `.env` when seeding, hashed with argon2. Remove the `hoopoe-admin` default text.
- [ ] "Common tasks" table linking each task to its doc: add a section type, add a migration, write a test, deploy, back up, restore
- [ ] Update the index of context files, including the new docs below
- [ ] Keep the root `README.md` short and have it link here (or the other way round). Pick one main doc and don't duplicate content.

### `context/architecture.md` — rewrite
- [ ] New repository layout tree (`lib.rs`/`main.rs` split, `config`, `error`, `auth/`, `db/`, `routes/`, `services/`, `cli.rs`, `migrations/`, `seed/`, `tests/`, `xtask/`)
- [ ] **Request flow diagram**: request → fairing (request ID, logging) → guard (`AdminSession`) → handler → service → repository → Diesel → Postgres
- [ ] **Layer rules**: what goes in a handler vs a service vs a repo, and what must never go where (e.g. no SQL in handlers)
- [ ] Shared types: `AppError`, `ApiResponse<T>`, `AdminSession`, repository traits, with a short example of a handler that uses all of them
- [ ] Replace the "SQLite Schema" section with the **Postgres schema** (tables, columns, keys), and say that `src/db/schema.rs` is generated by Diesel and must not be hand-edited
- [ ] Rewrite the content-model section for the normalised schema: a table diagram (ER-style), how `SiteContent` is assembled from tables (`load_site`) and saved (`save_site` in one transaction), slugs, and `work_images` ordering
- [ ] HTTP routes table: add `/healthz`, update the auth column so it names the `AdminSession` guard
- [ ] Replace "Current Security Notes" with how things work now: argon2, DB-backed sessions with expiry, cookie flags, upload rules, rate limiting
- [ ] CLI subcommands: `serve`, `migrate`, `seed [--force]`, `export-sqlite`

### `context/deployment.md` — rewrite
- [ ] Install and configure Postgres on the VPS (create user/DB, `DATABASE_URL`, local-only access)
- [ ] systemd unit with `EnvironmentFile=/root/lulu-website/.env` instead of inline `Environment=` lines. Also fix the paths and service name to match `vps.config.yaml` (`/root/lulu-website`, `hoopoe-cms`): the current doc says `/var/www/hoopoe` and `hoopoe`.
- [ ] `just deploy` (build on VPS): what each step does, the one-time swap file setup, `just rollback`, the backwards-compatible migration rule, and how to do it all by hand if the script fails
- [ ] Migrations on deploy, and how to roll back a bad deploy
- [ ] Logs: where the error log lives on the server (`/root/lulu-website/logs/error.log`), `just errors-remote`, and why only errors are saved (prod stdout is set to `error` so journald doesn't store other levels)
- [ ] Health check: `curl /healthz`
- [ ] One-time **SQLite → Postgres cutover** steps (from Phase 3c), marked as historical once done
- [ ] Keep the nginx/certbot section and add Rocket's `limits.file` next to `client_max_body_size`
- [ ] Replace the "Backups" section with a link to the new `backup-and-restore.md`

### `context/media-and-migration.md` — update
- [ ] Change references from `data/hoopoe.db` to Postgres and `seed/site_content.json`
- [ ] Explain how uploads relate to the DB (URLs stored in content, files on disk, `uploads` table if added), how to find orphaned files, and that `uploads/` is backed up, not committed
- [ ] Mark the Canva migration as completed history. Keep the image placement map, since it's still useful.

### `context/ui-and-design.md` — small update
- [ ] Change "persisted to SQLite" to "persisted to Postgres via `PUT /api/admin/content`"
- [ ] Document the API response envelope (`ApiResponse`) and error shape the frontend JS should expect
- [ ] Keep the pill-slider gotcha. The palette section now points at the active theme's `tokens.css` as its single source, and lists the token names.
- [ ] Describe the frontend structure from Phase 7b: shared vs page vs section folders, ES module rules (no inline JS, no `window` globals), and which CSS file a style belongs in
- [ ] Link to `context/pages/*.md` and the per-section READMEs

### New docs to add
- [ ] `context/development.md`: prerequisites, daily workflow, `justfile` command reference, env vars table (name, default, required in prod?), auto-reload, troubleshooting (port in use, DB not running, migration mismatch)
- [ ] `context/database.md`: Diesel workflow (`just migration-new NAME`, editing `up.sql`/`down.sql`, regenerating `schema.rs`), seeding, resetting the local DB, connecting with `psql`
- [ ] `context/testing.md`: test layout (unit / repo / HTTP / doc tests), how the test DB works, how to run one test, test helpers, what every new feature must include
- [ ] `context/errors.md`: error types per layer, the `AppError` → HTTP status/`code` table, the JSON error shape, the lint rules (no unwrap/panic), and how to add a new error variant
- [ ] `context/logging.md`: the "only ERROR is saved" rule and why, the level table (what counts as `error` vs `warn` vs `info`), where `logs/error.log` is and how rotation and retention work, `just errors` / `just errors-remote`, how to read one error line, how to trace an error from a user's "Error ref" back to its log line via request ID, and what never to log (passwords, session tokens)
- [ ] `context/images.md`: upload pipeline (original → EXIF fix/strip → WebP variants), folder layout, the `responsive_image` macro, `images regenerate` / `images orphans`, size limits, and how to change widths or quality
- [ ] `context/content-history.md`: how revisions are saved, how to preview and restore from the admin, retention setting
- [ ] `context/i18n.md` (short): what's already prepared for a second language (`t()` locale strings, `lang`, `/id` prefix plan, `*_translations` schema plan) and the step list for adding Indonesian later
- [ ] `context/backup-and-restore.md`: `cargo xtask backup` / `restore`, what's in a backup folder, how often to run it, how to restore prod data onto a fresh machine
- [ ] `context/how-to-add-a-section-type.md`: end-to-end walkthrough using the Phase 7b layout (copy a `static/sections/<type>/` folder → add a registry entry → Rust model and validation → template partial → section README → tests)
- [ ] `context/how-to-add-a-page.md`: route handler → template in `templates/pages/` → `static/pages/<name>/` CSS/JS → meta tags → page doc in `context/pages/` → integration test
- [ ] `context/pages/`: per-page design docs (see Phase 7b)
- [ ] `context/decisions.md`: short records of key choices and why: Postgres over SQLite, **sync Diesel** (`rocket_sync_db_pools`), **normalised tables** over a JSON blob, **Tera server templates** for public pages, **single admin user** for now, **build on the VPS** for deploys, **WebP variants** for uploads, **content history** via JSONB snapshots, **English only but i18n-ready** (`/id` prefix plan), token-based themes, only `ERROR` logs saved, no frontend build step (Node only for Playwright), `xtask` for cross-platform scripts
- [ ] `context/themes.md`: how theming works (tokens → Bootstrap variables → components), the token reference table, how to create a new theme (copy folder → edit `theme.toml` + `tokens.css` → check `/admin/styleguide` → run `just lint-css` and Playwright snapshots), template overrides, how to switch/preview themes in the admin

### Done when
- [ ] Someone new can clone the repo, follow only `context/README.md`, and have the site running locally with prod-like data, tests passing and docs built, without asking anyone
- [ ] `grep -ri "sqlite\|rusqlite\|hoopoe.db\|admin_settings" context/` only matches the historical/cutover notes
- [ ] Add a PR checklist item to `CONTRIBUTING.md`: "Updated `context/` if behaviour, commands or schema changed"

## Also worth fixing (found while reviewing)

- [ ] Plaintext admin password, and a default of `hoopoe-admin` when `ADMIN_PASSWORD` is unset. Hash it (Phase 3) and refuse to start in prod without it.
- [ ] Password comparison isn't constant-time. argon2 verify fixes this.
- [ ] Login has no rate limiting or lockout
- [ ] The session cookie has no `Secure` flag and no expiry
- [ ] `std::sync::Mutex` around the DB connection is held in async handlers. The pool in Phase 3 fixes this.
- [ ] SVG uploads are allowed. SVGs can carry scripts (XSS when served from the same origin). ✅ Decided: **block SVG uploads**.
- [ ] No upload size limit configured in Rocket (`limits.file`), only in nginx
- [ ] ✅ Decided: `uploads/` stays **out of git** (add it to `.gitignore`; it's covered by backups), and `porto.html` moves to `context/reference/`
- [ ] Health check endpoint (`GET /healthz`, checks the DB) for monitoring and for the deploy script

## Housekeeping (sensible defaults, no decision needed)

- [ ] `rust-toolchain.toml` pins the Rust version, so the laptop, CI and VPS build with the same compiler
- [ ] `cargo audit` / `cargo deny` in CI for vulnerable or unmaintained dependencies. Dependabot (or Renovate) for weekly update PRs.
- [ ] Prod **Rocket `secret_key`** set via env (required for private cookies; Rocket refuses to start in release mode without it). Document generating it with `openssl rand -base64 32`.
- [ ] **Forgot-password recovery:** a `hoopoe-cms admin reset-password` CLI command (run over SSH) that sets a new hashed password and clears all sessions. There's no email reset flow, since there's only one admin.
- [ ] Session lifetime: 7 days, sliding (`SESSION_TTL_DAYS`). Logout and password changes invalidate all other sessions. Expired sessions are cleaned up periodically.
- [ ] **Security headers** (Rocket fairing or nginx): `Content-Security-Policy` (allow only self, the Bootstrap CDN and Google Fonts), `X-Content-Type-Options: nosniff`, `Referrer-Policy`, `X-Frame-Options: DENY`, and HSTS once HTTPS is confirmed
- [ ] **CSRF:** admin API calls require a JSON content type, plus `SameSite=Lax` and an origin check on state-changing requests. Document why this is enough for a cookie-auth admin.
- [ ] **Uptime monitoring:** a free external check (e.g. UptimeRobot or Healthchecks.io) on `/healthz`, alerting by email or Telegram
- [ ] Postgres tuned for a small VPS (`shared_buffers`, `max_connections` ≈ 10, pool size ≈ 4), with the settings documented in `deployment.md`
- [ ] `.editorconfig` (consistent indentation across Rust, HTML, CSS, JS and TOML)
- [ ] `CHANGELOG.md`, updated on each deploy (what changed for the site owner), plus git tags per release so `just rollback` and backups can name a version
- [ ] Favicon, `apple-touch-icon` and a web manifest generated from the logo
