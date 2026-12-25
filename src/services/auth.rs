//! Login, sessions, password changes and admin bootstrap.

use chrono::{DateTime, Duration, Utc};

use crate::auth::{password, token};
use crate::config::Secret;
use crate::db::models::{AdminUser, SessionRow};
use crate::db::repo::{SessionRepo, UserRepo};
use crate::error::{AppError, AuthError};

/// Result of a successful session check.
#[derive(Debug, Clone)]
pub struct SessionCheck {
    /// The logged-in user.
    pub user: AdminUser,
    /// SHA-256 of the token.
    pub token_hash: String,
    /// `true` if the expiry was moved forward (refresh the cookie).
    pub extended: bool,
}

/// Verifies username + password and creates a session. Returns the raw
/// token for the cookie.
///
/// Any repository error is returned as an error: a DB failure can never
/// fall back to a default password (the old code did).
pub fn login<R: UserRepo + SessionRepo + ?Sized>(
    repo: &mut R,
    username: &str,
    password_plain: &str,
    ttl_days: i64,
    now: DateTime<Utc>,
) -> Result<(String, AdminUser), AppError> {
    let user = repo.find_user_by_username(username.trim())?;
    let ok = match &user {
        Some(u) => password::verify(password_plain, &u.password_hash),
        None => {
            // Same work as a real check, so timing does not reveal usernames.
            let _ = password::verify(password_plain, password::dummy_hash());
            false
        }
    };
    let user = match (ok, user) {
        (true, Some(u)) => u,
        _ => return Err(AuthError::InvalidCredentials.into()),
    };

    // Housekeeping: drop expired sessions whenever someone logs in.
    repo.delete_expired_sessions(now)?;

    let raw = token::generate();
    repo.create_session(&SessionRow {
        token_hash: token::hash(&raw),
        user_id: user.id,
        created_at: now,
        expires_at: now + Duration::days(ttl_days),
    })?;
    Ok((raw, user))
}

/// Checks a session token. Sliding expiry: if more than an hour has passed
/// since the last extension, the expiry moves to `now + ttl`.
pub fn validate_session<R: UserRepo + SessionRepo + ?Sized>(
    repo: &mut R,
    raw_token: &str,
    ttl_days: i64,
    now: DateTime<Utc>,
) -> Result<SessionCheck, AppError> {
    let token_hash = token::hash(raw_token);
    let Some(session) = repo.find_session(&token_hash)? else {
        return Err(AuthError::MissingSession.into());
    };
    if session.expires_at <= now {
        repo.delete_session(&token_hash)?;
        return Err(AuthError::SessionExpired.into());
    }
    let Some(user) = repo.find_user_by_id(session.user_id)? else {
        return Err(AuthError::MissingSession.into());
    };
    let full = now + Duration::days(ttl_days);
    let extended = full - session.expires_at > Duration::hours(1);
    if extended {
        repo.extend_session(&token_hash, full)?;
    }
    Ok(SessionCheck {
        user,
        token_hash,
        extended,
    })
}

/// Ends one session.
pub fn logout<R: SessionRepo + ?Sized>(repo: &mut R, token_hash: &str) -> Result<(), AppError> {
    repo.delete_session(token_hash)?;
    Ok(())
}

/// Changes the password after checking the current one, and logs out every
/// *other* session of this user.
///
/// * wrong current password → 401 `INVALID_CREDENTIALS`
/// * new password breaks the rules → 400 `VALIDATION_FAILED`
pub fn change_password<R: UserRepo + SessionRepo + ?Sized>(
    repo: &mut R,
    user_id: i32,
    current: &str,
    new: &str,
    keep_session: &str,
) -> Result<(), AppError> {
    let user = repo
        .find_user_by_id(user_id)?
        .ok_or(AppError::Unauthorized(AuthError::MissingSession))?;
    if !password::verify(current, &user.password_hash) {
        return Err(AuthError::InvalidCredentials.into());
    }
    password::check_rules("new_password", new)?;
    let hashed = password::hash(new)?;
    repo.update_password(user.id, &hashed)?;
    repo.delete_user_sessions(user.id, Some(keep_session))?;
    Ok(())
}

/// What [`ensure_admin`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum EnsureAdmin {
    /// At least one admin already existed.
    Exists,
    /// The admin was created from `ADMIN_USERNAME` / `ADMIN_PASSWORD`.
    Created,
}

/// Creates the admin user from env if there is none. Fails with a clear
/// message if there is no admin and no `ADMIN_PASSWORD`.
pub fn ensure_admin<R: UserRepo + ?Sized>(
    repo: &mut R,
    username: &str,
    password_env: Option<&Secret>,
) -> anyhow::Result<EnsureAdmin> {
    if repo.count_users()? > 0 {
        return Ok(EnsureAdmin::Exists);
    }
    let Some(pw) = password_env else {
        anyhow::bail!(
            "no admin user exists and ADMIN_PASSWORD is not set. \
             Set ADMIN_USERNAME / ADMIN_PASSWORD in .env (or the systemd EnvironmentFile) \
             and start again, or run `hoopoe-cms admin reset-password`."
        );
    };
    password::check_rules("ADMIN_PASSWORD", pw.expose())
        .map_err(|e| anyhow::anyhow!("ADMIN_PASSWORD is too weak: {e}"))?;
    let hashed = password::hash(pw.expose())?;
    repo.create_user(username, &hashed)?;
    Ok(EnsureAdmin::Created)
}

/// Sets a new password (creating the user if missing) and clears **all**
/// sessions. Used by `hoopoe-cms admin reset-password` over SSH.
pub fn reset_password<R: UserRepo + SessionRepo + ?Sized>(
    repo: &mut R,
    username: &str,
    new: &str,
) -> anyhow::Result<()> {
    password::check_rules("password", new).map_err(|e| anyhow::anyhow!("{e}"))?;
    let hashed = password::hash(new)?;
    match repo.find_user_by_username(username)? {
        Some(u) => {
            repo.update_password(u.id, &hashed)?;
            repo.delete_user_sessions(u.id, None)?;
        }
        None => {
            repo.create_user(username, &hashed)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::repo::DbResult;
    use crate::error::DbError;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        users: Vec<AdminUser>,
        sessions: HashMap<String, SessionRow>,
        fail: bool,
    }

    impl Fake {
        fn check(&self) -> DbResult<()> {
            if self.fail {
                Err(DbError::Connection("db down".into()))
            } else {
                Ok(())
            }
        }
        fn with_admin(pw: &str) -> Self {
            Fake {
                users: vec![AdminUser {
                    id: 1,
                    username: "admin".into(),
                    password_hash: password::hash(pw).unwrap(),
                }],
                ..Default::default()
            }
        }
    }

    impl UserRepo for Fake {
        fn count_users(&mut self) -> DbResult<i64> {
            self.check()?;
            Ok(self.users.len() as i64)
        }
        fn find_user_by_username(&mut self, u: &str) -> DbResult<Option<AdminUser>> {
            self.check()?;
            Ok(self.users.iter().find(|x| x.username == u).cloned())
        }
        fn find_user_by_id(&mut self, id: i32) -> DbResult<Option<AdminUser>> {
            self.check()?;
            Ok(self.users.iter().find(|x| x.id == id).cloned())
        }
        fn create_user(&mut self, u: &str, h: &str) -> DbResult<AdminUser> {
            self.check()?;
            let user = AdminUser {
                id: self.users.len() as i32 + 1,
                username: u.into(),
                password_hash: h.into(),
            };
            self.users.push(user.clone());
            Ok(user)
        }
        fn update_password(&mut self, id: i32, h: &str) -> DbResult<()> {
            self.check()?;
            if let Some(u) = self.users.iter_mut().find(|x| x.id == id) {
                u.password_hash = h.into();
            }
            Ok(())
        }
    }

    impl SessionRepo for Fake {
        fn create_session(&mut self, row: &SessionRow) -> DbResult<()> {
            self.check()?;
            self.sessions.insert(row.token_hash.clone(), row.clone());
            Ok(())
        }
        fn find_session(&mut self, h: &str) -> DbResult<Option<SessionRow>> {
            self.check()?;
            Ok(self.sessions.get(h).cloned())
        }
        fn extend_session(&mut self, h: &str, e: DateTime<Utc>) -> DbResult<()> {
            if let Some(s) = self.sessions.get_mut(h) {
                s.expires_at = e;
            }
            Ok(())
        }
        fn delete_session(&mut self, h: &str) -> DbResult<()> {
            self.sessions.remove(h);
            Ok(())
        }
        fn delete_user_sessions(&mut self, uid: i32, keep: Option<&str>) -> DbResult<usize> {
            let before = self.sessions.len();
            self.sessions
                .retain(|k, s| s.user_id != uid || Some(k.as_str()) == keep);
            Ok(before - self.sessions.len())
        }
        fn delete_expired_sessions(&mut self, now: DateTime<Utc>) -> DbResult<usize> {
            let before = self.sessions.len();
            self.sessions.retain(|_, s| s.expires_at > now);
            Ok(before - self.sessions.len())
        }
    }

    #[test]
    fn login_success_and_failure() {
        let mut repo = Fake::with_admin("right-password");
        let now = Utc::now();
        assert!(matches!(
            login(&mut repo, "admin", "wrong-password", 7, now),
            Err(AppError::Unauthorized(AuthError::InvalidCredentials))
        ));
        assert!(matches!(
            login(&mut repo, "nobody", "right-password", 7, now),
            Err(AppError::Unauthorized(AuthError::InvalidCredentials))
        ));
        let (tok, user) = login(&mut repo, "admin", "right-password", 7, now).unwrap();
        assert_eq!(user.id, 1);
        assert!(repo.sessions.contains_key(&token::hash(&tok)));
        assert!(
            !repo.sessions.contains_key(&tok),
            "raw token must not be stored"
        );
    }

    // Regression: a DB error during login must NOT accept the old default
    // password ("hoopoe-admin") or any other.
    #[test]
    fn db_error_during_login_never_accepts_a_password() {
        let mut repo = Fake::with_admin("right-password");
        repo.fail = true;
        for pw in ["hoopoe-admin", "right-password", ""] {
            let res = login(&mut repo, "admin", pw, 7, Utc::now());
            assert!(
                matches!(
                    res,
                    Err(AppError::Unavailable(_)) | Err(AppError::Internal(_))
                ),
                "{pw}: {res:?}"
            );
        }
    }

    #[test]
    fn expired_session_is_rejected_and_removed() {
        let mut repo = Fake::with_admin("right-password");
        let t0 = Utc::now();
        let (tok, _) = login(&mut repo, "admin", "right-password", 7, t0).unwrap();
        assert!(validate_session(&mut repo, &tok, 7, t0).is_ok());
        let later = t0 + Duration::days(8);
        assert!(matches!(
            validate_session(&mut repo, &tok, 7, later),
            Err(AppError::Unauthorized(AuthError::SessionExpired))
        ));
        assert!(matches!(
            validate_session(&mut repo, &tok, 7, later),
            Err(AppError::Unauthorized(AuthError::MissingSession))
        ));
    }

    #[test]
    fn sessions_slide() {
        let mut repo = Fake::with_admin("right-password");
        let t0 = Utc::now();
        let (tok, _) = login(&mut repo, "admin", "right-password", 7, t0).unwrap();
        let check = validate_session(&mut repo, &tok, 7, t0 + Duration::minutes(5)).unwrap();
        assert!(!check.extended, "no write for every request");
        let check = validate_session(&mut repo, &tok, 7, t0 + Duration::days(3)).unwrap();
        assert!(check.extended);
        // Day 9 is still fine because the session slid on day 3.
        assert!(validate_session(&mut repo, &tok, 7, t0 + Duration::days(9)).is_ok());
    }

    #[test]
    fn change_password_rules_and_other_sessions() {
        let mut repo = Fake::with_admin("old-password");
        let now = Utc::now();
        let (a, _) = login(&mut repo, "admin", "old-password", 7, now).unwrap();
        let (b, _) = login(&mut repo, "admin", "old-password", 7, now).unwrap();
        let keep = token::hash(&a);
        assert!(matches!(
            change_password(&mut repo, 1, "nope", "new-password-1", &keep),
            Err(AppError::Unauthorized(AuthError::InvalidCredentials))
        ));
        assert!(matches!(
            change_password(&mut repo, 1, "old-password", "short", &keep),
            Err(AppError::Validation(_))
        ));
        change_password(&mut repo, 1, "old-password", "new-password-1", &keep).unwrap();
        assert!(repo.sessions.contains_key(&keep));
        assert!(
            !repo.sessions.contains_key(&token::hash(&b)),
            "other sessions logged out"
        );
        assert!(login(&mut repo, "admin", "new-password-1", 7, now).is_ok());
    }

    #[test]
    fn ensure_admin_requires_password_when_empty() {
        let mut repo = Fake::default();
        assert!(ensure_admin(&mut repo, "admin", None).is_err());
        assert!(ensure_admin(&mut repo, "admin", Some(&Secret::new("short"))).is_err());
        assert_eq!(
            ensure_admin(&mut repo, "admin", Some(&Secret::new("long-enough"))).unwrap(),
            EnsureAdmin::Created
        );
        assert_eq!(
            ensure_admin(&mut repo, "admin", None).unwrap(),
            EnsureAdmin::Exists
        );
        assert!(!repo.users[0].password_hash.contains("long-enough"));
    }

    #[test]
    fn reset_password_clears_all_sessions() {
        let mut repo = Fake::with_admin("old-password");
        let now = Utc::now();
        login(&mut repo, "admin", "old-password", 7, now).unwrap();
        reset_password(&mut repo, "admin", "brand-new-pass").unwrap();
        assert!(repo.sessions.is_empty());
        assert!(login(&mut repo, "admin", "brand-new-pass", 7, now).is_ok());
    }
}
