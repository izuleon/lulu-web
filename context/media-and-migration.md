Last verified: 2026-12-25

# Media and the Canva / SQLite migrations

This is history plus a few rules that still apply. For how images work today
(pipeline, variants, macro, commands), see [images.md](./images.md).

## Sources

- Initial static HTML draft: `context/reference/porto.html`. Reference only,
  not served.
- Original live Canva site: `https://hoopoepictures.my.canva.site/`. It was a
  Canva codelet, with media patches embedded in the page bootstrap JSON.

## Canva image port (completed)

All 16 images that were active on Canva were downloaded from Canva's
`_assets/media/` into `uploads/`, so the site has no Canva dependency. These
files were tracked in git until 2026-12-25; now all uploads live only on
the server and in backups (see [images.md](./images.md#uploads-and-git)). This is the placement map from the
port:

| Placement | Card / Main Image | Modal Detail Image |
| --- | --- | --- |
| **Hero Portrait** (right side, 4:5 frame) | `/uploads/hero-portrait.png` | — |
| What If? — Campaign “Pangan Sehat” | `/uploads/what-if-pangan-sehat.jpg` | `/uploads/what-if-pangan-sehat.jpg` |
| EK Lime Factory Calendar | `/uploads/ek-lime-cover.png` | `/uploads/ek-lime-modal.png` |
| National Training: Forum Indonesia Muda | `/uploads/fim-cover.png` | `/uploads/fim-modal.png` |
| Putri Melta Sari — Understated Sustainability | `/uploads/putri-melta-sari.png` | `/uploads/putri-melta-sari.png` |
| Ayub D.P. Junus — Executive & Transparent Assets | `/uploads/ayub-dp-junus.png` | `/uploads/ayub-dp-junus.png` |
| Pandu Kartika — Leadership Portrait | `/uploads/pandu-kartika-cover.png` | `/uploads/pandu-kartika-modal.png` |
| Disya Arinda — Versatile Multi-Crop Series | `/uploads/disya-arinda-cover.png` | `/uploads/disya-arinda-modal.png` |
| Ust. Adriano Rusfi — Multi-Outfit Stock Images | `/uploads/ust-adriano-cover.png` | `/uploads/ust-adriano-modal.png` |
| Institut Ibu Profesional | `/uploads/iip-cover.png` | `/uploads/iip-modal.png` |

The 8 Canva collage modal images were also cropped into individual slides
(`ek-lime-slide-1.png` to `-6.png`, `fim-slide-*.png`, `iip-slide-*.png`, and
so on).

**La Ode Safiul Akbar — Environmental & Studio** and **Dr. Surya Kresnanda —
Elite Circle** were hidden on the live Canva page and had no images.

### What the live content uses now

After the port, the owner replaced most images through the old admin. Those
uploads are UUID-named top-level files (`/uploads/<uuid>.png|jpeg`).
`seed/site_content.json`, exported from the live SQLite database, references
**only** such UUID files. The named Canva files above are kept in git, but the
current content no longer references them. That means `images orphans` lists
them as unused legacy files (deleted only with `--include-legacy` / the cleanup script, see [images.md](./images.md#images-orphans---delete)), and a fresh clone
needs `just backup` and `just restore` to show the real images.

Current works and their slugs (generated from the titles):

| Title | Slug / URL |
|---|---|
| What If? Campaign "Pangan Sehat" | `/work/what-if-campaign-pangan-sehat` |
| EK Lime Factory Calendar | `/work/ek-lime-factory-calendar` |
| National Training: Forum Indonesia Muda | `/work/national-training-forum-indonesia-muda` |
| Putri Melta Sari | `/work/putri-melta-sari` |
| TJINERE | `/work/tjinere` |
| Disya Arinda | `/work/disya-arinda` |
| Ust. Adriano Rusfi | `/work/ust-adriano-rusfi` |
| Institut Ibu Profesional | `/work/institut-ibu-profesional` |
| Elite Circle | `/work/elite-circle` |

## Rules that came out of the migrations

### `modal_image` / `modal_images` became `images`

The old JSON had `cover_image`, `modal_image` and `modal_images[]`. Each work
now has `cover_image` (the card) and **`images[]`** (detail images, stored in
`work_images` with a `position`). `content::normalize`
(`src/services/content.rs`) folds the legacy fields:

- If `images` is empty, `images` becomes `[modal_image, ...modal_images]`,
  with the **main image first**.
- Empty strings and duplicates are dropped.
- The legacy fields are accepted on input only and never serialised back.

When rendering, the modal and `/work/<slug>` show a **carousel** for 2+
images, a single image for 1, and fall back to `cover_image` when `images`
is empty (`detail_images()` in `src/routes/pages.rs`).

### Slugs

Each work has a `slug` for `/work/<slug>`: lowercase ASCII letters, digits and
dashes, at most 80 characters. If it's empty, it's generated from the title.
Accents are folded (`Café` becomes `cafe`); if nothing usable is left, it
becomes `project`. Collisions get `-2`, `-3`, and so on, and explicit slugs
win over generated ones. Saving rejects invalid or duplicate slugs. **Changing a
slug breaks links people have already shared.**

### Legacy file locations

Legacy top-level files (named Canva files and old UUID uploads) **keep their
location and URL**, because content links to them. `images regenerate` gives
them variants named after the file stem, such as
`uploads/variants/ek-lime-cover-480.webp` and
`uploads/variants/<uuid>-960.webp`. New uploads go to
`uploads/originals/<uuid>.<ext>`.

### Mojibake repair

The old content had UTF-8 text that had been decoded as Windows-1252 somewhere
(`â€”` instead of `—`, `Â©` instead of `©`). `hoopoe-cms export-sqlite` runs
`repair_mojibake` (`src/services/seed.rs`) on every string. It only rewrites
exact, valid multi-byte sequences, so correct accented text is left alone. A
test makes sure the shipped seed contains no mojibake.

## SQLite to Postgres (completed, one-time)

The old app stored the whole site as one JSON blob in `data/hoopoe.db`. The
cutover used `hoopoe-cms export-sqlite data/hoopoe.db --out <file>`, then
`seed --file <file>` and `images regenerate`. The exact production steps are in
[deployment.md](./deployment.md#first-cutover-from-the-old-sqlite-app-one-time-historical).
The `legacy-sqlite` Cargo feature (and `rusqlite`) only exists for this and
can be removed afterwards.
