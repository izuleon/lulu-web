Last verified: 2026-12-25

# Deployment

The site is one Rust binary (`hoopoe-cms`) plus PostgreSQL, the `static/`,
`templates/` and `locales/` folders, and a runtime `uploads/` folder. It runs on
a small Ubuntu VPS behind nginx. **We build on the VPS** (`just deploy`), so the
server needs a Rust toolchain and a git checkout of this repo.

Everything machine-specific (host, SSH user and key, remote folder, branch,
systemd service name, app port) lives in `vps.config.yaml` at the repo root.
That file is gitignored. Ask the owner for a copy and **never commit it**.
The keys `cargo xtask` reads are `ip`, `port`, `user`, `ssh_key`,
`remote_dir`, `branch` (default `master`), `service_name` (default `hoopoe`)
and `app_port` (default `8000`).

In the examples below, `/root/lulu-website` stands for `remote_dir` and
`hoopoe-cms` stands for `service_name`. Use the values from your
`vps.config.yaml`.

## VPS layout

```
/root/lulu-website/                 git checkout (remote_dir)
├── .env                            production settings, chmod 600, not in git
├── target/release/hoopoe-cms       the running binary
├── target/release/hoopoe-cms.prev  previous binary, kept by `just deploy` for rollback
├── static/ templates/ locales/     served/loaded relative to the working directory
├── uploads/                        runtime data: originals/, variants/, legacy files
└── logs/error.YYYY-MM-DD.log       saved error log (ERROR level only)
/etc/systemd/system/hoopoe-cms.service
/etc/nginx/sites-available/<site>
```

`target/` stays between deploys, so dependency builds are reused. Never edit
tracked files on the server. `git merge --ff-only` will refuse to run if you do.
`uploads/` is not in git; deploy snapshots it around the merge anyway.

### The three everyday scripts (Windows PowerShell, from the repo root)

| Script | What it does |
|---|---|
| `.\scripts\deploy.ps1` | Deploys the latest **pushed** `master` (refuses if local `master` has unpushed commits). Same as `just deploy`. |
| `.\scripts\backup.ps1 [-Keep N]` | Production DB (`pg_dump`) + uploads + logs → `.\backups\<timestamp>\`. See [backup-and-restore.md](backup-and-restore.md). |
| `.\scripts\cleanup-images.ps1 [-Yes]` | Lists images on the server that no content or revision uses, asks, deletes them. See [images.md](images.md#images-orphans---delete). |

## One-time server setup

### Packages, Rust and swap

```bash
apt update && apt install -y build-essential git curl nginx postgresql certbot python3-certbot-nginx
curl --proto '=https' -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
# rust-toolchain.toml pins the compiler version; rustup installs it on the first build.
```

You don't need system libpq or OpenSSL. `pq-sys` compiles libpq from source
without TLS, which is why the database must be reached over localhost.

A 2 GB swap file stops the release build from running out of memory on a
1 GB machine. Set it up once:

```bash
fallocate -l 2G /swapfile && chmod 600 /swapfile && mkswap /swapfile && swapon /swapfile
echo '/swapfile none swap sw 0 0' >> /etc/fstab
echo 'vm.swappiness=10' > /etc/sysctl.d/99-swappiness.conf && sysctl --system
```

`just deploy` also sets `CARGO_BUILD_JOBS=1` when the machine has about 1 GB of RAM
or less. The release profile in `Cargo.toml` uses `codegen-units = 4` and thin LTO
to limit memory use.

### PostgreSQL

Create a user and a database. Postgres only listens on localhost by default,
so keep it that way.

```bash
sudo -u postgres psql -c "CREATE USER hoopoe WITH PASSWORD '<strong-password>';"
sudo -u postgres psql -c "CREATE DATABASE hoopoe OWNER hoopoe;"
```

To tune Postgres for a small VPS, edit `/etc/postgresql/<version>/main/postgresql.conf`
and then run `systemctl restart postgresql`:

```ini
listen_addresses = 'localhost'
max_connections = 10          # pool (4) + migrate/CLI + pg_dump + psql + session cleanup
shared_buffers = 128MB
effective_cache_size = 256MB
work_mem = 4MB
maintenance_work_mem = 64MB
```

Set `DB_POOL_SIZE=4` in `.env`. Postgres reserves 3 of `max_connections` for
superusers, so 10 leaves room for the pool plus one-off commands.

### `.env` (production settings)

Copy `.env.example` to `/root/lulu-website/.env`, run `chmod 600 .env`, and set at least:

| Variable | Production value | Why |
|---|---|---|
| `APP_ENV` | `production` | secure cookies by default, console log level `error` |
| `DATABASE_URL` | `postgres://hoopoe:<pw>@127.0.0.1:5432/hoopoe` | no TLS, so localhost only |
| `DB_POOL_SIZE` | `4` | matches `max_connections` above |
| `APP_ADDRESS` / `APP_PORT` | `127.0.0.1` / same as `app_port` | only nginx may reach the app (see X-Real-IP below) |
| `SITE_URL` | `https://<domain>` | sitemap, canonical and OpenGraph URLs |
| `ADMIN_USERNAME` / `ADMIN_PASSWORD` | your choice, at least 8 chars | only used to create the admin if none exists |
| `COOKIE_SECURE` | leave unset (defaults to `true` in production) | `serve` warns if it is `false` |
| `HSTS` | `true`, **once HTTPS works** | sends `Strict-Transport-Security` |
| `UPLOAD_MAX_MB` | `25` | must match nginx `client_max_body_size` |

Leave `LOG_LEVEL` unset in production. The default `error` keeps journald from
storing info/warn noise. Keep values unquoted, because systemd's
`EnvironmentFile=` and dotenv treat quotes slightly differently. Every
variable and its default is listed in `.env.example` and `src/config.rs`.

### systemd unit

Create `/etc/systemd/system/hoopoe-cms.service`. The file name must match
`service_name`:

```ini
[Unit]
Description=Hoopoe Pictures CMS
After=network.target postgresql.service
Wants=postgresql.service

[Service]
WorkingDirectory=/root/lulu-website
EnvironmentFile=/root/lulu-website/.env
ExecStart=/root/lulu-website/target/release/hoopoe-cms serve
Restart=always
RestartSec=3

[Install]
WantedBy=multi-user.target
```

```bash
systemctl daemon-reload && systemctl enable --now hoopoe-cms
```

`WorkingDirectory` matters because `static/`, `templates/`, `uploads/` and
`logs/` are relative paths. `serve` runs pending migrations and creates the
admin user (from `ADMIN_PASSWORD`) if none exists. The deploy script runs
`systemctl` directly when it connects as root, and through `sudo -n` otherwise.

### nginx reverse proxy and certbot

```nginx
server {
    server_name example.com www.example.com;

    # UPLOAD_MAX_MB (25) + 1 MB for the multipart envelope. Rocket's own limits
    # are set from the same variable: limits.file = UPLOAD_MAX_MB,
    # limits.data-form = UPLOAD_MAX_MB + 1 MiB (src/lib.rs).
    client_max_body_size 26M;

    location / {
        proxy_pass http://127.0.0.1:8000;
        proxy_set_header Host              $host;
        proxy_set_header X-Real-IP         $remote_addr;   # the app reads this
        proxy_set_header X-Forwarded-Host  $host;          # used by the CSRF origin check
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header X-Forwarded-For   $proxy_add_x_forwarded_for;
    }
}
```

```bash
ln -s /etc/nginx/sites-available/<site> /etc/nginx/sites-enabled/
nginx -t && systemctl reload nginx
certbot --nginx -d example.com -d www.example.com
```

Why the headers matter:

- **`X-Real-IP`.** Rocket is configured with `ip_header = "X-Real-IP"`
  (`src/lib.rs`), and the login rate limiter counts failed logins per client IP.
  Without this header, every visitor appears as `127.0.0.1` and shares one
  bucket, so one attacker can lock the owner out. Rocket trusts this header
  from anyone, so the app must listen only on `127.0.0.1`.
- **`Host` / `X-Forwarded-Host`.** State-changing admin requests must carry an
  `Origin` that matches `X-Forwarded-Host` (or `Host`)
  (`src/auth/guard.rs`). If either header is wrong, saves fail with
  `403 FORBIDDEN`.
- `X-Forwarded-Proto` isn't read by the app today. It's set so the proxy
  config is complete.
- If `client_max_body_size` is smaller than `UPLOAD_MAX_MB`, nginx rejects
  large uploads with its own 413 page before the app sees them.

Rocket already sends the cache headers (`/uploads/*` immutable for a year,
`/static/*` for 1 hour, `/api` and `/admin` `no-store`) and the security headers
(CSP, nosniff, `X-Frame-Options`, Referrer-Policy, HSTS when `HSTS=true`). See
`src/fairings.rs`. Don't duplicate them in nginx.

## Deploying: `just deploy`

Run this on your own machine. It needs `ssh` on PATH and `vps.config.yaml`.

```bash
just deploy                          # branch from vps.config.yaml
cargo xtask deploy --branch my-fix   # another branch
```

The script (`deploy()` in `xtask/src/main.rs`) sends one bash script over SSH,
which runs with `set -euo pipefail`:

1. `cd remote_dir`, then `git fetch origin <branch>`, `git checkout <branch>` and
   `git merge --ff-only origin/<branch>`. It prints the commit it ends up on.
   A diverged or dirty checkout stops the deploy here.
2. Copies the current binary to `target/release/hoopoe-cms.prev.pending`.
3. Sets `CARGO_BUILD_JOBS=1` if `MemTotal` is about 1.1 GB or less.
4. Runs `cargo build --release --locked` **while the old binary keeps
   serving**. If the build fails, it deletes the pending copy, prints "nothing
   was stopped" and exits 1. The site never goes down because of a broken build.
5. On success, renames `.prev.pending` to `hoopoe-cms.prev`.
6. Runs `systemctl stop` and then `hoopoe-cms migrate`. If the migration fails,
   it copies `.prev` back over the binary, starts the service again on the old
   version and exits 1.
7. Runs `systemctl start`.
8. Polls `curl http://127.0.0.1:<app_port>/healthz` once a second for up to
   30 s. If it never returns OK, it prints the last 40 lines of the newest
   `logs/error.*.log` and the last 20 journald lines, then exits 1. The new
   binary keeps running in that case. Use `just rollback` if needed.

After a successful deploy, add an entry to `CHANGELOG.md` and tag the release
(`git tag vX.Y.Z && git push --tags`).

### Rolling back: `just rollback`

`rollback()` copies the current binary to `hoopoe-cms.failed`, copies
`hoopoe-cms.prev` over `hoopoe-cms`, restarts the service and runs the same
health check. It **doesn't touch the database or the source checkout**. Fix
the problem, then deploy again. Only one previous binary is kept.

### Migrations must be backwards-compatible for one release

Rollback only swaps the binary, so the previous binary must still work
against the **new** schema. Within one release:

- **Allowed:** add tables, add nullable or defaulted columns, add indexes,
  widen a `CHECK` (for example, a new section type).
- **Not allowed:** drop or rename a column or table the previous release
  uses, or tighten a constraint the old code might violate. Make those
  changes in a later release, once nothing reads the old shape.

The rules for writing migrations are in `CONTRIBUTING.md`. If you really must
undo a migration after rolling back, use the binary that contains it. The old
binary doesn't know the new migration:

```bash
cd /root/lulu-website && ./target/release/hoopoe-cms.failed migrate --revert
```

### Manual fallback (if the script fails)

The same steps by hand on the server, as root:

```bash
cd /root/lulu-website
git fetch origin <branch> && git checkout <branch> && git merge --ff-only origin/<branch>
cp target/release/hoopoe-cms target/release/hoopoe-cms.prev
cargo build --release --locked            # if this fails, STOP: the site is still up
systemctl stop hoopoe-cms
./target/release/hoopoe-cms migrate       # reads .env from the current directory
systemctl start hoopoe-cms
curl -fsS http://127.0.0.1:8000/healthz   # {"ok":true,"data":{"db":"ok","version":"…"}}
```

To roll back manually, run
`cp target/release/hoopoe-cms.prev target/release/hoopoe-cms && systemctl restart hoopoe-cms`.

Other useful commands on the server: `./target/release/hoopoe-cms migrate --status`
lists pending migrations, and `./target/release/hoopoe-cms admin reset-password`
recovers a forgotten password (it reads the password from stdin and logs out
every session).

## Logs and health

- **Saved error log:** `/root/lulu-website/logs/error.YYYY-MM-DD.log`. It is
  rotated daily and `LOG_RETENTION_DAYS` files are kept (default 30). Only
  `ERROR` events are ever written there, whatever `LOG_LEVEL` says.
- **Console / journald:** `journalctl -u hoopoe-cms -n 100`. In production the
  console level defaults to `error`, so journald doesn't store other levels.
- **From your machine:** `just errors-remote` prints the newest error log
  (last 100 lines), and `cargo xtask errors-remote -n 300` prints more.
  `just errors` does the same for your local `logs/`.
- **Health:** `curl -fsS http://127.0.0.1:8000/healthz` returns 200 when the DB
  answers and 503 otherwise. Point an external uptime monitor at
  `https://<domain>/healthz`.

Each error line carries a `request_id`. The user sees the same ID as
"Error ref" on error pages and toasts, so you can grep for it.

## First cutover from the old SQLite app (one-time, historical)

The pre-rebuild app kept content in SQLite (`data/hoopoe.db`), and the
admin password in plain text. Do this once, then mark this section as done.

1. **Save the old data first.** Copy `data/hoopoe.db` and `uploads/` off the
   server (with `scp` or `tar czf - data uploads | ssh …`). `just backup` only
   works after the cutover, because it uses `pg_dump`.
2. Do the one-time setup above (packages, swap, Postgres, `.env`, systemd
   unit, nginx `client_max_body_size 26M`). If the old app lived elsewhere,
   move `uploads/` and `data/` into `/root/lulu-website`.
3. Build: `cargo build --release --locked`. `export-sqlite` is in the default
   `legacy-sqlite` feature.
4. Stop the old service. Export the live content to a file **outside the
   checkout**, so no tracked file is modified:
   ```bash
   ./target/release/hoopoe-cms export-sqlite data/hoopoe.db --out /root/live-content.json
   ```
   The export fixes the old mojibake (`â€”` becomes `—`, `Â©` becomes `©`) and
   checks the JSON against the model.
5. Load it into Postgres and build the image variants:
   ```bash
   ./target/release/hoopoe-cms migrate
   ./target/release/hoopoe-cms seed --file /root/live-content.json
   ./target/release/hoopoe-cms images regenerate
   ```
   `seed` creates the admin from `ADMIN_USERNAME` / `ADMIN_PASSWORD`. The old
   password isn't migrated. Legacy `modal_image` / `modal_images` are folded
   into `images`, and slugs are generated from titles.
6. Run `systemctl start hoopoe-cms`, check `/healthz`, and check the home page
   and a `/work/<slug>` page through nginx. Then run `just backup` from your
   machine.
7. Keep `data/hoopoe.db` as a historical copy (`*.db` is gitignored). Once
   production is stable, drop the `legacy-sqlite` feature and `rusqlite`
   from `Cargo.toml`.

## Backups

See [backup-and-restore.md](./backup-and-restore.md). Take a backup before
every deploy that contains a migration.
