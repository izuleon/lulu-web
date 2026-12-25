//! Content history: list, preview, restore.

use std::path::Path;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::db::models::RevisionRow;
use crate::db::repo::{ContentRepo, RevisionMeta, RevisionRepo};
use crate::error::{AppError, DbError};
use crate::models::SiteContent;
use crate::services::{content, uploads};

/// One row in the admin History panel.
#[derive(Debug, Clone, Serialize)]
pub struct RevisionSummary {
    /// Revision id.
    pub id: i32,
    /// When it was saved.
    pub saved_at: DateTime<Utc>,
    /// Who saved it.
    pub saved_by: String,
    /// Optional note.
    pub note: String,
    /// Number of dynamic sections.
    pub sections: usize,
    /// Number of portfolio items.
    pub works: usize,
}

fn summarize(row: &RevisionRow) -> RevisionSummary {
    let sections = row.snapshot.get("sections").and_then(|s| s.as_array());
    let works = sections
        .map(|secs| {
            secs.iter()
                .filter_map(|s| s.get("works").and_then(|w| w.as_array()))
                .map(Vec::len)
                .sum()
        })
        .unwrap_or(0);
    RevisionSummary {
        id: row.id,
        saved_at: row.saved_at,
        saved_by: row.saved_by.clone(),
        note: row.note.clone(),
        sections: sections.map(Vec::len).unwrap_or(0),
        works,
    }
}

/// Newest first.
pub fn list<R: RevisionRepo + ?Sized>(
    repo: &mut R,
    limit: i64,
) -> Result<Vec<RevisionSummary>, AppError> {
    Ok(repo.list_revisions(limit)?.iter().map(summarize).collect())
}

/// Parses a stored snapshot (with the current model's defaults, so older
/// snapshots keep working after fields are added).
pub fn snapshot<R: RevisionRepo + ?Sized>(repo: &mut R, id: i32) -> Result<SiteContent, AppError> {
    let row = repo
        .get_revision(id)?
        .ok_or(AppError::NotFound("revision"))?;
    let mut c: SiteContent = serde_json::from_value(row.snapshot)
        .map_err(|e| AppError::from(DbError::Corrupt(format!("revision {id}: {e}"))))?;
    content::normalize(&mut c);
    Ok(c)
}

/// Result of a restore.
#[derive(Debug, Clone, Serialize)]
pub struct RestoreOutcome {
    /// The new revision created by the restore (so it can be undone too).
    pub new_revision: i32,
    /// Images the restored content refers to that no longer exist on disk.
    pub missing_images: Vec<String>,
}

/// Restore = validate + `save_site(snapshot)` in one transaction, which
/// writes a new revision. Missing images only produce warnings.
pub fn restore<R: ContentRepo + RevisionRepo + ?Sized>(
    repo: &mut R,
    id: i32,
    username: &str,
    keep: i64,
    uploads_dir: &Path,
) -> Result<RestoreOutcome, AppError> {
    let snap = snapshot(repo, id)?;
    let missing_images = uploads::missing_files(&snap, uploads_dir);
    let meta = RevisionMeta {
        saved_by: username.to_string(),
        note: format!("Restored revision #{id}"),
        keep,
    };
    let (_, new_revision) = content::save(repo, snap, &meta)?;
    Ok(RestoreOutcome {
        new_revision,
        missing_images,
    })
}
