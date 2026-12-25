//! Typed application config, loaded from environment variables.
//!
//! In development a `.env` file is loaded first (see `.env.example` for every
//! variable with its default). The full table lives in
//! `context/development.md`.

use std::fmt;
use std::net::IpAddr;
use std::path::PathBuf;

use crate::error::ConfigError;

/// Which environment we run in. Controls safe defaults (secure cookies,
/// console log level, required secrets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Local development (default).
    Development,
    /// The VPS.
    Production,
}

/// Output format of the saved error log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// One human-readable line per error (default).
    Pretty,
    /// One JSON object per line.
    Json,
}

/// All runtime settings. Build with [`AppConfig::from_env`] or, in tests,
/// [`AppConfig::from_lookup`].
#[derive(Clone)]
pub struct AppConfig {
    /// `APP_ENV` = `development` (default) | `production`.
    pub profile: Profile,
    /// `DATABASE_URL` (required).
    pub database_url: String,
    /// `DB_POOL_SIZE` (default 4).
    pub db_pool_size: u32,
    /// `APP_ADDRESS` (default `127.0.0.1`).
    pub address: IpAddr,
    /// `APP_PORT` (default 8000).
    pub port: u16,
    /// `SITE_URL`: public base URL used for sitemap / OpenGraph links
    /// (default `http://127.0.0.1:<port>`).
    pub site_url: String,
    /// `UPLOADS_DIR` (default `uploads`).
    pub uploads_dir: PathBuf,
    /// `STATIC_DIR` (default `static`).
    pub static_dir: PathBuf,
    /// `TEMPLATES_DIR` (default `templates`).
    pub templates_dir: PathBuf,
    /// `LOCALES_DIR` (default `locales`).
    pub locales_dir: PathBuf,
    /// `LOGS_DIR` (default `logs`).
    pub logs_dir: PathBuf,
    /// `LOG_LEVEL`: console filter (`RUST_LOG` syntax). Default `info` in
    /// development, `error` in production.
    pub log_level: String,
    /// `LOG_FORMAT` = `pretty` (default) | `json`, for the saved error log.
    pub log_format: LogFormat,
    /// `LOG_RETENTION_DAYS` (default 30).
    pub log_retention_days: usize,
    /// `ADMIN_USERNAME` (default `admin`). Used when creating the admin user.
    pub admin_username: String,
    /// `ADMIN_PASSWORD`. Only used to create the admin user if none exists.
    pub admin_password: Option<Secret>,
    /// `SESSION_TTL_DAYS` (default 7, sliding).
    pub session_ttl_days: i64,
    /// `COOKIE_SECURE` (default `true` in production, `false` in development).
    pub cookie_secure: bool,
    /// `UPLOAD_MAX_MB` (default 25).
    pub upload_max_mb: u64,
    /// `IMAGE_MAX_PIXELS` (default 60 000 000): decompression-bomb guard.
    pub image_max_pixels: u64,
    /// `CONTENT_REVISIONS_KEEP` (default 100).
    pub content_revisions_keep: i64,
    /// `LOGIN_MAX_ATTEMPTS` failed logins per IP per window (default 5).
    pub login_max_attempts: u32,
    /// `LOGIN_WINDOW_MINUTES` (default 15).
    pub login_window_minutes: u64,
    /// `HSTS` (default `false`). Turn on once HTTPS is confirmed working.
    pub hsts: bool,
}

/// A string that never shows up in `Debug` output or logs.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    /// Wraps a secret value.
    pub fn new(s: impl Into<String>) -> Self {
        Secret(s.into())
    }
    /// The secret value. Do not log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(<redacted>)")
    }
}

impl fmt::Debug for AppConfig {
    /// Debug output with the password in the database URL redacted, so the
    /// startup config can be logged.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AppConfig")
            .field("profile", &self.profile)
            .field("database_url", &redact_url(&self.database_url))
            .field("db_pool_size", &self.db_pool_size)
            .field("address", &self.address)
            .field("port", &self.port)
            .field("site_url", &self.site_url)
            .field("uploads_dir", &self.uploads_dir)
            .field("static_dir", &self.static_dir)
            .field("templates_dir", &self.templates_dir)
            .field("logs_dir", &self.logs_dir)
            .field("log_level", &self.log_level)
            .field("log_format", &self.log_format)
            .field("admin_username", &self.admin_username)
            .field(
                "admin_password",
                &self.admin_password.as_ref().map(|_| "<redacted>"),
            )
            .field("session_ttl_days", &self.session_ttl_days)
            .field("cookie_secure", &self.cookie_secure)
            .field("upload_max_mb", &self.upload_max_mb)
            .field("content_revisions_keep", &self.content_revisions_keep)
            .field("hsts", &self.hsts)
            .finish_non_exhaustive()
    }
}

/// Replaces the password in `scheme://user:password@host/db` with `***`.
pub fn redact_url(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return url.to_string();
    };
    let rest = &url[scheme_end + 3..];
    let Some(at) = rest.find('@') else {
        return url.to_string();
    };
    let creds = &rest[..at];
    match creds.find(':') {
        Some(colon) => format!(
            "{}://{}:***@{}",
            &url[..scheme_end],
            &creds[..colon],
            &rest[at + 1..]
        ),
        None => url.to_string(),
    }
}

impl AppConfig {
    /// Loads config from the process environment. Call
    /// [`load_dotenv`] first in development.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|k| std::env::var(k).ok())
    }

    /// Loads config through an arbitrary lookup function (used by tests).
    pub fn from_lookup(get: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |k: &str| {
            get(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };

        let profile = match get("APP_ENV").as_deref() {
            None | Some("development") | Some("dev") => Profile::Development,
            Some("production") | Some("prod") => Profile::Production,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    var: "APP_ENV",
                    reason: format!("expected `development` or `production`, got `{other}`"),
                })
            }
        };
        let prod = profile == Profile::Production;

        let database_url = get("DATABASE_URL").ok_or(ConfigError::Missing("DATABASE_URL"))?;
        let port: u16 = parse(&get, "APP_PORT", 8000)?;

        let log_format = match get("LOG_FORMAT").as_deref() {
            None | Some("pretty") => LogFormat::Pretty,
            Some("json") => LogFormat::Json,
            Some(other) => {
                return Err(ConfigError::Invalid {
                    var: "LOG_FORMAT",
                    reason: format!("expected `pretty` or `json`, got `{other}`"),
                })
            }
        };

        let admin_password = get("ADMIN_PASSWORD").map(Secret::new);

        let cfg = AppConfig {
            profile,
            database_url,
            db_pool_size: parse(&get, "DB_POOL_SIZE", 4)?,
            address: parse(&get, "APP_ADDRESS", IpAddr::from([127, 0, 0, 1]))?,
            port,
            site_url: get("SITE_URL")
                .unwrap_or_else(|| format!("http://127.0.0.1:{port}"))
                .trim_end_matches('/')
                .to_string(),
            uploads_dir: get("UPLOADS_DIR")
                .unwrap_or_else(|| "uploads".into())
                .into(),
            static_dir: get("STATIC_DIR").unwrap_or_else(|| "static".into()).into(),
            templates_dir: get("TEMPLATES_DIR")
                .unwrap_or_else(|| "templates".into())
                .into(),
            locales_dir: get("LOCALES_DIR")
                .unwrap_or_else(|| "locales".into())
                .into(),
            logs_dir: get("LOGS_DIR").unwrap_or_else(|| "logs".into()).into(),
            log_level: get("LOG_LEVEL")
                .or_else(|| get("RUST_LOG"))
                .unwrap_or_else(|| if prod { "error".into() } else { "info".into() }),
            log_format,
            log_retention_days: parse(&get, "LOG_RETENTION_DAYS", 30)?,
            admin_username: get("ADMIN_USERNAME").unwrap_or_else(|| "admin".into()),
            admin_password,
            session_ttl_days: parse(&get, "SESSION_TTL_DAYS", 7)?,
            cookie_secure: parse(&get, "COOKIE_SECURE", prod)?,
            upload_max_mb: parse(&get, "UPLOAD_MAX_MB", 25)?,
            image_max_pixels: parse(&get, "IMAGE_MAX_PIXELS", 60_000_000)?,
            content_revisions_keep: parse(&get, "CONTENT_REVISIONS_KEEP", 100)?,
            login_max_attempts: parse(&get, "LOGIN_MAX_ATTEMPTS", 5)?,
            login_window_minutes: parse(&get, "LOGIN_WINDOW_MINUTES", 15)?,
            hsts: parse(&get, "HSTS", false)?,
        };

        if cfg.session_ttl_days < 1 {
            return Err(ConfigError::Invalid {
                var: "SESSION_TTL_DAYS",
                reason: "must be at least 1".into(),
            });
        }
        if cfg.content_revisions_keep < 1 {
            return Err(ConfigError::Invalid {
                var: "CONTENT_REVISIONS_KEEP",
                reason: "must be at least 1".into(),
            });
        }
        Ok(cfg)
    }

    /// `true` in production.
    pub fn is_production(&self) -> bool {
        self.profile == Profile::Production
    }

    /// Upload size limit in bytes.
    pub fn upload_max_bytes(&self) -> u64 {
        self.upload_max_mb * 1024 * 1024
    }
}

fn parse<T: std::str::FromStr>(
    get: &impl Fn(&str) -> Option<String>,
    var: &'static str,
    default: T,
) -> Result<T, ConfigError>
where
    T::Err: fmt::Display,
{
    match get(var) {
        None => Ok(default),
        Some(raw) => raw.parse::<T>().map_err(|e| ConfigError::Invalid {
            var,
            reason: format!("`{raw}`: {e}"),
        }),
    }
}

/// Loads `.env` from the current directory if present. A missing file is
/// fine (production uses systemd's `EnvironmentFile=`); a malformed one is an
/// error.
pub fn load_dotenv() -> Result<(), ConfigError> {
    match dotenvy::dotenv() {
        Ok(_) => Ok(()),
        Err(e) if e.not_found() => Ok(()),
        Err(e) => Err(ConfigError::Dotenv(e.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(pairs: &[(&str, &str)]) -> Result<AppConfig, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        AppConfig::from_lookup(|k| map.get(k).cloned())
    }

    #[test]
    fn database_url_is_required() {
        let err = cfg(&[]).unwrap_err();
        assert!(err.to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn defaults_for_development() {
        let c = cfg(&[("DATABASE_URL", "postgres://a@b/c")]).unwrap();
        assert_eq!(c.profile, Profile::Development);
        assert_eq!(c.port, 8000);
        assert_eq!(c.log_level, "info");
        assert!(!c.cookie_secure);
        assert_eq!(c.session_ttl_days, 7);
        assert_eq!(c.site_url, "http://127.0.0.1:8000");
    }

    #[test]
    fn production_defaults_are_strict() {
        let c = cfg(&[
            ("DATABASE_URL", "postgres://a@b/c"),
            ("APP_ENV", "production"),
        ])
        .unwrap();
        assert!(c.cookie_secure);
        assert_eq!(c.log_level, "error");
    }

    #[test]
    fn invalid_values_name_the_variable() {
        let err = cfg(&[("DATABASE_URL", "x"), ("APP_PORT", "nope")]).unwrap_err();
        assert!(err.to_string().contains("APP_PORT"), "{err}");
        let err = cfg(&[("DATABASE_URL", "x"), ("LOG_FORMAT", "xml")]).unwrap_err();
        assert!(err.to_string().contains("LOG_FORMAT"), "{err}");
    }

    #[test]
    fn debug_output_redacts_secrets() {
        let c = cfg(&[
            ("DATABASE_URL", "postgres://user:hunter2@localhost/db"),
            ("ADMIN_PASSWORD", "supersecret"),
        ])
        .unwrap();
        let dbg = format!("{c:?}");
        assert!(!dbg.contains("hunter2"));
        assert!(!dbg.contains("supersecret"));
        assert!(dbg.contains("user:***@localhost"));
    }

    #[test]
    fn redact_url_handles_odd_input() {
        assert_eq!(redact_url("no-scheme"), "no-scheme");
        assert_eq!(redact_url("postgres://host/db"), "postgres://host/db");
        assert_eq!(redact_url("postgres://u@host/db"), "postgres://u@host/db");
    }
}
