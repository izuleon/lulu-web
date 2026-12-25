Last verified: 2026-12-25

# How to add a section type

A section type (such as `about`, `works`, `services` or `text`) is spread over
Rust, JS, templates, CSS, the DB and docs. `tests/registry.rs` checks that
every piece exists and fails with a precise message ("section type `quote` is
missing static/sections/quote/editor.js"). Follow the list in order and run
`cargo test --test registry` as you go.

The example adds `quote`. **Start by copying `text`**, the simplest type,
which has no behaviour and only shared fields.

## Checklist

What `tests/registry.rs` enforces is marked ✔.

### 1. Rust registry ✔

Add an entry to `SECTION_TYPES` in `src/services/sections.rs`. The order of
the entries is the order in the "Add section" modal.

```rust
SectionType { key: "quote", label: "Pull Quote" },
```

`content::validate` rejects any `section_type` that isn't in this list.
`registry_js_has_no_unknown_types` fails if `registry.js` has a key that
isn't here.

### 2. Section folder ✔

```bash
cp -r static/sections/text static/sections/quote
```

You need four files:

- `editor.js` must export `defaults(num)` and `renderEditor(sec, idx)`
  (✔ checked). `defaults` returns the starting values for a new section.
  `renderEditor` returns HTML built with `html```, plus field builders from
  `static/pages/admin/fields.js`. Every input needs
  `data-path="sections.${idx}.<field>"`. The common fields (nav label,
  anchor, label, title, lead) are rendered by `editor.js` in
  `static/pages/admin/`, so don't repeat them. If your type has repeatable
  items, export `items` (factories keyed by `data-template`) like
  `services/editor.js` does.
- `wireframe.js` default-exports the grey layout preview markup (`wf-box`
  classes).
- `style.css` holds styles for this section only. Use tokens only, or the
  CSS lint fails.
- `README.md` contains the fields table (field, where it shows up), editor
  notes and gotchas. Use `static/sections/text/README.md` as the model.

If the section needs browser behaviour, add a module such as `public.js` and
import it from `static/pages/home/home.js` (and `styleguide.js`).

### 3. JS registry ✔

Add an import and an entry to `static/sections/registry.js`. The test looks
for exactly `  quote: {` (two spaces of indent):

```js
import * as quote from './quote/editor.js';
import quoteWireframe from './quote/wireframe.js';
// …
  quote: {
    label: 'Pull Quote',
    description: 'One large quotation with an attribution line.',
    module: quote,
    wireframe: quoteWireframe,
  },
```

If the type adds **new fields**, also add them with empty defaults to the
`base` object in `newSection()` in the same file. The API expects every
field to be present.

### 4. Template partial ✔

Create `templates/sections/quote.html.tera`. Start from `text.html.tera`.
The context contains `sec` (the section), `sec_idx`, `images` (URL to
`ImageView` map), `works_json` and `theme`. The root element must be
`<section id="{{ sec.id }}" class="section-quote">`, so navbar anchors
(`#<id>`) work.

- Partials are rendered **on their own**, not included in the page. If you
  use `responsive_image`, add `{% import "macros/image.html.tera" as img %}`
  at the top of the partial, as `works.html.tera` does.
- UI strings go through `{{ t(key="…") }}`. Every key must exist in
  `locales/en.toml`, or `every_translation_key_used_in_templates_exists`
  fails.
- Themes can override the partial later, at
  `templates/themes/<id>/sections/quote.html.tera`.

### 5. Migration widening the `CHECK` ✔

`sections.section_type` has a `CHECK` constraint. The test requires that some
migration's `up.sql` contains `'quote'`. Create the migration (see
`CONTRIBUTING.md`) and write:

```sql
-- up.sql
ALTER TABLE sections DROP CONSTRAINT sections_section_type_check;
ALTER TABLE sections ADD CONSTRAINT sections_section_type_check
  CHECK (section_type IN ('about', 'works', 'services', 'text', 'quote'));
```

```sql
-- down.sql (removes sections of the new type, then narrows the check again)
DELETE FROM sections WHERE section_type = 'quote';
ALTER TABLE sections DROP CONSTRAINT sections_section_type_check;
ALTER TABLE sections ADD CONSTRAINT sections_section_type_check
  CHECK (section_type IN ('about', 'works', 'services', 'text'));
```

Widening a `CHECK` is backwards-compatible, so `just rollback` stays safe.

### 6. Styleguide fixture ✔

Add a section with `"section_type": "quote"` (with exactly that spacing) and
realistic sample values to `seed/styleguide.json`. Without it,
`/admin/styleguide` can't show the type. The unit test
`styleguide_fixture_is_valid_and_covers_every_type` also validates the
fixture through `content::validate`.

### 7. Model and repository (only if the type has new fields)

Sections are stored in normalised tables. `DynamicSection` in
`src/models.rs` is a union of the fields of all types. If `quote` only uses
existing fields (`label`, `title`, `lead`, `paragraphs`), skip this step.
Otherwise:

- Add the field to `DynamicSection` (with `#[serde(default)]` and a doc
  comment) in `src/models.rs`.
- In the same migration, add a column to `sections` (nullable or
  `DEFAULT ''`) or a child table. Then regenerate `src/db/schema.rs`, which is
  generated by Diesel; never edit it by hand.
- Load and save the field in `src/db/repo/content.rs` (`load_site` /
  `save_site`, one transaction) and the row models in `src/db/models/`.
- Add validation rules in `content::validate` (`src/services/content.rs`).
  Field paths must match the editor's `data-path`.
- If the field holds image URLs, add it to `SiteContent::image_urls()` in
  `src/models.rs`. Otherwise the images get no `srcset`, and
  `images orphans` deletes them.
- Add a round-trip assertion in `tests/repo.rs` (`save_then_load_round_trips`
  is the model to follow).

### 8. Check it

```bash
cargo test --test registry   # all pieces present
just lint                    # fmt, clippy -D warnings, CSS tokens
cargo test --workspace       # validation, repo round-trip, HTTP
just dev                     # /admin → "+ Add Section" → Pull Quote; save; check /
just e2e                     # "styleguide renders every section type", console checks
```

Then open `/admin/styleguide` in every theme, and add a line to
`CHANGELOG.md`.

## What you don't need to touch

- `templates/pages/home.html.tera`: sections are rendered in a loop, and their
  CSS is linked automatically when the type is used (`section_types`).
- The navbar: it's built from the sections' `nav_label` / `title`.
- The admin tabs and the "Add section" modal: they read the registry.
