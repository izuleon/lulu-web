//! Command-line interface: `serve` (default), `migrate`, `seed`,
//! `export-json`, `export-sqlite`, `images …`, `admin …`, `db reset`.
//!
//! Failures read like `error: failed to seed DB: failed to read
//! seed/site_content.json: No such file` and exit with code 1.

use std::io::{BufRead as _, Write as _};
use std::path::PathBuf;

use anyhow::{bail, Context as _};
use clap::{Parser, Subcommand};

use crate::config::{self, AppConfig};
use crate::db;
use crate::services::auth::{self as auth_service, EnsureAdmin};
use crate::services::content::SeedOutcome;
use crate::services::seed;
use crate::services::uploads::{self, UploadSettings};
use crate::{build_rocket, logging};

/// `hoopoe-cms` — Hoopoe Pictures website + CMS.
#[derive(Debug, Parser)]
#[command(name = "hoopoe-cms", version, about)]
pub struct Cli {
    /// What to do (default: `serve`).
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// Subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run migrations, make sure the admin exists, and start the web server.
    Serve,
    /// Apply pending migrations (or show / revert them).
    Migrate {
        /// Revert the most recent migration instead.
        #[arg(long)]
        revert: bool,
        /// Only list pending migrations.
        #[arg(long)]
        status: bool,
    },
    /// Load content from a JSON file (skips if content exists) and create
    /// the admin from ADMIN_USERNAME / ADMIN_PASSWORD if missing.
    Seed {
        /// Seed file.
        #[arg(long, default_value = seed::DEFAULT_SEED_FILE)]
        file: PathBuf,
        /// Overwrite existing content (and reset the admin password from
        /// ADMIN_PASSWORD).
        #[arg(long)]
        force: bool,
    },
    /// Print the current DB content as JSON (same shape as the seed file).
    ExportJson {
        /// Write to this file instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// One-off: read content from the old SQLite database.
    #[cfg(feature = "legacy-sqlite")]
    ExportSqlite {
        /// Path to the old `data/hoopoe.db`.
        db: PathBuf,
        /// Output file.
        #[arg(long, default_value = seed::DEFAULT_SEED_FILE)]
        out: PathBuf,
    },
    /// Image maintenance.
    Images {
        /// Which task.
        #[command(subcommand)]
        cmd: ImagesCmd,
    },
    /// Admin user maintenance.
    Admin {
        /// Which task.
        #[command(subcommand)]
        cmd: AdminCmd,
    },
    /// Database maintenance (development only).
    Db {
        /// Which task.
        #[command(subcommand)]
        cmd: DbCmd,
    },
}

/// `images` subcommands.
#[derive(Debug, Subcommand)]
pub enum ImagesCmd {
    /// (Re)generate WebP variants for every file in UPLOADS_DIR. Safe to re-run.
    Regenerate {
        /// Skip files whose variants already exist.
        #[arg(long)]
        missing_only: bool,
    },
    /// List files and rows not referenced by any content or revision.
    Orphans {
        /// Delete them.
        #[arg(long)]
        delete: bool,
        /// Also delete unreferenced files directly in UPLOADS_DIR
        /// (pre-rebuild uploads). Safe now that uploads are not in git.
        #[arg(long)]
        include_legacy: bool,
    },
}

/// `admin` subcommands.
#[derive(Debug, Subcommand)]
pub enum AdminCmd {
    /// Set a new password and log out every session (forgot-password
    /// recovery over SSH). Reads the password from stdin if not given.
    ResetPassword {
        /// Username (default: ADMIN_USERNAME or `admin`).
        #[arg(long)]
        username: Option<String>,
        /// New password. Prefer stdin: arguments end up in shell history.
        #[arg(long)]
        password: Option<String>,
    },
}

/// `db` subcommands.
#[derive(Debug, Subcommand)]
pub enum DbCmd {
    /// DROP everything and re-run migrations. Refused when APP_ENV=production.
    Reset {
        /// Required confirmation.
        #[arg(long)]
        yes: bool,
    },
}

fn load_config() -> anyhow::Result<AppConfig> {
    config::load_dotenv()?;
    Ok(AppConfig::from_env()?)
}

fn connect(cfg: &AppConfig) -> anyhow::Result<diesel::PgConnection> {
    db::establish(&cfg.database_url).with_context(|| {
        format!(
            "failed to connect to the database at {} (is it running? `docker compose up -d db`)",
            config::redact_url(&cfg.database_url)
        )
    })
}

/// Runs the CLI.
pub fn run(cli: Cli) -> anyhow::Result<()> {
    let cfg = load_config()?;
    let _log = logging::init(&cfg)?;
    match cli.command.unwrap_or(Command::Serve) {
        Command::Serve => serve(cfg),
        Command::Migrate { revert, status } => {
            let mut conn = connect(&cfg)?;
            if status {
                let pending = db::pending_migrations(&mut conn)?;
                if pending.is_empty() {
                    println!("No pending migrations.");
                }
                for m in pending {
                    println!("pending: {m}");
                }
            } else if revert {
                let m =
                    db::revert_last_migration(&mut conn).context("failed to revert migration")?;
                println!("Reverted {m}");
            } else {
                let applied = db::run_migrations(&mut conn).context("failed to run migrations")?;
                if applied.is_empty() {
                    println!("Database is up to date.");
                }
                for m in applied {
                    println!("Applied {m}");
                }
            }
            Ok(())
        }
        Command::Seed { file, force } => {
            let mut conn = connect(&cfg)?;
            db::run_migrations(&mut conn).context("failed to run migrations")?;
            match seed::seed_from_file(&mut conn, &file, force, cfg.content_revisions_keep)? {
                SeedOutcome::Seeded(rev) => {
                    println!("Seeded content from {} (revision #{rev}).", file.display())
                }
                SeedOutcome::Skipped => {
                    println!("Content already exists; skipped (use --force to overwrite).")
                }
            }
            if force {
                if let Some(pw) = &cfg.admin_password {
                    auth_service::reset_password(&mut conn, &cfg.admin_username, pw.expose())
                        .context("failed to reset admin password")?;
                    println!(
                        "Admin `{}` password set from ADMIN_PASSWORD.",
                        cfg.admin_username
                    );
                    return Ok(());
                }
            }
            match auth_service::ensure_admin(
                &mut conn,
                &cfg.admin_username,
                cfg.admin_password.as_ref(),
            )? {
                EnsureAdmin::Created => println!("Created admin `{}`.", cfg.admin_username),
                EnsureAdmin::Exists => println!("Admin user already exists."),
            }
            Ok(())
        }
        Command::ExportJson { out } => {
            let mut conn = connect(&cfg)?;
            let json = seed::export_json(&mut conn)?;
            match out {
                Some(p) => {
                    std::fs::write(&p, json)
                        .with_context(|| format!("failed to write {}", p.display()))?;
                    eprintln!("Wrote {}", p.display());
                }
                None => print!("{json}"),
            }
            Ok(())
        }
        #[cfg(feature = "legacy-sqlite")]
        Command::ExportSqlite { db: path, out } => {
            let json = seed::export_sqlite(&path)?;
            if let Some(parent) = out.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&out, json)
                .with_context(|| format!("failed to write {}", out.display()))?;
            println!("Wrote {}", out.display());
            Ok(())
        }
        Command::Images { cmd } => images(cfg, cmd),
        Command::Admin {
            cmd: AdminCmd::ResetPassword { username, password },
        } => {
            let username = username.unwrap_or_else(|| cfg.admin_username.clone());
            let password = match password {
                Some(p) => p,
                None => {
                    eprint!("New password for `{username}`: ");
                    std::io::stderr().flush()?;
                    let mut line = String::new();
                    std::io::stdin().lock().read_line(&mut line)?;
                    line.trim_end_matches(['\r', '\n']).to_string()
                }
            };
            let mut conn = connect(&cfg)?;
            auth_service::reset_password(&mut conn, &username, &password)
                .context("failed to reset password")?;
            println!("Password for `{username}` updated; all sessions were logged out.");
            Ok(())
        }
        Command::Db {
            cmd: DbCmd::Reset { yes },
        } => {
            if cfg.is_production() {
                bail!("refusing to reset the database when APP_ENV=production");
            }
            if !yes {
                bail!(
                    "this deletes ALL data in {}; re-run with --yes",
                    config::redact_url(&cfg.database_url)
                );
            }
            let mut conn = connect(&cfg)?;
            db::reset_schema(&mut conn).context("failed to reset the database")?;
            println!("Database reset and migrated.");
            Ok(())
        }
    }
}

fn serve(cfg: AppConfig) -> anyhow::Result<()> {
    tracing::info!(config = ?cfg, "starting hoopoe-cms {}", env!("CARGO_PKG_VERSION"));
    if cfg.is_production() && !cfg.cookie_secure {
        tracing::warn!("COOKIE_SECURE=false in production: the session cookie can leak over HTTP");
    }
    let mut conn = connect(&cfg)?;
    for m in db::run_migrations(&mut conn).context("failed to run migrations")? {
        tracing::info!("applied migration {m}");
    }
    if auth_service::ensure_admin(&mut conn, &cfg.admin_username, cfg.admin_password.as_ref())?
        == EnsureAdmin::Created
    {
        tracing::info!(
            "created admin user `{}` from ADMIN_PASSWORD",
            cfg.admin_username
        );
    }
    drop(conn);

    let addr = format!("http://{}:{}", cfg.address, cfg.port);
    let rocket = build_rocket(cfg)?;
    println!("Listening on {addr}  (admin: {addr}/admin)");
    rocket::execute(async move { rocket.launch().await })
        .map(|_| ())
        .map_err(|e| anyhow::anyhow!("web server failed: {e}"))
}

fn images(cfg: AppConfig, cmd: ImagesCmd) -> anyhow::Result<()> {
    let settings = UploadSettings::from_config(&cfg);
    let mut conn = connect(&cfg)?;
    match cmd {
        ImagesCmd::Regenerate { missing_only } => {
            let report = uploads::regenerate(&mut conn, &settings, missing_only, |p| {
                println!("processing {p}");
            })?;
            println!(
                "Done: {} processed, {} skipped, {} failed.",
                report.processed,
                report.skipped,
                report.failed.len()
            );
            for (p, e) in &report.failed {
                eprintln!("  failed {p}: {e}");
            }
            if !report.failed.is_empty() {
                bail!("{} file(s) could not be processed", report.failed.len());
            }
        }
        ImagesCmd::Orphans {
            delete,
            include_legacy,
        } => {
            let mut report = uploads::find_orphans(&mut conn, &settings.uploads_dir)?;
            if include_legacy {
                let legacy = std::mem::take(&mut report.legacy_files);
                report.files.extend(legacy);
            }
            for f in &report.legacy_files {
                println!("unused legacy file (kept; add --include-legacy to delete): {f}");
            }
            if report.files.is_empty() && report.rows.is_empty() {
                println!("No orphans.");
                return Ok(());
            }
            for f in &report.files {
                println!("orphan file: {f}");
            }
            for (_, url) in &report.rows {
                println!("orphan row:  {url}");
            }
            if delete {
                uploads::delete_orphans(&mut conn, &settings.uploads_dir, &report)?;
                println!(
                    "Deleted {} file(s) and {} row(s).",
                    report.files.len(),
                    report.rows.len()
                );
            } else {
                println!("Re-run with --delete to remove them.");
            }
        }
    }
    Ok(())
}
