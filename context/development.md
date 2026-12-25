Last verified: 2026-12-25

# Development

## Prerequisites

| Tool | Why | Install |
|---|---|---|
| **Rust** via `rustup` | Builds the app. The version is pinned in `rust-toolchain.toml` (currently `1.99.0` + rustfmt + clippy), and `rustup` installs it on the first `cargo` command in the repo. | <https://rustup.rs> |
| **Docker** (Desktop on Windows/macOS) | Local Postgres 16 (`docker-compose.yml`) and the `hoopoe/diesel-cli` image for new migrations | <https://docs.docker.com/get-docker/> |
| **just** (optional but recommended) | Runs the recipes in `justfile`. Without it, run the command shown in each recipe. | `cargo install just`, `winget install Casey.Just`, `brew install just` |
| **Node 18+** (optional) | Only for Playwright tests in `e2e/`. Not needed to run the site. | <https://nodejs.org> |
| C toolchain | libpq is compiled from source (`pq-sys` `bundled_without_openssl`), so you don't need a system libpq or OpenSSL | Windows: "Desktop development with C++" (MSVC build tools). macOS: `xcode-select --install`. Linux: `build-essential` |

## First-time setup

```bash
git clone <repo> && cd <repo>
docker compose up -d db        # creates databases hoopoe + hoopoe_test (first start only)
cp .env.example .env           # PowerShell: Copy-Item .env.example .env
# edit .env: set ADMIN_PASSWORD (min 8 chars)
just seed                      # migrates and loads seed/site_content.json, creates the admin
just dev                       # http://127.0.0.1:8000  /  /admin
```

Uploads are not in git, so a fresh clone shows the content without most images. To get prod data and images, see [backup-and-restore.md](backup-and-restore.md) (`just backup`, then `just restore backups/<timestamp>`).

## Daily workflow

1. `just dev`: starts the DB container if needed, then `cargo run -- serve` (runs migrations and starts the server).
2. Edit code. Rust changes need a restart (Ctrl+C, `just dev`). For automatic restarts use `cargo install cargo-watch`, then `cargo watch -x "run -- serve"`.
3. Templates (`templates/**`) **reload on every request** whenever `APP_ENV` is not `production`, so just refresh the browser. CSS/JS in `static/` is served from disk. Refresh, or hard-refresh, since `/static` has a 1 h `Cache-Control`.
4. Before committing: `just fmt`, `just lint`, `just test`.

## Environment variables

Every variable with its default is in [`.env.example`](../.env.example), which is the reference. Parsing is in `src/config.rs`. In development `.env` is loaded with `dotenvy`. In production systemd's `EnvironmentFile=` provides the same variables. Empty values count as unset. An invalid value stops startup with a message naming the variable.

| Variable | Default | Required in prod? | Notes |
|---|---|---|---|
| `APP_ENV` | `development` | set to `production` | Production means secure cookies by default, console level `error`, and no template reload. `db reset` is refused. |
| `DATABASE_URL` | none | **yes** | Required everywhere |
| `TEST_DATABASE_URL` | docker `hoopoe_test` | no | Server used by `cargo test` ([testing.md](testing.md)) |
| `DB_POOL_SIZE` | `4` | | See [database.md](database.md#postgres-tuning-for-a-small-vps) |
| `APP_ADDRESS` / `APP_PORT` | `127.0.0.1` / `8000` | | Keep 127.0.0.1 behind nginx |
| `SITE_URL` | `http://127.0.0.1:<port>` | **yes** (`https://…`) | Absolute URLs in sitemap / OpenGraph |
| `ADMIN_USERNAME` | `admin` | | |
| `ADMIN_PASSWORD` | none | until the admin exists | Used only to create the admin if none exists (and by `seed --force`). Min 8 chars. |
| `SESSION_TTL_DAYS` | `7` | | Sliding, ≥ 1 |
| `COOKIE_SECURE` | `true` in prod, `false` in dev | | |
| `UPLOADS_DIR` / `STATIC_DIR` / `TEMPLATES_DIR` / `LOCALES_DIR` / `LOGS_DIR` | `uploads` / `static` / `templates` / `locales` / `logs` | | Relative to the working directory |
| `LOG_LEVEL` | `info` dev, `error` prod | | Console only. Falls back to `RUST_LOG`. See [logging.md](logging.md). |
| `LOG_FORMAT` | `pretty` | | `pretty` or `json` (saved log) |
| `LOG_RETENTION_DAYS` | `30` | | Daily error-log files kept |
| `UPLOAD_MAX_MB` | `25` | | Also sets Rocket's `file` limit. Keep nginx `client_max_body_size` at least this. |
| `IMAGE_MAX_PIXELS` | `60000000` | | Decompression-bomb guard |
| `CONTENT_REVISIONS_KEEP` | `100` | | ≥ 1, see [content-history.md](content-history.md) |
| `LOGIN_MAX_ATTEMPTS` / `LOGIN_WINDOW_MINUTES` | `5` / `15` | | Per-IP login rate limit |
| `HSTS` | `false` | `true` once HTTPS works | |

Playwright has its own variables (`E2E_PORT`, `E2E_DATABASE_URL`, `E2E_ADMIN_PASSWORD`), described in [testing.md](testing.md#playwright-e2e).

## justfile recipes

`just` (no arguments) lists them. On Windows, recipes run in PowerShell. `.env` is loaded into recipe environments (`set dotenv-load`).

| Recipe | Runs | Notes |
|---|---|---|
| `just dev` | `docker compose up -d db` + `cargo run -- serve` | |
| `just test` | `cargo test --workspace` | DB tests skip without Postgres |
| `just e2e` | `npm ci`, `playwright install chromium`, `playwright test` in `e2e/` | Wipes `E2E_DATABASE_URL` |
| `just doc` | `cargo doc --no-deps --document-private-items --open` | |
| `just fmt` | `cargo fmt --all` | |
| `just lint` | fmt check + `clippy --workspace --all-targets -D warnings` + `lint-css` | Same as CI |
| `just lint-css` | `cargo test --test css_lint` | |
| `just migrate` | `cargo run -- migrate` | |
| `just migration-new NAME` | `diesel migration generate NAME` in the `hoopoe/diesel-cli` image | See [database.md](database.md#migrations) |
| `just seed` | `cargo run -- seed` | Use `cargo run -- seed --force` to overwrite |
| `just export-json` | `cargo run -- export-json --out seed/site_content.json` | |
| `just images-regenerate` | `cargo run -- images regenerate` | [images.md](images.md) |
| `just backup` / `just restore DIR` | `cargo xtask backup` / `restore DIR` | [backup-and-restore.md](backup-and-restore.md) |
| `just errors` / `just errors-remote` | `cargo xtask errors` / `errors-remote` | [logging.md](logging.md) |
| `just deploy` / `just rollback` | `cargo xtask deploy` / `rollback` | [deployment.md](deployment.md) |

Other useful commands without a recipe: `cargo run -- db reset --yes`, `cargo run -- admin reset-password`, `cargo run -- migrate --status`, `cargo run -- images orphans`, `cargo xtask icons`.

## Code style and lints

- `rustfmt.toml`: edition 2021, `max_width = 100`. Run `just fmt`.
- `src/lib.rs` sets:
  - `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]`, allowed under `cfg(test)`. `clippy.toml` also allows them in tests. Handle errors with `?` and a typed error / `anyhow::Context` ([errors.md](errors.md)).
  - `#![warn(missing_docs)]`: every public item needs a `///` doc comment. CI turns warnings into errors (`RUSTFLAGS=-D warnings`), so a missing doc fails CI.
  - `#![deny(rustdoc::broken_intra_doc_links)]`
- `clippy.toml`: `too-many-arguments-threshold = 9` (Rocket handlers take many guards).
- `.editorconfig` keeps indentation consistent across Rust, HTML, CSS, JS and TOML.
- Layer rules (handler → service → repo) are in [architecture.md](architecture.md#layer-rules) and [CONTRIBUTING.md](../CONTRIBUTING.md).
- Frontend: no inline JS, no `window` globals, CSS uses tokens only ([ui-and-design.md](ui-and-design.md), [themes.md](themes.md)).

## Rustdoc

```bash
just doc                                                  # builds and opens target/doc/hoopoe_cms/index.html
cargo doc --no-deps --document-private-items              # build only
```

CI builds the docs with `RUSTDOCFLAGS=-D warnings`. Start reading at the crate page: it shows the request flow and links to `build_rocket`, `routes` and `services::content`. Doc examples (`///` with code) run as tests in `cargo test`.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `failed to connect to the database at postgres://hoopoe:***@127.0.0.1:5432/hoopoe (is it running?…)` | `docker compose up -d db`, then `docker compose ps` should show it healthy |
| `missing required environment variable DATABASE_URL` | No `.env` file. Run `cp .env.example .env`. |
| `no admin user exists and ADMIN_PASSWORD is not set` | Set `ADMIN_PASSWORD` in `.env` (8+ chars), or run `cargo run -- admin reset-password` |
| Port 8000 already in use | Stop the other process, or set `APP_PORT=8001` (and `SITE_URL`) in `.env`. Windows: `Get-NetTCPConnection -LocalPort 8000`. Linux/macOS: `lsof -i :8000`. |
| Port 5432 in use (a local Postgres) | Stop it, or change the port mapping in `docker-compose.yml` and the URLs in `.env` |
| `migration failed` / schema mismatch after switching branches | Locally: `cargo run -- db reset --yes` then `just seed`. To inspect: `cargo run -- migrate --status`. |
| `hoopoe_test` does not exist | The init script only runs on a fresh volume. Run `docker compose exec db createdb -U hoopoe hoopoe_test`, or `docker compose down -v` then `up -d db`. |
| Tests print `SKIPPED: Postgres not reachable` | Start the DB. Use `REQUIRE_DB_TESTS=1` to make that an error. |
| `log directory logs is not writable` | Fix permissions or set `LOGS_DIR` |
| Template edit doesn't show | Check `APP_ENV` isn't `production`. A template syntax error appears in the console/log as a 500 with the Tera message. |
| Build fails compiling `pq-sys` on Windows | Install the MSVC C++ build tools |
