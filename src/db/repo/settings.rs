//! [`SettingsRepo`] for Postgres.

use diesel::prelude::*;
use diesel::upsert::excluded;
use diesel::PgConnection;

use super::{DbResult, SettingsRepo};
use crate::db::schema::site_settings::dsl as s;

/// Read only the browser icon without loading the portfolio.
pub(crate) fn favicon_svg(conn: &mut PgConnection) -> DbResult<Option<String>> {
    Ok(s::site_settings
        .select(s::favicon_svg)
        .first(conn)
        .optional()?)
}

impl SettingsRepo for PgConnection {
    fn active_theme(&mut self) -> DbResult<Option<String>> {
        Ok(s::site_settings
            .select(s::active_theme)
            .first(self)
            .optional()?)
    }

    fn set_active_theme(&mut self, theme: &str) -> DbResult<()> {
        diesel::insert_into(s::site_settings)
            .values((s::id.eq(1), s::active_theme.eq(theme)))
            .on_conflict(s::id)
            .do_update()
            .set(s::active_theme.eq(excluded(s::active_theme)))
            .execute(self)?;
        Ok(())
    }
}
