//! # hoopoe-cms
//!
//! Portfolio website + small CMS for **Hoopoe Pictures**
//! (portrait & visual storytelling studio, Jakarta).
//!
//! * **Public pages** are rendered on the server with Tera templates
//!   (`templates/`), so search engines and link previews see real HTML.
//! * **Admin** (`/admin`) is a client-side app (native ES modules, no build
//!   step) talking to the JSON API under `/api/admin/*`.
//! * **Storage** is PostgreSQL through sync Diesel
//!   (`rocket_sync_db_pools`), in normalised tables, with a JSONB snapshot
//!   per save for history / undo.
//!
//! ## Request flow
//!
//! ```text
//! request → fairings (request id, security headers)
//!         → guards (AdminSession, SameOrigin, JsonBody)
//!         → handler (routes/*)      parse input, pick a service
//!         → service (services/*)    rules, validation, orchestration
//!         → repository (db/repo/*)  Diesel queries, transactions
//!         → Postgres
//! ```
//!
//! Errors: library code returns typed errors ([`error`]), handlers return
//! [`error::AppError`], which renders the JSON error contract and logs once.
//! Only `ERROR` level is saved to disk ([`logging`]).
//!
//! Start reading at [`build_rocket`], [`routes`] and [`services::content`].
//! The human docs are in `context/README.md`.

#![warn(missing_docs)]
#![deny(rustdoc::broken_intra_doc_links)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::time::Duration;

use anyhow::Context as _;
use rocket::config::LogLevel;
use rocket::data::{ByteUnit, Limits};
use rocket::fairing::AdHoc;
use rocket::fs::FileServer;
use rocket::{Build, Rocket};

pub mod auth;
pub mod cli;
pub mod config;
pub mod db;
pub mod error;
pub mod fairings;
pub mod logging;
pub mod models;
pub mod request_id;
pub mod response;
pub mod routes;
pub mod services;
pub mod templates;

use config::AppConfig;
use db::repo::{SessionRepo, SettingsRepo};
use db::Db;
use services::i18n::{Locale, DEFAULT_LOCALE};
use services::themes::ThemeState;
use services::uploads::UploadSettings;

/// Builds the Rocket instance: config, DB pool, fairings, managed state,
/// routes, static files and catchers. Does **not** run migrations (the
/// `serve` command does that first).
pub fn build_rocket(cfg: AppConfig) -> anyhow::Result<Rocket<Build>> {
    let locale = Locale::load(&cfg.locales_dir, DEFAULT_LOCALE)?;
    let tpl = templates::Templates::load(&cfg.templates_dir, locale.clone(), !cfg.is_production())?;
    let themes = ThemeState::load(&cfg.static_dir.join("themes"));
    std::fs::create_dir_all(&cfg.uploads_dir)
        .with_context(|| format!("failed to create {}", cfg.uploads_dir.display()))?;

    let max_upload = ByteUnit::Byte(cfg.upload_max_bytes());
    let limits = Limits::default()
        .limit("file", max_upload)
        .limit("data-form", max_upload + ByteUnit::Mebibyte(1))
        .limit("json", ByteUnit::Mebibyte(2));

    let figment = rocket::Config::figment()
        .merge(("address", cfg.address))
        .merge(("port", cfg.port))
        .merge(("log_level", LogLevel::Critical))
        .merge(("cli_colors", false))
        .merge(("ip_header", "X-Real-IP"))
        .merge(("limits", limits))
        .merge(("databases.hoopoe.url", cfg.database_url.clone()))
        .merge(("databases.hoopoe.pool_size", cfg.db_pool_size))
        .merge(("databases.hoopoe.timeout", 5));

    let limiter = auth::rate_limit::LoginRateLimiter::new(
        cfg.login_max_attempts,
        Duration::from_secs(cfg.login_window_minutes * 60),
    );
    let upload_settings = UploadSettings::from_config(&cfg);
    let static_dir = cfg.static_dir.clone();
    let uploads_dir = cfg.uploads_dir.clone();
    let hsts = cfg.hsts;
    let cleanup_url = cfg.database_url.clone();

    Ok(rocket::custom(figment)
        .attach(Db::fairing())
        .attach(request_id::RequestIdFairing)
        .attach(fairings::SecurityHeaders { hsts })
        .attach(AdHoc::on_liftoff("Load active theme", |rocket| {
            Box::pin(async move {
                let (Some(db), Some(themes)) =
                    (Db::get_one(rocket).await, rocket.state::<ThemeState>())
                else {
                    return;
                };
                match db.run(|c| c.active_theme()).await {
                    Ok(Some(id)) => themes.set_active(&id),
                    Ok(None) => {}
                    Err(e) => tracing::error!("failed to load active theme: {e}"),
                }
            })
        }))
        .attach(AdHoc::on_liftoff("Expired-session cleanup", move |_| {
            Box::pin(async move {
                rocket::tokio::spawn(session_cleanup_loop(cleanup_url));
            })
        }))
        .manage(cfg)
        .manage(themes)
        .manage(tpl)
        .manage(limiter)
        .manage(upload_settings)
        .manage(locale)
        .mount("/", routes::all())
        .mount("/static", FileServer::from(static_dir))
        .mount("/uploads", FileServer::from(uploads_dir))
        .register("/", routes::catchers()))
}

/// Deletes expired sessions once an hour.
async fn session_cleanup_loop(database_url: String) {
    let mut interval = rocket::tokio::time::interval(Duration::from_secs(3600));
    interval.tick().await; // first tick fires immediately; skip it
    loop {
        interval.tick().await;
        let url = database_url.clone();
        let res = rocket::tokio::task::spawn_blocking(move || -> anyhow::Result<usize> {
            let mut conn = db::establish(&url)?;
            Ok(conn.delete_expired_sessions(chrono::Utc::now())?)
        })
        .await;
        match res {
            Ok(Ok(n)) if n > 0 => tracing::info!(removed = n, "expired sessions cleaned up"),
            Ok(Ok(_)) => {}
            Ok(Err(e)) => tracing::error!("session cleanup failed: {e:#}"),
            Err(e) => tracing::error!("session cleanup task panicked: {e}"),
        }
    }
}
