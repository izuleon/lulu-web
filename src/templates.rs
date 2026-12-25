//! Server-side templates (Tera).
//!
//! All templates under `templates/` are loaded at startup. In development
//! they are reloaded on every render so edits show up without a restart.
//! Autoescaping is on for `*.html.tera` and `*.xml.tera`.
//!
//! Layout: `layouts/` (base page), `pages/` (one per page), `sections/`
//! (one partial per section type), `partials/`, `macros/`, and optional
//! per-theme overrides in `themes/<theme>/sections/<type>.html.tera`.

use std::path::Path;
use std::sync::RwLock;

use anyhow::Context as _;
use tera::Tera;

use crate::error::AppError;
use crate::services::i18n::{self, Locale};

/// HTML/XML escaping for autoescaped templates.
///
/// Same as Tera's default except `/` is left alone: Tera turns it into
/// `&#x2F;`, which is harmless in HTML attributes but breaks URLs in
/// `sitemap.xml` and makes every page bigger. Escaping `& < > " '` is
/// enough for both text and quoted attributes.
///
/// ```
/// assert_eq!(
///     hoopoe_cms::templates::escape_html(r#"<a href="/x?a=1&b='2'">"#),
///     "&lt;a href=&quot;/x?a=1&amp;b=&#x27;2&#x27;&quot;&gt;"
/// );
/// ```
pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 8);
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(c),
        }
    }
    out
}

/// The template engine, managed by Rocket.
pub struct Templates {
    tera: RwLock<Tera>,
    reload: bool,
}

impl Templates {
    /// Loads `dir/**/*.tera` and registers the `t()` function.
    pub fn load(dir: &Path, locale: Locale, reload: bool) -> anyhow::Result<Self> {
        let glob = format!("{}/**/*.tera", dir.display()).replace('\\', "/");
        let mut tera = Tera::new(&glob)
            .map_err(anyhow::Error::new)
            .with_context(|| format!("failed to load templates from {}", dir.display()))?;
        tera.autoescape_on(vec![".html.tera", ".xml.tera", ".html", ".xml"]);
        tera.set_escape_fn(escape_html);
        tera.register_function("t", i18n::tera_function(locale));
        Ok(Templates {
            tera: RwLock::new(tera),
            reload,
        })
    }

    /// `true` if a template with this name exists
    /// (e.g. `themes/light-gallery/sections/works.html.tera`).
    pub fn has(&self, name: &str) -> bool {
        self.tera
            .read()
            .map(|t| t.get_template_names().any(|n| n == name))
            .unwrap_or(false)
    }

    /// Renders a template. Errors include Tera's full explanation (which
    /// variable / line) in the log, never in the response.
    #[track_caller]
    pub fn render(&self, name: &str, ctx: &tera::Context) -> Result<String, AppError> {
        if self.reload {
            match self.tera.write() {
                Ok(mut t) => {
                    if let Err(e) = t.full_reload() {
                        return Err(AppError::internal(
                            anyhow::Error::new(e).context("failed to reload templates"),
                        ));
                    }
                }
                Err(_) => {
                    return Err(AppError::internal(anyhow::anyhow!(
                        "template lock poisoned"
                    )))
                }
            }
        }
        let tera = self
            .tera
            .read()
            .map_err(|_| AppError::internal(anyhow::anyhow!("template lock poisoned")))?;
        tera.render(name, ctx).map_err(|e| {
            AppError::internal(anyhow::Error::new(e).context(format!("failed to render {name}")))
        })
    }

    /// Template names (tests).
    pub fn names(&self) -> Vec<String> {
        self.tera
            .read()
            .map(|t| t.get_template_names().map(String::from).collect())
            .unwrap_or_default()
    }
}

/// Renders an error with its full source chain (Tera nests the useful part).
pub fn error_chain(e: &dyn std::error::Error) -> String {
    let mut s = e.to_string();
    let mut cur = e.source();
    while let Some(c) = cur {
        s.push_str(": ");
        s.push_str(&c.to_string());
        cur = c.source();
    }
    s
}
