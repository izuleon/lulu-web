Last verified: 2026-12-25

# Backup and restore

One command copies production (the database, every upload and the error logs)
onto your machine. Another command loads such a copy into your **local**
Postgres, so you can work with real data. Both commands are in
`xtask/src/main.rs` and work on Windows, macOS and Linux. They need `ssh` and
`tar` on PATH; both ship with Windows 10+.

They read the SSH settings (`ip`, `port`, `user`, `ssh_key`, `remote_dir`)
from `vps.config.yaml`, which is gitignored. Ask the owner for it.

## Back up: `just backup`

```bash
just backup                      # = cargo xtask backup
cargo xtask backup --keep 10     # same, then delete all but the 10 newest backups
```

`just backup` takes no arguments. Use `cargo xtask backup --keep N` to prune
old backups. Pruning only counts folders that contain a `manifest.json`, so a
half-written folder from a failed run is never counted or deleted. Delete
such folders yourself.

What the command does:

1. Reads `git rev-parse HEAD` on the server. If that fails, it records `unknown`.
2. Runs `pg_dump -Fc --no-owner "$DATABASE_URL"` on the server, using the
   server's `.env`, and streams the output to `db.dump`. An empty dump counts
   as a failure.
3. Runs `tar czf - uploads logs` on the server, streams it to
   `files.tar.gz`, and unpacks it next to the archive.
4. Writes `manifest.json` and prints a summary. Any failure exits non-zero.

### What's in a backup folder

`backups/` is gitignored.

```
backups/2026-12-25_143000/
├── db.dump          pg_dump custom format (restore with pg_restore)
├── files.tar.gz     uploads/ + logs/ exactly as on the server
├── uploads/         unpacked: originals/, variants/, legacy top-level files
├── logs/            unpacked error logs (if the server has any)
└── manifest.json    timestamp, server_commit, db_dump {file, bytes, sha256},
                     files_archive {file, sha256}, uploads {files, bytes}
```

Backups contain **both originals and WebP variants**, so a restore is
immediately complete. Variants can always be rebuilt from the originals with
`hoopoe-cms images regenerate` (see [images.md](./images.md)). If disk
space is tight, the originals and `db.dump` are what really matter.

## Restore locally: `just restore`

```bash
just restore backups/2026-12-25_143000            # asks you to type `yes`
cargo xtask restore backups/2026-12-25_143000 --yes
```

What the command does:

1. Checks that the folder contains `db.dump`.
2. **Refuses to run if `APP_ENV` starts with `prod`**, whether it is set in the
   environment or in `./.env`. Restore is for local machines only.
3. Reads `DATABASE_URL` from the environment or `.env`.
4. Asks for confirmation: "This replaces ALL content in the local database…".
   `--yes` skips the question.
5. Runs `pg_restore --clean --if-exists --no-owner --no-privileges -d $DATABASE_URL db.dump`.
   If `pg_restore` isn't on PATH (typical on Windows), it pipes the dump into
   `docker compose exec -T db pg_restore … -U hoopoe -d hoopoe`. That fallback
   uses the docker-compose user and database names, not `DATABASE_URL`.
6. Copies `uploads/` from the backup into `./uploads`. It overwrites files
   with the same name and doesn't delete extra local files. `logs/` stay in the
   backup folder.

Then run `just dev`. The dump includes Diesel's migration table, so `serve`
only applies migrations that are newer than production.

`pg_restore` must be at least as new as the server's `pg_dump`. The compose
container is Postgres 16. If a local `pg_restore` is older, it fails. In that
case, remove it from PATH or use the container.

## Restoring production data on a fresh machine

```bash
git clone <repo> && cd <repo>
cp .env.example .env              # keep APP_ENV=development
docker compose up -d db
# get vps.config.yaml from the owner
just backup                       # or copy an existing backups/<timestamp>/ folder over
just restore backups/<timestamp>
just dev                          # http://127.0.0.1:8000 with production content
```

You don't need `just migrate` or `just seed` here. The restore brings the
schema, the content, the admin user and the revisions. Log in with the
**production** admin password. To use your own instead, run
`cargo run -- admin reset-password`.

## Restoring onto the production server (disaster recovery)

`cargo xtask restore` deliberately won't do this. By hand on the server, after
copying the backup folder there:

```bash
systemctl stop hoopoe-cms
cd /root/lulu-website && set -a && . ./.env && set +a
pg_restore --clean --if-exists --no-owner --no-privileges -d "$DATABASE_URL" /root/<backup>/db.dump
tar xzf /root/<backup>/files.tar.gz -C /root/lulu-website   # uploads/ (+ logs/)
systemctl start hoopoe-cms && curl -fsS http://127.0.0.1:8000/healthz
```

## How often

- **Before every deploy**, and always before one that has a migration.
- **Weekly** at minimum, and after the owner uploads a batch of new work.
  Uploads made through the admin exist **only** on the server and in backups.
  They aren't in git (see [images.md](./images.md#uploads-and-git)).
- Keep a few (`--keep 10`) and copy one off your laptop now and then.

There's no server-side scheduled backup in the repo yet. If you want one, a
root cron job like
`0 3 * * * cd /root/lulu-website && set -a && . ./.env && pg_dump -Fc "$DATABASE_URL" > /root/db-$(date +\%a).dump`
keeps a rolling week of dumps on the VPS. That protects against bad edits,
but not against losing the server.
