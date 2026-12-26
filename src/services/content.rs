//! Content rules: normalisation, validation, save, seed-if-empty.

use std::collections::HashSet;

use crate::db::repo::{ContentRepo, RevisionMeta};
use crate::error::{AppError, ContentError, DbError, ValidationError};
use crate::models::{SiteContent, WorkItem};
use crate::services::sections;

/// Maximum number of dynamic sections.
pub const MAX_SECTIONS: usize = 10;
/// Longest allowed slug / anchor id.
pub const MAX_ID_LEN: usize = 80;
/// Longest allowed text field (characters).
pub const MAX_TEXT_LEN: usize = 20_000;

/// Turns a title into a URL slug: lowercase ASCII letters, digits and
/// single dashes.
///
/// ```
/// use hoopoe_cms::services::content::slugify;
/// assert_eq!(slugify("EK Lime Factory Calendar"), "ek-lime-factory-calendar");
/// assert_eq!(slugify("What If? Campaign \"Pangan Sehat\""), "what-if-campaign-pangan-sehat");
/// assert_eq!(slugify("Ust. Adriano Rusfi"), "ust-adriano-rusfi");
/// assert_eq!(slugify("Café — Ünïcödé"), "cafe-unicode");
/// assert_eq!(slugify("???"), "");
/// ```
pub fn slugify(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut dash = false;
    for ch in input.chars() {
        let ch = fold_accent(ch);
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out.truncate(MAX_ID_LEN);
    while out.ends_with('-') {
        out.pop();
    }
    out
}

fn fold_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' => 'a',
        'è' | 'é' | 'ê' | 'ë' | 'È' | 'É' | 'Ê' | 'Ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' | 'Ì' | 'Í' | 'Î' | 'Ï' => 'i',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' | 'Ù' | 'Ú' | 'Û' | 'Ü' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        other => other,
    }
}

fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID_LEN
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

fn is_anchor(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= MAX_ID_LEN
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Folds legacy fields, de-duplicates images and fills in missing slugs.
/// Safe to call repeatedly.
///
/// * `modal_image` + `modal_images` (old JSON) → `images`, main image first,
///   duplicates and empty strings dropped.
/// * Empty `slug` → generated from the title (`project` if the title has no
///   usable characters); collisions get `-2`, `-3`, …
pub fn normalize(content: &mut SiteContent) {
    let mut used: HashSet<String> = HashSet::new();
    // Keep explicit slugs first so generated ones never steal them.
    for sec in &content.sections {
        for w in &sec.works {
            if is_slug(&w.slug) {
                used.insert(w.slug.clone());
            }
        }
    }
    let mut seen_explicit: HashSet<String> = HashSet::new();
    for sec in &mut content.sections {
        for w in &mut sec.works {
            fold_legacy_images(w);
            let explicit_ok = is_slug(&w.slug) && seen_explicit.insert(w.slug.clone());
            if !explicit_ok {
                let base = match slugify(if w.slug.is_empty() { &w.title } else { &w.slug }) {
                    s if s.is_empty() => "project".to_string(),
                    s => s,
                };
                let mut candidate = base.clone();
                let mut n = 2;
                while used.contains(&candidate) {
                    candidate = format!("{base}-{n}");
                    n += 1;
                }
                used.insert(candidate.clone());
                seen_explicit.insert(candidate.clone());
                w.slug = candidate;
            }
        }
    }
}

fn fold_legacy_images(w: &mut WorkItem) {
    let mut all: Vec<String> = Vec::new();
    if w.images.is_empty() {
        all.push(std::mem::take(&mut w.modal_image));
        all.append(&mut w.modal_images);
    } else {
        all.append(&mut w.images);
        w.modal_image.clear();
        w.modal_images.clear();
    }
    let mut seen = HashSet::new();
    w.images = all
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect();
}

/// `true` for links we are happy to put in an `href`: empty, `#anchor`,
/// site-relative `/path`, `http(s)://`, `mailto:` and `tel:`. Blocks
/// `javascript:` and friends (stored XSS).
pub fn is_safe_link(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || s.starts_with('#') || (s.starts_with('/') && !s.starts_with("//")) {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    ["http://", "https://", "mailto:", "tel:"]
        .iter()
        .any(|p| lower.starts_with(p))
}

/// `true` for image URLs: empty, site-relative or `http(s)://`.
pub fn is_safe_image_url(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() || (s.starts_with('/') && !s.starts_with("//")) {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

/// Validate a small static SVG. An empty value selects the bundled icon.
pub(crate) fn validate_favicon_svg(value: &str) -> Result<(), &'static str> {
    if value.len() > 64 * 1024 {
        return Err("Favicon must be at most 64 KiB.");
    }
    let svg = value.trim();
    if svg.is_empty() {
        return Ok(());
    }
    let doc = roxmltree::Document::parse(svg).map_err(|_| "Enter valid SVG markup.")?;
    let ns = "http://www.w3.org/2000/svg";
    if !doc.root_element().has_tag_name((ns, "svg")) {
        return Err("Use an SVG root with the http://www.w3.org/2000/svg namespace.");
    }
    for node in doc.descendants() {
        if node.is_pi() {
            return Err("Remove XML processing instructions.");
        }
        if !node.is_element() {
            continue;
        }
        if node.tag_name().namespace() != Some(ns)
            || !matches!(
                node.tag_name().name(),
                "svg"
                    | "g"
                    | "path"
                    | "rect"
                    | "circle"
                    | "ellipse"
                    | "line"
                    | "polygon"
                    | "polyline"
                    | "title"
                    | "desc"
                    | "defs"
                    | "use"
                    | "symbol"
                    | "clipPath"
                    | "mask"
                    | "linearGradient"
                    | "radialGradient"
                    | "stop"
                    | "style"
                    | "text"
                    | "tspan"
                    | "pattern"
            )
        {
            return Err("Use a static SVG with shapes, text or gradients.");
        }
        for attr in node.attributes() {
            let name = attr.name().to_ascii_lowercase();
            if name.starts_with("on")
                || name == "base"
                || (name == "href" && !attr.value().starts_with('#'))
            {
                return Err("Remove event handlers and external links from the SVG.");
            }
        }
    }
    Ok(())
}

/// Checks every rule and returns **all** problems at once. Field names are
/// dotted paths matching the admin form (`sections.1.works.0.slug`).
pub fn validate(c: &SiteContent) -> Result<(), ValidationError> {
    let mut v = ValidationError::new();

    let link = |v: &mut ValidationError, field: String, value: &str| {
        if !is_safe_link(value) {
            v.add(
                field,
                "Use a link starting with https://, mailto:, tel:, / or #.",
            );
        }
    };
    let image = |v: &mut ValidationError, field: String, value: &str| {
        if !is_safe_image_url(value) {
            v.add(
                field,
                "Use an uploaded image (/uploads/…) or an https:// URL.",
            );
        }
    };

    link(
        &mut v,
        "hero.primary_cta_link".into(),
        &c.hero.primary_cta_link,
    );
    link(
        &mut v,
        "hero.secondary_cta_link".into(),
        &c.hero.secondary_cta_link,
    );
    image(&mut v, "hero.image".into(), &c.hero.image);
    link(&mut v, "contact.cta_link".into(), &c.contact.cta_link);
    link(&mut v, "contact.phone_link".into(), &c.contact.phone_link);
    link(
        &mut v,
        "contact.instagram_link".into(),
        &c.contact.instagram_link,
    );
    if !c.contact.email.is_empty() && !c.contact.email.contains('@') {
        v.add("contact.email", "Enter a valid email address.");
    }
    let icon = &c.brand.favicon_url;
    if !icon.is_empty()
        && !icon
            .strip_prefix("/uploads/originals/")
            .and_then(|file| file.strip_suffix(".png"))
            .is_some_and(|stem| uuid::Uuid::parse_str(stem).is_ok())
    {
        v.add("brand.favicon_url", "Choose an uploaded favicon.");
    }
    if let Err(msg) = validate_favicon_svg(&c.brand.favicon_svg) {
        v.add("brand.favicon_svg", msg);
    }

    for (path, text) in long_texts(c) {
        if text.chars().count() > MAX_TEXT_LEN {
            v.add(path, format!("Too long (max {MAX_TEXT_LEN} characters)."));
        }
    }

    if c.sections.len() > MAX_SECTIONS {
        v.add(
            "sections",
            ContentError::TooManySections { max: MAX_SECTIONS }.to_string(),
        );
    }

    let mut anchors = HashSet::new();
    let mut slugs = HashSet::new();
    for (si, sec) in c.sections.iter().enumerate() {
        let p = format!("sections.{si}");
        if !sections::is_valid(&sec.section_type) {
            v.add(
                format!("{p}.section_type"),
                ContentError::UnknownSectionType(sec.section_type.clone()).to_string(),
            );
        }
        if !is_anchor(&sec.id) {
            v.add(
                format!("{p}.id"),
                "Anchor id must be 1–80 letters, digits, - or _.",
            );
        } else if sec.id == "contact" {
            v.add(
                format!("{p}.id"),
                "`contact` is reserved for the contact section.",
            );
        } else if !anchors.insert(sec.id.to_ascii_lowercase()) {
            v.add(
                format!("{p}.id"),
                "Another section already uses this anchor id.",
            );
        }

        let mut keys = HashSet::new();
        for (ci, cat) in sec.work_categories.iter().enumerate() {
            if cat.id.trim().is_empty() {
                v.add(
                    format!("{p}.work_categories.{ci}.id"),
                    "Category key is required.",
                );
            } else if !keys.insert(cat.id.clone()) {
                v.add(
                    format!("{p}.work_categories.{ci}.id"),
                    "Duplicate category key.",
                );
            }
        }

        for (wi, w) in sec.works.iter().enumerate() {
            let wp = format!("{p}.works.{wi}");
            if !is_slug(&w.slug) {
                v.add(
                    format!("{wp}.slug"),
                    "Slug must be lowercase letters, digits and dashes.",
                );
            } else if !slugs.insert(w.slug.clone()) {
                v.add(
                    format!("{wp}.slug"),
                    "Another project already uses this slug.",
                );
            }
            image(&mut v, format!("{wp}.cover_image"), &w.cover_image);
            for (ii, img) in w.images.iter().enumerate() {
                image(&mut v, format!("{wp}.images.{ii}"), img);
            }
        }
    }

    v.into_result()
}

fn long_texts(c: &SiteContent) -> Vec<(String, &str)> {
    let mut out: Vec<(String, &str)> = vec![
        ("hero.description".into(), c.hero.description.as_str()),
        ("contact.lead".into(), c.contact.lead.as_str()),
        ("footer".into(), c.footer.as_str()),
    ];
    for (si, sec) in c.sections.iter().enumerate() {
        out.push((format!("sections.{si}.lead"), sec.lead.as_str()));
        for (pi, para) in sec.paragraphs.iter().enumerate() {
            out.push((format!("sections.{si}.paragraphs.{pi}"), para.as_str()));
        }
        for (wi, w) in sec.works.iter().enumerate() {
            out.push((
                format!("sections.{si}.works.{wi}.details"),
                w.details.as_str(),
            ));
            out.push((
                format!("sections.{si}.works.{wi}.approach"),
                w.approach.as_str(),
            ));
        }
    }
    out
}

/// Normalises, validates and saves in one transaction (with a revision).
/// Returns the saved content and the revision id.
pub fn save<R: ContentRepo + ?Sized>(
    repo: &mut R,
    mut content: SiteContent,
    meta: &RevisionMeta,
) -> Result<(SiteContent, i32), AppError> {
    normalize(&mut content);
    validate(&content)?;
    let rev = repo.save_site(&content, meta)?;
    Ok((content, rev))
}

/// Loads content, or the in-memory placeholder if nothing has been seeded.
/// A DB error is returned as an error, never replaced with placeholder
/// content.
pub fn load_or_placeholder<R: ContentRepo + ?Sized>(repo: &mut R) -> Result<SiteContent, DbError> {
    Ok(repo.load_site()?.unwrap_or_else(SiteContent::placeholder))
}

/// Outcome of [`seed_if_empty`].
#[derive(Debug, PartialEq, Eq)]
pub enum SeedOutcome {
    /// Content was written (revision id).
    Seeded(i32),
    /// Content already existed; nothing was written.
    Skipped,
}

/// Writes `content` only if the DB has no content yet (or `force`).
///
/// If checking for existing content **fails**, the error is returned and
/// nothing is written. (The old SQLite code treated *any* read error as
/// "empty" and overwrote real content with defaults.)
pub fn seed_if_empty<R: ContentRepo + ?Sized>(
    repo: &mut R,
    content: SiteContent,
    force: bool,
    meta: &RevisionMeta,
) -> Result<SeedOutcome, AppError> {
    if !force && repo.has_content()? {
        return Ok(SeedOutcome::Skipped);
    }
    let (_, rev) = save(repo, content, meta)?;
    Ok(SeedOutcome::Seeded(rev))
}

#[cfg(test)]
mod tests {
    #[test]
    fn favicon_validation() {
        for valid in [" ", include_str!("../../static/shared/img/favicon.svg")] {
            assert!(super::validate_favicon_svg(valid).is_ok());
        }
        for child in [
            "<script/>",
            "<path onclick='x'/>",
            "<foreignObject/>",
            "<use href='https://example.org'/>",
            "<g>",
        ] {
            let svg = format!("<svg xmlns='http://www.w3.org/2000/svg'>{child}</svg>");
            assert!(super::validate_favicon_svg(&svg).is_err());
        }
        assert!(super::validate_favicon_svg(&" ".repeat(65537)).is_err());
    }

    use super::*;
    use crate::db::repo::DbResult;
    use crate::models::{DynamicSection, WorkCategory};

    /// In-memory fake that can be told to fail.
    #[derive(Default)]
    struct FakeRepo {
        stored: Option<SiteContent>,
        fail_reads: bool,
        saves: usize,
    }

    impl ContentRepo for FakeRepo {
        fn has_content(&mut self) -> DbResult<bool> {
            if self.fail_reads {
                return Err(DbError::Connection("database is locked".into()));
            }
            Ok(self.stored.is_some())
        }
        fn load_site(&mut self) -> DbResult<Option<SiteContent>> {
            if self.fail_reads {
                return Err(DbError::Connection("database is locked".into()));
            }
            Ok(self.stored.clone())
        }
        fn save_site(&mut self, c: &SiteContent, _: &RevisionMeta) -> DbResult<i32> {
            self.saves += 1;
            self.stored = Some(c.clone());
            Ok(self.saves as i32)
        }
    }

    fn section(id: &str, ty: &str) -> DynamicSection {
        DynamicSection {
            id: id.into(),
            section_type: ty.into(),
            ..Default::default()
        }
    }

    fn work(title: &str) -> WorkItem {
        WorkItem {
            title: title.into(),
            ..Default::default()
        }
    }

    #[test]
    fn zero_to_ten_sections_are_valid_eleven_is_not() {
        let mut c = SiteContent::placeholder();
        assert!(validate(&c).is_ok());
        for i in 0..10 {
            c.sections.push(section(&format!("s{i}"), "text"));
        }
        assert!(validate(&c).is_ok());
        c.sections.push(section("s10", "text"));
        let err = validate(&c).unwrap_err();
        assert!(err.fields.iter().any(|f| f.field == "sections"));
    }

    #[test]
    fn all_problems_are_reported_at_once() {
        let mut c = SiteContent::placeholder();
        c.hero.primary_cta_link = "javascript:alert(1)".into();
        c.sections.push(section("dup", "bogus"));
        c.sections.push(section("dup", "text"));
        c.sections.push(section("", "text"));
        let err = validate(&c).unwrap_err();
        let fields: Vec<_> = err.fields.iter().map(|f| f.field.as_str()).collect();
        assert!(fields.contains(&"hero.primary_cta_link"));
        assert!(fields.contains(&"sections.0.section_type"));
        assert!(fields.contains(&"sections.1.id"));
        assert!(fields.contains(&"sections.2.id"));
    }

    #[test]
    fn contact_anchor_is_reserved() {
        let mut c = SiteContent::placeholder();
        c.sections.push(section("contact", "text"));
        assert!(validate(&c).is_err());
    }

    #[test]
    fn duplicate_category_keys_rejected() {
        let mut c = SiteContent::placeholder();
        let mut s = section("work", "works");
        s.work_categories = vec![
            WorkCategory {
                id: "a".into(),
                label: "A".into(),
            },
            WorkCategory {
                id: "a".into(),
                label: "B".into(),
            },
        ];
        c.sections.push(s);
        let err = validate(&c).unwrap_err();
        assert_eq!(err.fields[0].field, "sections.0.work_categories.1.id");
    }

    #[test]
    fn normalize_generates_unique_slugs() {
        let mut c = SiteContent::placeholder();
        let mut s = section("work", "works");
        s.works = vec![work("Elite Circle"), work("Elite Circle"), work("???")];
        s.works.push(WorkItem {
            slug: "elite-circle-2".into(),
            title: "Explicit".into(),
            ..Default::default()
        });
        c.sections.push(s);
        normalize(&mut c);
        let slugs: Vec<_> = c.sections[0]
            .works
            .iter()
            .map(|w| w.slug.as_str())
            .collect();
        assert_eq!(
            slugs,
            [
                "elite-circle",
                "elite-circle-3",
                "project",
                "elite-circle-2"
            ]
        );
        assert!(validate(&c).is_ok());
    }

    #[test]
    fn normalize_is_idempotent() {
        let mut c = SiteContent::placeholder();
        let mut s = section("work", "works");
        s.works = vec![work("A"), work("A"), work("B")];
        c.sections.push(s);
        normalize(&mut c);
        let once = c.clone();
        normalize(&mut c);
        assert_eq!(once, c);
    }

    #[test]
    fn legacy_modal_images_fold_into_images() {
        let mut w = WorkItem {
            modal_image: "/m.png".into(),
            modal_images: vec!["/a.png".into(), "/m.png".into(), "".into(), "/b.png".into()],
            ..work("X")
        };
        fold_legacy_images(&mut w);
        assert_eq!(w.images, ["/m.png", "/a.png", "/b.png"]);
        assert!(w.modal_image.is_empty() && w.modal_images.is_empty());

        let mut empty = WorkItem {
            modal_image: "".into(),
            ..work("Hidden")
        };
        fold_legacy_images(&mut empty);
        assert!(empty.images.is_empty());
    }

    #[test]
    fn safe_links() {
        for ok in [
            "",
            "#work",
            "/x",
            "https://wa.me/1",
            "mailto:a@b",
            "tel:+62",
            "HTTPS://X",
        ] {
            assert!(is_safe_link(ok), "{ok}");
        }
        for bad in [
            "javascript:alert(1)",
            " JavaScript:x",
            "data:text/html,x",
            "//evil.com",
        ] {
            assert!(!is_safe_link(bad), "{bad}");
        }
        assert!(!is_safe_image_url("javascript:x"));
        assert!(is_safe_image_url("/uploads/a.png"));
    }

    // Regression: a DB error while checking for existing content must NOT
    // overwrite it (the old init_db did exactly that).
    #[test]
    fn seed_does_not_overwrite_on_db_error() {
        let mut repo = FakeRepo {
            stored: Some(SiteContent::placeholder()),
            fail_reads: true,
            saves: 0,
        };
        let err = seed_if_empty(
            &mut repo,
            SiteContent::placeholder(),
            false,
            &Default::default(),
        );
        assert!(err.is_err());
        assert_eq!(repo.saves, 0, "content was overwritten after a DB error");
    }

    #[test]
    fn seed_skips_when_content_exists_and_forces_when_asked() {
        let mut repo = FakeRepo::default();
        let meta = RevisionMeta::default();
        assert_eq!(
            seed_if_empty(&mut repo, SiteContent::placeholder(), false, &meta).unwrap(),
            SeedOutcome::Seeded(1)
        );
        assert_eq!(
            seed_if_empty(&mut repo, SiteContent::placeholder(), false, &meta).unwrap(),
            SeedOutcome::Skipped
        );
        assert_eq!(
            seed_if_empty(&mut repo, SiteContent::placeholder(), true, &meta).unwrap(),
            SeedOutcome::Seeded(2)
        );
    }

    #[test]
    fn load_or_placeholder_propagates_errors() {
        let mut repo = FakeRepo {
            fail_reads: true,
            ..Default::default()
        };
        assert!(load_or_placeholder(&mut repo).is_err());
        let mut empty = FakeRepo::default();
        assert_eq!(
            load_or_placeholder(&mut empty).unwrap(),
            SiteContent::placeholder()
        );
    }
}
