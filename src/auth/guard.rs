//! Request guards.
//!
//! * [`AdminSession`] — "is an admin logged in?" A handler just takes
//!   `admin: AdminSession`. For state-changing methods it also runs the
//!   same-origin check.
//! * [`SameOrigin`] — CSRF check for endpoints that do not need a session
//!   (login).
//! * [`JsonBody`] — JSON body that turns parse errors into
//!   `VALIDATION_FAILED` and a wrong `Content-Type` into
//!   `UNSUPPORTED_MEDIA_TYPE` (instead of Rocket's HTML error pages).
//!
//! Why this is enough CSRF protection for a cookie-authenticated admin: the
//! cookie is `SameSite=Lax` (not sent on cross-site POST/PUT), JSON bodies
//! cannot be sent cross-site without a CORS preflight (which we never
//! allow), and every state-changing request must come from our own origin
//! (`Origin` / `Sec-Fetch-Site` check). See `context/architecture.md`.

use chrono::Utc;
use rocket::data::{self, Data, FromData};
use rocket::http::{Cookie, Method, SameSite, Status};
use rocket::request::{FromRequest, Outcome, Request};
use rocket::serde::json::Json;
use rocket::serde::DeserializeOwned;

use super::SESSION_COOKIE;
use crate::config::AppConfig;
use crate::db::Db;
use crate::error::{AppError, AuthError, GuardFailure, ValidationError};
use crate::services::auth::{self as auth_service, SessionCheck};

/// A logged-in admin.
#[derive(Debug, Clone)]
pub struct AdminSession {
    /// `admin_users.id`
    pub user_id: i32,
    /// `admin_users.username`
    pub username: String,
    /// SHA-256 of the session token (to keep this session on password
    /// change, or delete it on logout).
    pub token_hash: String,
}

fn fail<T, E>(req: &Request<'_>, err: AppError) -> Outcome<T, E>
where
    E: Default,
{
    let status = GuardFailure::set(req, err);
    Outcome::Error((status, E::default()))
}

/// Builds the session cookie.
pub fn session_cookie(token: String, cfg: &AppConfig) -> Cookie<'static> {
    Cookie::build((SESSION_COOKIE, token))
        .http_only(true)
        .secure(cfg.cookie_secure)
        .same_site(SameSite::Lax)
        .path("/")
        .max_age(rocket::time::Duration::days(cfg.session_ttl_days))
        .build()
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for AdminSession {
    type Error = ();

    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, ()> {
        let Some(cfg) = req.rocket().state::<AppConfig>() else {
            return fail(
                req,
                AppError::internal(anyhow::anyhow!("AppConfig not managed")),
            );
        };
        let Some(token) = req
            .cookies()
            .get(SESSION_COOKIE)
            .map(|c| c.value().to_string())
        else {
            return fail(req, AuthError::MissingSession.into());
        };
        let db = match req.guard::<Db>().await {
            Outcome::Success(db) => db,
            _ => {
                return fail(
                    req,
                    AppError::from(crate::error::DbError::Connection(
                        "no pooled connection available".into(),
                    )),
                )
            }
        };
        let ttl = cfg.session_ttl_days;
        let token_for_db = token.clone();
        let checked = db
            .run(move |c| auth_service::validate_session(c, &token_for_db, ttl, Utc::now()))
            .await;

        let session = match checked {
            Ok(SessionCheck {
                user,
                token_hash,
                extended,
            }) => {
                if extended {
                    // Sliding expiry: refresh the cookie lifetime too.
                    req.cookies().add(session_cookie(token, cfg));
                }
                AdminSession {
                    user_id: user.id,
                    username: user.username,
                    token_hash,
                }
            }
            Err(e) => return fail(req, e),
        };

        if !matches!(req.method(), Method::Get | Method::Head | Method::Options) {
            if let Err(e) = check_same_origin(req) {
                return fail(req, e);
            }
        }
        Outcome::Success(session)
    }
}

/// Passes only if the request comes from our own origin (or from a
/// non-browser client that sends neither `Origin` nor `Sec-Fetch-Site`).
pub struct SameOrigin;

#[rocket::async_trait]
impl<'r> FromRequest<'r> for SameOrigin {
    type Error = ();
    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, ()> {
        match check_same_origin(req) {
            Ok(()) => Outcome::Success(SameOrigin),
            Err(e) => fail(req, e),
        }
    }
}

/// The CSRF origin check, see the module docs.
pub fn check_same_origin(req: &Request<'_>) -> Result<(), AppError> {
    let headers = req.headers();
    if headers.get_one("Sec-Fetch-Site") == Some("cross-site") {
        return Err(AppError::Forbidden("cross-site request"));
    }
    let Some(origin) = headers.get_one("Origin") else {
        return Ok(());
    };
    let host = headers
        .get_one("X-Forwarded-Host")
        .or_else(|| headers.get_one("Host"));
    let origin_host = origin
        .split_once("://")
        .map(|(_, rest)| rest.trim_end_matches('/'))
        .unwrap_or("");
    match host {
        Some(h) if !origin_host.is_empty() && origin_host.eq_ignore_ascii_case(h) => Ok(()),
        _ => Err(AppError::Forbidden("cross-origin request")),
    }
}

/// A JSON request body.
///
/// * wrong / missing `Content-Type` → 415 `UNSUPPORTED_MEDIA_TYPE` (this
///   also blocks HTML-form CSRF, which cannot send JSON);
/// * unparseable body → 400 `VALIDATION_FAILED` with the serde message.
#[derive(Debug)]
pub struct JsonBody<T>(pub T);

impl<T> JsonBody<T> {
    /// The parsed value.
    pub fn into_inner(self) -> T {
        self.0
    }
}

#[rocket::async_trait]
impl<'r, T: DeserializeOwned + Send + 'static> FromData<'r> for JsonBody<T> {
    type Error = ();

    async fn from_data(req: &'r Request<'_>, data: Data<'r>) -> data::Outcome<'r, Self, ()> {
        let is_json = req.content_type().map(|ct| ct.is_json()).unwrap_or(false);
        if !is_json {
            let status = GuardFailure::set(
                req,
                AppError::UnsupportedMedia("Send the request as application/json.".into()),
            );
            return data::Outcome::Error((status, ()));
        }
        match Json::<T>::from_data(req, data).await {
            data::Outcome::Success(Json(v)) => data::Outcome::Success(JsonBody(v)),
            data::Outcome::Forward(f) => data::Outcome::Forward(f),
            data::Outcome::Error((status, err)) => {
                use rocket::serde::json::Error as JErr;
                let app = match err {
                    JErr::Io(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                        AppError::Validation(ValidationError::single(
                            "body",
                            "Request body is incomplete.",
                        ))
                    }
                    JErr::Io(_) if status == Status::PayloadTooLarge => AppError::PayloadTooLarge,
                    JErr::Io(_) => AppError::Validation(ValidationError::single(
                        "body",
                        "Request body could not be read.",
                    )),
                    // serde's message names the field and position, e.g.
                    // "missing field `brand` at line 1 column 2". It never
                    // contains server internals, so it is safe to return.
                    JErr::Parse(_, e) => AppError::Validation(ValidationError::single(
                        "body",
                        format!("Invalid JSON: {e}"),
                    )),
                };
                let status = GuardFailure::set(req, app);
                data::Outcome::Error((status, ()))
            }
        }
    }
}
