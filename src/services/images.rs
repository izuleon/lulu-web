//! Image index for templates: resolves a stored image URL into everything
//! the `responsive_image` macro needs (WebP `srcset`, intrinsic size,
//! thumbnail, OpenGraph image).

use std::collections::HashMap;

use serde::Serialize;

use crate::db::models::{UploadRow, VariantRow};
use crate::db::repo::{DbResult, UploadRepo};
use crate::models::SiteContent;

/// Largest variant width used for `og:image`.
pub const OG_MAX_WIDTH: i32 = 1600;
/// Variant width used for admin thumbnails.
pub const THUMB_WIDTH: i32 = 480;

/// What templates (and the admin) get for one image URL.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImageView {
    /// Original URL (fallback `<img src>`).
    pub src: String,
    /// `"/uploads/variants/x-480.webp 480w, …"`, empty if no variants.
    pub srcset: String,
    /// Intrinsic width of the (oriented) original, if known.
    pub width: Option<i32>,
    /// Intrinsic height, if known.
    pub height: Option<i32>,
    /// Small preview (480 variant, or the original).
    pub thumb: String,
    /// Best image for `og:image` (largest variant ≤ 1600, or the original).
    pub og: String,
    /// Size of the original in bytes, if known.
    pub size_bytes: Option<i64>,
}

/// All known uploads keyed by URL.
#[derive(Debug, Default, Clone)]
pub struct ImageIndex {
    by_url: HashMap<String, (UploadRow, Vec<VariantRow>)>,
}

impl ImageIndex {
    /// Loads every upload and variant (two queries).
    pub fn load<R: UploadRepo + ?Sized>(repo: &mut R) -> DbResult<Self> {
        let by_url = repo
            .list_uploads()?
            .into_iter()
            .map(|(u, v)| (u.url.clone(), (u, v)))
            .collect();
        Ok(ImageIndex { by_url })
    }

    /// Builds an index from rows (tests).
    pub fn from_rows(rows: Vec<(UploadRow, Vec<VariantRow>)>) -> Self {
        ImageIndex {
            by_url: rows
                .into_iter()
                .map(|(u, v)| (u.url.clone(), (u, v)))
                .collect(),
        }
    }

    /// The view for one URL. Unknown URLs (external, not yet regenerated)
    /// get a plain view with no `srcset`.
    pub fn view(&self, url: &str) -> ImageView {
        let Some((upload, variants)) = self.by_url.get(url) else {
            return ImageView {
                src: url.to_string(),
                thumb: url.to_string(),
                og: url.to_string(),
                ..Default::default()
            };
        };
        let webp: Vec<&VariantRow> = variants.iter().filter(|v| v.format == "webp").collect();
        let srcset = webp
            .iter()
            .map(|v| format!("/uploads/{} {}w", v.path, v.width))
            .collect::<Vec<_>>()
            .join(", ");
        let thumb = webp
            .iter()
            .find(|v| v.width >= THUMB_WIDTH)
            .or(webp.last())
            .map(|v| format!("/uploads/{}", v.path))
            .unwrap_or_else(|| url.to_string());
        let og = webp
            .iter()
            .rev()
            .find(|v| v.width <= OG_MAX_WIDTH)
            .map(|v| format!("/uploads/{}", v.path))
            .unwrap_or_else(|| url.to_string());
        ImageView {
            src: url.to_string(),
            srcset,
            width: upload.width,
            height: upload.height,
            thumb,
            og,
            size_bytes: Some(upload.size_bytes),
        }
    }

    /// A view for every image referenced by `content` (plus `""`), so
    /// templates can always look up `images[url]` without a missing key.
    pub fn views_for(&self, content: &SiteContent) -> HashMap<String, ImageView> {
        let mut out: HashMap<String, ImageView> = content
            .image_urls()
            .into_iter()
            .map(|u| (u.to_string(), self.view(u)))
            .collect();
        out.insert(String::new(), ImageView::default());
        out
    }

    /// Views for every known upload (admin thumbnails / sizes).
    pub fn all_views(&self) -> HashMap<String, ImageView> {
        self.by_url
            .keys()
            .map(|u| (u.clone(), self.view(u)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(url: &str) -> UploadRow {
        UploadRow {
            id: 1,
            url: url.into(),
            original_filename: String::new(),
            stored_path: url.trim_start_matches("/uploads/").into(),
            mime: "image/png".into(),
            width: Some(2000),
            height: Some(1000),
            size_bytes: 123,
        }
    }

    fn var(w: i32) -> VariantRow {
        VariantRow {
            upload_id: 1,
            format: "webp".into(),
            width: w,
            height: w / 2,
            path: format!("variants/a-{w}.webp"),
            size_bytes: 1,
        }
    }

    #[test]
    fn known_image_gets_srcset_thumb_and_og() {
        let idx = ImageIndex::from_rows(vec![(
            row("/uploads/a.png"),
            vec![var(480), var(960), var(1600)],
        )]);
        let v = idx.view("/uploads/a.png");
        assert_eq!(
            v.srcset,
            "/uploads/variants/a-480.webp 480w, /uploads/variants/a-960.webp 960w, /uploads/variants/a-1600.webp 1600w"
        );
        assert_eq!(v.thumb, "/uploads/variants/a-480.webp");
        assert_eq!(v.og, "/uploads/variants/a-1600.webp");
        assert_eq!(v.width, Some(2000));
    }

    #[test]
    fn unknown_image_falls_back_to_original() {
        let v = ImageIndex::default().view("https://x/y.jpg");
        assert_eq!(v.src, "https://x/y.jpg");
        assert!(v.srcset.is_empty());
        assert_eq!(v.og, "https://x/y.jpg");
    }

    #[test]
    fn views_for_always_has_empty_key() {
        let views = ImageIndex::default().views_for(&SiteContent::placeholder());
        assert!(views.contains_key(""));
    }
}
