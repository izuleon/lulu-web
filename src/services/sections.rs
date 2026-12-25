//! Rust side of the **section registry**.
//!
//! The JS side is `static/sections/registry.js`. Adding a section type means:
//! one folder in `static/sections/<type>/`, one line in `registry.js`, one
//! entry here, a template partial in `templates/sections/<type>.html.tera`
//! and a DB `CHECK` update in a new migration. `tests/registry.rs` fails if
//! a piece is missing. See `context/how-to-add-a-section-type.md`.

/// A section type known to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SectionType {
    /// Stored in `sections.section_type`.
    pub key: &'static str,
    /// Name in the admin "Add section" modal.
    pub label: &'static str,
}

/// Every valid `section_type`, in "Add section" order.
pub const SECTION_TYPES: &[SectionType] = &[
    SectionType {
        key: "about",
        label: "Story & Highlights",
    },
    SectionType {
        key: "works",
        label: "Filterable Showcase",
    },
    SectionType {
        key: "services",
        label: "Card Grid",
    },
    SectionType {
        key: "text",
        label: "Text Block",
    },
];

/// `true` if `key` is a registered section type.
pub fn is_valid(key: &str) -> bool {
    SECTION_TYPES.iter().any(|t| t.key == key)
}
