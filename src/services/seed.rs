//! Seeding and JSON export (`hoopoe-cms seed`, `export-json`,
//! `export-sqlite`).

use std::fs;
use std::path::Path;

use anyhow::Context as _;

use crate::db::repo::{ContentRepo, RevisionMeta};
use crate::models::SiteContent;
use crate::services::content::{self, SeedOutcome};

/// Default seed file (committed; real content, no secrets).
pub const DEFAULT_SEED_FILE: &str = "seed/site_content.json";

/// Reads a seed / export file (today's JSON shape; legacy `modal_image(s)`
/// fields are accepted).
pub fn read_seed_file(path: &Path) -> anyhow::Result<SiteContent> {
    let raw =
        fs::read_to_string(path).with_context(|| format!("failed to read {}", path.display()))?;
    serde_json::from_str(&raw).with_context(|| format!("failed to parse {}", path.display()))
}

/// Seeds content from a file through `ContentRepo::save_site` (one
/// transaction). Skips if content exists unless `force`.
pub fn seed_from_file<R: ContentRepo + ?Sized>(
    repo: &mut R,
    path: &Path,
    force: bool,
    keep: i64,
) -> anyhow::Result<SeedOutcome> {
    let c = read_seed_file(path)?;
    let meta = RevisionMeta {
        saved_by: "cli:seed".into(),
        note: format!("Seeded from {}", path.display()),
        keep,
    };
    content::seed_if_empty(repo, c, force, &meta)
        .map_err(|e| anyhow::anyhow!("failed to seed DB: {e}"))
}

/// Current DB content as pretty JSON (same shape as the seed file).
pub fn export_json<R: ContentRepo + ?Sized>(repo: &mut R) -> anyhow::Result<String> {
    let c = repo
        .load_site()
        .context("failed to load content")?
        .context("the database has no content yet (run `hoopoe-cms seed`)")?;
    let mut s = serde_json::to_string_pretty(&c)?;
    s.push('\n');
    Ok(s)
}

/// Reads `site_content.content_json` from the old SQLite database.
#[cfg(feature = "legacy-sqlite")]
pub fn export_sqlite(db_path: &Path) -> anyhow::Result<String> {
    use rusqlite::{Connection, OpenFlags};
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .with_context(|| format!("failed to open {}", db_path.display()))?;
    let json: String = conn
        .query_row(
            "SELECT content_json FROM site_content WHERE id = 1",
            [],
            |r| r.get(0),
        )
        .with_context(|| format!("failed to read site_content from {}", db_path.display()))?;
    // Re-serialise through the model so the output is validated and pretty.
    let mut value: serde_json::Value =
        serde_json::from_str(&json).context("stored content is not valid JSON")?;
    repair_value(&mut value);
    let _check: SiteContent =
        serde_json::from_value(value.clone()).context("stored content does not match the model")?;
    let mut s = serde_json::to_string_pretty(&value)?;
    s.push('\n');
    Ok(s)
}

/// The Windows-1252 byte for a character, if it has one (used to undo
/// "UTF-8 read as Windows-1252" damage).
fn cp1252_byte(c: char) -> Option<u8> {
    const HIGH: [(char, u8); 27] = [
        ('€', 0x80),
        ('‚', 0x82),
        ('ƒ', 0x83),
        ('„', 0x84),
        ('…', 0x85),
        ('†', 0x86),
        ('‡', 0x87),
        ('ˆ', 0x88),
        ('‰', 0x89),
        ('Š', 0x8A),
        ('‹', 0x8B),
        ('Œ', 0x8C),
        ('Ž', 0x8E),
        ('‘', 0x91),
        ('’', 0x92),
        ('“', 0x93),
        ('”', 0x94),
        ('•', 0x95),
        ('–', 0x96),
        ('—', 0x97),
        ('˜', 0x98),
        ('™', 0x99),
        ('š', 0x9A),
        ('›', 0x9B),
        ('œ', 0x9C),
        ('ž', 0x9E),
        ('Ÿ', 0x9F),
    ];
    let code = u32::from(c);
    // 0x81/0x8D/0x8F/0x90/0x9D are undefined in cp1252 but often survive
    // as the matching C1 control character.
    if (0xA0..=0xFF).contains(&code) || matches!(code, 0x81 | 0x8D | 0x8F | 0x90 | 0x9D) {
        return u8::try_from(code).ok();
    }
    HIGH.iter().find(|(h, _)| *h == c).map(|(_, b)| *b)
}

/// Repairs text that was UTF-8 but got decoded as Windows-1252 somewhere
/// along the way (the legacy content had `â€”` for `—` and `Â©` for `©`).
/// Only exact, valid multi-byte sequences are rewritten, so correct text
/// (including real accented letters) is left alone.
///
/// ```
/// use hoopoe_cms::services::seed::repair_mojibake;
/// assert_eq!(repair_mojibake("Â© 2026 â€” ok"), "© 2026 — ok");
/// assert_eq!(repair_mojibake("café — fine"), "café — fine");
/// ```
pub fn repair_mojibake(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let len = match cp1252_byte(c) {
            Some(0xC2..=0xDF) => 2,
            Some(0xE0..=0xEF) => 3,
            Some(0xF0..=0xF4) => 4,
            _ => 0,
        };
        let fixed = chars
            .get(i..i + len)
            .filter(|_| len > 0)
            .and_then(|run| {
                run.iter()
                    .map(|c| cp1252_byte(*c))
                    .collect::<Option<Vec<u8>>>()
            })
            .filter(|bytes| bytes.iter().skip(1).all(|b| (0x80..=0xBF).contains(b)))
            .and_then(|bytes| String::from_utf8(bytes).ok());
        match fixed {
            Some(s) => {
                out.push_str(&s);
                i += len;
            }
            None => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// Applies [`repair_mojibake`] to every string in a JSON document.
pub fn repair_value(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::String(s) => *s = repair_mojibake(s),
        serde_json::Value::Array(items) => items.iter_mut().for_each(repair_value),
        serde_json::Value::Object(map) => map.values_mut().for_each(repair_value),
        _ => {}
    }
}

#[cfg(test)]
mod mojibake_tests {
    use super::*;

    #[test]
    fn repairs_known_legacy_damage() {
        assert_eq!(repair_mojibake("changesâ€”each"), "changes—each");
        assert_eq!(repair_mojibake("â€œquotedâ€\u{9d}"), "“quoted”");
        assert_eq!(repair_mojibake("plain ascii"), "plain ascii");
        assert_eq!(repair_mojibake("Ã©"), "é");
        assert_eq!(repair_mojibake("é — ©"), "é — ©");
    }

    #[test]
    fn shipped_seed_has_no_mojibake() {
        let seed = include_str!("../../seed/site_content.json");
        assert_eq!(repair_mojibake(seed), seed);
    }
}
