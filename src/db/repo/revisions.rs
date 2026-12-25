//! [`RevisionRepo`] for Postgres.

use diesel::prelude::*;
use diesel::PgConnection;

use super::{DbResult, RevisionRepo};
use crate::db::models::RevisionRow;
use crate::db::schema::content_revisions::dsl as r;

impl RevisionRepo for PgConnection {
    fn list_revisions(&mut self, limit: i64) -> DbResult<Vec<RevisionRow>> {
        Ok(r::content_revisions
            .select(RevisionRow::as_select())
            .order(r::id.desc())
            .limit(limit)
            .load(self)?)
    }

    fn get_revision(&mut self, id: i32) -> DbResult<Option<RevisionRow>> {
        Ok(r::content_revisions
            .find(id)
            .select(RevisionRow::as_select())
            .first(self)
            .optional()?)
    }
}
