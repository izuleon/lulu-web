//! `just lint-css`: outside `static/themes/`, CSS must use design tokens
//! (`var(--color-…)`, `var(--font-…)`) instead of raw colours or font
//! names, so a theme can restyle everything. See `context/themes.md`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};

fn css_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "themes") {
                continue;
            }
            css_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "css") {
            out.push(path);
        }
    }
}

/// Strips `/* … */` comments.
fn strip_comments(css: &str) -> String {
    let mut out = String::new();
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    out.push_str(rest);
    out
}

/// Problems on one line of CSS (empty if fine).
fn problems(line: &str) -> Vec<&'static str> {
    let mut found = Vec::new();
    let lower = line.to_ascii_lowercase();
    let value = lower.split_once(':').map_or("", |(_, v)| v);
    if value.contains("rgb(")
        || value.contains("rgba(")
        || value.contains("hsl(")
        || value.contains("hsla(")
    {
        found.push("raw rgb()/hsl() colour");
    }
    let bytes = value.as_bytes();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'#' {
            let hex = bytes[i + 1..]
                .iter()
                .take_while(|c| c.is_ascii_hexdigit())
                .count();
            if matches!(hex, 3 | 4 | 6 | 8) {
                found.push("raw hex colour");
                break;
            }
        }
    }
    let prop = lower.trim_start();
    if (prop.starts_with("font-family") || prop.starts_with("--bs-body-font-family"))
        && !value.contains("var(--font-")
        && !value.contains("inherit")
    {
        found.push("font-family without a --font-* token");
    }
    for named in [" white", " black", ":white", ":black"] {
        if lower.contains(named)
            && (prop.starts_with("color")
                || prop.starts_with("background")
                || prop.starts_with("border"))
        {
            found.push("named colour");
            break;
        }
    }
    found
}

#[test]
fn css_outside_themes_uses_tokens_only() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("static");
    let mut files = Vec::new();
    css_files(&root, &mut files);
    assert!(!files.is_empty());
    let mut report = Vec::new();
    for file in files {
        let css = strip_comments(&fs::read_to_string(&file).unwrap());
        for (n, line) in css.lines().enumerate() {
            for p in problems(line) {
                report.push(format!(
                    "{}:{}: {p}: {}",
                    file.display(),
                    n + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        report.is_empty(),
        "use theme tokens instead:\n{}",
        report.join("\n")
    );
}

#[test]
fn the_linter_catches_things() {
    assert!(!problems("  color: #fff;").is_empty());
    assert!(!problems("  background: rgba(0,0,0,.5);").is_empty());
    assert!(!problems("  font-family: Inter, sans-serif;").is_empty());
    assert!(problems("  color: var(--color-text);").is_empty());
    assert!(problems("  font-family: var(--font-body);").is_empty());
    assert!(problems("  grid-area: a;").is_empty());
}
