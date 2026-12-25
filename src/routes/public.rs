//! Public JSON endpoints and the health check.

use rocket::http::Status;
use rocket::serde::json::Json;
use rocket::{get, routes, Route};
use serde::Serialize;

use crate::db::{self, Db};
use crate::models::SiteContent;
use crate::response::{ApiResponse, ApiResult};
use crate::services::content;

/// Routes in this module.
pub fn routes() -> Vec<Route> {
    routes![get_content, healthz]
}

/// `GET /api/content` — the live content document (used by the admin; the
/// public pages are rendered on the server).
#[get("/api/content")]
pub async fn get_content(db: Db) -> ApiResult<SiteContent> {
    let c = db.run(content::load_or_placeholder).await?;
    Ok(ApiResponse::ok(c).json())
}

/// Health check body.
#[derive(Debug, Serialize)]
pub struct Health {
    /// `"ok"` or `"unreachable"`.
    pub db: &'static str,
    /// Crate version.
    pub version: &'static str,
}

/// `GET /healthz` — 200 if the app and DB are fine, 503 otherwise. Used by
/// the deploy script and uptime monitoring.
#[get("/healthz")]
pub async fn healthz(db: Option<Db>) -> (Status, Json<ApiResponse<Health>>) {
    let ok = match db {
        Some(db) => db.run(db::ping).await.is_ok(),
        None => false,
    };
    let health = Health {
        db: if ok { "ok" } else { "unreachable" },
        version: env!("CARGO_PKG_VERSION"),
    };
    if ok {
        (Status::Ok, ApiResponse::ok(health).json())
    } else {
        // Logged as an error so it shows up in the saved log.
        tracing::error!("health check failed: database unreachable");
        (Status::ServiceUnavailable, ApiResponse::ok(health).json())
    }
}
