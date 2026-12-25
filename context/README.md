Last verified: 2026-12-25

# hoopoe-cms: developer docs

Portfolio website and small CMS for **Hoopoe Pictures**, a portrait and visual-storytelling studio in Jakarta.

- **Public pages** (`/`, `/work/<slug>`) are rendered on the server with Tera, so search engines and link previews get real HTML.
- **Admin** (`/admin`) is a client-side app (native ES modules, no build step). It talks to the JSON API under `/api/admin/*`.
- **Content** is stored in normalised PostgreSQL tables. Every save also writes a JSONB snapshot, so you can undo it later.

This folder is the main documentation. The root [`README.md`](../README.md) is only a short overview that links here.

## Stack

| Layer | Choice |
|---|---|
| Web framework | Rocket 0.5 (`src/lib.rs` `build_rocket`) |
| Database | PostgreSQL 16, sync Diesel 2 via `rocket_sync_db_pools` |
| Templates | Tera, used directly (`src/templates.rs`) |
| Logging | `tracing` + `tracing-appender`. Only `ERROR` is saved to disk. |
| Frontend | Bootstrap 5.3 + native ES modules + plain CSS with design tokens. No Node needed to run the site. |
| Images | `image` + `webp`, which generate EXIF-stripped WebP variants |
| Ops scripts | `cargo xtask …` (cross-platform), wrapped by the `justfile` |
| Tests | `cargo test` (unit, doc, repo, HTTP, registry, CSS lint) and Playwright (`e2e/`) |

## Quick start (Windows PowerShell, macOS, Linux)

Prerequisites: Rust (`rustup` installs the version pinned in `rust-toolchain.toml` automatically), Docker, and optionally [`just`](https://github.com/casey/just). Setup details are in [development.md](development.md).

```bash
docker compose up -d db      # Postgres 16 on 127.0.0.1:5432 (creates hoopoe + hoopoe_test)
cp .env.example .env         # PowerShell: Copy-Item .env.example .env   then set ADMIN_PASSWORD (8+ chars)
just migrate                 # = cargo run -- migrate   (serve also migrates on start)
just seed                    # = cargo run -- seed      loads seed/site_content.json into the empty DB
just dev                     # = docker compose up -d db + cargo run -- serve
```

- Site: <http://127.0.0.1:8000>. Admin: <http://127.0.0.1:8000/admin>
- The admin login is `ADMIN_USERNAME` (default `admin`) / `ADMIN_PASSWORD` from `.env`. The user is created, hashed with argon2id, the first time `seed` or `serve` runs and finds no admin. There is **no default password**: if no admin exists and `ADMIN_PASSWORD` is unset, startup fails with a clear message. Forgot the password? Run `cargo run -- admin reset-password`.
- Without `just`, run the commands in the comments.

## Docs index

### Core (this folder)
| Doc | What's in it |
|---|---|
| [architecture.md](architecture.md) | Repo layout, request flow, layers, managed state, fairings, full route table, section registry |
| [database.md](database.md) | Tables and relations, migrations, seed/export, resetting, `psql`, Postgres tuning |
| [errors.md](errors.md) | Error types, the JSON error contract, every `ErrorCode`, catchers, frontend handling |
| [logging.md](logging.md) | "Only ERROR is saved", levels, rotation, `just errors`, tracing an Error ref |
| [testing.md](testing.md) | Test kinds, throwaway test DBs, how to run and write tests, CI |
| [development.md](development.md) | Local setup, env vars, `just` recipes, lints, rustdoc, troubleshooting |
| [content-history.md](content-history.md) | Revisions, retention, History tab, preview, restore |
| [i18n.md](i18n.md) | `t()` strings, `lang`, and the concrete plan for Indonesian under `/id` |
| [deployment.md](deployment.md) | VPS setup, systemd, nginx, `just deploy` / `just rollback` |
| [backup-and-restore.md](backup-and-restore.md) | `cargo xtask backup` / `restore`, what a backup contains |
| [images.md](images.md) | Upload pipeline, WebP variants, `responsive_image`, regenerate/orphans |
| [media-and-migration.md](media-and-migration.md) | How uploads relate to content, and the Canva migration (history) |
| [ui-and-design.md](ui-and-design.md) | Frontend structure, ES module rules, pill slider, API envelope |
| [themes.md](themes.md) | Design tokens, theme folders, creating and switching themes |
| [how-to-add-a-section-type.md](how-to-add-a-section-type.md) | End-to-end walkthrough for a new section type |
| [how-to-add-a-page.md](how-to-add-a-page.md) | Route, template, CSS/JS, meta tags, page doc, test |
| [decisions.md](decisions.md) | Why Postgres, sync Diesel, Tera, themes, build-on-VPS, and so on |

### Per-page docs ([`pages/`](pages/))
[home](pages/home.md), [work-detail](pages/work-detail.md), [admin](pages/admin.md), [styleguide](pages/styleguide.md), [error](pages/error.md). Each section type also has its own `static/sections/<type>/README.md`.

### Repo root
[README.md](../README.md) (overview), [CONTRIBUTING.md](../CONTRIBUTING.md) (layer rules, PR checklist), [CHANGELOG.md](../CHANGELOG.md) (what changed per deploy), [suggested.md](../suggested.md) (judgement calls made during the rebuild, worth reviewing), `reference/porto.html` (the original prototype, not a live page).

## Common tasks

| Task | Command / start here |
|---|---|
| Run the site locally | `just dev`, see [development.md](development.md) |
| Add a section type | [how-to-add-a-section-type.md](how-to-add-a-section-type.md) |
| Add a page | [how-to-add-a-page.md](how-to-add-a-page.md) |
| Add a migration | `just migration-new NAME`, see [database.md](database.md#migrations) |
| Reset the local DB | `cargo run -- db reset --yes` then `just seed`, see [database.md](database.md#resetting-the-local-database) |
| Write a test | [testing.md](testing.md#writing-a-new-http-test) |
| Add an error case | [errors.md](errors.md#adding-a-new-error) |
| Find the log line for an "Error ref" | [logging.md](logging.md#from-error-ref-to-log-line) |
| Create or change a theme | [themes.md](themes.md) |
| Regenerate image variants | `just images-regenerate`, see [images.md](images.md) |
| Undo a content change | Admin, History tab, see [content-history.md](content-history.md) |
| Deploy / roll back | `just deploy` / `just rollback`, see [deployment.md](deployment.md) |
| Back up prod | `just backup`, see [backup-and-restore.md](backup-and-restore.md) |
| Get prod data on your machine | `just restore backups/<timestamp>`, see [backup-and-restore.md](backup-and-restore.md) |
| Read prod errors | `just errors-remote`, see [logging.md](logging.md) |
| Build API docs | `just doc`, see [development.md](development.md#rustdoc) |
