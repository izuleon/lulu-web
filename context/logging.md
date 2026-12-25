Last verified: 2026-12-25

# Logging

Code: `src/logging.rs` (setup), `src/request_id.rs`, and `AppError::log` in `src/error.rs`.

## The rule: only ERROR is saved

The saved log should contain **only real problems**, so the site owner can open it and see at once what's wrong. `warn`, `info`, `debug` and `trace` go to the console only and are never written to disk.

Why: a small VPS, one person reading the log, and nginx already keeps an access log. In production, stdout goes to journald, so the console level also defaults to `error` there.

## Two layers

| Layer | Filter | Destination | Format |
|---|---|---|---|
| **Saved error log** | Hard-coded `ERROR`. No env var can raise it. Rocket's own lines (targets `rocket*` and `_`) are excluded. | `LOGS_DIR/error.YYYY-MM-DD.log` (default `logs/`), non-blocking writer | `LOG_FORMAT=pretty` (default, one line per error) or `json` (one object per line) |
| **Console** | `LOG_LEVEL` (falls back to `RUST_LOG`, `RUST_LOG` syntax). Default `info` in development, `error` in production. Rocket's chatter is capped at `warn` unless `LOG_LEVEL` mentions `rocket`. | stdout | Human-readable, local time |

- **Rotation**: daily (`tracing-appender`). A new file is created per day. **Retention**: the newest `LOG_RETENTION_DAYS` files are kept (default 30), and older ones are deleted automatically.
- Startup creates the log directory and checks that it is writable. If it isn't, startup fails with `log directory … is not writable`.
- **Why Rocket's lines are excluded**: Rocket logs "No matching routes" (a plain 404) at error level. Our catcher and `AppError` already log every real failure once, with a request id, so Rocket's copy would be noise. Rocket's own `log_level` is set to `critical` in `build_rocket`.
- `logs/` is gitignored. On the server it is `/root/lulu-website/logs/` ([deployment.md](deployment.md)). Backups include it ([backup-and-restore.md](backup-and-restore.md)).

Examples: `LOG_LEVEL=debug` (everything of ours), `LOG_LEVEL=info,rocket=info` (also Rocket's per-request lines), `LOG_LEVEL=warn,hoopoe_cms=debug`.

## What goes at which level

| Level | Saved? | Use for | Examples in the code |
|---|---|---|---|
| `error` | **yes** | Something is broken and needs a human | 5xx / `AppError::Internal` / `Unavailable`, catcher status ≥ 500, `/healthz` DB unreachable, template render failure, broken theme skipped / stored theme missing, failed to load the active theme, session cleanup failure, any CLI/startup failure (`main.rs`) |
| `warn` | no | Client mistakes and security signals | Every 4xx `AppError` (with code), failed login (IP + username, **never** the password), login rate-limit hit, `COOKIE_SECURE=false` in production |
| `info` | no | Normal events worth seeing while developing | Startup config (secrets redacted via `Secret` / `redact_url`), migrations applied, admin created, login, content saved (`revision_id`), image uploaded, theme changed, password changed, expired sessions cleaned |
| `debug`/`trace` | no | Temporary local investigation | Don't commit noisy ones |

Rules:
- Log an error **once, at the boundary** (the `AppError` responder or the catcher). Services and repos return errors and don't log them.
- Use structured fields: `tracing::info!(user = %admin.username, revision_id, "content saved")`.
- Background jobs and startup code have no request, so they call `tracing::error!` themselves (see `lib.rs`).

## Reading one error line

A `pretty` line looks like this (wrapped here for readability):

```
2026-12-25T14:03:11.123+07:00 ERROR hoopoe_cms::error: src/error.rs:<line>: <message with context chain>
    request_id="3f9a1c0b7e21" method="PUT" path="/api/admin/content" status=500 at=src/routes/admin.rs:<line>:<col>
```

| Part | Meaning |
|---|---|
| Timestamp | Server local time with offset |
| Target + file:line | Where the log call was made (for `AppError` that is `error.rs`) |
| Message | The full `.context()` chain, `{:#}` |
| `request_id` | Matches the response header and the user's "Error ref" |
| `method`, `path`, `status` | The request |
| `at` | Where the error was converted into an `AppError` (the `?` site). **Start debugging here.** |

With `LOG_FORMAT=json` the same fields are flat JSON keys (`level`, `request_id`, `message`, …), one object per line.

## Commands

| Command | What it shows |
|---|---|
| `just errors` (= `cargo xtask errors [--lines N]`) | Last N lines (default 100) of the newest local `logs/error.*.log` |
| `just errors-remote` (= `cargo xtask errors-remote [-n N]`) | Same on the VPS over SSH, using host/user/key/remote dir from `vps.config.yaml` (gitignored) |

Pass flags through cargo directly, e.g. `cargo xtask errors --lines 300`. `just deploy` also prints the last error lines if the health check fails.

## From "Error ref" to log line

1. The user sees `Error ref: 3f9a1c0b7e21` in the admin toast or on the error page.
2. Search for it:
   ```bash
   # local, Linux/macOS
   grep -h 3f9a1c0b7e21 logs/error.*.log
   # local, PowerShell
   Select-String -Path logs\error.*.log -Pattern 3f9a1c0b7e21
   # server
   ssh <user>@<host> "grep -h 3f9a1c0b7e21 /root/lulu-website/logs/error.*.log"
   ```
3. If there's **no match**, it was a 4xx (logged as `warn`, console only). The toast message is the whole story: validation, auth, and so on.
4. On a match, read `at=` and the context chain.

Every response carries the id in `X-Request-Id`, so you can also find it in the browser devtools.

## Never log

- Passwords (login, change-password, `ADMIN_PASSWORD`). `Secret`'s `Debug` prints `<redacted>`.
- Session tokens or cookie values (the DB stores only their SHA-256).
- The password inside `DATABASE_URL` (`AppConfig`'s `Debug` redacts it).
- File contents and request bodies.
- Personal data beyond what's needed (IP and username on a failed login are fine).

## Tests

The unit tests in `src/logging.rs` attach the file layer to an in-memory writer. They check that trace/debug/info/warn write nothing, that error writes a line with `request_id` and file name, that Rocket's 404 lines are dropped, and that JSON format produces one object per line.
