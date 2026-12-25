//! Shared helpers for integration tests.
//!
//! Database tests need Postgres. Each [`TestDb`] creates a **fresh, empty
//! database** (`hoopoe_t_<random>`) on the server named by
//! `TEST_DATABASE_URL` (default: the docker-compose one), runs migrations
//! and drops it again on `Drop`, so tests can run in parallel without
//! seeing each other's data.
//!
//! If Postgres is not reachable the test prints a notice and returns early
//! (counts as passed), unless `REQUIRE_DB_TESTS=1` (set in CI) in which case
//! it fails. Start the DB locally with `docker compose up -d db`.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::{Path, PathBuf};

use diesel::connection::SimpleConnection;
use diesel::{Connection, PgConnection};
use hoopoe_cms::config::{AppConfig, Secret};
use rocket::http::{ContentType, Status};
use rocket::local::blocking::Client;

/// Default test server (docker-compose.yml).
pub const DEFAULT_TEST_URL: &str = "postgres://hoopoe:hoopoe@127.0.0.1:5432/hoopoe_test";
/// Admin password used by [`test_client`].
pub const ADMIN_PASSWORD: &str = "test-password-123";

/// Repo root (for templates, static, seed files).
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn base_url() -> String {
    let _ = dotenvy::dotenv();
    std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| DEFAULT_TEST_URL.to_string())
}

/// Replaces the database name at the end of a postgres URL.
fn with_db(url: &str, db: &str) -> String {
    let (base, _) = url.rsplit_once('/').expect("database url has a path");
    format!("{base}/{db}")
}

/// `CREATE DATABASE` copies `template1` and fails with "source database is
/// being accessed by other users" when several run at once, so creation is
/// serialised within the process and retried across processes.
fn create_database(admin: &mut PgConnection, name: &str) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut last_err = None;
    for attempt in 0..10u64 {
        match admin.batch_execute(&format!("CREATE DATABASE {name}")) {
            Ok(()) => return,
            Err(e) => {
                last_err = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(200 * (attempt + 1)));
            }
        }
    }
    panic!("create test database {name}: {last_err:?}");
}

/// A throwaway database, dropped on `Drop`.
pub struct TestDb {
    /// URL of the throwaway database.
    pub url: String,
    name: String,
    admin_url: String,
}

impl TestDb {
    /// Creates and migrates a fresh database, or `None` (after printing a
    /// notice) when Postgres is unavailable and `REQUIRE_DB_TESTS` is unset.
    pub fn new() -> Option<Self> {
        let admin_url = base_url();
        let mut admin = match PgConnection::establish(&admin_url) {
            Ok(c) => c,
            Err(e) => {
                if std::env::var("REQUIRE_DB_TESTS").as_deref() == Ok("1") {
                    panic!("REQUIRE_DB_TESTS=1 but Postgres is unreachable at {admin_url}: {e}");
                }
                eprintln!(
                    "SKIPPED: Postgres not reachable ({e}). Run `docker compose up -d db` \
                     or set TEST_DATABASE_URL to run database tests."
                );
                return None;
            }
        };
        let name = format!("hoopoe_t_{}", uuid::Uuid::new_v4().simple());
        create_database(&mut admin, &name);
        let url = with_db(&admin_url, &name);
        let mut conn = PgConnection::establish(&url).expect("connect to test database");
        hoopoe_cms::db::run_migrations(&mut conn).expect("run migrations");
        Some(Self {
            url,
            name,
            admin_url,
        })
    }

    /// A new connection to this database.
    pub fn conn(&self) -> PgConnection {
        PgConnection::establish(&self.url).expect("connect to test database")
    }
}

impl Drop for TestDb {
    fn drop(&mut self) {
        if let Ok(mut admin) = PgConnection::establish(&self.admin_url) {
            let _ = admin.batch_execute(&format!(
                "DROP DATABASE IF EXISTS {} WITH (FORCE)",
                self.name
            ));
        }
    }
}

/// Config pointing at `db`, the repo's templates/static and a temp uploads dir.
pub fn test_config(db: &TestDb, uploads: &Path) -> AppConfig {
    let root = root();
    let vars: Vec<(&str, String)> = vec![
        ("APP_ENV", "development".into()),
        ("DATABASE_URL", db.url.clone()),
        ("DB_POOL_SIZE", "2".into()),
        ("UPLOADS_DIR", uploads.display().to_string()),
        ("STATIC_DIR", root.join("static").display().to_string()),
        (
            "TEMPLATES_DIR",
            root.join("templates").display().to_string(),
        ),
        ("LOCALES_DIR", root.join("locales").display().to_string()),
        ("LOGS_DIR", uploads.join("logs").display().to_string()),
        ("SITE_URL", "https://example.test".into()),
        ("ADMIN_USERNAME", "admin".into()),
        ("ADMIN_PASSWORD", ADMIN_PASSWORD.into()),
        ("LOGIN_MAX_ATTEMPTS", "5".into()),
    ];
    AppConfig::from_lookup(|k| {
        vars.iter()
            .find(|(name, _)| *name == k)
            .map(|(_, v)| v.clone())
    })
    .expect("valid test config")
}

/// A running app (in-process) plus everything it owns.
pub struct TestApp {
    /// The Rocket local client (keeps cookies between requests).
    pub client: Client,
    /// The database behind it.
    pub db: TestDb,
    /// Temp uploads directory.
    pub uploads: tempfile::TempDir,
}

/// Builds the app against a fresh DB with an `admin` user; `None` = skipped.
pub fn test_client() -> Option<TestApp> {
    let db = TestDb::new()?;
    let uploads = tempfile::tempdir().expect("temp uploads dir");
    let cfg = test_config(&db, uploads.path());
    let mut conn = db.conn();
    hoopoe_cms::services::auth::ensure_admin(
        &mut conn,
        "admin",
        Some(&Secret::new(ADMIN_PASSWORD)),
    )
    .expect("create admin");
    let rocket = hoopoe_cms::build_rocket(cfg).expect("build rocket");
    let client = Client::tracked(rocket).expect("valid rocket");
    Some(TestApp {
        client,
        db,
        uploads,
    })
}

/// Logs in as the default admin (the session cookie is kept by the client).
pub fn login_as_admin(client: &Client) {
    let res = client
        .post("/api/admin/login")
        .header(ContentType::JSON)
        .body(format!(
            r#"{{"username":"admin","password":"{ADMIN_PASSWORD}"}}"#
        ))
        .dispatch();
    assert_eq!(
        res.status(),
        Status::Ok,
        "login failed: {:?}",
        res.into_string()
    );
}

/// Seeds the shipped `seed/site_content.json` into `db`.
pub fn seed_minimal(db: &TestDb) {
    let mut conn = db.conn();
    hoopoe_cms::services::seed::seed_from_file(
        &mut conn,
        &root().join("seed/site_content.json"),
        true,
        100,
    )
    .expect("seed content");
}

/// Parses a response body as JSON.
pub fn json(res: rocket::local::blocking::LocalResponse<'_>) -> serde_json::Value {
    let body = res.into_string().unwrap_or_default();
    serde_json::from_str(&body).unwrap_or_else(|e| panic!("not JSON ({e}): {body}"))
}
