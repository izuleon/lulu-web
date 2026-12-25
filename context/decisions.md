Last verified: 2026-12-25

# Decisions

Short records of the key choices and why. Smaller judgement calls made
while implementing (and worth a second look) are in
[`../suggested.md`](../suggested.md).

| # | Decision | Why | Alternatives rejected |
|---|---|---|---|
| 1 | **PostgreSQL** instead of SQLite | Real migrations, concurrent access without a global mutex, `pg_dump` backups, JSONB for history, room to grow (multiple admins, i18n). | SQLite: fine for reads, but the old app held a `Mutex<Connection>` across async handlers and had no migrations. |
| 2 | **Sync Diesel** via `rocket_sync_db_pools` | Mature, compile-time-checked queries; the site has tiny traffic, so a blocking pool (r2d2) run on Rocket's blocking threads is simpler than async Diesel. | `diesel-async`, `sqlx`: more moving parts for no measurable gain here. |
| 3 | **Normalised tables** (sections, works, work_images, …) instead of one JSON blob | Validation and constraints in the DB, per-item queries (`/work/<slug>`, sitemap), safe migrations of individual fields. | Keeping `content_json`: easy but untyped, no constraints, all-or-nothing writes. |
| 4 | **Tera server-side rendering** for public pages | SEO and link previews see real content; works without JS; faster first paint. The admin stays a JS app. | Client-side rendering from `/api/content` (the old way). |
| 5 | Tera used **directly**, not `rocket_dyn_templates` | Real render error messages (with the failing template) and runtime checks for theme override templates. | `rocket_dyn_templates` hides errors behind a generic 500. |
| 6 | **Single admin user** (table supports more) | Only one person edits the site. `admin_users` already has `username`, so adding users later is a UI change only. | Roles/permissions now: YAGNI. |
| 7 | **Build on the VPS** for deploys | No cross-compilation toolchain needed on Windows; the VPS already has Rust. The old binary keeps serving during the build; a failed build never stops the site. | Building in CI and uploading: needs matching glibc/target and artifact storage. |
| 8 | **WebP variants** (480/960/1600/2400) with `srcset` | Home page from 6.49 MB to 0.35 MB. Originals are kept, so variants can always be regenerated. | On-the-fly resizing: CPU on a small VPS, cache complexity. |
| 9 | **Content history as JSONB snapshots** | One row per save, trivially restorable/previewable, survives schema changes better than per-table audit logs. Pruned to `CONTENT_REVISIONS_KEEP`. | Per-row audit triggers: complex to restore. |
| 10 | **English only, i18n-ready** | Only English content today; `t()` + `locales/en.toml` + `lang` mean adding Indonesian at `/id/…` later doesn't touch templates. See [i18n.md](i18n.md). | Full bilingual content now: doubles the editor work. |
| 11 | **Token-based themes** | Every colour/font/radius is a CSS custom property; a theme is a folder with `theme.toml` + `tokens.css` (+ optional overrides). The CSS lint test keeps raw colours out of shared CSS. | Separate stylesheets per theme: drift. |
| 12 | **Only `ERROR` logs are saved** to disk | The owner reads one small file; prod stdout/journald stays quiet. Each error has a request id shown to the user as "Error ref". See [logging.md](logging.md). | Saving info/warn: noise, disk use on a small VPS. |
| 13 | **No frontend build step** | Native ES modules + Bootstrap from a CDN with SRI. Node is only needed for Playwright tests. | Vite/webpack: a toolchain to maintain for a few KB of JS. |
| 14 | **`xtask`** for scripts | Cross-platform (works on Windows without bash/rsync/make); `justfile` recipes are thin wrappers. | Shell scripts: break on Windows. |
| 15 | **Random session token, only its SHA-256 stored**; plain cookie | A DB leak doesn't reveal usable sessions; no Rocket `secret_key` to manage. `HttpOnly`, `SameSite=Lax`, `Secure` in prod, 7-day sliding expiry. | Rocket private cookies: requires managing `secret_key` and gives no server-side revocation. |
| 16 | **CSRF**: JSON-only bodies + Origin / `Sec-Fetch-Site` check on unsafe methods | HTML forms can't send `application/json`; the origin check covers the rest without tokens in every request. | Synchronizer tokens: more frontend plumbing for the same protection here. |
