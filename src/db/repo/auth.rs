//! [`UserRepo`] and [`SessionRepo`] for Postgres.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::PgConnection;

use super::{DbResult, SessionRepo, UserRepo};
use crate::db::models::{AdminUser, NewAdminUser, SessionRow};
use crate::db::schema::{admin_users, sessions};

impl UserRepo for PgConnection {
    fn count_users(&mut self) -> DbResult<i64> {
        Ok(admin_users::table.count().get_result(self)?)
    }

    fn find_user_by_username(&mut self, username: &str) -> DbResult<Option<AdminUser>> {
        Ok(admin_users::table
            .filter(admin_users::username.eq(username))
            .select(AdminUser::as_select())
            .first(self)
            .optional()?)
    }

    fn find_user_by_id(&mut self, id: i32) -> DbResult<Option<AdminUser>> {
        Ok(admin_users::table
            .find(id)
            .select(AdminUser::as_select())
            .first(self)
            .optional()?)
    }

    fn create_user(&mut self, username: &str, password_hash: &str) -> DbResult<AdminUser> {
        Ok(diesel::insert_into(admin_users::table)
            .values(NewAdminUser {
                username,
                password_hash,
            })
            .returning(AdminUser::as_returning())
            .get_result(self)?)
    }

    fn update_password(&mut self, user_id: i32, password_hash: &str) -> DbResult<()> {
        diesel::update(admin_users::table.find(user_id))
            .set(admin_users::password_hash.eq(password_hash))
            .execute(self)?;
        Ok(())
    }
}

impl SessionRepo for PgConnection {
    fn create_session(&mut self, row: &SessionRow) -> DbResult<()> {
        diesel::insert_into(sessions::table)
            .values(row)
            .execute(self)?;
        Ok(())
    }

    fn find_session(&mut self, token_hash: &str) -> DbResult<Option<SessionRow>> {
        Ok(sessions::table
            .find(token_hash)
            .select(SessionRow::as_select())
            .first(self)
            .optional()?)
    }

    fn extend_session(&mut self, token_hash: &str, expires_at: DateTime<Utc>) -> DbResult<()> {
        diesel::update(sessions::table.find(token_hash))
            .set(sessions::expires_at.eq(expires_at))
            .execute(self)?;
        Ok(())
    }

    fn delete_session(&mut self, token_hash: &str) -> DbResult<()> {
        diesel::delete(sessions::table.find(token_hash)).execute(self)?;
        Ok(())
    }

    fn delete_user_sessions(&mut self, user_id: i32, keep: Option<&str>) -> DbResult<usize> {
        let q = sessions::table.filter(sessions::user_id.eq(user_id));
        Ok(match keep {
            Some(k) => diesel::delete(q.filter(sessions::token_hash.ne(k))).execute(self)?,
            None => diesel::delete(q).execute(self)?,
        })
    }

    fn delete_expired_sessions(&mut self, now: DateTime<Utc>) -> DbResult<usize> {
        Ok(diesel::delete(sessions::table.filter(sessions::expires_at.lt(now))).execute(self)?)
    }
}
