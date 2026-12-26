//! End-to-end HTTP tests against the real app with a fresh Postgres DB per
//! test (see `tests/common/mod.rs`). They pin the JSON error contract in
//! `context/errors.md` and the security behaviour (auth, CSRF, escaping).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{json, login_as_admin, seed_minimal, test_client};
use hoopoe_cms::db::repo::ContentRepo;
use rocket::http::{ContentType, Header, Status};

macro_rules! app_or_skip {
    () => {
        match test_client() {
            Some(app) => app,
            None => return,
        }
    };
}

fn first_work_slug(content: &serde_json::Value) -> String {
    content["sections"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["works"].as_array().cloned().unwrap_or_default())
        .next()
        .expect("seed has works")["slug"]
        .as_str()
        .unwrap()
        .to_string()
}

fn get_content(client: &rocket::local::blocking::Client) -> serde_json::Value {
    let v = json(client.get("/api/content").dispatch());
    assert_eq!(v["ok"], true);
    v["data"].clone()
}

fn put_content(
    client: &rocket::local::blocking::Client,
    body: &serde_json::Value,
) -> (Status, serde_json::Value) {
    let res = client
        .put("/api/admin/content?note=test")
        .header(ContentType::JSON)
        .body(body.to_string())
        .dispatch();
    let status = res.status();
    (status, json(res))
}

#[test]
fn healthz_reports_db() {
    let app = app_or_skip!();
    let res = app.client.get("/healthz").dispatch();
    assert_eq!(res.status(), Status::Ok);
    let v = json(res);
    assert_eq!(v["data"]["db"], "ok");
}

#[test]
fn empty_db_serves_placeholder_without_writing() {
    let app = app_or_skip!();
    let content = get_content(&app.client);
    assert!(content["brand"]["name"].is_string());
    let res = app.client.get("/").dispatch();
    assert_eq!(res.status(), Status::Ok);
    let mut conn = app.db.conn();
    assert!(
        !conn.has_content().unwrap(),
        "placeholder must never be written to the DB"
    );
}

#[test]
fn public_pages_render() {
    let app = app_or_skip!();
    seed_minimal(&app.db);
    let content = get_content(&app.client);
    let slug = first_work_slug(&content);

    let home = app.client.get("/").dispatch();
    assert_eq!(home.status(), Status::Ok);
    assert_eq!(home.content_type(), Some(ContentType::HTML));
    let html = home.into_string().unwrap();
    assert!(html.contains(content["brand"]["name"].as_str().unwrap()));
    assert!(html.contains("<html lang=\"en\""));
    assert!(
        html.contains(&format!("/work/{slug}")),
        "cards link to detail pages"
    );
    assert!(html.contains("og:title"));

    let detail = app.client.get(format!("/work/{slug}")).dispatch();
    assert_eq!(detail.status(), Status::Ok);
    assert!(detail.into_string().unwrap().contains("rel=\"canonical\""));

    let sitemap = app
        .client
        .get("/sitemap.xml")
        .dispatch()
        .into_string()
        .unwrap();
    assert!(sitemap.contains(&format!("https://example.test/work/{slug}")));
    let robots = app
        .client
        .get("/robots.txt")
        .dispatch()
        .into_string()
        .unwrap();
    assert!(robots.contains("Disallow: /admin"));
    assert!(robots.contains("Sitemap: https://example.test/sitemap.xml"));
}

#[test]
fn unknown_pages_404_with_html_and_api_with_json() {
    let app = app_or_skip!();
    let res = app.client.get("/work/does-not-exist").dispatch();
    assert_eq!(res.status(), Status::NotFound);
    assert_eq!(res.content_type(), Some(ContentType::HTML));

    let res = app.client.get("/api/nope").dispatch();
    assert_eq!(res.status(), Status::NotFound);
    let rid = res.headers().get_one("X-Request-Id").map(str::to_owned);
    let v = json(res);
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], "NOT_FOUND");
    assert_eq!(
        v["error"]["request_id"].as_str(),
        rid.as_deref(),
        "body and header ids match"
    );
}

#[test]
fn security_headers_are_set() {
    let app = app_or_skip!();
    let res = app.client.get("/").dispatch();
    let h = res.headers();
    assert!(h
        .get_one("Content-Security-Policy")
        .unwrap()
        .contains("default-src 'self'"));
    assert_eq!(h.get_one("X-Content-Type-Options"), Some("nosniff"));
    assert_eq!(h.get_one("X-Frame-Options"), Some("DENY"));
    assert!(h.get_one("X-Request-Id").is_some());
}

#[test]
fn admin_api_requires_login() {
    let app = app_or_skip!();
    for (method, path) in [
        ("GET", "/api/admin/revisions"),
        ("PUT", "/api/admin/content"),
        ("GET", "/api/admin/themes"),
    ] {
        let req = match method {
            "GET" => app.client.get(path),
            _ => app.client.put(path).header(ContentType::JSON).body("{}"),
        };
        let res = req.dispatch();
        assert_eq!(res.status(), Status::Unauthorized, "{method} {path}");
        assert_eq!(json(res)["error"]["code"], "UNAUTHORIZED");
    }
    let me = json(app.client.get("/api/admin/me").dispatch());
    assert_eq!(me["data"]["authenticated"], false);
    // Admin HTML pages redirect to the login screen instead.
    let res = app.client.get("/admin/styleguide").dispatch();
    assert_eq!(res.status(), Status::SeeOther);
    let res = app.client.get("/?preview_theme=light-gallery").dispatch();
    assert_eq!(res.status(), Status::SeeOther);
}

#[test]
fn login_logout_and_bad_credentials() {
    let app = app_or_skip!();
    let res = app
        .client
        .post("/api/admin/login")
        .header(ContentType::JSON)
        .body(r#"{"username":"admin","password":"wrong-password"}"#)
        .dispatch();
    assert_eq!(res.status(), Status::Unauthorized);
    assert_eq!(json(res)["error"]["code"], "INVALID_CREDENTIALS");

    login_as_admin(&app.client);
    let me = json(app.client.get("/api/admin/me").dispatch());
    assert_eq!(me["data"]["authenticated"], true);
    assert_eq!(me["data"]["username"], "admin");

    let res = app.client.post("/api/admin/logout").dispatch();
    assert_eq!(res.status(), Status::Ok);
    let me = json(app.client.get("/api/admin/me").dispatch());
    assert_eq!(me["data"]["authenticated"], false);
}

#[test]
fn login_is_rate_limited() {
    let app = app_or_skip!();
    let mut last = Status::Ok;
    for _ in 0..6 {
        last = app
            .client
            .post("/api/admin/login")
            .header(ContentType::JSON)
            .body(r#"{"password":"nope-nope"}"#)
            .dispatch()
            .status();
    }
    assert_eq!(last, Status::TooManyRequests);
}

#[test]
fn uploaded_favicon_can_be_switched_and_reset() {
    let app = app_or_skip!();
    seed_minimal(&app.db);
    login_as_admin(&app.client);
    let mut content = get_content(&app.client);
    let mut previous = String::new();
    for name in ["first.png", "second.png"] {
        let (ct, body) = multipart(name, &tiny_png());
        let uploaded = json(
            app.client
                .post("/api/admin/upload")
                .header(ct)
                .body(body)
                .dispatch(),
        );
        let url = uploaded["data"]["url"].as_str().unwrap();
        assert_ne!(url, previous);
        content["brand"]["favicon_url"] = url.into();
        let (status, result) = put_content(&app.client, &content);
        assert_eq!(status, Status::Ok, "{result}");
        assert_eq!(get_content(&app.client)["brand"]["favicon_url"], url);
        for path in ["/", "/admin"] {
            let html = app.client.get(path).dispatch().into_string().unwrap();
            assert!(
                html.contains(&format!(r#"rel="icon" href="{url}""#)),
                "{path}"
            );
        }
        previous = url.to_owned();
    }
    content["brand"]["favicon_url"] = "https://example.org/icon.png".into();
    assert_eq!(put_content(&app.client, &content).0, Status::BadRequest);
    content["brand"]["favicon_url"] = "".into();
    assert_eq!(put_content(&app.client, &content).0, Status::Ok);
    let html = app.client.get("/").dispatch().into_string().unwrap();
    assert!(html.contains(r#"rel="icon" href="/favicon.svg""#));
}

#[test]
fn favicon_save_validate_and_reset() {
    let app = app_or_skip!();
    seed_minimal(&app.db);
    login_as_admin(&app.client);
    let mut content = get_content(&app.client);
    let icon = r#"<svg xmlns="http://www.w3.org/2000/svg"><circle r="8"/></svg>"#;
    content["brand"]["favicon_svg"] = icon.into();
    assert_eq!(put_content(&app.client, &content).0, Status::Ok);
    assert_eq!(get_content(&app.client)["brand"]["favicon_svg"], icon);
    content["brand"]["favicon_svg"] = "<svg>".into();
    assert_eq!(put_content(&app.client, &content).0, Status::BadRequest);
    let response = app.client.get("/favicon.svg").dispatch();
    assert_eq!(response.content_type(), Some(ContentType::SVG));
    assert!(response
        .headers()
        .get("Content-Security-Policy")
        .any(|h| h.contains("sandbox")));
    assert_eq!(response.into_string().unwrap(), icon);
    content["brand"]["favicon_svg"] = "".into();
    assert_eq!(put_content(&app.client, &content).0, Status::Ok);
    assert_eq!(
        app.client
            .get("/favicon.svg")
            .dispatch()
            .into_string()
            .unwrap(),
        include_str!("../static/shared/img/favicon.svg")
    );
}

#[test]
fn save_validates_and_creates_revisions() {
    let app = app_or_skip!();
    seed_minimal(&app.db);
    login_as_admin(&app.client);
    let mut content = get_content(&app.client);

    content["brand"]["name"] = "Renamed Studio".into();
    let (status, v) = put_content(&app.client, &content);
    assert_eq!(status, Status::Ok, "{v}");
    assert!(v["data"]["revision_id"].as_i64().unwrap() >= 2);
    assert_eq!(get_content(&app.client)["brand"]["name"], "Renamed Studio");

    // Invalid: every problem is reported at once, and nothing is saved.
    let mut bad = content.clone();
    bad["brand"]["name"] = "Should Not Persist".into();
    bad["hero"]["primary_cta_link"] = "javascript:alert(1)".into();
    bad["sections"][0]["id"] = "contact".into();
    let (status, v) = put_content(&app.client, &bad);
    assert_eq!(status, Status::BadRequest);
    assert_eq!(v["error"]["code"], "VALIDATION_FAILED");
    let fields: Vec<&str> = v["error"]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["field"].as_str().unwrap())
        .collect();
    assert!(fields.contains(&"hero.primary_cta_link"), "{fields:?}");
    assert!(fields.contains(&"sections.0.id"), "{fields:?}");
    assert_eq!(get_content(&app.client)["brand"]["name"], "Renamed Studio");

    let revs = json(app.client.get("/api/admin/revisions").dispatch());
    let list = revs["data"].as_array().unwrap();
    assert!(list.len() >= 2);
    assert_eq!(list[0]["note"], "test");
}

#[test]
fn restore_brings_back_old_content() {
    let app = app_or_skip!();
    seed_minimal(&app.db);
    login_as_admin(&app.client);
    let original = get_content(&app.client);
    let first_rev = json(app.client.get("/api/admin/revisions").dispatch())["data"][0]["id"]
        .as_i64()
        .unwrap();

    let mut changed = original.clone();
    changed["footer"] = "Changed footer".into();
    assert_eq!(put_content(&app.client, &changed).0, Status::Ok);

    let res = app
        .client
        .post(format!("/api/admin/revisions/{first_rev}/restore"))
        .header(ContentType::JSON)
        .body("{}")
        .dispatch();
    assert_eq!(res.status(), Status::Ok);
    assert_eq!(get_content(&app.client)["footer"], original["footer"]);

    let preview = app
        .client
        .get(format!("/admin/history/{first_rev}/preview"))
        .dispatch();
    assert_eq!(preview.status(), Status::Ok);
}

#[test]
fn cross_origin_and_non_json_writes_are_rejected() {
    let app = app_or_skip!();
    seed_minimal(&app.db);
    login_as_admin(&app.client);
    let content = get_content(&app.client);

    let res = app
        .client
        .put("/api/admin/content")
        .header(ContentType::JSON)
        .header(Header::new("Origin", "https://evil.example"))
        .header(Header::new("Host", "localhost:8000"))
        .body(content.to_string())
        .dispatch();
    assert_eq!(res.status(), Status::Forbidden);
    assert_eq!(json(res)["error"]["code"], "FORBIDDEN");

    let res = app
        .client
        .put("/api/admin/content")
        .header(ContentType::Form)
        .body("a=b")
        .dispatch();
    assert_eq!(res.status(), Status::UnsupportedMediaType);
    assert_eq!(json(res)["error"]["code"], "UNSUPPORTED_MEDIA_TYPE");
}

#[test]
fn wrong_current_password_keeps_session() {
    let app = app_or_skip!();
    login_as_admin(&app.client);
    let res = app
        .client
        .post("/api/admin/change-password")
        .header(ContentType::JSON)
        .body(r#"{"current_password":"not-it","new_password":"brand-new-password"}"#)
        .dispatch();
    assert_eq!(res.status(), Status::Unauthorized);
    assert_eq!(json(res)["error"]["code"], "INVALID_CREDENTIALS");
    let me = json(app.client.get("/api/admin/me").dispatch());
    assert_eq!(
        me["data"]["authenticated"], true,
        "a typo must not log the user out"
    );

    let res = app
        .client
        .post("/api/admin/change-password")
        .header(ContentType::JSON)
        .body(format!(
            r#"{{"current_password":"{}","new_password":"short"}}"#,
            common::ADMIN_PASSWORD
        ))
        .dispatch();
    assert_eq!(res.status(), Status::BadRequest);
}

#[test]
fn html_in_content_is_escaped() {
    let app = app_or_skip!();
    seed_minimal(&app.db);
    login_as_admin(&app.client);
    let mut content = get_content(&app.client);
    content["hero"]["tagline"] = "<script>alert('x')</script>".into();
    assert_eq!(put_content(&app.client, &content).0, Status::Ok);
    let html = app.client.get("/").dispatch().into_string().unwrap();
    assert!(!html.contains("<script>alert('x')</script>"));
    assert!(html.contains("&lt;script&gt;"));
}

#[test]
fn theme_switch_changes_public_tokens() {
    let app = app_or_skip!();
    login_as_admin(&app.client);
    let themes = json(app.client.get("/api/admin/themes").dispatch());
    assert!(themes["data"]["themes"].as_array().unwrap().len() >= 2);

    let res = app
        .client
        .put("/api/admin/theme")
        .header(ContentType::JSON)
        .body(r#"{"theme":"light-gallery"}"#)
        .dispatch();
    assert_eq!(res.status(), Status::Ok);
    let html = app.client.get("/").dispatch().into_string().unwrap();
    assert!(html.contains("/static/themes/light-gallery/tokens.css"));

    let res = app
        .client
        .put("/api/admin/theme")
        .header(ContentType::JSON)
        .body(r#"{"theme":"nope"}"#)
        .dispatch();
    assert_eq!(res.status(), Status::BadRequest);

    let res = app
        .client
        .get("/admin/styleguide?theme=dark-studio")
        .dispatch();
    assert_eq!(res.status(), Status::Ok);
}

fn tiny_png() -> Vec<u8> {
    let img = image::RgbImage::from_pixel(640, 400, image::Rgb([200, 80, 40]));
    let mut buf = std::io::Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
    buf.into_inner()
}

fn multipart(filename: &str, bytes: &[u8]) -> (ContentType, Vec<u8>) {
    let boundary = "X-CMS-BOUNDARY";
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (
        ContentType::new("multipart", "form-data").with_params(("boundary", boundary)),
        body,
    )
}

#[test]
fn upload_stores_original_and_variants() {
    let app = app_or_skip!();
    login_as_admin(&app.client);
    let (ct, body) = multipart("photo.png", &tiny_png());
    let res = app
        .client
        .post("/api/admin/upload")
        .header(ct)
        .body(body)
        .dispatch();
    assert_eq!(res.status(), Status::Ok);
    let v = json(res);
    let url = v["data"]["url"].as_str().unwrap();
    assert!(url.starts_with("/uploads/originals/"));
    let rel = url.trim_start_matches("/uploads/");
    assert!(app.uploads.path().join(rel).exists());
    assert!(v["data"]["image"]["srcset"]
        .as_str()
        .unwrap()
        .contains("480w"));

    let images = json(app.client.get("/api/admin/images").dispatch());
    assert!(images["data"][url].is_object());

    let (ct, body) = multipart(
        "evil.svg",
        b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>",
    );
    let res = app
        .client
        .post("/api/admin/upload")
        .header(ct)
        .body(body)
        .dispatch();
    assert_eq!(res.status(), Status::UnsupportedMediaType);
}
