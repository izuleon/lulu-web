//! Server-rendered pages: one handler per page, each loads content through
//! the service layer and renders its template in `templates/pages/`.

use std::collections::HashMap;

use rocket::http::{ContentType, Header};
use rocket::response::content::RawHtml;
use rocket::response::Redirect;
use rocket::{get, routes, Route, State};
use serde::Serialize;
use serde_json::json;

use crate::auth::AdminSession;
use crate::config::AppConfig;
use crate::db::Db;
use crate::error::AppError;
use crate::models::{DynamicSection, SiteContent, WorkItem};
use crate::services::content;
use crate::services::i18n::DEFAULT_LOCALE;
use crate::services::images::{ImageIndex, ImageView};
use crate::services::revisions;
use crate::services::sections::SECTION_TYPES;
use crate::services::themes::{Theme, ThemeState};
use crate::templates::Templates;

/// Routes in this module.
pub fn routes() -> Vec<Route> {
    routes![
        home,
        work_detail,
        admin_page,
        styleguide,
        styleguide_login,
        history_preview,
        favicon,
        sitemap,
        robots
    ]
}

/// A rendered HTML page or a redirect.
#[derive(Debug, rocket::Responder)]
pub enum Page {
    /// 200 HTML.
    Html(RawHtml<String>),
    /// Redirect (e.g. to the login page).
    Redirect(Box<Redirect>),
}

/// One navbar link.
#[derive(Debug, Serialize)]
struct NavItem {
    href: String,
    label: String,
}

fn nav(content: &SiteContent, prefix: &str) -> Vec<NavItem> {
    content
        .sections
        .iter()
        .map(|s| NavItem {
            href: format!("{prefix}#{}", s.id),
            label: if s.nav_label.is_empty() {
                s.title.clone()
            } else {
                s.nav_label.clone()
            },
        })
        .collect()
}

fn absolute(site_url: &str, path: &str) -> String {
    if path.is_empty() || path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else {
        format!("{site_url}{path}")
    }
}

/// Escapes JSON for embedding inside `<script type="application/json">`.
fn script_json<T: Serialize>(v: &T) -> Result<String, AppError> {
    Ok(serde_json::to_string(v)?
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026"))
}

/// Data the works modal / carousel JS needs for one item.
#[derive(Debug, Serialize)]
struct WorkJs<'a> {
    slug: &'a str,
    tag: &'a str,
    title: &'a str,
    client: &'a str,
    year: &'a str,
    details: &'a str,
    approach: &'a str,
    deliverables: &'a str,
    images: Vec<ImageView>,
}

/// Detail images of a work: `images`, else the cover, else nothing.
pub fn detail_images(w: &WorkItem) -> Vec<&str> {
    if !w.images.is_empty() {
        w.images.iter().map(String::as_str).collect()
    } else if !w.cover_image.is_empty() {
        vec![w.cover_image.as_str()]
    } else {
        vec![]
    }
}

/// Everything the base layout needs.
struct Base<'a> {
    theme: Theme,
    content: &'a SiteContent,
    cfg: &'a AppConfig,
    nav_prefix: &'a str,
    page: &'a str,
    title: String,
    description: String,
    og_image: String,
    canonical: String,
    noindex: bool,
}

impl Base<'_> {
    fn context(&self) -> tera::Context {
        let mut ctx = tera::Context::new();
        let used_types: Vec<&str> = SECTION_TYPES
            .iter()
            .map(|t| t.key)
            .filter(|k| self.content.sections.iter().any(|s| s.section_type == *k))
            .collect();
        ctx.insert("locale", DEFAULT_LOCALE);
        ctx.insert("theme", &self.theme);
        ctx.insert("page", self.page);
        ctx.insert("brand", &self.content.brand);
        ctx.insert("footer", &self.content.footer);
        ctx.insert("nav", &nav(self.content, self.nav_prefix));
        ctx.insert("nav_prefix", self.nav_prefix);
        ctx.insert("section_types", &used_types);
        ctx.insert(
            "meta",
            &json!({
                "title": self.title,
                "description": self.description,
                "og_image": absolute(&self.cfg.site_url, &self.og_image),
                "canonical": absolute(&self.cfg.site_url, &self.canonical),
                "site_name": self.content.brand.name,
                "noindex": self.noindex,
            }),
        );
        ctx
    }
}

/// Renders every section partial (theme override first) to HTML strings.
fn render_sections(
    tpl: &Templates,
    theme: &Theme,
    content: &SiteContent,
    images: &HashMap<String, ImageView>,
) -> Result<Vec<String>, AppError> {
    content
        .sections
        .iter()
        .enumerate()
        .map(|(idx, sec)| render_section(tpl, theme, sec, idx, images))
        .collect()
}

fn render_section(
    tpl: &Templates,
    theme: &Theme,
    sec: &DynamicSection,
    idx: usize,
    images: &HashMap<String, ImageView>,
) -> Result<String, AppError> {
    let override_name = format!(
        "themes/{}/sections/{}.html.tera",
        theme.id, sec.section_type
    );
    let name = if tpl.has(&override_name) {
        override_name
    } else {
        format!("sections/{}.html.tera", sec.section_type)
    };
    let works_js: Vec<WorkJs<'_>> = sec
        .works
        .iter()
        .map(|w| WorkJs {
            slug: &w.slug,
            tag: &w.tag,
            title: &w.title,
            client: &w.client,
            year: &w.year,
            details: if w.details.is_empty() {
                &w.summary
            } else {
                &w.details
            },
            approach: &w.approach,
            deliverables: &w.deliverables,
            images: detail_images(w)
                .into_iter()
                .map(|u| images.get(u).cloned().unwrap_or_default())
                .collect(),
        })
        .collect();
    let mut ctx = tera::Context::new();
    ctx.insert("sec", sec);
    ctx.insert("sec_idx", &idx);
    ctx.insert("images", images);
    ctx.insert("works_json", &script_json(&works_js)?);
    ctx.insert("theme", theme);
    tpl.render(&name, &ctx)
}

/// Shared by `/`, the history preview and the theme preview.
fn render_home(
    tpl: &Templates,
    cfg: &AppConfig,
    theme: Theme,
    content: &SiteContent,
    index: &ImageIndex,
    banner: Option<String>,
) -> Result<String, AppError> {
    let images = index.views_for(content);
    let sections_html = render_sections(tpl, &theme, content, &images)?;
    let hero_img = images.get(&content.hero.image).cloned().unwrap_or_default();
    let base = Base {
        theme,
        content,
        cfg,
        nav_prefix: "",
        page: "home",
        title: format!("{} — {}", content.brand.name, content.hero.tagline),
        description: content.hero.description.clone(),
        og_image: hero_img.og.clone(),
        canonical: "/".into(),
        noindex: banner.is_some(),
    };
    let mut ctx = base.context();
    ctx.insert("hero", &content.hero);
    ctx.insert("hero_image", &hero_img);
    ctx.insert("contact", &content.contact);
    ctx.insert("sections_html", &sections_html);
    ctx.insert("preview_banner", &banner);
    tpl.render("pages/home.html.tera", &ctx)
}

/// `GET /` (and `/?preview_theme=<id>` for admins).
#[get("/?<preview_theme>")]
pub async fn home(
    preview_theme: Option<String>,
    admin: Option<AdminSession>,
    tpl: &State<Templates>,
    themes: &State<ThemeState>,
    cfg: &State<AppConfig>,
    db: Db,
) -> Result<Page, AppError> {
    let (content, index) = db
        .run(|c| -> Result<_, AppError> {
            Ok((content::load_or_placeholder(c)?, ImageIndex::load(c)?))
        })
        .await?;
    let (theme, banner) = match preview_theme {
        Some(id) if admin.is_some() => match themes.get(&id) {
            Some(t) => (
                t.clone(),
                Some(format!("Previewing theme “{}” — not applied.", t.name)),
            ),
            None => return Err(AppError::NotFound("theme")),
        },
        Some(_) => return Ok(Page::Redirect(Box::new(Redirect::to("/admin")))),
        None => (themes.active(), None),
    };
    let html = render_home(tpl, cfg, theme, &content, &index, banner)?;
    Ok(Page::Html(RawHtml(html)))
}

/// `GET /work/<slug>` — shareable detail page per portfolio item.
#[get("/work/<slug>")]
pub async fn work_detail(
    slug: &str,
    tpl: &State<Templates>,
    themes: &State<ThemeState>,
    cfg: &State<AppConfig>,
    db: Db,
) -> Result<RawHtml<String>, AppError> {
    let (content, index) = db
        .run(|c| -> Result<_, AppError> {
            Ok((content::load_or_placeholder(c)?, ImageIndex::load(c)?))
        })
        .await?;
    let (si, wi) = content
        .find_work(slug)
        .ok_or(AppError::NotFound("project"))?;
    let sec = &content.sections[si];
    let work = &sec.works[wi];
    let images = index.views_for(&content);
    let detail: Vec<ImageView> = detail_images(work)
        .into_iter()
        .map(|u| images.get(u).cloned().unwrap_or_default())
        .collect();
    let link = |w: &WorkItem| json!({ "slug": w.slug, "title": w.title });
    let prev = wi.checked_sub(1).map(|i| link(&sec.works[i]));
    let next = sec.works.get(wi + 1).map(link);
    let og = images
        .get(&work.cover_image)
        .filter(|_| !work.cover_image.is_empty())
        .or_else(|| detail.first())
        .map(|v| v.og.clone())
        .unwrap_or_default();

    let base = Base {
        theme: themes.active(),
        content: &content,
        cfg,
        nav_prefix: "/",
        page: "work-detail",
        title: format!("{} — {}", work.title, content.brand.name),
        description: if work.summary.is_empty() {
            work.details.clone()
        } else {
            work.summary.clone()
        },
        og_image: og,
        canonical: format!("/work/{}", work.slug),
        noindex: false,
    };
    let mut ctx = base.context();
    ctx.insert("work", work);
    ctx.insert(
        "section",
        &json!({ "id": sec.id, "title": sec.title, "label": sec.label }),
    );
    ctx.insert("detail_images", &detail);
    ctx.insert("prev", &prev);
    ctx.insert("next", &next);
    ctx.insert("contact", &content.contact);
    Ok(RawHtml(tpl.render("pages/work-detail.html.tera", &ctx)?))
}

/// `GET /admin` — the admin shell (client-side ES modules).
#[get("/admin")]
pub async fn admin_page(
    tpl: &State<Templates>,
    themes: &State<ThemeState>,
    db: Db,
) -> Result<RawHtml<String>, AppError> {
    let brand = db
        .run(content::load_or_placeholder)
        .await
        .map(|c| c.brand)
        .unwrap_or_default();
    let site_name = if brand.name.trim().is_empty() {
        "Portfolio Studio".to_string()
    } else {
        brand.name.clone()
    };
    let mut ctx = tera::Context::new();
    ctx.insert("theme", &themes.active());
    ctx.insert("locale", DEFAULT_LOCALE);
    ctx.insert("site_name", &site_name);
    ctx.insert("brand", &brand);
    let types: Vec<_> = SECTION_TYPES.iter().map(|t| t.key).collect();
    ctx.insert("section_types", &types);
    Ok(RawHtml(tpl.render("pages/admin.html.tera", &ctx)?))
}

/// Sample content for the styleguide (a fixture, not live content).
pub fn styleguide_fixture() -> Result<SiteContent, AppError> {
    let mut c: SiteContent = serde_json::from_str(include_str!("../../seed/styleguide.json"))?;
    content::normalize(&mut c);
    Ok(c)
}

/// `GET /admin/styleguide?theme=<id>` — every component with sample data.
#[get("/admin/styleguide?<theme>")]
pub async fn styleguide(
    _admin: AdminSession,
    theme: Option<String>,
    tpl: &State<Templates>,
    themes: &State<ThemeState>,
    cfg: &State<AppConfig>,
    db: Db,
) -> Result<RawHtml<String>, AppError> {
    let fixture = styleguide_fixture()?;
    let index = db.run(ImageIndex::load).await?;
    let active = themes.resolve(theme.as_deref().or(Some(&themes.active().id)));
    let images = index.views_for(&fixture);
    let sections_html = render_sections(tpl, &active, &fixture, &images)?;
    let base = Base {
        theme: active.clone(),
        content: &fixture,
        cfg,
        nav_prefix: "",
        page: "styleguide",
        title: "Styleguide".into(),
        description: String::new(),
        og_image: String::new(),
        canonical: "/admin/styleguide".into(),
        noindex: true,
    };
    let mut ctx = base.context();
    let all_types: Vec<_> = SECTION_TYPES
        .iter()
        .map(|t| json!({"key": t.key, "label": t.label}))
        .collect();
    ctx.insert("all_section_types", &all_types);
    ctx.insert("themes", themes.all());
    ctx.insert("hero", &fixture.hero);
    ctx.insert(
        "hero_image",
        &images.get(&fixture.hero.image).cloned().unwrap_or_default(),
    );
    ctx.insert("contact", &fixture.contact);
    ctx.insert("sections_html", &sections_html);
    ctx.insert(
        "sample_work",
        &fixture.sections.iter().flat_map(|s| s.works.iter()).next(),
    );
    Ok(RawHtml(tpl.render("pages/styleguide.html.tera", &ctx)?))
}

/// Unauthenticated `/admin/styleguide` → login page. (Rank 2 so the guarded
/// route is tried first.)
#[get("/admin/styleguide", rank = 2)]
pub fn styleguide_login() -> Redirect {
    Redirect::to("/admin")
}

/// `GET /admin/history/<id>/preview` — a revision rendered with the public
/// templates.
#[get("/admin/history/<id>/preview")]
pub async fn history_preview(
    _admin: AdminSession,
    id: i32,
    tpl: &State<Templates>,
    themes: &State<ThemeState>,
    cfg: &State<AppConfig>,
    db: Db,
) -> Result<RawHtml<String>, AppError> {
    let (snap, index) = db
        .run(move |c| -> Result<_, AppError> {
            Ok((revisions::snapshot(c, id)?, ImageIndex::load(c)?))
        })
        .await?;
    let banner = format!("Preview of revision #{id} — this is not the live site.");
    let html = render_home(tpl, cfg, themes.active(), &snap, &index, Some(banner))?;
    Ok(RawHtml(html))
}

/// Safe SVG response with strict CSP so inline SVGs cannot execute scripts.
#[derive(rocket::Responder)]
#[response(status = 200)]
pub struct SvgResponse {
    body: String,
    content_type: ContentType,
    csp: Header<'static>,
    nosniff: Header<'static>,
    cache: Header<'static>,
}

/// `GET /favicon.svg` — custom SVG from the DB, or the default static icon.
#[get("/favicon.svg")]
pub async fn favicon(cfg: &State<AppConfig>, db: Db) -> Result<SvgResponse, AppError> {
    let custom = db
        .run(crate::db::repo::settings::favicon_svg)
        .await?
        .unwrap_or_default();
    let trimmed = custom.trim();
    let body = if !trimmed.is_empty() && content::validate_favicon_svg(trimmed).is_ok() {
        trimmed.to_string()
    } else {
        let path = cfg.static_dir.join("shared/img/favicon.svg");
        rocket::tokio::fs::read_to_string(path)
            .await
            .unwrap_or_else(|_| include_str!("../../static/shared/img/favicon.svg").to_owned())
    };
    Ok(SvgResponse {
        body,
        content_type: ContentType::SVG,
        csp: Header::new(
            "Content-Security-Policy",
            "sandbox; default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'",
        ),
        nosniff: Header::new("X-Content-Type-Options", "nosniff"),
        cache: Header::new("Cache-Control", "no-cache"),
    })
}

/// `GET /sitemap.xml` — home + every `/work/<slug>`.
#[get("/sitemap.xml")]
pub async fn sitemap(
    tpl: &State<Templates>,
    cfg: &State<AppConfig>,
    db: Db,
) -> Result<(ContentType, String), AppError> {
    let content = db.run(content::load_or_placeholder).await?;
    let mut urls = vec![format!("{}/", cfg.site_url)];
    for sec in &content.sections {
        for w in &sec.works {
            urls.push(format!("{}/work/{}", cfg.site_url, w.slug));
        }
    }
    let mut ctx = tera::Context::new();
    ctx.insert("urls", &urls);
    Ok((ContentType::XML, tpl.render("sitemap.xml.tera", &ctx)?))
}

/// `GET /robots.txt`
#[get("/robots.txt")]
pub fn robots(cfg: &State<AppConfig>) -> (ContentType, String) {
    (
        ContentType::Plain,
        format!(
            "User-agent: *\nAllow: /\nDisallow: /admin\nDisallow: /api/\n\nSitemap: {}/sitemap.xml\n",
            cfg.site_url
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_json_cannot_close_the_script_tag() {
        let s = script_json(&json!({"t": "</script><script>alert(1)</script>"})).unwrap();
        assert!(!s.contains("</script>"));
        assert!(!s.contains('<'));
    }

    #[test]
    fn detail_images_fallbacks() {
        let mut w = WorkItem {
            cover_image: "/c.png".into(),
            ..Default::default()
        };
        assert_eq!(detail_images(&w), ["/c.png"]);
        w.images = vec!["/a.png".into(), "/b.png".into()];
        assert_eq!(detail_images(&w), ["/a.png", "/b.png"]);
        w.images.clear();
        w.cover_image.clear();
        assert!(detail_images(&w).is_empty());
    }

    #[test]
    fn styleguide_fixture_is_valid_and_covers_every_type() {
        let c = styleguide_fixture().unwrap();
        content::validate(&c).unwrap();
        for t in SECTION_TYPES {
            assert!(
                c.sections.iter().any(|s| s.section_type == t.key),
                "fixture lacks {}",
                t.key
            );
        }
    }
}
