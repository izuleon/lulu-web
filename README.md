# Hoopoe Pictures — portfolio site + CMS

Server-rendered portfolio website for **Hoopoe Pictures** (portrait &
visual storytelling studio, Jakarta) with a built-in admin for editing all
content, images, themes and history.

* **Rust** — Rocket 0.5, Diesel 2 (sync, `rocket_sync_db_pools`), Tera templates
* **PostgreSQL 16** — normalised content tables, JSONB revision history
* **Frontend** — Bootstrap 5.3 + native ES modules, **no build step**
  (Node is only used for the Playwright browser tests)
* **Images** — EXIF-corrected, metadata-stripped WebP variants with `srcset`

## Quick start

```bash
docker compose up -d db          # Postgres on 127.0.0.1:5432 (+ hoopoe_test DB)
cp .env.example .env             # then set ADMIN_PASSWORD
cargo run -- seed                # load seed/site_content.json into the empty DB
cargo run                        # = cargo run -- serve (runs migrations first)
```

* Site: <http://127.0.0.1:8000> · Admin: <http://127.0.0.1:8000/admin>
  (user `admin`, password from `ADMIN_PASSWORD` on first start)
* Styleguide (logged in): <http://127.0.0.1:8000/admin/styleguide>

With [`just`](https://github.com/casey/just) installed, `just` lists every
task (`just dev`, `just test`, `just lint`, `just e2e`, `just deploy`, …).

## CLI

```text
hoopoe-cms serve                         run the site (default)
hoopoe-cms migrate [--status|--revert]   database migrations
hoopoe-cms seed [--file F] [--force]     load content JSON (only into an empty DB unless --force)
hoopoe-cms export-json [--out F]         dump current content as JSON
hoopoe-cms export-sqlite DB [--out F]    read the legacy SQLite DB (one-time cutover)
hoopoe-cms images regenerate|orphans     rebuild WebP variants / find unused uploads
hoopoe-cms admin reset-password          set a new admin password (stdin or --password)
hoopoe-cms db reset --yes                wipe the local DB (refused in production)
cargo xtask backup|restore|deploy|rollback|errors|errors-remote|icons
```

## Tests

```bash
cargo test --workspace     # unit, doc, repo, HTTP, registry and CSS-lint tests
just e2e                   # Playwright (desktop + mobile) against a seeded server
```

Database tests create a throwaway database per test on `TEST_DATABASE_URL`
(defaults to the docker one) and skip with a notice if Postgres is down.

## Documentation

Everything lives in [`context/`](context/README.md): architecture, database,
errors, logging, images, themes, deployment, backup & restore, testing and
per-page docs. Contribution rules: [CONTRIBUTING.md](CONTRIBUTING.md).
Decisions made during the rebuild that may need a second look:
[suggested.md](suggested.md).
