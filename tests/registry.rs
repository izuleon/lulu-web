//! The section registry is spread over several files (Rust, JS, templates,
//! CSS, docs, DB). These tests fail with a precise message when a piece of
//! a section type is missing, so adding a type cannot be half-done.
//! See `context/how-to-add-a-section-type.md`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;

use hoopoe_cms::services::i18n::Locale;
use hoopoe_cms::services::sections::SECTION_TYPES;
use hoopoe_cms::services::themes;
use hoopoe_cms::templates::Templates;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("cannot read {rel}: {e}"))
}

#[test]
fn every_section_type_is_complete() {
    let registry_js = read("static/sections/registry.js");
    let migrations: String = fs::read_dir(root().join("migrations"))
        .unwrap()
        .filter_map(Result::ok)
        .filter_map(|d| fs::read_to_string(d.path().join("up.sql")).ok())
        .collect();
    let styleguide = read("seed/styleguide.json");

    for t in SECTION_TYPES {
        let k = t.key;
        for rel in [
            format!("templates/sections/{k}.html.tera"),
            format!("static/sections/{k}/editor.js"),
            format!("static/sections/{k}/wireframe.js"),
            format!("static/sections/{k}/style.css"),
            format!("static/sections/{k}/README.md"),
        ] {
            assert!(
                root().join(&rel).is_file(),
                "section type `{k}` is missing {rel}"
            );
        }
        assert!(
            registry_js.contains(&format!("  {k}: {{")),
            "section type `{k}` is missing from static/sections/registry.js"
        );
        assert!(
            migrations.contains(&format!("'{k}'")),
            "section type `{k}` is not allowed by the sections.section_type CHECK (add a migration)"
        );
        assert!(
            styleguide.contains(&format!("\"section_type\": \"{k}\"")),
            "seed/styleguide.json has no `{k}` section, so the styleguide cannot show it"
        );
        let editor = read(&format!("static/sections/{k}/editor.js"));
        for export in ["export function defaults", "export function renderEditor"] {
            assert!(
                editor.contains(export),
                "static/sections/{k}/editor.js lacks `{export}`"
            );
        }
    }
}

#[test]
fn registry_js_has_no_unknown_types() {
    let registry_js = read("static/sections/registry.js");
    for line in registry_js.lines() {
        let trimmed = line.trim_end();
        if let Some(key) = trimmed
            .strip_prefix("  ")
            .and_then(|l| l.strip_suffix(": {"))
        {
            if key.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                assert!(
                    SECTION_TYPES.iter().any(|t| t.key == key),
                    "registry.js has `{key}` but src/services/sections.rs does not"
                );
            }
        }
    }
}

#[test]
fn all_templates_parse() {
    let locale = Locale::load(&root().join("locales"), "en").unwrap();
    let tpl = Templates::load(&root().join("templates"), locale, false)
        .unwrap_or_else(|e| panic!("templates failed to load: {e:#}"));
    for page in [
        "pages/home.html.tera",
        "pages/work-detail.html.tera",
        "pages/error.html.tera",
        "pages/admin.html.tera",
        "pages/styleguide.html.tera",
        "sitemap.xml.tera",
    ] {
        assert!(tpl.has(page), "missing template {page}");
    }
}

#[test]
fn every_translation_key_used_in_templates_exists() {
    let locale = Locale::load(&root().join("locales"), "en").unwrap();
    let mut missing = Vec::new();
    let mut stack = vec![root().join("templates")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap().filter_map(Result::ok) {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let text = fs::read_to_string(&path).unwrap_or_default();
            let parts = text
                .split("t(key=\"")
                .skip(1)
                .map(|p| (p, '"'))
                .chain(text.split("t(key='").skip(1).map(|p| (p, '\'')));
            for (part, quote) in parts {
                let key = part.split(quote).next().unwrap_or_default();
                if !locale.has(key) {
                    missing.push(format!("{key} (in {})", path.display()));
                }
            }
        }
    }
    assert!(
        missing.is_empty(),
        "keys missing from locales/en.toml:\n{}",
        missing.join("\n")
    );
}

#[test]
fn shipped_themes_are_valid_and_complete() {
    let dir = root().join("static/themes");
    let found = themes::scan(&dir);
    let ids: Vec<&str> = found.iter().map(|t| t.id.as_str()).collect();
    assert!(ids.contains(&"dark-studio"), "{ids:?}");
    assert!(ids.contains(&"light-gallery"), "{ids:?}");
    // scan() skips invalid themes; every folder must have loaded.
    let folders = fs::read_dir(&dir)
        .unwrap()
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .count();
    assert_eq!(
        folders,
        found.len(),
        "a theme folder failed validation (see `themes::load_theme`)"
    );
}
