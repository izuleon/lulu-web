//! API / view models.
//!
//! [`SiteContent`] is the whole public site as one document. It is what the
//! admin UI sends to `PUT /api/admin/content`, what `GET /api/content`
//! returns, what `seed/site_content.json` contains and what a
//! `content_revisions.snapshot` stores.
//!
//! In the database the same data lives in normalised tables (see
//! `migrations/` and [`crate::db::models`]); [`crate::db::repo::ContentRepo`]
//! converts between the two.

use serde::{Deserialize, Serialize};

/// The whole public site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteContent {
    /// Name and subtitle in the navbar.
    pub brand: BrandContent,
    /// Static top section.
    pub hero: HeroContent,
    /// 0–10 dynamic sections, in display order.
    #[serde(default)]
    pub sections: Vec<DynamicSection>,
    /// Static bottom section.
    pub contact: ContactContent,
    /// Footer line.
    #[serde(default)]
    pub footer: String,
}

/// Brand shown in the navbar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrandContent {
    /// e.g. `STUDIO NAME`
    #[serde(default)]
    pub name: String,
    /// e.g. `PORTFOLIO & CREATIVE STUDIO`
    #[serde(default)]
    pub sub: String,
    /// Optional inline SVG markup served at `/favicon.svg`. Empty = default static icon.
    #[serde(default)]
    pub favicon_svg: String,
    /// URL of the uploaded browser icon, empty for the legacy or default icon.
    #[serde(default)]
    pub favicon_url: String,
}

/// Static hero section at the top of the home page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct HeroContent {
    #[serde(default)]
    pub eyebrow: String,
    #[serde(default)]
    pub title_line1: String,
    #[serde(default)]
    pub title_line2: String,
    #[serde(default)]
    pub tagline: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub primary_cta_text: String,
    #[serde(default)]
    pub primary_cta_link: String,
    #[serde(default)]
    pub secondary_cta_text: String,
    #[serde(default)]
    pub secondary_cta_link: String,
    /// Optional 4:5 portrait. Empty string = text spans the full width.
    #[serde(default)]
    pub image: String,
}

/// One dynamic section. Which fields are used depends on `section_type`
/// (see [`crate::services::sections::SECTION_TYPES`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DynamicSection {
    /// Anchor id (`#work`), unique per page.
    pub id: String,
    /// `about` | `works` | `services` | `text`
    pub section_type: String,
    /// Label in the navbar and admin tab.
    #[serde(default)]
    pub nav_label: String,
    /// Small eyebrow above the title.
    #[serde(default)]
    pub label: String,
    /// Section heading.
    #[serde(default)]
    pub title: String,
    /// Lead line under the title.
    #[serde(default)]
    pub lead: String,
    /// Body paragraphs (`about`, `text`).
    #[serde(default)]
    pub paragraphs: Vec<String>,
    /// Eyebrow above the process cards (`about`).
    #[serde(default)]
    pub process_label: String,
    /// Heading above the process cards (`about`).
    #[serde(default)]
    pub process_title: String,
    /// Optional layout variant (e.g. `split` for `about`).
    #[serde(default)]
    pub layout: String,
    /// Numbered process / highlight cards (`about`).
    #[serde(default)]
    pub process: Vec<ProcessStep>,
    /// Filter pills (`works`). The first one is selected initially; a key of
    /// `all` shows everything.
    #[serde(default)]
    pub work_categories: Vec<WorkCategory>,
    /// Portfolio items (`works`).
    #[serde(default)]
    pub works: Vec<WorkItem>,
    /// Numbered cards (`services`).
    #[serde(default)]
    pub services: Vec<ServiceItem>,
}

/// A numbered card in an `about` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct ProcessStep {
    #[serde(default)]
    pub num: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
}

/// A filter pill in a `works` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkCategory {
    /// Machine key, matched against [`WorkItem::category`]. `all` = no filter.
    pub id: String,
    /// Text on the pill.
    #[serde(default)]
    pub label: String,
}

/// A portfolio item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkItem {
    /// URL slug for `/work/<slug>`. Generated from the title when empty.
    #[serde(default)]
    pub slug: String,
    /// Key of a [`WorkCategory`].
    #[serde(default)]
    pub category: String,
    /// Small label above the title on the card.
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    #[allow(missing_docs)]
    pub title: String,
    /// Short text on the card.
    #[serde(default)]
    pub summary: String,
    /// Card thumbnail.
    #[serde(default)]
    pub cover_image: String,
    /// Detail images. `images[0]` is the main modal image; with 2+ images the
    /// modal shows a carousel. Falls back to `cover_image` when empty.
    #[serde(default)]
    pub images: Vec<String>,
    /// "Context & Overview" text. Falls back to `summary`.
    #[serde(default)]
    pub details: String,
    /// "Visual Approach" text (optional).
    #[serde(default)]
    pub approach: String,
    /// "Deliverables" text (optional).
    #[serde(default)]
    pub deliverables: String,
    #[serde(default)]
    #[allow(missing_docs)]
    pub year: String,
    #[serde(default)]
    #[allow(missing_docs)]
    pub client: String,

    /// Legacy (pre-Postgres) field, accepted on input only and folded into
    /// [`WorkItem::images`] by [`crate::services::content::normalize`].
    #[serde(default, skip_serializing)]
    pub modal_image: String,
    /// Legacy (pre-Postgres) field, see [`WorkItem::modal_image`].
    #[serde(default, skip_serializing)]
    pub modal_images: Vec<String>,
}

/// A numbered card in a `services` section.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct ServiceItem {
    #[serde(default)]
    pub num: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
}

/// Static contact section at the bottom of the home page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[allow(missing_docs)]
pub struct ContactContent {
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub lead: String,
    #[serde(default)]
    pub cta_text: String,
    #[serde(default)]
    pub cta_link: String,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub phone_display: String,
    #[serde(default)]
    pub phone_link: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub instagram_handle: String,
    #[serde(default)]
    pub instagram_link: String,
    #[serde(default)]
    pub layout: String,
}

impl SiteContent {
    /// Minimal placeholder content, shown when the database has no content
    /// yet (before `seed`). It is **never written** automatically.
    pub fn placeholder() -> Self {
        SiteContent {
            brand: BrandContent {
                favicon_svg: String::new(),
                favicon_url: String::new(),
                name: "STUDIO NAME".into(),
                sub: "PORTFOLIO & CREATIVE STUDIO".into(),
            },
            hero: HeroContent {
                eyebrow: "Creative Direction & Visual Studio".into(),
                title_line1: "STUDIO".into(),
                title_line2: "NAME".into(),
                tagline: "Crafted Visual Stories".into(),
                description: "Content has not been seeded yet. Run `seed` to load initial content."
                    .into(),
                primary_cta_text: "Let’s Connect".into(),
                primary_cta_link: "#contact".into(),
                ..Default::default()
            },
            sections: vec![],
            contact: ContactContent {
                label: "Contact".into(),
                title: "Let’s Connect".into(),
                ..Default::default()
            },
            footer: "© Studio Name".into(),
        }
    }

    /// Every image URL referenced anywhere in the content (may contain
    /// duplicates and empty strings are skipped).
    pub fn image_urls(&self) -> Vec<&str> {
        let mut out = Vec::new();
        if !self.brand.favicon_url.is_empty() {
            out.push(self.brand.favicon_url.as_str());
        }
        if !self.hero.image.is_empty() {
            out.push(self.hero.image.as_str());
        }
        for sec in &self.sections {
            for w in &sec.works {
                if !w.cover_image.is_empty() {
                    out.push(w.cover_image.as_str());
                }
                out.extend(
                    w.images
                        .iter()
                        .filter(|s| !s.is_empty())
                        .map(String::as_str),
                );
                if !w.modal_image.is_empty() {
                    out.push(w.modal_image.as_str());
                }
                out.extend(
                    w.modal_images
                        .iter()
                        .filter(|s| !s.is_empty())
                        .map(String::as_str),
                );
            }
        }
        out
    }

    /// Finds a work item by slug, returning `(section index, work index)`.
    pub fn find_work(&self, slug: &str) -> Option<(usize, usize)> {
        self.sections.iter().enumerate().find_map(|(si, sec)| {
            sec.works
                .iter()
                .position(|w| w.slug == slug)
                .map(|wi| (si, wi))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_round_trip_keeps_everything() {
        let mut c = SiteContent::placeholder();
        c.sections.push(DynamicSection {
            id: "work".into(),
            section_type: "works".into(),
            works: vec![WorkItem {
                slug: "a".into(),
                title: "A".into(),
                images: vec!["/uploads/a.png".into()],
                ..Default::default()
            }],
            ..Default::default()
        });
        let json = serde_json::to_string(&c).unwrap();
        let back: SiteContent = serde_json::from_str(&json).unwrap();
        assert_eq!(c, back);
    }

    #[test]
    fn missing_optional_fields_default() {
        let json = r#"{
            "brand": {"name": "X", "sub": "Y"},
            "hero": {"title_line1": "T"},
            "contact": {},
            "sections": [{"id": "s", "section_type": "text"}]
        }"#;
        let c: SiteContent = serde_json::from_str(json).unwrap();
        assert_eq!(c.footer, "");
        assert_eq!(c.hero.image, "");
        assert!(c.sections[0].paragraphs.is_empty());
    }

    #[test]
    fn legacy_modal_fields_are_read_but_not_written() {
        let json = r#"{"title": "W", "modal_image": "/m.png", "modal_images": ["/a.png"]}"#;
        let w: WorkItem = serde_json::from_str(json).unwrap();
        assert_eq!(w.modal_image, "/m.png");
        let out = serde_json::to_string(&w).unwrap();
        assert!(!out.contains("modal_image"));
    }
}
