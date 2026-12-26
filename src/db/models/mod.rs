//! Row structs, one per table (`Queryable` for reading, `Insertable` for
//! writing). These are **DB models**; the API/view models are in
//! [`crate::models`]. Conversions live in [`crate::db::repo::content`].

#![allow(missing_docs)] // fields mirror the columns in migrations/

use chrono::{DateTime, Utc};
use diesel::prelude::*;

use crate::db::schema::*;

// ------------------------------------------------------------- singletons

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = site_settings)]
pub struct SiteSettingsRow {
    pub brand_name: String,
    pub brand_sub: String,
    pub favicon_svg: String,
    pub favicon_url: String,
    pub footer: String,
    pub active_theme: String,
    pub default_locale: String,
}

#[derive(Debug, Insertable, AsChangeset)]
#[diesel(table_name = site_settings)]
pub struct SiteSettingsContent<'a> {
    pub id: i32,
    pub brand_name: &'a str,
    pub brand_sub: &'a str,
    pub favicon_svg: &'a str,
    pub favicon_url: &'a str,
    pub footer: &'a str,
}

#[derive(Debug, Clone, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = hero)]
pub struct HeroRow {
    pub id: i32,
    pub eyebrow: String,
    pub title_line1: String,
    pub title_line2: String,
    pub tagline: String,
    pub description: String,
    pub primary_cta_text: String,
    pub primary_cta_link: String,
    pub secondary_cta_text: String,
    pub secondary_cta_link: String,
    pub image: String,
}

#[derive(Debug, Clone, Queryable, Selectable, Insertable, AsChangeset)]
#[diesel(table_name = contact)]
pub struct ContactRow {
    pub id: i32,
    pub label: String,
    pub title: String,
    pub lead: String,
    pub cta_text: String,
    pub cta_link: String,
    pub location: String,
    pub phone_display: String,
    pub phone_link: String,
    pub email: String,
    pub instagram_handle: String,
    pub instagram_link: String,
    pub layout: String,
}

// --------------------------------------------------------------- sections

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = sections)]
pub struct SectionRow {
    pub id: i32,
    pub anchor_id: String,
    pub section_type: String,
    pub nav_label: String,
    pub label: String,
    pub title: String,
    pub lead: String,
    pub process_label: String,
    pub process_title: String,
    pub layout: String,
    pub position: i32,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = sections)]
pub struct NewSection<'a> {
    pub anchor_id: &'a str,
    pub section_type: &'a str,
    pub nav_label: &'a str,
    pub label: &'a str,
    pub title: &'a str,
    pub lead: &'a str,
    pub process_label: &'a str,
    pub process_title: &'a str,
    pub layout: &'a str,
    pub position: i32,
}

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = section_paragraphs)]
pub struct ParagraphRow {
    pub section_id: i32,
    pub position: i32,
    pub body: String,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = section_paragraphs)]
pub struct NewParagraph<'a> {
    pub section_id: i32,
    pub position: i32,
    pub body: &'a str,
}

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = process_steps)]
pub struct ProcessStepRow {
    pub section_id: i32,
    pub position: i32,
    pub num: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = process_steps)]
pub struct NewProcessStep<'a> {
    pub section_id: i32,
    pub position: i32,
    pub num: &'a str,
    pub title: &'a str,
    pub description: &'a str,
}

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = services)]
pub struct ServiceRow {
    pub section_id: i32,
    pub position: i32,
    pub num: String,
    pub title: String,
    pub description: String,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = services)]
pub struct NewService<'a> {
    pub section_id: i32,
    pub position: i32,
    pub num: &'a str,
    pub title: &'a str,
    pub description: &'a str,
}

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = work_categories)]
pub struct WorkCategoryRow {
    pub section_id: i32,
    pub position: i32,
    pub key: String,
    pub label: String,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = work_categories)]
pub struct NewWorkCategory<'a> {
    pub section_id: i32,
    pub position: i32,
    pub key: &'a str,
    pub label: &'a str,
}

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = works)]
pub struct WorkRow {
    pub id: i32,
    pub section_id: i32,
    pub position: i32,
    pub slug: String,
    pub category_key: String,
    pub tag: String,
    pub title: String,
    pub summary: String,
    pub details: String,
    pub approach: String,
    pub deliverables: String,
    pub year: String,
    pub client: String,
    pub cover_image: String,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = works)]
pub struct NewWork<'a> {
    pub section_id: i32,
    pub position: i32,
    pub slug: &'a str,
    pub category_key: &'a str,
    pub tag: &'a str,
    pub title: &'a str,
    pub summary: &'a str,
    pub details: &'a str,
    pub approach: &'a str,
    pub deliverables: &'a str,
    pub year: &'a str,
    pub client: &'a str,
    pub cover_image: &'a str,
}

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = work_images)]
pub struct WorkImageRow {
    pub work_id: i32,
    pub position: i32,
    pub url: String,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = work_images)]
pub struct NewWorkImage<'a> {
    pub work_id: i32,
    pub position: i32,
    pub url: &'a str,
}

// ------------------------------------------------------------------- auth

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = admin_users)]
pub struct AdminUser {
    pub id: i32,
    pub username: String,
    pub password_hash: String,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = admin_users)]
pub struct NewAdminUser<'a> {
    pub username: &'a str,
    pub password_hash: &'a str,
}

#[derive(Debug, Clone, Queryable, Selectable, Insertable)]
#[diesel(table_name = sessions)]
pub struct SessionRow {
    pub token_hash: String,
    pub user_id: i32,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

// ---------------------------------------------------------------- uploads

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = uploads)]
pub struct UploadRow {
    pub id: i32,
    pub url: String,
    pub original_filename: String,
    pub stored_path: String,
    pub mime: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Insertable, AsChangeset)]
#[diesel(table_name = uploads)]
pub struct NewUpload {
    pub url: String,
    pub original_filename: String,
    pub stored_path: String,
    pub mime: String,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub size_bytes: i64,
}

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = upload_variants)]
pub struct VariantRow {
    pub upload_id: i32,
    pub format: String,
    pub width: i32,
    pub height: i32,
    pub path: String,
    pub size_bytes: i64,
}

/// A generated variant, before it has an `upload_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewVariant {
    pub format: String,
    pub width: i32,
    pub height: i32,
    pub path: String,
    pub size_bytes: i64,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = upload_variants)]
pub struct NewVariantRow<'a> {
    pub upload_id: i32,
    pub format: &'a str,
    pub width: i32,
    pub height: i32,
    pub path: &'a str,
    pub size_bytes: i64,
}

// -------------------------------------------------------------- revisions

#[derive(Debug, Clone, Queryable, Selectable)]
#[diesel(table_name = content_revisions)]
pub struct RevisionRow {
    pub id: i32,
    pub snapshot: serde_json::Value,
    pub saved_at: DateTime<Utc>,
    pub saved_by: String,
    pub note: String,
}

#[derive(Debug, Insertable)]
#[diesel(table_name = content_revisions)]
pub struct NewRevision<'a> {
    pub snapshot: serde_json::Value,
    pub saved_by: &'a str,
    pub note: &'a str,
}
