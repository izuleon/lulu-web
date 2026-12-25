//! Repository traits and their Diesel (`PgConnection`) implementations.
//!
//! Services are generic over these traits, so business rules can be unit
//! tested with an in-memory fake (see `services::content` tests) and the
//! real implementation is tested against Postgres (`tests/repo.rs`).

use chrono::{DateTime, Utc};

use crate::db::models::*;
use crate::error::DbError;
use crate::models::SiteContent;

pub mod auth;
pub mod content;
pub mod revisions;
pub mod settings;
pub mod uploads;

/// Result type of every repository method.
pub type DbResult<T> = Result<T, DbError>;

/// Who saved a revision and why.
#[derive(Debug, Clone, Default)]
pub struct RevisionMeta {
    /// Username (or `cli:seed`, `restore:<id>`, …).
    pub saved_by: String,
    /// Optional note typed by the admin.
    pub note: String,
    /// How many revisions to keep (older ones are pruned in the same
    /// transaction).
    pub keep: i64,
}

/// The site content, stored in normalised tables.
pub trait ContentRepo {
    /// `true` once content has been seeded / saved.
    fn has_content(&mut self) -> DbResult<bool>;
    /// Assembles the full [`SiteContent`] from all tables (a fixed number of
    /// queries, no N+1). `None` if nothing has been saved yet.
    fn load_site(&mut self) -> DbResult<Option<SiteContent>>;
    /// Replaces everything in **one transaction** and writes a
    /// `content_revisions` snapshot in the same transaction. Returns the new
    /// revision id. Content must already be validated and normalised.
    fn save_site(&mut self, content: &SiteContent, meta: &RevisionMeta) -> DbResult<i32>;
}

/// Content history.
pub trait RevisionRepo {
    /// Newest first.
    fn list_revisions(&mut self, limit: i64) -> DbResult<Vec<RevisionRow>>;
    /// One revision.
    fn get_revision(&mut self, id: i32) -> DbResult<Option<RevisionRow>>;
}

/// Site-wide settings that are not part of the content document.
pub trait SettingsRepo {
    /// Stored theme id, if any.
    fn active_theme(&mut self) -> DbResult<Option<String>>;
    /// Stores the theme id.
    fn set_active_theme(&mut self, theme: &str) -> DbResult<()>;
}

/// Admin users.
pub trait UserRepo {
    /// Number of admin users.
    fn count_users(&mut self) -> DbResult<i64>;
    /// Lookup by username.
    fn find_user_by_username(&mut self, username: &str) -> DbResult<Option<AdminUser>>;
    /// Lookup by id.
    fn find_user_by_id(&mut self, id: i32) -> DbResult<Option<AdminUser>>;
    /// Creates a user with an already-hashed password.
    fn create_user(&mut self, username: &str, password_hash: &str) -> DbResult<AdminUser>;
    /// Replaces a user's password hash.
    fn update_password(&mut self, user_id: i32, password_hash: &str) -> DbResult<()>;
}

/// DB-backed sessions (survive restarts, expire).
pub trait SessionRepo {
    /// Stores a new session.
    fn create_session(&mut self, row: &SessionRow) -> DbResult<()>;
    /// Lookup by token hash (expired sessions are returned too, so the caller
    /// can say `SESSION_EXPIRED`).
    fn find_session(&mut self, token_hash: &str) -> DbResult<Option<SessionRow>>;
    /// Moves the expiry forward (sliding sessions).
    fn extend_session(&mut self, token_hash: &str, expires_at: DateTime<Utc>) -> DbResult<()>;
    /// Logout.
    fn delete_session(&mut self, token_hash: &str) -> DbResult<()>;
    /// Deletes all sessions of a user, optionally keeping one.
    fn delete_user_sessions(&mut self, user_id: i32, keep: Option<&str>) -> DbResult<usize>;
    /// Cleanup job.
    fn delete_expired_sessions(&mut self, now: DateTime<Utc>) -> DbResult<usize>;
}

/// Uploaded files and their generated variants.
pub trait UploadRepo {
    /// Inserts or updates an upload (by url) and replaces its variants.
    fn upsert_upload(&mut self, upload: &NewUpload, variants: &[NewVariant]) -> DbResult<i32>;
    /// Lookup by public URL.
    fn find_upload_by_url(&mut self, url: &str) -> DbResult<Option<UploadRow>>;
    /// Every upload with its variants (for the image index).
    fn list_uploads(&mut self) -> DbResult<Vec<(UploadRow, Vec<VariantRow>)>>;
    /// Deletes an upload row (variants cascade).
    fn delete_upload(&mut self, id: i32) -> DbResult<()>;
}
