# Decisions I made on your behalf (suggested.md)

`todo.md` was implemented on branch **`proper-website`**, locally only:
nothing was pushed, deployed, or run against the VPS. Wherever the todo
left a question open, or something came up during the work, I picked what
seemed best and recorded it below so you can review it. Each entry says
**what I chose**, **why**, and **how to change it**.

The big architectural choices (Postgres, Tera, themes, and so on) are in
[`context/decisions.md`](context/decisions.md). This file covers the
smaller judgement calls.

---

## Before you deploy: action items

1. **Hero image is not in git.** The seed's hero image is
   `/uploads/545ebc0a-….png`, which was uploaded through the old admin and is
   untracked, like about 25 other UUID-named uploads in your working copy. A
   fresh clone (and CI) shows the hero without its image. On the server the
   files exist already. To get prod files onto a new machine, use
   `cargo xtask backup` then `cargo xtask restore backups/<ts>`.
2. **nginx must send `X-Real-IP`.** The app reads the client IP from
   `X-Real-IP` (for the login rate limit). Without it, every visitor shares
   one rate-limit bucket. Add `proxy_set_header X-Real-IP $remote_addr;`
   (see `context/deployment.md`).
3. **Set production env vars** in the server's `.env`: `APP_ENV=production`,
   `DATABASE_URL`, `ADMIN_PASSWORD` (needed only until the first start),
   `SITE_URL=https://your-domain`, and `HSTS=true` once HTTPS works.
   `COOKIE_SECURE` defaults to true in production.
4. **The first cutover is manual**, once:
   `hoopoe-cms export-sqlite data/hoopoe.db --out seed/site_content.json`,
   then `hoopoe-cms seed`, then `hoopoe-cms images regenerate`. Steps are in
   `context/deployment.md`.
5. I haven't verified on a real VPS whether the server user can run
   `systemctl` (the deploy script uses `sudo -n` when not root). Run
   `just deploy` once with a terminal open to watch it.

---

## Build and tooling

| Decision | Why | To change |
|---|---|---|
| libpq is built **bundled without TLS** (`pq-sys` feature `bundled_without_openssl`) | The full `bundled` feature needs OpenSSL to compile, which failed on this Windows machine. The DB is on localhost, so TLS isn't needed. | If the DB ever moves off-box, switch the feature to `bundled` (needs OpenSSL dev libraries) or use the system libpq. |
| Toolchain pinned to **Rust 1.99.0** (`rust-toolchain.toml`) | Reproducible builds on dev, CI and the VPS. | Bump the file; CI reads the same version. |
| `just migration-new` uses a small **`hoopoe/diesel-cli` Docker image** | Building `diesel_cli` on Windows needs libpq/OpenSSL. | Install `diesel_cli` natively and edit the recipe. |
| `rusqlite` is kept behind the default feature **`legacy-sqlite`** | It's needed only for the one-time `export-sqlite` cutover. | After the cutover, remove the feature and the dependency. |
| **cargo-deny** runs in CI with a license allowlist (`deny.toml`) | Housekeeping item; it covers both audit and licenses. | Edit `deny.toml`. |
| CI has three jobs: **rust** (fmt, clippy, tests with Postgres, docs), **e2e** (Playwright) and **audit** | As listed in the todo. | `.github/workflows/ci.yml`. |

## Data model and content

| Decision | Why | To change |
|---|---|---|
| `save_site` **replaces all sections** in one transaction rather than syncing row by row | Simpler, and correct under reordering. At this scale it's instant. | Only needed if other tables ever reference section rows. |
| WorkItem `id` is replaced by a **`slug`**, taken from an explicit slug or generated from the title. Collisions get `-2`, `-3`. | Slugs become shareable `/work/<slug>` URLs. | Editing the slug field in the admin changes the URL, which breaks old links. |
| `modal_image` and `modal_images` are folded into **`images`** (main image first, duplicates removed). The modal shows all of them. | One list is simpler. Old JSON still loads, because the legacy fields are input-only. | — |
| Work **category keys can be edited** in the admin (new categories editor) | Before, the category list could only be changed through the DB. | — |
| Links and image URLs are validated: **`javascript:` and similar schemes are blocked** | This was an XSS risk. Allowed are `https://`, `http://`, `mailto:`, `tel:`, `/` and `#`. | `services/content.rs` (`is_safe_link`). |
| The `contact` anchor id is **reserved** | The static contact section uses `#contact`. | — |
| An empty DB serves **placeholder content in memory** and never writes it | The DB stays empty until you seed or save. | — |
| `seed --force` also **resets the admin password** from `ADMIN_PASSWORD` | Puts the site back to a known state in dev and e2e. | — |
| `ADMIN_PASSWORD` is **required when no admin exists**, in dev too. There is no default password. | The old default `hoopoe-admin` was a security hole. | — |
| The minimum password length went from **6 to 8** characters | Current baseline. | `auth/password.rs` `MIN_LEN`. |
| Mojibake (`â€”` → `—`, `Â©` → `©`) is **repaired** in the seed and automatically in `export-sqlite` | The live DB has double-encoded text, visible in the footer. | `services/seed.rs` `repair_mojibake`. |
| `db reset --yes` CLI added, and **refused in production** | Needed for e2e runs. | — |

## Auth and security

| Decision | Why | To change |
|---|---|---|
| The login form gained a **username** field (default `admin`) | Ready for more users; costs nothing now. | — |
| A wrong current password on change-password returns **401 `INVALID_CREDENTIALS`**, which does **not** log you out | A typo shouldn't end the session. | — |
| New error code **`SERVICE_UNAVAILABLE`** (503) for "DB down" | Lets the frontend say "try again" instead of "bug". | — |
| The login rate limit is **in memory**: 5 failures per 15 minutes per IP (`LOGIN_MAX_ATTEMPTS`, `LOGIN_WINDOW_MINUTES`) | There's one process, so in-memory is enough. It resets on restart. | Set it in `.env`. |
| Requests **without a known IP share one bucket** rather than being unlimited | Fail-safe if the nginx header is missing. | `auth/rate_limit.rs` `key()`. |
| Sessions slide: 7 days, **extended at most once per hour** | Avoids a DB write on every request. | `SESSION_TTL_DAYS`. |
| CSP allows **`style-src 'unsafe-inline'`** | Bootstrap components set inline styles (carousel, modal). Scripts stay strict, with no inline JS anywhere. | `fairings.rs`. |
| **SVG uploads blocked** (as decided in the todo); content is sniffed, not taken from the extension | SVGs can carry scripts. | — |

## Templates, pages and frontend

| Decision | Why | To change |
|---|---|---|
| Theme template overrides live in **`templates/themes/<id>/sections/`** rather than `static/themes/<id>/templates/` | Templates shouldn't be publicly downloadable from `/static`. | — |
| Custom Tera escaping that **doesn't escape `/`** | Tera's default turns `/` into `&#x2F;`, which broke URLs in `sitemap.xml`. `& < > " '` are still escaped, which is enough for text and quoted attributes. | `templates.rs` `escape_html`. |
| `responsive_image` takes a precomputed **`ImageView`** (src, srcset, width, height) instead of a URL | Templates can't query the DB. The page handler builds an `images` map once. | — |
| Images smaller than 480px get **one variant at their own width**. Legacy root uploads get variants named `<stem>-<w>.webp`. New uploads go to `uploads/originals/`. | No upscaling, and the old URLs keep working. | — |
| The admin shell is served **through a Tera template**, so it gets the active theme | The admin matches the chosen theme. | — |
| **History** and **Theme** are admin **tabs** next to the content tabs | Everything stays in one place. | — |
| Theme preview images are **SVG** (hand-made, not screenshots) | Small and crisp, and they don't need a running site to generate. | Replace `static/themes/*/preview.svg`. |
| The styleguide fixture lives in **`seed/styleguide.json`** | The same data feeds the page and the test that every section type appears. | — |
| PNG icons (`apple-touch-icon`, 192, 512) are **drawn by `cargo xtask icons`** from the favicon's shapes, with no SVG renderer | Avoids a heavy dependency. Rerun it if the logo changes, or replace the PNGs by hand. | `xtask/src/main.rs` `icons()`. |
| Card body text is **slightly brighter** than before | Contrast fix from the accessibility pass. This is the only visible design difference in the before/after screenshots (`e2e/screenshots-before/` vs `screenshots-after/`). | The `--color-text-soft` token. |
| Home page: **0.35 MB, 29 requests** (was 6.49 MB, 17 requests) | More requests come from split ES modules and per-section CSS. They're small and cacheable, and HTTP/2 through nginx makes this cheap. | Merge CSS/JS files if you want fewer requests. |

## Logging and errors

| Decision | Why | To change |
|---|---|---|
| Per-request tracing spans are skipped. **`request_id` is a field on each error event** instead. | Simpler, and every saved error line still carries the id shown to the user. | — |
| Rocket's own log lines are **excluded from the saved error file**, and capped at `warn` on the console unless `LOG_LEVEL` mentions `rocket` | Rocket logs "No matching routes" (a plain 404) at ERROR level, which would fill the owner's error log with noise. Our catchers log real errors once. | `logging.rs` `file_filter()` / `console_directives()`. |

## Deploy, backup and ops (`cargo xtask`)

| Decision | Why | To change |
|---|---|---|
| `vps.config.yaml` is read with a **tiny flat-YAML parser**, not a YAML crate | Only eight flat keys are needed. | Add `serde_yaml` if the file gets nested. |
| Deploy uses **`git merge --ff-only`** rather than `reset --hard` | It never silently throws away changes made on the server. If the server checkout has diverged, the deploy stops with an error. | — |
| The deploy keeps the binary at `target/release/hoopoe-cms`. It copies it to `.prev.pending` **before** the build and promotes that to `.prev` only after a successful build. | `.prev` is always a binary that ran. A failed build leaves everything untouched. | — |
| If **`migrate` fails** during deploy, the script puts the previous binary back and starts it | The site comes back up, still on the old schema. | — |
| `CARGO_BUILD_JOBS=1` is set automatically when the VPS has about 1 GB RAM or less | Avoids out-of-memory kills during the build (also add swap; see the deployment doc). | — |
| Backup streams **`pg_dump -Fc` and `tar czf` over ssh**, with no rsync. It reads `DATABASE_URL` from the server's `.env`. | Works from Windows with only OpenSSH and the built-in `tar`. | — |
| Restore uses a local `pg_restore` if available, **otherwise `docker compose exec db pg_restore`**. It asks for confirmation (`--yes` skips this) and refuses when `APP_ENV=production`. | Windows machines rarely have Postgres client tools installed. | — |
| **Uploads and git:** the Canva files already tracked **stay tracked**. Everything new under `uploads/` is ignored, as are `originals/` and `variants/`. | The todo says "uploads out of git". But `git rm --cached` would make the next `git pull` on the VPS **delete** those files from the live site. Ignoring new files is the safe version of that decision. | To fully untrack: take a backup, `git rm -r --cached uploads`, deploy, then restore uploads from the backup on the server. |

## Late fixes from the doc review

| Decision | Why | To change |
|---|---|---|
| `images orphans --delete` **never deletes files directly in `uploads/`**. They're listed as "unused legacy file" instead. | The seed (exported from your live DB) references only UUID re-uploads, so every tracked Canva file looks orphaned. Deleting them on the server would dirty the git checkout. | `services/uploads.rs` `find_orphans`. |
| "Has content" means **a `hero` row exists**, not a `site_settings` row | Choosing a theme on an empty DB created `site_settings`, after which `seed` skipped and the site rendered empty. Fixed, with a regression test in `tests/repo.rs`. | — |
| `docker/diesel-cli/Dockerfile` added. `just migration-new` and the new `just schema` build it automatically. | The image only existed on this machine. | — |
| `just db-reset` recipe added, and `just backup` passes its arguments through (`just backup --keep 10`) | Matches the docs. | — |

## Known gaps (left on purpose or for later)

* **Some handlers call repos directly** (theme set, image list, upload
  upsert, `ImageIndex::load`) instead of going through a service. They're
  thin one-liners. Move them into services if they grow.
* **`/healthz` returns `ok: true` in the body even when it sends 503.** Use
  the HTTP status (the deploy script does).
* **Restore's docker fallback assumes user/db `hoopoe`/`hoopoe`**, matching
  `docker-compose.yml`.
* **Variant file names use only the file stem**, so legacy `foo.png` and
  `foo.jpg` would collide. No such pair exists today.
* **The request id isn't a tracing span.** It's logged on request errors
  only; background-job errors have no id.
* **`site_settings.default_locale` is unused.** The `en` constant is used
  until a second language is added (see `context/i18n.md`).
* **The admin and styleguide UI are English-only**, without `t()`. Only
  public pages are translatable.
* **Not done from the todo:** Playwright visual snapshots per theme, a
  Playwright upload/carousel test, a dedicated test of the
  `responsive_image` macro output (it's covered indirectly by the HTTP
  page tests), a recorded Lighthouse score, and scheduled server-side
  backups.

## Tests

| Decision | Why | To change |
|---|---|---|
| Each DB test **creates and drops its own database** on `TEST_DATABASE_URL` (default: the docker `hoopoe_test` server) | Tests run in parallel without seeing each other's data. | — |
| DB tests **skip with a notice** when Postgres is down, unless `REQUIRE_DB_TESTS=1` (set in CI) | `cargo test` works out of the box on a fresh machine. | — |
| Playwright starts the app on **port 8099** against the **`hoopoe_test`** DB, which it **wipes** (`db reset`) and reseeds | Never touches your dev data. | `E2E_DATABASE_URL`, `E2E_PORT`. |
| The e2e console check **ignores missing `/uploads/` files** | Which uploads exist depends on the machine, not the code. Missing static assets and JS errors still fail the test. | `e2e/tests/console.spec.mjs`. |

---

## What was verified locally

* `cargo build`, `cargo clippy --workspace --all-targets -D warnings`,
  `cargo fmt --check`, and `cargo doc` with `-D warnings`: all clean.
* `cargo test --workspace`: unit, doc, repo (Postgres), HTTP (Postgres),
  registry, CSS-lint and xtask tests all pass.
* Playwright: 21 tests pass across desktop and mobile (home, filters,
  modal and shareable URL, work page, 404, admin login/save/validation/
  sections/history/theme/styleguide, no console errors).
* Ran `migrate`, `seed` and `images regenerate` (83 images) on the local
  copy. Manual smoke test of every route, plus upload, CSRF rejection,
  validation errors and SVG rejection.
* The Bootstrap SRI hashes match the CDN files.

## Not done or not verifiable here

* **Nothing was run against the VPS.** Deploy, rollback, backup and
  errors-remote are written and unit-tested for parsing and quoting, but
  haven't run for real.
* cargo-deny hasn't run locally (it isn't installed); it runs in CI.
* GitHub Actions hasn't run (nothing was pushed).
