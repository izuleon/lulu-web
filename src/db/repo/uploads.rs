//! [`UploadRepo`] for Postgres.

use std::collections::HashMap;

use diesel::prelude::*;
use diesel::PgConnection;

use super::{DbResult, UploadRepo};
use crate::db::models::{NewUpload, NewVariant, NewVariantRow, UploadRow, VariantRow};
use crate::db::schema::{upload_variants, uploads};
use crate::error::DbError;

impl UploadRepo for PgConnection {
    fn upsert_upload(&mut self, upload: &NewUpload, variants: &[NewVariant]) -> DbResult<i32> {
        self.transaction::<_, DbError, _>(|conn| {
            let id: i32 = diesel::insert_into(uploads::table)
                .values(upload)
                .on_conflict(uploads::url)
                .do_update()
                .set(upload)
                .returning(uploads::id)
                .get_result(conn)?;
            diesel::delete(upload_variants::table.filter(upload_variants::upload_id.eq(id)))
                .execute(conn)?;
            let rows: Vec<NewVariantRow<'_>> = variants
                .iter()
                .map(|v| NewVariantRow {
                    upload_id: id,
                    format: &v.format,
                    width: v.width,
                    height: v.height,
                    path: &v.path,
                    size_bytes: v.size_bytes,
                })
                .collect();
            if !rows.is_empty() {
                diesel::insert_into(upload_variants::table)
                    .values(&rows)
                    .execute(conn)?;
            }
            Ok(id)
        })
    }

    fn find_upload_by_url(&mut self, url: &str) -> DbResult<Option<UploadRow>> {
        Ok(uploads::table
            .filter(uploads::url.eq(url))
            .select(UploadRow::as_select())
            .first(self)
            .optional()?)
    }

    fn list_uploads(&mut self) -> DbResult<Vec<(UploadRow, Vec<VariantRow>)>> {
        let ups: Vec<UploadRow> = uploads::table
            .select(UploadRow::as_select())
            .order(uploads::id)
            .load(self)?;
        let vars: Vec<VariantRow> = upload_variants::table
            .select(VariantRow::as_select())
            .order((upload_variants::upload_id, upload_variants::width))
            .load(self)?;
        let mut by: HashMap<i32, Vec<VariantRow>> = HashMap::new();
        for v in vars {
            by.entry(v.upload_id).or_default().push(v);
        }
        Ok(ups
            .into_iter()
            .map(|u| {
                let v = by.remove(&u.id).unwrap_or_default();
                (u, v)
            })
            .collect())
    }

    fn delete_upload(&mut self, id: i32) -> DbResult<()> {
        diesel::delete(uploads::table.find(id)).execute(self)?;
        Ok(())
    }
}
