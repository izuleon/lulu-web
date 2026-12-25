//! Error types.
//!
//! * Library code returns a **typed error per area** ([`ConfigError`],
//!   [`DbError`], [`AuthError`], [`ValidationError`], [`UploadError`],
//!   [`ContentError`]).
//! * HTTP handlers return [`AppError`], which wraps those with `From`, so `?`
//!   works everywhere. Its [`Responder`] impl turns it into the JSON error
//!   contract below and **logs it once** (5xx → `error`, saved to disk;
//!   4xx → `warn`, console only).
//! * The binary / CLI uses `anyhow` with `.context(..)`.
//!
//! ```json
//! { "ok": false,
//!   "error": { "code": "VALIDATION_FAILED", "message": "Some fields are invalid.",
//!              "fields": [{ "field": "sections", "message": "Maximum of 10 sections." }],
//!              "request_id": "c0ffee…" } }
//! ```
//!
//! A 5xx response never contains the inner error text; the cause is logged
//! under the same `request_id`. See `context/errors.md`.

use std::fmt;
use std::panic::Location;
use std::sync::Mutex;

use rocket::http::{ContentType, Status};
use rocket::response::{self, Responder};
use rocket::serde::json::Json;
use rocket::{Request, Response};
use serde::Serialize;

use crate::request_id::RequestId;

// --------------------------------------------------------------------- codes

/// Stable, machine-readable error codes. The admin UI switches on these;
/// never rename one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    /// 400 — input failed validation; see `fields`.
    ValidationFailed,
    /// 401 — not logged in.
    Unauthorized,
    /// 401 — the session cookie was valid but has expired.
    SessionExpired,
    /// 401 — wrong username/password (does **not** log the user out).
    InvalidCredentials,
    /// 403 — e.g. cross-origin request to the admin API.
    Forbidden,
    /// 404
    NotFound,
    /// 409 — e.g. a unique value already exists.
    Conflict,
    /// 413
    PayloadTooLarge,
    /// 415
    UnsupportedMediaType,
    /// 429
    RateLimited,
    /// 500 — details are in the log under `request_id`.
    InternalError,
    /// 503 — e.g. the database is unreachable.
    ServiceUnavailable,
}

impl ErrorCode {
    /// The code as it appears in JSON (`"VALIDATION_FAILED"`).
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::ValidationFailed => "VALIDATION_FAILED",
            ErrorCode::Unauthorized => "UNAUTHORIZED",
            ErrorCode::SessionExpired => "SESSION_EXPIRED",
            ErrorCode::InvalidCredentials => "INVALID_CREDENTIALS",
            ErrorCode::Forbidden => "FORBIDDEN",
            ErrorCode::NotFound => "NOT_FOUND",
            ErrorCode::Conflict => "CONFLICT",
            ErrorCode::PayloadTooLarge => "PAYLOAD_TOO_LARGE",
            ErrorCode::UnsupportedMediaType => "UNSUPPORTED_MEDIA_TYPE",
            ErrorCode::RateLimited => "RATE_LIMITED",
            ErrorCode::InternalError => "INTERNAL_ERROR",
            ErrorCode::ServiceUnavailable => "SERVICE_UNAVAILABLE",
        }
    }

    /// Best code for a bare HTTP status (used by catchers).
    pub fn from_status(status: Status) -> Self {
        match status.code {
            400 | 422 => ErrorCode::ValidationFailed,
            401 => ErrorCode::Unauthorized,
            403 => ErrorCode::Forbidden,
            404 => ErrorCode::NotFound,
            409 => ErrorCode::Conflict,
            413 => ErrorCode::PayloadTooLarge,
            415 => ErrorCode::UnsupportedMediaType,
            429 => ErrorCode::RateLimited,
            503 => ErrorCode::ServiceUnavailable,
            _ => ErrorCode::InternalError,
        }
    }

    /// Default user-facing message for a code.
    pub fn default_message(self) -> &'static str {
        match self {
            ErrorCode::ValidationFailed => "Some fields are invalid.",
            ErrorCode::Unauthorized => "Please log in.",
            ErrorCode::SessionExpired => "Your session has expired. Please log in again.",
            ErrorCode::InvalidCredentials => "Invalid username or password.",
            ErrorCode::Forbidden => "This request is not allowed.",
            ErrorCode::NotFound => "Not found.",
            ErrorCode::Conflict => "That conflicts with existing data.",
            ErrorCode::PayloadTooLarge => "The upload is too large.",
            ErrorCode::UnsupportedMediaType => "Unsupported media type.",
            ErrorCode::RateLimited => "Too many attempts. Please wait a few minutes.",
            ErrorCode::InternalError => "Something went wrong on our side.",
            ErrorCode::ServiceUnavailable => "The service is temporarily unavailable.",
        }
    }
}

// ------------------------------------------------------------ domain errors

/// Missing or invalid configuration. Always names the variable.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// A required env var is not set.
    #[error("missing required environment variable {0} (see .env.example)")]
    Missing(&'static str),
    /// An env var has an unusable value.
    #[error("invalid value for {var}: {reason}")]
    Invalid {
        /// Variable name.
        var: &'static str,
        /// What is wrong with it.
        reason: String,
    },
    /// `.env` exists but could not be parsed.
    #[error("failed to read .env: {0}")]
    Dotenv(String),
}

/// Database failures.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// Could not connect.
    #[error("database connection failed: {0}")]
    Connection(String),
    /// A query failed.
    #[error(transparent)]
    Query(#[from] diesel::result::Error),
    /// Running migrations failed.
    #[error("migration failed: {0}")]
    Migration(String),
    /// Stored data could not be (de)serialised.
    #[error("corrupt stored data: {0}")]
    Corrupt(String),
}

/// Authentication failures.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuthError {
    /// Wrong username or password.
    #[error("invalid credentials")]
    InvalidCredentials,
    /// No session cookie, or it does not match a session.
    #[error("not logged in")]
    MissingSession,
    /// The session existed but has expired.
    #[error("session expired")]
    SessionExpired,
    /// Too many failed attempts from this client.
    #[error("rate limited")]
    RateLimited,
}

/// One invalid field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldError {
    /// Dotted path matching the admin form, e.g. `sections.1.works.0.slug`.
    pub field: String,
    /// Human-readable problem.
    pub message: String,
}

/// A list of field problems, so *all* of them come back at once.
#[derive(Debug, Clone, Default, PartialEq, Eq, thiserror::Error)]
#[error("validation failed: {}", .fields.iter().map(|f| format!("{}: {}", f.field, f.message)).collect::<Vec<_>>().join("; "))]
pub struct ValidationError {
    /// The problems.
    pub fields: Vec<FieldError>,
}

impl ValidationError {
    /// Empty list.
    pub fn new() -> Self {
        Self::default()
    }
    /// Single-field error.
    pub fn single(field: impl Into<String>, message: impl Into<String>) -> Self {
        let mut v = Self::new();
        v.add(field, message);
        v
    }
    /// Adds a problem.
    pub fn add(&mut self, field: impl Into<String>, message: impl Into<String>) {
        self.fields.push(FieldError {
            field: field.into(),
            message: message.into(),
        });
    }
    /// `true` if there are no problems.
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
    /// `Ok(())` if empty, else `Err(self)`.
    pub fn into_result(self) -> Result<(), ValidationError> {
        if self.is_empty() {
            Ok(())
        } else {
            Err(self)
        }
    }
}

/// Upload failures.
#[derive(Debug, thiserror::Error)]
pub enum UploadError {
    /// Not an allowed image type (SVG is always blocked).
    #[error("unsupported file type: {0}")]
    Unsupported(String),
    /// Bigger than `UPLOAD_MAX_MB`.
    #[error("file too large")]
    TooLarge,
    /// More pixels than `IMAGE_MAX_PIXELS` (decompression-bomb guard).
    #[error("image dimensions too large: {width}x{height}")]
    TooManyPixels {
        /// Width in px.
        width: u32,
        /// Height in px.
        height: u32,
    },
    /// The file looks like an image but cannot be decoded.
    #[error("image could not be decoded: {0}")]
    Corrupt(String),
    /// Writing the file failed.
    #[error("failed to store upload: {0}")]
    Persist(#[from] std::io::Error),
    /// Encoding a variant failed.
    #[error("failed to encode image variant: {0}")]
    Encode(String),
}

/// Content rule violations; converted into [`ValidationError`] fields.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ContentError {
    /// More than [`crate::services::content::MAX_SECTIONS`] sections.
    #[error("Maximum of {max} sections.")]
    TooManySections {
        /// The limit.
        max: usize,
    },
    /// `section_type` is not in the registry.
    #[error("Unknown section type `{0}`.")]
    UnknownSectionType(String),
}

// ------------------------------------------------------------------ AppError

/// Wrapper for unexpected failures: the cause plus where it happened.
pub struct InternalError {
    /// The cause, with its `.context()` chain.
    pub source: anyhow::Error,
    /// Where the error was converted into an `AppError` (the `?` site).
    pub location: &'static Location<'static>,
}

impl fmt::Debug for InternalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:#} (at {})", self.source, self.location)
    }
}

/// The error type every HTTP handler returns.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// 400 `VALIDATION_FAILED`
    #[error("{0}")]
    Validation(ValidationError),
    /// 401 `UNAUTHORIZED` / `SESSION_EXPIRED` / `INVALID_CREDENTIALS`
    #[error("{0}")]
    Unauthorized(AuthError),
    /// 403 `FORBIDDEN`
    #[error("forbidden: {0}")]
    Forbidden(&'static str),
    /// 404 `NOT_FOUND` — the argument names what was not found.
    #[error("{0} not found")]
    NotFound(&'static str),
    /// 409 `CONFLICT` — the message is shown to the user.
    #[error("conflict: {0}")]
    Conflict(String),
    /// 413 `PAYLOAD_TOO_LARGE`
    #[error("payload too large")]
    PayloadTooLarge,
    /// 415 `UNSUPPORTED_MEDIA_TYPE` — the message is shown to the user.
    #[error("unsupported media: {0}")]
    UnsupportedMedia(String),
    /// 429 `RATE_LIMITED`
    #[error("rate limited")]
    RateLimited,
    /// 503 `SERVICE_UNAVAILABLE` — details logged, never returned.
    #[error("service unavailable: {0:?}")]
    Unavailable(InternalError),
    /// 500 `INTERNAL_ERROR` — details logged, never returned.
    #[error("internal error: {0:?}")]
    Internal(InternalError),
}

impl AppError {
    /// Builds an [`AppError::Internal`] from anything error-like, recording
    /// the caller's location.
    #[track_caller]
    pub fn internal(err: impl Into<anyhow::Error>) -> Self {
        AppError::Internal(InternalError {
            source: err.into(),
            location: Location::caller(),
        })
    }

    /// HTTP status for this error.
    pub fn status(&self) -> Status {
        match self {
            AppError::Validation(_) => Status::BadRequest,
            AppError::Unauthorized(AuthError::RateLimited) | AppError::RateLimited => {
                Status::TooManyRequests
            }
            AppError::Unauthorized(_) => Status::Unauthorized,
            AppError::Forbidden(_) => Status::Forbidden,
            AppError::NotFound(_) => Status::NotFound,
            AppError::Conflict(_) => Status::Conflict,
            AppError::PayloadTooLarge => Status::PayloadTooLarge,
            AppError::UnsupportedMedia(_) => Status::UnsupportedMediaType,
            AppError::Unavailable(_) => Status::ServiceUnavailable,
            AppError::Internal(_) => Status::InternalServerError,
        }
    }

    /// Stable error code for this error.
    pub fn code(&self) -> ErrorCode {
        match self {
            AppError::Validation(_) => ErrorCode::ValidationFailed,
            AppError::Unauthorized(AuthError::InvalidCredentials) => ErrorCode::InvalidCredentials,
            AppError::Unauthorized(AuthError::SessionExpired) => ErrorCode::SessionExpired,
            AppError::Unauthorized(AuthError::MissingSession) => ErrorCode::Unauthorized,
            AppError::Unauthorized(AuthError::RateLimited) | AppError::RateLimited => {
                ErrorCode::RateLimited
            }
            AppError::Forbidden(_) => ErrorCode::Forbidden,
            AppError::NotFound(_) => ErrorCode::NotFound,
            AppError::Conflict(_) => ErrorCode::Conflict,
            AppError::PayloadTooLarge => ErrorCode::PayloadTooLarge,
            AppError::UnsupportedMedia(_) => ErrorCode::UnsupportedMediaType,
            AppError::Unavailable(_) => ErrorCode::ServiceUnavailable,
            AppError::Internal(_) => ErrorCode::InternalError,
        }
    }

    /// The message safe to show a user. Never includes internal details.
    pub fn public_message(&self) -> String {
        match self {
            AppError::NotFound(what) => format!("{} not found.", capitalise(what)),
            AppError::Conflict(msg) | AppError::UnsupportedMedia(msg) => msg.clone(),
            AppError::Validation(v) if v.fields.len() == 1 => v.fields[0].message.clone(),
            _ => self.code().default_message().to_string(),
        }
    }

    /// Field problems, if this is a validation error.
    pub fn fields(&self) -> &[FieldError] {
        match self {
            AppError::Validation(v) => &v.fields,
            _ => &[],
        }
    }

    /// Logs this error once: 5xx → `error` (saved to `logs/`), 4xx → `warn`
    /// (console only). Called by the responder; do not call it yourself.
    pub fn log(&self, request_id: &str, method: &str, path: &str) {
        match self {
            AppError::Internal(inner) | AppError::Unavailable(inner) => {
                tracing::error!(
                    request_id,
                    method,
                    path,
                    status = self.status().code,
                    at = %inner.location,
                    "{:#}",
                    inner.source
                );
            }
            other => {
                tracing::warn!(
                    request_id,
                    method,
                    path,
                    status = other.status().code,
                    code = other.code().as_str(),
                    "{other}"
                );
            }
        }
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------- From conversions

impl From<ValidationError> for AppError {
    fn from(v: ValidationError) -> Self {
        AppError::Validation(v)
    }
}

impl From<ContentError> for AppError {
    fn from(e: ContentError) -> Self {
        let field = match e {
            ContentError::TooManySections { .. } => "sections",
            ContentError::UnknownSectionType(_) => "section_type",
        };
        AppError::Validation(ValidationError::single(field, e.to_string()))
    }
}

impl From<AuthError> for AppError {
    fn from(e: AuthError) -> Self {
        match e {
            AuthError::RateLimited => AppError::RateLimited,
            other => AppError::Unauthorized(other),
        }
    }
}

impl From<DbError> for AppError {
    #[track_caller]
    fn from(e: DbError) -> Self {
        let location = Location::caller();
        match e {
            DbError::Query(q) => from_diesel(q, location),
            DbError::Connection(_) => AppError::Unavailable(InternalError {
                source: anyhow::Error::new(e),
                location,
            }),
            other => AppError::Internal(InternalError {
                source: anyhow::Error::new(other),
                location,
            }),
        }
    }
}

impl From<diesel::result::Error> for AppError {
    #[track_caller]
    fn from(e: diesel::result::Error) -> Self {
        from_diesel(e, Location::caller())
    }
}

/// Explicit Diesel mapping: `NotFound` → 404, unique violation → 409,
/// foreign-key violation → 400, everything else → 500.
fn from_diesel(e: diesel::result::Error, location: &'static Location<'static>) -> AppError {
    use diesel::result::{DatabaseErrorKind, Error};
    match &e {
        Error::NotFound => AppError::NotFound("record"),
        Error::DatabaseError(DatabaseErrorKind::UniqueViolation, info) => {
            let constraint = info.constraint_name().unwrap_or_default();
            let msg = if constraint.contains("slug") {
                "Another project already uses this slug."
            } else if constraint.contains("anchor") {
                "Another section already uses this anchor id."
            } else if constraint.contains("username") {
                "That username is taken."
            } else {
                "That value already exists."
            };
            AppError::Conflict(msg.to_string())
        }
        Error::DatabaseError(DatabaseErrorKind::ForeignKeyViolation, _) => AppError::Validation(
            ValidationError::single("reference", "Refers to something that does not exist."),
        ),
        Error::DatabaseError(DatabaseErrorKind::ClosedConnection, _) => {
            AppError::Unavailable(InternalError {
                source: anyhow::Error::new(e),
                location,
            })
        }
        _ => AppError::Internal(InternalError {
            source: anyhow::Error::new(e),
            location,
        }),
    }
}

impl From<UploadError> for AppError {
    #[track_caller]
    fn from(e: UploadError) -> Self {
        match e {
            UploadError::Unsupported(what) => AppError::UnsupportedMedia(format!(
                "Unsupported file type ({what}). Use JPG, PNG, WebP or GIF."
            )),
            UploadError::TooLarge => AppError::PayloadTooLarge,
            UploadError::TooManyPixels { width, height } => {
                AppError::Validation(ValidationError::single(
                    "file",
                    format!("Image is too large ({width}×{height} px)."),
                ))
            }
            UploadError::Corrupt(_) => AppError::Validation(ValidationError::single(
                "file",
                "The file could not be read as an image.",
            )),
            other => AppError::internal(other),
        }
    }
}

impl From<anyhow::Error> for AppError {
    #[track_caller]
    fn from(e: anyhow::Error) -> Self {
        AppError::internal(e)
    }
}

impl From<std::io::Error> for AppError {
    #[track_caller]
    fn from(e: std::io::Error) -> Self {
        AppError::internal(e)
    }
}

impl From<serde_json::Error> for AppError {
    #[track_caller]
    fn from(e: serde_json::Error) -> Self {
        AppError::internal(e)
    }
}

impl From<rocket::tokio::task::JoinError> for AppError {
    #[track_caller]
    fn from(e: rocket::tokio::task::JoinError) -> Self {
        AppError::internal(e)
    }
}

// ----------------------------------------------------------- JSON rendering

/// The `error` object of the JSON contract.
#[derive(Debug, Serialize)]
pub struct ErrorBody {
    /// Stable code, e.g. `VALIDATION_FAILED`.
    pub code: ErrorCode,
    /// Safe, human-readable message.
    pub message: String,
    /// Field problems (validation only).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldError>,
    /// Matches the `X-Request-Id` header and the log line.
    pub request_id: String,
}

/// The full JSON error response.
#[derive(Debug, Serialize)]
pub struct ErrorEnvelope {
    /// Always `false`.
    pub ok: bool,
    /// Details.
    pub error: ErrorBody,
}

impl ErrorEnvelope {
    /// Builds the response body for an error.
    pub fn from_app_error(err: &AppError, request_id: &str) -> Self {
        ErrorEnvelope {
            ok: false,
            error: ErrorBody {
                code: err.code(),
                message: err.public_message(),
                fields: err.fields().to_vec(),
                request_id: request_id.to_string(),
            },
        }
    }

    /// Builds a body from a bare status (catchers without a richer error).
    pub fn from_status(status: Status, request_id: &str) -> Self {
        let code = ErrorCode::from_status(status);
        ErrorEnvelope {
            ok: false,
            error: ErrorBody {
                code,
                message: code.default_message().to_string(),
                fields: vec![],
                request_id: request_id.to_string(),
            },
        }
    }
}

impl<'r> Responder<'r, 'static> for AppError {
    /// `/api/*`: logs and renders the JSON contract. Pages: hands the error
    /// to the catcher (which logs it and renders the themed HTML page).
    fn respond_to(self, req: &'r Request<'_>) -> response::Result<'static> {
        let path = req.uri().path();
        if !crate::routes::catchers::is_api(path.as_str()) {
            let status = GuardFailure::set(req, self);
            return Err(status);
        }
        let rid = RequestId::of(req);
        self.log(rid.as_str(), req.method().as_str(), path.as_str());
        let body = ErrorEnvelope::from_app_error(&self, rid.as_str());
        Response::build_from(Json(body).respond_to(req)?)
            .status(self.status())
            .header(ContentType::JSON)
            .ok()
    }
}

// ---------------------------------------------------- request-guard failures

/// Request guards can only fail with a bare `Status`. To keep the richer
/// [`AppError`] (e.g. `SESSION_EXPIRED` vs `UNAUTHORIZED`), a guard stores it
/// here with [`GuardFailure::set`] and the catcher picks it up with
/// [`GuardFailure::take`].
#[derive(Default)]
pub struct GuardFailure(Mutex<Option<AppError>>);

impl GuardFailure {
    /// Records the error for this request and returns its status.
    pub fn set(req: &Request<'_>, err: AppError) -> Status {
        let status = err.status();
        let slot = req.local_cache(GuardFailure::default);
        if let Ok(mut guard) = slot.0.lock() {
            *guard = Some(err);
        }
        status
    }

    /// Takes the recorded error, if any.
    pub fn take(req: &Request<'_>) -> Option<AppError> {
        let slot = req.local_cache(GuardFailure::default);
        slot.0.lock().ok().and_then(|mut g| g.take())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_variants() -> Vec<(AppError, u16, &'static str)> {
        vec![
            (
                AppError::Validation(ValidationError::single("x", "bad")),
                400,
                "VALIDATION_FAILED",
            ),
            (
                AppError::Unauthorized(AuthError::MissingSession),
                401,
                "UNAUTHORIZED",
            ),
            (
                AppError::Unauthorized(AuthError::SessionExpired),
                401,
                "SESSION_EXPIRED",
            ),
            (
                AppError::Unauthorized(AuthError::InvalidCredentials),
                401,
                "INVALID_CREDENTIALS",
            ),
            (
                AppError::Unauthorized(AuthError::RateLimited),
                429,
                "RATE_LIMITED",
            ),
            (AppError::Forbidden("x"), 403, "FORBIDDEN"),
            (AppError::NotFound("page"), 404, "NOT_FOUND"),
            (AppError::Conflict("dup".into()), 409, "CONFLICT"),
            (AppError::PayloadTooLarge, 413, "PAYLOAD_TOO_LARGE"),
            (
                AppError::UnsupportedMedia("svg".into()),
                415,
                "UNSUPPORTED_MEDIA_TYPE",
            ),
            (AppError::RateLimited, 429, "RATE_LIMITED"),
            (
                AppError::Unavailable(InternalError {
                    source: anyhow::anyhow!("db down"),
                    location: Location::caller(),
                }),
                503,
                "SERVICE_UNAVAILABLE",
            ),
            (
                AppError::internal(anyhow::anyhow!("boom")),
                500,
                "INTERNAL_ERROR",
            ),
        ]
    }

    #[test]
    fn every_variant_maps_to_status_and_code() {
        for (err, status, code) in all_variants() {
            assert_eq!(err.status().code, status, "{err:?}");
            assert_eq!(err.code().as_str(), code, "{err:?}");
            // serde name and as_str agree
            assert_eq!(serde_json::to_value(err.code()).unwrap(), code);
        }
    }

    #[test]
    fn internal_error_body_never_contains_inner_text() {
        let secret = "password=hunter2 at /srv/db";
        for err in [
            AppError::internal(anyhow::anyhow!(secret)),
            AppError::from(DbError::Connection(secret.into())),
            AppError::from(DbError::Corrupt(secret.into())),
        ] {
            let body = serde_json::to_string(&ErrorEnvelope::from_app_error(&err, "rid")).unwrap();
            assert!(!body.contains("hunter2"), "{body}");
            assert!(body.contains("\"request_id\":\"rid\""));
        }
    }

    #[test]
    fn diesel_errors_map_explicitly() {
        let nf = AppError::from(diesel::result::Error::NotFound);
        assert_eq!(nf.status(), Status::NotFound);
        let other = AppError::from(diesel::result::Error::RollbackTransaction);
        assert_eq!(other.status(), Status::InternalServerError);
    }

    #[test]
    fn validation_collects_all_fields() {
        let mut v = ValidationError::new();
        v.add("a", "one");
        v.add("b", "two");
        let err = AppError::from(v);
        let body = ErrorEnvelope::from_app_error(&err, "r");
        assert_eq!(body.error.fields.len(), 2);
        assert_eq!(body.error.message, "Some fields are invalid.");
    }

    #[test]
    fn upload_errors_map() {
        assert_eq!(
            AppError::from(UploadError::Unsupported("svg".into())).status(),
            Status::UnsupportedMediaType
        );
        assert_eq!(
            AppError::from(UploadError::TooLarge).status(),
            Status::PayloadTooLarge
        );
    }

    #[test]
    fn internal_records_caller_location() {
        let err = AppError::internal(anyhow::anyhow!("x"));
        match err {
            AppError::Internal(i) => assert!(i.location.file().ends_with("error.rs")),
            _ => unreachable!(),
        }
    }
}
