# Task runner: https://github.com/casey/just  (`just` lists recipes)
# Every recipe is a thin wrapper, so you can also run the command by hand.

set dotenv-load := true
set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

default:
    @just --list

# Start Postgres (docker) and run the app with template auto-reload
dev:
    docker compose up -d db
    cargo run -- serve

# Unit + repo + HTTP + doc tests (needs `docker compose up -d db` for DB tests)
test:
    cargo test --workspace

# Playwright browser tests against a freshly seeded local server
e2e:
    cd e2e; npm ci; npx playwright install chromium; npx playwright test

# Build API docs (warnings are errors) and open them
doc:
    cargo doc --no-deps --document-private-items --open

fmt:
    cargo fmt --all

# rustfmt check + clippy with warnings as errors + CSS token lint
lint:
    cargo fmt --all -- --check
    cargo clippy --workspace --all-targets -- -D warnings
    just lint-css

# CSS outside static/themes/ must use design tokens (no raw colours/fonts)
lint-css:
    cargo test --test css_lint

migrate:
    cargo run -- migrate

# Create a new empty migration: just migration-new add_foo_table
migration-new NAME:
    docker build -q -t hoopoe/diesel-cli docker/diesel-cli
    docker run --rm -v "{{justfile_directory()}}:/app" -w /app hoopoe/diesel-cli diesel migration generate {{NAME}}

# Regenerate src/db/schema.rs from the migrations (against the local docker DB)
schema:
    docker build -q -t hoopoe/diesel-cli docker/diesel-cli
    docker run --rm -v "{{justfile_directory()}}:/app" -w /app hoopoe/diesel-cli diesel print-schema --database-url postgres://hoopoe:hoopoe@host.docker.internal:5432/hoopoe -o src/db/schema.rs

# Wipe the local DB and re-run migrations (refused in production)
db-reset:
    cargo run -- db reset --yes

# Load seed/site_content.json into an empty DB (`cargo run -- seed --force` to overwrite)
seed:
    cargo run -- seed

# Dump the current DB content to seed/site_content.json
export-json:
    cargo run -- export-json --out seed/site_content.json

# Rebuild WebP variants for every upload (EXIF orientation applied, metadata stripped)
images-regenerate:
    cargo run -- images regenerate

# Prod DB + uploads + logs → backups/<timestamp>/  (just backup --keep 10)
backup *ARGS:
    cargo xtask backup {{ARGS}}

# A backup folder → local Postgres + uploads/
restore DIR:
    cargo xtask restore {{DIR}}

# Last 100 lines of today's local error log
errors:
    cargo xtask errors

# Same, on the VPS (vps.config.yaml)
errors-remote:
    cargo xtask errors-remote

# Deploy pushed master: build on the VPS, migrate, restart, health-check
deploy:
    cargo xtask deploy --branch hoopoepictures

# Delete images on the VPS that no content or revision uses (asks first)
cleanup-images:
    cargo xtask cleanup-images

# Put the previous binary back and restart
rollback:
    cargo xtask rollback
