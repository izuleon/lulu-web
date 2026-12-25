Last verified: 2026-12-25

# Testing

## Quick reference

```bash
docker compose up -d db          # once; DB tests need it (they skip otherwise)
cargo test --workspace           # = just test: unit + doc + repo + HTTP + registry + CSS lint
just lint                        # fmt --check + clippy -D warnings + CSS lint
just e2e                         # Playwright (needs Node 18+)
```

## Test kinds

| Kind | Where | Needs DB? | What it covers |
|---|---|---|---|
| Unit | `#[cfg(test)] mod tests` next to the code in `src/` | no | Error to status/code mapping and "500 never leaks", config parsing and redaction, content normalise/validate/slugify (with an in-memory `FakeRepo`), "a DB error never seeds over content", password rules + argon2 round-trip, rate limiter, upload sniffing/variants/EXIF/limits, logging filter, theme loader, locale parsing, page helpers |
| Doc | `///` examples (`response.rs`, `services/content.rs` `slugify`, `templates.rs` `escape_html`) | no | Examples in the API docs stay correct |
| Repo | `tests/repo.rs` | **yes** | `save_site` → `load_site` round-trip, reordering/removing sections, revision pruning, active theme, users and sessions, seed → export round-trip |
| HTTP | `tests/http.rs` | **yes** | The real app in-process (`rocket::local::blocking::Client`): health, placeholder on an empty DB, pages + 404s (HTML vs JSON), security headers, auth/login/logout/rate limit, save validation + revisions, restore + preview, CSRF/non-JSON rejection, change password, HTML escaping, theme switch, upload (variants, SVG rejected) |
| Registry | `tests/registry.rs` | no | Every section type has all its pieces ([architecture.md](architecture.md#section-registry)), every template parses, every `t(key=…)` exists in `locales/en.toml`, shipped themes are valid |
| CSS lint | `tests/css_lint.rs` (`just lint-css`) | no | CSS outside `static/themes/` uses only tokens: no raw hex/rgb colours, no font names |
| Browser | `e2e/tests/*.spec.mjs` (Playwright) | yes (its own) | Home (render, filters, modal + URL, Escape), work detail, themed 404, admin (wrong password, edit → save → public page, field errors, add section, history restore, theme switch + preview, styleguide), no console errors or missing assets on `/` and `/admin`. Projects: desktop + mobile (admin specs run on desktop only). |

## How the test database works

Implemented in `tests/common/mod.rs`:

- `TEST_DATABASE_URL` names a Postgres **server** to connect to. It defaults to `postgres://hoopoe:hoopoe@127.0.0.1:5432/hoopoe_test` (docker-compose creates `hoopoe_test`), and `.env` is read if present.
- Each `TestDb::new()` runs `CREATE DATABASE hoopoe_t_<uuid>` on that server, runs all migrations, and `DROP DATABASE … WITH (FORCE)` on `Drop`. Each test gets its own empty DB, so tests run **in parallel** without seeing each other's data.
- **If Postgres is unreachable**, the test prints `SKIPPED: Postgres not reachable …` and returns early, so it counts as passed. Then `cargo test` passes on a machine without Docker, but the DB tests didn't actually run. Look for `SKIPPED` in the output (`cargo test -- --nocapture`).
- **`REQUIRE_DB_TESTS=1`** makes an unreachable DB a hard failure. CI sets this. Set it locally when you want to be sure:
  ```bash
  REQUIRE_DB_TESTS=1 cargo test --workspace             # bash
  $env:REQUIRE_DB_TESTS='1'; cargo test --workspace     # PowerShell
  ```
- If the run crashes, leftover `hoopoe_t_*` databases can remain. They are harmless. Remove them with `docker compose down -v` (wipes the dev DB too) or drop them in `psql`.

## Running a subset

```bash
cargo test --lib                              # unit tests only (no DB)
cargo test --doc                              # doc tests
cargo test --test http                        # one integration file
cargo test --test http login_                 # tests whose name contains "login_"
cargo test --lib services::content            # unit tests in one module
cargo test --test repo -- --nocapture         # show println/SKIPPED output
cargo test -p xtask                           # xtask's own unit tests
```

## Test helpers (`tests/common/mod.rs`)

| Helper | Does |
|---|---|
| `TestDb::new() -> Option<TestDb>` | Fresh migrated DB, or `None` if skipped. `.conn()` gives a `PgConnection`. |
| `test_client() -> Option<TestApp>` | Fresh DB + `admin` user (password `ADMIN_PASSWORD` = `test-password-123`) + the full Rocket app built with `build_rocket` (repo templates/static/locales, temp uploads dir, `SITE_URL=https://example.test`). `TestApp { client, db, uploads }`. |
| `login_as_admin(&client)` | Logs in. The client keeps the cookie. |
| `seed_minimal(&db)` | Seeds the shipped `seed/site_content.json` (force) |
| `json(response)` | Parses the body as `serde_json::Value` (panics with the body if it isn't JSON) |
| `test_config(&db, uploads)` | The `AppConfig` used by `test_client`, for custom setups |
| `root()` | Repo root path |

## Writing a new HTTP test

Add it to `tests/http.rs`, which already has the `app_or_skip!()` macro:

```rust
#[test]
fn renaming_hero_shows_on_home() {
    let app = app_or_skip!();            // returns early if no Postgres
    seed_minimal(&app.db);
    login_as_admin(&app.client);

    let mut content = get_content(&app.client);          // helper in http.rs
    content["hero"]["title_line1"] = "New title".into();
    let (status, body) = put_content(&app.client, &content);
    assert_eq!(status, Status::Ok, "{body}");

    let html = app.client.get("/").dispatch().into_string().unwrap();
    assert!(html.contains("New title"));
}
```

Tips:
- For error cases, assert on both the status and `json(res)["error"]["code"]`. Codes are the contract ([errors.md](errors.md)).
- Write requests need `ContentType::JSON`, or they get 415. To test CSRF, add an `Origin` header that differs from `Host`.
- To check the DB directly, use `app.db.conn()` with the repo traits (`ContentRepo`, …).
- In a new test *file*, add `mod common;` and copy the `app_or_skip!` / `db_or_skip!` macro.

## What every change should include

| Change | Tests |
|---|---|
| New validation rule | Unit test in the service + one HTTP test for the `VALIDATION_FAILED` field path |
| New endpoint | HTTP tests: happy path, unauthenticated (401 `UNAUTHORIZED`), bad input |
| New repo method / migration | Repo test in `tests/repo.rs` |
| New `AppError` variant / code | Update `all_variants()` in `src/error.rs` tests |
| New section type | `tests/registry.rs` passes (it tells you what's missing) |
| New template string | Key in `locales/en.toml` (the registry test enforces this) |
| New CSS | `just lint-css` passes |
| UI behaviour | A Playwright spec in `e2e/tests/` |

## Playwright (e2e)

- `just e2e` runs `npm ci`, `npx playwright install chromium` and `npx playwright test` in `e2e/`.
- `e2e/playwright.config.mjs` starts the app itself with `cargo run -q -- db reset --yes && … seed --force && … serve` on port `E2E_PORT` (default 8099), and waits for `/healthz`. The first run compiles, so allow a few minutes.
- The database is `E2E_DATABASE_URL`, default `postgres://hoopoe:hoopoe@127.0.0.1:5432/hoopoe_test`. **It is wiped on every run**, so never point it at data you care about. The admin password is `E2E_ADMIN_PASSWORD` (default `e2e-password-123`). Logs and uploads go to `target/e2e-logs` and `target/e2e-uploads`.
- Runs serially (one worker, shared server). Traces are kept on failure: `npx playwright show-report`.

## CI (`.github/workflows/ci.yml`)

Runs on pushes to `master` and on every PR. `RUSTFLAGS=-D warnings`.

| Job | Steps |
|---|---|
| `rust` | Postgres 16 service (`hoopoe_test`), `TEST_DATABASE_URL`, `REQUIRE_DB_TESTS=1`. Then `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `cargo doc --no-deps --document-private-items` with `RUSTDOCFLAGS=-D warnings` |
| `e2e` (after `rust`) | Postgres service, Node 22, `cargo build`, `npm ci`, `npx playwright install --with-deps chromium`, `npx playwright test`. Uploads `playwright-report` on failure. |
| `audit` | `cargo-deny` (advisories, licenses, bans, sources; config in `deny.toml`) |
