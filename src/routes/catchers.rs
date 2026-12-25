//! Error catchers.
//!
//! * `/api/*` → the JSON error contract (so a malformed body or unknown
//!   endpoint never returns an HTML page to the admin JS);
//! * `401` on `/admin/*` pages → redirect to the login page;
//! * everything else → the themed HTML error page.
//!
//! A richer error stored by a guard or a page handler (see
//! [`GuardFailure`]) is used when present, and logged here exactly once.

use rocket::http::Status;
use rocket::response::content::RawHtml;
use rocket::response::Redirect;
use rocket::serde::json::Json;
use rocket::{catch, catchers, Catcher, Request};

use crate::error::{ErrorCode, ErrorEnvelope, GuardFailure};
use crate::models::SiteContent;
use crate::request_id::RequestId;
use crate::services::i18n::DEFAULT_LOCALE;
use crate::services::themes::{Theme, ThemeState};
use crate::templates::Templates;

/// Every catcher.
pub fn all() -> Vec<Catcher> {
    catchers![default_catcher]
}

/// What a catcher returns.
#[derive(Debug, rocket::Responder)]
pub enum CaughtResponse {
    /// JSON error body.
    Json((Status, Json<ErrorEnvelope>)),
    /// HTML error page.
    Html((Status, RawHtml<String>)),
    /// Redirect to login.
    Redirect(Redirect),
}

/// `true` for paths that get JSON errors.
pub fn is_api(path: &str) -> bool {
    path.starts_with("/api/") || path == "/api" || path == "/healthz"
}

#[catch(default)]
fn default_catcher(status: Status, req: &Request<'_>) -> CaughtResponse {
    let rid = RequestId::of(req).as_str().to_string();
    let path = req.uri().path().as_str().to_string();
    let method = req.method().as_str();
    let stored = GuardFailure::take(req);

    // Log once.
    match &stored {
        Some(err) => err.log(&rid, method, &path),
        None if status.code >= 500 => {
            tracing::error!(request_id = %rid, method, path = %path, status = status.code, "unhandled server error")
        }
        None => {
            tracing::warn!(request_id = %rid, method, path = %path, status = status.code, "client error")
        }
    }

    // A guard may have failed with a different status than the catcher
    // was invoked for (e.g. 422 from Rocket vs our 400): prefer ours.
    let status = stored.as_ref().map(|e| e.status()).unwrap_or(status);

    if is_api(&path) {
        let body = match &stored {
            Some(err) => ErrorEnvelope::from_app_error(err, &rid),
            None => ErrorEnvelope::from_status(status, &rid),
        };
        return CaughtResponse::Json((status, Json(body)));
    }

    if status == Status::Unauthorized && path.starts_with("/admin") {
        return CaughtResponse::Redirect(Redirect::to("/admin"));
    }

    let message = match &stored {
        Some(err) => err.public_message(),
        None => ErrorCode::from_status(status).default_message().to_string(),
    };
    CaughtResponse::Html((
        status,
        RawHtml(render_error_page(req, status, &message, &rid)),
    ))
}

/// Themed error page; falls back to plain HTML if templates are broken.
pub fn render_error_page(req: &Request<'_>, status: Status, message: &str, rid: &str) -> String {
    let theme = req
        .rocket()
        .state::<ThemeState>()
        .map(|t| t.active())
        .unwrap_or_else(Theme::fallback);
    let placeholder = SiteContent::placeholder();
    let mut ctx = tera::Context::new();
    ctx.insert("locale", DEFAULT_LOCALE);
    ctx.insert("theme", &theme);
    ctx.insert("page", "error");
    ctx.insert("brand", &placeholder.brand);
    ctx.insert("footer", "");
    ctx.insert("nav", &Vec::<()>::new());
    ctx.insert("nav_prefix", "/");
    ctx.insert("section_types", &Vec::<&str>::new());
    ctx.insert(
        "meta",
        &serde_json::json!({
            "title": format!("{} — {}", status.code, status.reason_lossy()),
            "description": "", "og_image": "", "canonical": "", "site_name": placeholder.brand.name,
            "noindex": true,
        }),
    );
    ctx.insert("status", &status.code);
    ctx.insert("reason", status.reason_lossy());
    ctx.insert("message", message);
    ctx.insert("request_id", rid);

    match req
        .rocket()
        .state::<Templates>()
        .map(|t| t.render("pages/error.html.tera", &ctx))
    {
        Some(Ok(html)) => html,
        Some(Err(e)) => {
            e.log(rid, req.method().as_str(), req.uri().path().as_str());
            plain_error(status, message, rid)
        }
        None => plain_error(status, message, rid),
    }
}

fn plain_error(status: Status, message: &str, rid: &str) -> String {
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>{code}</title>\
         <body style=\"font-family:sans-serif;padding:3rem\"><h1>{code}</h1><p>{msg}</p>\
         <p><small>Error ref: {rid}</small></p><p><a href=\"/\">Home</a></p></body></html>",
        code = status.code,
        msg = esc(message),
        rid = esc(rid),
    )
}
