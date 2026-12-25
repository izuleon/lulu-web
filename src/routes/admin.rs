//! Admin JSON API (`/api/admin/*`). Every handler except `login` and `me`
//! requires an [`AdminSession`].

use std::net::IpAddr;

use chrono::Utc;
use rocket::http::{Cookie, CookieJar};
use rocket::{get, post, put, routes, Route, State};
use serde::{Deserialize, Serialize};

use crate::auth::guard::session_cookie;
use crate::auth::rate_limit::LoginRateLimiter;
use crate::auth::{AdminSession, JsonBody, SameOrigin, SESSION_COOKIE};
use crate::config::AppConfig;
use crate::db::repo::{RevisionMeta, SettingsRepo};
use crate::db::Db;
use crate::error::{AppError, AuthError, ValidationError};
use crate::models::SiteContent;
use crate::response::{ApiResponse, ApiResult};
use crate::services::images::{ImageIndex, ImageView};
use crate::services::revisions::{self, RestoreOutcome, RevisionSummary};
use crate::services::themes::{Theme, ThemeState};
use crate::services::{auth as auth_service, content};

/// Routes in this module.
pub fn routes() -> Vec<Route> {
    routes![
        login,
        logout,
        me,
        update_content,
        change_password,
        list_revisions,
        restore_revision,
        list_themes,
        set_theme,
        list_images
    ]
}

/// Login body.
#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    /// Defaults to `admin` if omitted.
    #[serde(default)]
    pub username: Option<String>,
    /// Password.
    pub password: String,
}

/// `{ "authenticated": bool, "username"?: string }`
#[derive(Debug, Serialize)]
pub struct AuthStatus {
    /// Logged in?
    pub authenticated: bool,
    /// Username when logged in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

/// `POST /api/admin/login`
#[post("/api/admin/login", data = "<body>")]
pub async fn login(
    _origin: SameOrigin,
    body: JsonBody<LoginRequest>,
    cookies: &CookieJar<'_>,
    cfg: &State<AppConfig>,
    limiter: &State<LoginRateLimiter>,
    ip: Option<IpAddr>,
    db: Db,
) -> ApiResult<AuthStatus> {
    if !limiter.check(ip) {
        tracing::warn!(ip = ?ip, "login rate limit hit");
        return Err(AppError::RateLimited);
    }
    let req = body.into_inner();
    let username = req
        .username
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| cfg.admin_username.clone());
    let ttl = cfg.session_ttl_days;
    let user_for_log = username.clone();
    let result = db
        .run(move |c| auth_service::login(c, &username, &req.password, ttl, Utc::now()))
        .await;
    match result {
        Ok((token, user)) => {
            limiter.reset(ip);
            cookies.add(session_cookie(token, cfg));
            tracing::info!(user = %user.username, "admin logged in");
            Ok(ApiResponse::ok(AuthStatus {
                authenticated: true,
                username: Some(user.username),
            })
            .with_message("Logged in")
            .json())
        }
        Err(e) => {
            if matches!(e, AppError::Unauthorized(AuthError::InvalidCredentials)) {
                limiter.record_failure(ip);
                // Never log the password.
                tracing::warn!(ip = ?ip, user = %user_for_log, "failed login");
            }
            Err(e)
        }
    }
}

/// `POST /api/admin/logout` — always succeeds and clears the cookie.
#[post("/api/admin/logout")]
pub async fn logout(admin: Option<AdminSession>, cookies: &CookieJar<'_>, db: Db) -> ApiResult<()> {
    if let Some(a) = admin {
        let hash = a.token_hash.clone();
        db.run(move |c| auth_service::logout(c, &hash)).await?;
    }
    cookies.remove(Cookie::build(SESSION_COOKIE).path("/"));
    Ok(ApiResponse::message("Logged out").json())
}

/// `GET /api/admin/me`
#[get("/api/admin/me")]
pub async fn me(admin: Option<AdminSession>) -> ApiResult<AuthStatus> {
    Ok(ApiResponse::ok(AuthStatus {
        authenticated: admin.is_some(),
        username: admin.map(|a| a.username),
    })
    .json())
}

/// Response of a successful save.
#[derive(Debug, Serialize)]
pub struct SaveResult {
    /// The new revision id.
    pub revision_id: i32,
    /// The content as stored (with generated slugs etc.).
    pub content: SiteContent,
}

/// `PUT /api/admin/content?note=…` — replaces the whole content document.
#[put("/api/admin/content?<note>", data = "<body>")]
pub async fn update_content(
    admin: AdminSession,
    body: JsonBody<SiteContent>,
    note: Option<String>,
    cfg: &State<AppConfig>,
    db: Db,
) -> ApiResult<SaveResult> {
    let meta = RevisionMeta {
        saved_by: admin.username.clone(),
        note: note.unwrap_or_default().chars().take(200).collect(),
        keep: cfg.content_revisions_keep,
    };
    let incoming = body.into_inner();
    let (saved, revision_id) = db.run(move |c| content::save(c, incoming, &meta)).await?;
    tracing::info!(user = %admin.username, revision_id, "content saved");
    Ok(ApiResponse::ok(SaveResult {
        revision_id,
        content: saved,
    })
    .with_message("Content saved")
    .json())
}

/// Change-password body.
#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    /// Current password.
    pub current_password: String,
    /// New password (min 8 characters).
    pub new_password: String,
}

/// `POST /api/admin/change-password` — other sessions are logged out.
#[post("/api/admin/change-password", data = "<body>")]
pub async fn change_password(
    admin: AdminSession,
    body: JsonBody<ChangePasswordRequest>,
    db: Db,
) -> ApiResult<()> {
    let req = body.into_inner();
    let keep = admin.token_hash.clone();
    let uid = admin.user_id;
    db.run(move |c| {
        auth_service::change_password(c, uid, &req.current_password, &req.new_password, &keep)
    })
    .await?;
    tracing::info!(user = %admin.username, "password changed");
    Ok(ApiResponse::message("Password updated. Other sessions were logged out.").json())
}

/// `GET /api/admin/revisions`
#[get("/api/admin/revisions")]
pub async fn list_revisions(
    _admin: AdminSession,
    cfg: &State<AppConfig>,
    db: Db,
) -> ApiResult<Vec<RevisionSummary>> {
    let limit = cfg.content_revisions_keep;
    let list = db.run(move |c| revisions::list(c, limit)).await?;
    Ok(ApiResponse::ok(list).json())
}

/// `POST /api/admin/revisions/<id>/restore` (body: `{}`)
#[post("/api/admin/revisions/<id>/restore", data = "<_body>")]
pub async fn restore_revision(
    admin: AdminSession,
    id: i32,
    _body: JsonBody<serde_json::Value>,
    cfg: &State<AppConfig>,
    db: Db,
) -> ApiResult<RestoreOutcome> {
    let keep = cfg.content_revisions_keep;
    let uploads_dir = cfg.uploads_dir.clone();
    let user = admin.username.clone();
    let outcome = db
        .run(move |c| revisions::restore(c, id, &user, keep, &uploads_dir))
        .await?;
    let msg = if outcome.missing_images.is_empty() {
        format!("Restored revision #{id}.")
    } else {
        format!(
            "Restored revision #{id}. {} image(s) it uses no longer exist.",
            outcome.missing_images.len()
        )
    };
    Ok(ApiResponse::ok(outcome).with_message(msg).json())
}

/// Theme list response.
#[derive(Debug, Serialize)]
pub struct ThemesResponse {
    /// Valid themes.
    pub themes: Vec<Theme>,
    /// Active theme id.
    pub active: String,
}

/// `GET /api/admin/themes`
#[get("/api/admin/themes")]
pub async fn list_themes(
    _admin: AdminSession,
    themes: &State<ThemeState>,
) -> ApiResult<ThemesResponse> {
    Ok(ApiResponse::ok(ThemesResponse {
        themes: themes.all().to_vec(),
        active: themes.active().id,
    })
    .json())
}

/// Set-theme body.
#[derive(Debug, Deserialize)]
pub struct SetThemeRequest {
    /// Theme id (folder name).
    pub theme: String,
}

/// `PUT /api/admin/theme`
#[put("/api/admin/theme", data = "<body>")]
pub async fn set_theme(
    _admin: AdminSession,
    body: JsonBody<SetThemeRequest>,
    themes: &State<ThemeState>,
    db: Db,
) -> ApiResult<ThemesResponse> {
    let id = body.into_inner().theme;
    if themes.get(&id).is_none() {
        return Err(ValidationError::single("theme", "Unknown theme.").into());
    }
    let to_store = id.clone();
    db.run(move |c| c.set_active_theme(&to_store)).await?;
    themes.set_active(&id);
    tracing::info!(theme = %id, "theme changed");
    Ok(ApiResponse::ok(ThemesResponse {
        themes: themes.all().to_vec(),
        active: id,
    })
    .with_message("Theme applied")
    .json())
}

/// `GET /api/admin/images` — thumbnail, size and dimensions per known image.
#[get("/api/admin/images")]
pub async fn list_images(
    _admin: AdminSession,
    db: Db,
) -> ApiResult<std::collections::HashMap<String, ImageView>> {
    let index = db.run(ImageIndex::load).await?;
    Ok(ApiResponse::ok(index.all_views()).json())
}
