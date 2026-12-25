//! Theme loader.
//!
//! A theme is one folder in `static/themes/<id>/`:
//!
//! * `theme.toml` — manifest (name, description, author, `color_scheme`,
//!   font URLs, preview image);
//! * `tokens.css` — **the only place visual values live** (colours, fonts,
//!   radii, spacing as CSS variables), must define [`REQUIRED_TOKENS`];
//! * `overrides.css` — optional component tweaks;
//! * a preview image shown in the admin theme picker.
//!
//! Broken themes are logged at `error` and skipped. Optional template
//! overrides live in `templates/themes/<id>/sections/<type>.html.tera`.
//! See `context/themes.md`.

use std::fs;
use std::path::Path;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

/// The default theme (current look). Used as the fallback.
pub const DEFAULT_THEME: &str = "dark-studio";

/// Tokens every theme must define in `tokens.css`.
pub const REQUIRED_TOKENS: &[&str] = &[
    "--color-bg",
    "--color-surface",
    "--color-surface-alt",
    "--color-surface-raised",
    "--color-input",
    "--color-media-bg",
    "--color-header-bg",
    "--color-border",
    "--color-border-strong",
    "--color-border-focus",
    "--color-text",
    "--color-text-soft",
    "--color-text-muted",
    "--color-accent",
    "--color-accent-contrast",
    "--color-danger",
    "--color-success",
    "--color-overlay",
    "--color-overlay-border",
    "--color-indicator",
    "--color-indicator-active",
    "--color-banner-bg",
    "--color-banner-text",
    "--color-wireframe-bg",
    "--color-wireframe",
    "--color-wireframe-border",
    "--color-wireframe-text",
    "--font-body",
    "--font-display",
    "--weight-display",
    "--tracking-display",
    "--radius-card",
    "--radius-panel",
    "--radius-modal",
    "--radius-media",
    "--radius-pill",
    "--space-section",
    "--space-hero-top",
    "--transition-fast",
    "--ease-slide",
    "--duration-slide",
];

/// `color_scheme` in `theme.toml`; sets Bootstrap's `data-bs-theme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColorScheme {
    /// `data-bs-theme="dark"`
    Dark,
    /// `data-bs-theme="light"`
    Light,
}

#[derive(Debug, Deserialize)]
struct Manifest {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    author: String,
    color_scheme: ColorScheme,
    #[serde(default)]
    fonts: Vec<String>,
    #[serde(default)]
    preview: Option<String>,
}

/// A loaded, validated theme.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Theme {
    /// Folder name, e.g. `dark-studio`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// One-line description.
    pub description: String,
    /// Author.
    pub author: String,
    /// Bootstrap colour scheme.
    pub color_scheme: ColorScheme,
    /// Font stylesheet URLs (`<link rel="stylesheet">`).
    pub fonts: Vec<String>,
    /// `/static/themes/<id>/tokens.css`
    pub tokens_url: String,
    /// `/static/themes/<id>/overrides.css` if present.
    pub overrides_url: Option<String>,
    /// Preview image URL if present.
    pub preview_url: Option<String>,
}

impl Theme {
    /// Built-in fallback used only if *no* theme folder loads.
    pub fn fallback() -> Self {
        Theme {
            id: DEFAULT_THEME.into(),
            name: "Dark Studio".into(),
            description: String::new(),
            author: String::new(),
            color_scheme: ColorScheme::Dark,
            fonts: vec![],
            tokens_url: format!("/static/themes/{DEFAULT_THEME}/tokens.css"),
            overrides_url: None,
            preview_url: None,
        }
    }
}

/// Why a theme folder was rejected.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ThemeError {
    /// Required file missing.
    #[error("missing {0}")]
    MissingFile(&'static str),
    /// `theme.toml` invalid.
    #[error("invalid theme.toml: {0}")]
    Manifest(String),
    /// Required tokens not defined.
    #[error("tokens.css is missing required tokens: {0}")]
    MissingTokens(String),
    /// I/O.
    #[error("could not read theme: {0}")]
    Io(String),
}

/// Loads and validates one theme folder.
pub fn load_theme(dir: &Path) -> Result<Theme, ThemeError> {
    let id = dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(ThemeError::Io("bad folder name".into()))?
        .to_string();
    let manifest_path = dir.join("theme.toml");
    if !manifest_path.is_file() {
        return Err(ThemeError::MissingFile("theme.toml"));
    }
    let tokens_path = dir.join("tokens.css");
    if !tokens_path.is_file() {
        return Err(ThemeError::MissingFile("tokens.css"));
    }
    let raw = fs::read_to_string(&manifest_path).map_err(|e| ThemeError::Io(e.to_string()))?;
    let m: Manifest = toml::from_str(&raw).map_err(|e| ThemeError::Manifest(e.to_string()))?;
    let tokens = fs::read_to_string(&tokens_path).map_err(|e| ThemeError::Io(e.to_string()))?;
    let missing: Vec<&str> = REQUIRED_TOKENS
        .iter()
        .copied()
        .filter(|t| !tokens.contains(&format!("{t}:")))
        .collect();
    if !missing.is_empty() {
        return Err(ThemeError::MissingTokens(missing.join(", ")));
    }
    let preview_url = m
        .preview
        .filter(|p| !p.contains("..") && dir.join(p).is_file())
        .map(|p| format!("/static/themes/{id}/{p}"));
    Ok(Theme {
        tokens_url: format!("/static/themes/{id}/tokens.css"),
        overrides_url: dir
            .join("overrides.css")
            .is_file()
            .then(|| format!("/static/themes/{id}/overrides.css")),
        preview_url,
        name: m.name,
        description: m.description,
        author: m.author,
        color_scheme: m.color_scheme,
        fonts: m.fonts,
        id,
    })
}

/// Scans `themes_dir/*/`. Returns valid themes sorted by id (default
/// first) and logs an `error` for each broken one.
pub fn scan(themes_dir: &Path) -> Vec<Theme> {
    let mut out = Vec::new();
    let entries = match fs::read_dir(themes_dir) {
        Ok(e) => e,
        Err(e) => {
            tracing::error!("cannot read themes directory {}: {e}", themes_dir.display());
            return out;
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        match load_theme(&path) {
            Ok(t) => out.push(t),
            Err(e) => tracing::error!("skipping broken theme {}: {e}", path.display()),
        }
    }
    out.sort_by(|a, b| (a.id != DEFAULT_THEME, &a.id).cmp(&(b.id != DEFAULT_THEME, &b.id)));
    out
}

/// Loaded themes plus the active one (cached; persisted in
/// `site_settings.active_theme`).
pub struct ThemeState {
    themes: Vec<Theme>,
    active: RwLock<String>,
}

impl ThemeState {
    /// Scans themes; the active theme starts as the default.
    pub fn load(themes_dir: &Path) -> Self {
        let themes = scan(themes_dir);
        if themes.is_empty() {
            tracing::error!("no valid themes found in {}", themes_dir.display());
        }
        ThemeState {
            themes,
            active: RwLock::new(DEFAULT_THEME.into()),
        }
    }

    /// All valid themes.
    pub fn all(&self) -> &[Theme] {
        &self.themes
    }

    /// A theme by id.
    pub fn get(&self, id: &str) -> Option<&Theme> {
        self.themes.iter().find(|t| t.id == id)
    }

    /// Sets the cached active theme. Unknown ids fall back to the default
    /// (and log an error).
    pub fn set_active(&self, id: &str) {
        let id = if self.get(id).is_some() {
            id
        } else {
            tracing::error!("stored theme `{id}` is missing; falling back to {DEFAULT_THEME}");
            DEFAULT_THEME
        };
        if let Ok(mut a) = self.active.write() {
            *a = id.to_string();
        }
    }

    /// The active theme, falling back to the default, then to any theme.
    pub fn active(&self) -> Theme {
        let id = self.active.read().map(|a| a.clone()).unwrap_or_default();
        self.resolve(Some(&id))
    }

    /// `id` if it exists, else the default theme, else the first theme.
    pub fn resolve(&self, id: Option<&str>) -> Theme {
        id.and_then(|i| self.get(i))
            .or_else(|| self.get(DEFAULT_THEME))
            .or_else(|| self.themes.first())
            .cloned()
            .unwrap_or_else(Theme::fallback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_theme(root: &Path, id: &str, tokens: &str, manifest: &str) {
        let d = root.join(id);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("theme.toml"), manifest).unwrap();
        if !tokens.is_empty() {
            fs::write(d.join("tokens.css"), tokens).unwrap();
        }
    }

    fn all_tokens() -> String {
        REQUIRED_TOKENS
            .iter()
            .map(|t| format!("{t}: x;\n"))
            .collect()
    }

    const MANIFEST: &str = "name = \"T\"\ncolor_scheme = \"light\"\n";

    #[test]
    fn valid_theme_loads() {
        let tmp = tempfile::tempdir().unwrap();
        write_theme(tmp.path(), "t1", &all_tokens(), MANIFEST);
        let t = load_theme(&tmp.path().join("t1")).unwrap();
        assert_eq!(t.color_scheme, ColorScheme::Light);
        assert_eq!(t.tokens_url, "/static/themes/t1/tokens.css");
        assert!(t.overrides_url.is_none());
    }

    #[test]
    fn missing_tokens_file_is_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        write_theme(tmp.path(), "t1", "", MANIFEST);
        assert_eq!(
            load_theme(&tmp.path().join("t1")),
            Err(ThemeError::MissingFile("tokens.css"))
        );
    }

    #[test]
    fn missing_required_tokens_are_named() {
        let tmp = tempfile::tempdir().unwrap();
        write_theme(tmp.path(), "t1", "--color-bg: #000;", MANIFEST);
        match load_theme(&tmp.path().join("t1")) {
            Err(ThemeError::MissingTokens(list)) => assert!(list.contains("--color-accent")),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn bad_manifest_is_rejected_and_scan_skips_it() {
        let tmp = tempfile::tempdir().unwrap();
        write_theme(tmp.path(), "bad", &all_tokens(), "name = 1");
        write_theme(tmp.path(), "good", &all_tokens(), MANIFEST);
        let themes = scan(tmp.path());
        assert_eq!(themes.len(), 1);
        assert_eq!(themes[0].id, "good");
    }

    #[test]
    fn state_falls_back_to_default() {
        let tmp = tempfile::tempdir().unwrap();
        write_theme(tmp.path(), DEFAULT_THEME, &all_tokens(), MANIFEST);
        write_theme(tmp.path(), "other", &all_tokens(), MANIFEST);
        let st = ThemeState::load(tmp.path());
        assert_eq!(st.all()[0].id, DEFAULT_THEME);
        st.set_active("other");
        assert_eq!(st.active().id, "other");
        st.set_active("deleted-theme");
        assert_eq!(st.active().id, DEFAULT_THEME);
    }

    #[test]
    fn shipped_themes_are_valid() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("static/themes");
        for id in [DEFAULT_THEME, "light-gallery"] {
            let t = load_theme(&dir.join(id)).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert!(t.preview_url.is_some(), "{id} has no preview image");
        }
    }
}
