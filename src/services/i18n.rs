//! UI strings for templates.
//!
//! All user-facing text lives in content tables or in `locales/<lang>.toml`
//! — never hard-coded in templates. Templates call `{{ t(key="work.client") }}`.
//! Only English exists today; see `context/i18n.md` for adding Indonesian.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use anyhow::Context as _;

/// The only locale for now.
pub const DEFAULT_LOCALE: &str = "en";

/// Flattened `key → text` map for one locale.
#[derive(Debug, Clone, Default)]
pub struct Locale {
    /// Locale code (`en`).
    pub code: String,
    strings: HashMap<String, String>,
}

impl Locale {
    /// Loads `locales_dir/<code>.toml`. Nested tables become dotted keys.
    pub fn load(locales_dir: &Path, code: &str) -> anyhow::Result<Self> {
        let path = locales_dir.join(format!("{code}.toml"));
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("failed to read locale file {}", path.display()))?;
        Self::parse(code, &raw).with_context(|| format!("invalid locale file {}", path.display()))
    }

    /// Parses TOML text.
    pub fn parse(code: &str, raw: &str) -> anyhow::Result<Self> {
        let table: toml::Table = toml::from_str(raw)?;
        let mut strings = HashMap::new();
        flatten("", &toml::Value::Table(table), &mut strings);
        Ok(Locale {
            code: code.into(),
            strings,
        })
    }

    /// The text for `key`, or the key itself if missing (visible in the
    /// page, and caught by `tests/registry.rs`).
    pub fn t<'a>(&'a self, key: &'a str) -> &'a str {
        self.strings.get(key).map(String::as_str).unwrap_or(key)
    }

    /// `true` if the key exists.
    pub fn has(&self, key: &str) -> bool {
        self.strings.contains_key(key)
    }

    /// All strings (exposed to JS on pages that need them).
    pub fn strings(&self) -> &HashMap<String, String> {
        &self.strings
    }
}

fn flatten(prefix: &str, v: &toml::Value, out: &mut HashMap<String, String>) {
    match v {
        toml::Value::Table(t) => {
            for (k, v) in t {
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                flatten(&key, v, out);
            }
        }
        toml::Value::String(s) => {
            out.insert(prefix.to_string(), s.clone());
        }
        other => {
            out.insert(prefix.to_string(), other.to_string());
        }
    }
}

/// Tera function `t(key="...")`.
pub fn tera_function(locale: Locale) -> impl tera::Function {
    move |args: &HashMap<String, tera::Value>| -> tera::Result<tera::Value> {
        let key = args
            .get("key")
            .and_then(|v| v.as_str())
            .ok_or_else(|| tera::Error::msg("t() needs a `key` argument"))?;
        Ok(tera::Value::String(locale.t(key).to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_tables_flatten() {
        let l = Locale::parse(
            "en",
            "[work]\nclient = \"Client\"\n[nav]\ncontact = \"Contact\"",
        )
        .unwrap();
        assert_eq!(l.t("work.client"), "Client");
        assert_eq!(l.t("nav.contact"), "Contact");
        assert_eq!(l.t("missing.key"), "missing.key");
    }

    #[test]
    fn shipped_english_locale_loads() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("locales");
        let l = Locale::load(&dir, "en").unwrap();
        assert!(l.has("work.client"));
    }
}
