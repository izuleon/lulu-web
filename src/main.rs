#[macro_use]
extern crate rocket;

mod models;

use models::{
    BrandContent, ContactContent, HeroContent, SiteContent,
};
use rocket::form::{Form, FromForm};
use rocket::fs::{FileServer, NamedFile, TempFile};
use rocket::http::{Cookie, CookieJar, SameSite, Status};
use rocket::serde::json::Json;
use rocket::State;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::sync::RwLock;
use uuid::Uuid;

const DB_PATH: &str = "data/hoopoe.db";
const UPLOADS_DIR: &str = "uploads";
const SESSION_COOKIE: &str = "hoopoe_session";

struct AppState {
    content: Arc<RwLock<SiteContent>>,
    db: Arc<Mutex<Connection>>,
    sessions: Arc<RwLock<HashSet<String>>>,
}

#[derive(Deserialize)]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

#[derive(Deserialize)]
struct LoginRequest {
    password: String,
}

#[derive(Serialize)]
struct AuthStatus {
    authenticated: bool,
}

#[derive(Serialize)]
struct MessageResponse {
    ok: bool,
    message: String,
}

#[derive(Serialize)]
struct UploadResponse {
    ok: bool,
    url: String,
}

#[derive(FromForm)]
struct UploadForm<'r> {
    file: TempFile<'r>,
}

fn is_authenticated(cookies: &CookieJar<'_>, sessions: &HashSet<String>) -> bool {
    cookies
        .get(SESSION_COOKIE)
        .map(|c| sessions.contains(c.value()))
        .unwrap_or(false)
}

fn init_db() -> (Connection, SiteContent) {
    if let Some(parent) = Path::new(DB_PATH).parent() {
        let _ = fs::create_dir_all(parent);
    }
    let conn = Connection::open(DB_PATH)
        .unwrap_or_else(|e| panic!("Failed to open SQLite DB {}: {}", DB_PATH, e));
    conn.execute(
        "CREATE TABLE IF NOT EXISTS site_content (
            id INTEGER PRIMARY KEY CHECK (id = 1),
            content_json TEXT NOT NULL,
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        )",
        [],
    )
    .unwrap_or_else(|e| panic!("Failed to create table: {}", e));

    conn.execute(
        "CREATE TABLE IF NOT EXISTS admin_settings (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        )",
        [],
    )
    .unwrap_or_else(|e| panic!("Failed to create admin_settings table: {}", e));

    let has_pw: Option<String> = conn
        .query_row(
            "SELECT value FROM admin_settings WHERE key = 'admin_password'",
            [],
            |row| row.get(0),
        )
        .ok();
    if has_pw.is_none() {
        let default_pw = env::var("ADMIN_PASSWORD").unwrap_or_else(|_| "hoopoe-admin".to_string());
        conn.execute(
            "INSERT INTO admin_settings (key, value) VALUES ('admin_password', ?1)",
            params![default_pw],
        )
        .unwrap_or_else(|e| panic!("Failed to seed admin password: {}", e));
    }

    let existing: Option<String> = conn
        .query_row("SELECT content_json FROM site_content WHERE id = 1", [], |row| {
            row.get(0)
        })
        .ok();

    if let Some(json) = existing {
        let content: SiteContent = serde_json::from_str(&json)
            .unwrap_or_else(|e| panic!("Failed to parse content from SQLite: {}", e));
        return (conn, content);
    }

    let content = default_content();
    save_content_db(&conn, &content).unwrap_or_else(|e| panic!("Failed to seed SQLite: {}", e));
    (conn, content)
}

fn default_content() -> SiteContent {
    SiteContent {
        brand: BrandContent {
            name: "HOOPOE PICTURES".to_string(),
            sub: "BORN FROM STORIES".to_string(),
        },
        hero: HeroContent {
            eyebrow: "Visual Storytelling & Portrait Studio — Jakarta, Indonesia".to_string(),
            title_line1: "HOOPOE".to_string(),
            title_line2: "PICTURES".to_string(),
            tagline: "Visual Born From Stories".to_string(),
            description: "An exploration of identity, social roles, and human character through portrait photography.".to_string(),
            primary_cta_text: "Explore Selected Works".to_string(),
            primary_cta_link: "#work".to_string(),
            secondary_cta_text: "Let’s Connect".to_string(),
            secondary_cta_link: "#contact".to_string(),
            image: String::new(),
        },
        sections: vec![],
        contact: ContactContent {
            label: "Contact".to_string(),
            title: "Let’s Connect".to_string(),
            lead: "Reach out to discuss your project brief.".to_string(),
            cta_text: "Send a Message".to_string(),
            cta_link: "#contact".to_string(),
            location: "Jakarta, Indonesia".to_string(),
            phone_display: String::new(),
            phone_link: String::new(),
            email: String::new(),
            instagram_handle: String::new(),
            instagram_link: String::new(),
        },
        footer: "© 2026 Hoopoe Pictures".to_string(),
    }
}

fn save_content_db(conn: &Connection, content: &SiteContent) -> Result<(), String> {
    let json = serde_json::to_string_pretty(content)
        .map_err(|e| format!("Failed to serialize content: {}", e))?;
    conn.execute(
        "INSERT INTO site_content (id, content_json, updated_at)
         VALUES (1, ?1, datetime('now'))
         ON CONFLICT(id) DO UPDATE SET
            content_json = excluded.content_json,
            updated_at = datetime('now')",
        params![json],
    )
    .map_err(|e| format!("Failed to save content to SQLite: {}", e))?;
    Ok(())
}

#[get("/")]
async fn index() -> Option<NamedFile> {
    NamedFile::open(PathBuf::from("static/index.html")).await.ok()
}

#[get("/admin")]
async fn admin_page() -> Option<NamedFile> {
    NamedFile::open(PathBuf::from("static/admin.html")).await.ok()
}

#[get("/api/content")]
async fn get_content(state: &State<AppState>) -> Json<SiteContent> {
    let guard = state.content.read().await;
    Json(guard.clone())
}

fn get_admin_password(conn: &Connection) -> String {
    conn.query_row(
        "SELECT value FROM admin_settings WHERE key = 'admin_password'",
        [],
        |row| row.get(0),
    )
    .unwrap_or_else(|_| "hoopoe-admin".to_string())
}

fn set_admin_password(conn: &Connection, new_pw: &str) -> Result<(), String> {
    conn.execute(
        "INSERT INTO admin_settings (key, value) VALUES ('admin_password', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![new_pw],
    )
    .map_err(|e| format!("Failed to update password: {}", e))?;
    Ok(())
}

#[post("/api/admin/login", format = "json", data = "<req>")]
async fn login(
    req: Json<LoginRequest>,
    cookies: &CookieJar<'_>,
    state: &State<AppState>,
) -> (Status, Json<MessageResponse>) {
    let current_pw = {
        let conn = state.db.lock().unwrap();
        get_admin_password(&conn)
    };
    if req.password == current_pw {
        let token = Uuid::new_v4().to_string();
        state.sessions.write().await.insert(token.clone());
        let cookie = Cookie::build((SESSION_COOKIE, token))
            .http_only(true)
            .same_site(SameSite::Lax)
            .path("/");
        cookies.add(cookie);
        (
            Status::Ok,
            Json(MessageResponse {
                ok: true,
                message: "Logged in".to_string(),
            }),
        )
    } else {
        (
            Status::Unauthorized,
            Json(MessageResponse {
                ok: false,
                message: "Invalid password".to_string(),
            }),
        )
    }
}

#[post("/api/admin/change-password", format = "json", data = "<req>")]
async fn change_password(
    req: Json<ChangePasswordRequest>,
    cookies: &CookieJar<'_>,
    state: &State<AppState>,
) -> (Status, Json<MessageResponse>) {
    {
        let sessions = state.sessions.read().await;
        if !is_authenticated(cookies, &sessions) {
            return (
                Status::Unauthorized,
                Json(MessageResponse {
                    ok: false,
                    message: "Unauthorized".to_string(),
                }),
            );
        }
    }

    if req.new_password.len() < 6 {
        return (
            Status::BadRequest,
            Json(MessageResponse {
                ok: false,
                message: "New password must be at least 6 characters.".to_string(),
            }),
        );
    }

    let result = {
        let conn = state.db.lock().unwrap();
        let current_pw = get_admin_password(&conn);
        if req.current_password != current_pw {
            return (
                Status::Unauthorized,
                Json(MessageResponse {
                    ok: false,
                    message: "Current password is incorrect.".to_string(),
                }),
            );
        }
        set_admin_password(&conn, &req.new_password)
    };

    match result {
        Ok(()) => (
            Status::Ok,
            Json(MessageResponse {
                ok: true,
                message: "Password updated successfully.".to_string(),
            }),
        ),
        Err(e) => (
            Status::InternalServerError,
            Json(MessageResponse {
                ok: false,
                message: e,
            }),
        ),
    }
}

#[post("/api/admin/logout")]
async fn logout(cookies: &CookieJar<'_>, state: &State<AppState>) -> Json<MessageResponse> {
    if let Some(c) = cookies.get(SESSION_COOKIE) {
        state.sessions.write().await.remove(c.value());
    }
    cookies.remove(Cookie::build(SESSION_COOKIE).path("/"));
    Json(MessageResponse {
        ok: true,
        message: "Logged out".to_string(),
    })
}

#[get("/api/admin/me")]
async fn me(cookies: &CookieJar<'_>, state: &State<AppState>) -> Json<AuthStatus> {
    let sessions = state.sessions.read().await;
    Json(AuthStatus {
        authenticated: is_authenticated(cookies, &sessions),
    })
}

#[put("/api/admin/content", format = "json", data = "<new_content>")]
async fn update_content(
    new_content: Json<SiteContent>,
    cookies: &CookieJar<'_>,
    state: &State<AppState>,
) -> (Status, Json<MessageResponse>) {
    {
        let sessions = state.sessions.read().await;
        if !is_authenticated(cookies, &sessions) {
            return (
                Status::Unauthorized,
                Json(MessageResponse {
                    ok: false,
                    message: "Unauthorized".to_string(),
                }),
            );
        }
    }

    let content = new_content.into_inner();
    if content.sections.len() > 10 {
        return (
            Status::BadRequest,
            Json(MessageResponse {
                ok: false,
                message: "Maximum of 10 dynamic sections allowed.".to_string(),
            }),
        );
    }
    let save_res = {
        let conn = state.db.lock().unwrap();
        save_content_db(&conn, &content)
    };
    if let Err(err) = save_res {
        return (
            Status::InternalServerError,
            Json(MessageResponse {
                ok: false,
                message: err,
            }),
        );
    }

    *state.content.write().await = content;
    (
        Status::Ok,
        Json(MessageResponse {
            ok: true,
            message: "Content saved".to_string(),
        }),
    )
}

#[post("/api/admin/upload", data = "<form>")]
async fn upload_image(
    mut form: Form<UploadForm<'_>>,
    cookies: &CookieJar<'_>,
    state: &State<AppState>,
) -> Result<Json<UploadResponse>, (Status, Json<MessageResponse>)> {
    {
        let sessions = state.sessions.read().await;
        if !is_authenticated(cookies, &sessions) {
            return Err((
                Status::Unauthorized,
                Json(MessageResponse {
                    ok: false,
                    message: "Unauthorized".to_string(),
                }),
            ));
        }
    }

    let ext = form
        .file
        .content_type()
        .and_then(|ct| ct.extension())
        .map(|e| e.as_str().to_lowercase())
        .or_else(|| {
            form.file
                .name()
                .and_then(|n| Path::new(n).extension().and_then(|s| s.to_str()))
                .map(|s| s.to_lowercase())
        })
        .unwrap_or_else(|| "jpg".to_string());

    let allowed = ["jpg", "jpeg", "png", "webp", "gif", "svg"];
    if !allowed.contains(&ext.as_str()) {
        return Err((
            Status::BadRequest,
            Json(MessageResponse {
                ok: false,
                message: "Unsupported file type. Use jpg, png, webp, gif, or svg.".to_string(),
            }),
        ));
    }

    if let Err(e) = fs::create_dir_all(UPLOADS_DIR) {
        return Err((
            Status::InternalServerError,
            Json(MessageResponse {
                ok: false,
                message: format!("Failed to create uploads directory: {}", e),
            }),
        ));
    }

    let filename = format!("{}.{}", Uuid::new_v4(), ext);
    let dest = Path::new(UPLOADS_DIR).join(&filename);
    if let Err(e) = form.file.persist_to(&dest).await {
        return Err((
            Status::InternalServerError,
            Json(MessageResponse {
                ok: false,
                message: format!("Failed to save uploaded file: {}", e),
            }),
        ));
    }

    Ok(Json(UploadResponse {
        ok: true,
        url: format!("/uploads/{}", filename),
    }))
}

#[launch]
fn rocket() -> _ {
    let _ = fs::create_dir_all(UPLOADS_DIR);
    let (conn, content) = init_db();

    rocket::build()
        .manage(AppState {
            content: Arc::new(RwLock::new(content)),
            db: Arc::new(Mutex::new(conn)),
            sessions: Arc::new(RwLock::new(HashSet::new())),
        })
        .mount(
            "/",
            routes![
                index,
                admin_page,
                get_content,
                login,
                change_password,
                logout,
                me,
                update_content,
                upload_image
            ],
        )
        .mount("/uploads", FileServer::from(UPLOADS_DIR))
        .mount("/static", FileServer::from("static"))
}
