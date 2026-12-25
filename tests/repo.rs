//! Repository tests against real Postgres (fresh DB per test).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use chrono::{Duration, Utc};
use common::{root, TestDb};
use hoopoe_cms::db::models::SessionRow;
use hoopoe_cms::db::repo::{
    ContentRepo, RevisionMeta, RevisionRepo, SessionRepo, SettingsRepo, UserRepo,
};
use hoopoe_cms::models::SiteContent;
use hoopoe_cms::services::{content, seed};

macro_rules! db_or_skip {
    () => {
        match TestDb::new() {
            Some(db) => db,
            None => return,
        }
    };
}

fn meta(keep: i64) -> RevisionMeta {
    RevisionMeta {
        saved_by: "test".into(),
        note: String::new(),
        keep,
    }
}

fn seed_content() -> SiteContent {
    let mut c = seed::read_seed_file(&root().join("seed/site_content.json")).unwrap();
    content::normalize(&mut c);
    c
}

#[test]
fn save_then_load_round_trips() {
    let db = db_or_skip!();
    let mut conn = db.conn();
    assert!(!conn.has_content().unwrap());
    assert!(conn.load_site().unwrap().is_none());

    let c = seed_content();
    conn.save_site(&c, &meta(10)).unwrap();
    assert!(conn.has_content().unwrap());
    let loaded = conn.load_site().unwrap().unwrap();
    assert_eq!(
        serde_json::to_value(&loaded).unwrap(),
        serde_json::to_value(&c).unwrap(),
        "what goes in must come out, in order"
    );
}

#[test]
fn reordering_and_removing_sections_persists() {
    let db = db_or_skip!();
    let mut conn = db.conn();
    let mut c = seed_content();
    conn.save_site(&c, &meta(10)).unwrap();
    c.sections.reverse();
    c.sections.pop();
    conn.save_site(&c, &meta(10)).unwrap();
    let loaded = conn.load_site().unwrap().unwrap();
    let ids: Vec<_> = loaded.sections.iter().map(|s| s.id.clone()).collect();
    let want: Vec<_> = c.sections.iter().map(|s| s.id.clone()).collect();
    assert_eq!(ids, want);
}

#[test]
fn revisions_are_pruned_to_keep() {
    let db = db_or_skip!();
    let mut conn = db.conn();
    let c = seed_content();
    let mut last = 0;
    for _ in 0..5 {
        last = conn.save_site(&c, &meta(3)).unwrap();
    }
    let revs = conn.list_revisions(100).unwrap();
    assert_eq!(revs.len(), 3);
    assert_eq!(revs[0].id, last, "newest first");
    let snap = conn.get_revision(last).unwrap().unwrap();
    let back: SiteContent = serde_json::from_value(snap.snapshot).unwrap();
    assert_eq!(back.brand.name, c.brand.name);
}

#[test]
fn settings_store_active_theme() {
    let db = db_or_skip!();
    let mut conn = db.conn();
    assert_eq!(conn.active_theme().unwrap(), None);
    conn.set_active_theme("light-gallery").unwrap();
    assert_eq!(
        conn.active_theme().unwrap().as_deref(),
        Some("light-gallery")
    );
}

#[test]
fn users_and_sessions() {
    let db = db_or_skip!();
    let mut conn = db.conn();
    assert_eq!(conn.count_users().unwrap(), 0);
    let u = conn.create_user("admin", "hash").unwrap();
    assert!(
        conn.create_user("admin", "hash2").is_err(),
        "usernames are unique"
    );

    let now = Utc::now();
    for (hash, exp) in [
        ("live", now + Duration::days(7)),
        ("old", now - Duration::days(1)),
    ] {
        conn.create_session(&SessionRow {
            token_hash: hash.into(),
            user_id: u.id,
            created_at: now,
            expires_at: exp,
        })
        .unwrap();
    }
    assert_eq!(conn.delete_expired_sessions(now).unwrap(), 1);
    assert!(conn.find_session("live").unwrap().is_some());
    assert!(conn.find_session("old").unwrap().is_none());

    let later = now + Duration::days(10);
    conn.extend_session("live", later).unwrap();
    let s = conn.find_session("live").unwrap().unwrap();
    assert!((s.expires_at - later).num_seconds().abs() < 2);

    conn.create_session(&SessionRow {
        token_hash: "other".into(),
        user_id: u.id,
        created_at: now,
        expires_at: later,
    })
    .unwrap();
    assert_eq!(conn.delete_user_sessions(u.id, Some("live")).unwrap(), 1);
    assert!(conn.find_session("live").unwrap().is_some());
}

#[test]
fn seed_export_round_trip() {
    let db = db_or_skip!();
    let mut conn = db.conn();
    seed::seed_from_file(&mut conn, &root().join("seed/site_content.json"), false, 10).unwrap();
    let exported = seed::export_json(&mut conn).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("export.json");
    std::fs::write(&path, &exported).unwrap();

    let db2 = db_or_skip!();
    let mut conn2 = db2.conn();
    seed::seed_from_file(&mut conn2, &path, false, 10).unwrap();
    assert_eq!(
        serde_json::to_value(conn.load_site().unwrap()).unwrap(),
        serde_json::to_value(conn2.load_site().unwrap()).unwrap()
    );
}
