Last verified: 2026-12-25

# Images

Every uploaded image is kept untouched as the **original**. Resized, lossy
**WebP variants** are generated from it, and pages serve them through
`<picture srcset>`. Some of the ported Canva images were roughly 6 MB PNGs.
Visitors now download a variant sized for their screen.

Code: `src/services/uploads.rs` (pipeline and maintenance),
`src/services/images.rs` (lookup for templates), `src/routes/upload.rs`
(HTTP), `templates/macros/image.html.tera` (markup).

## Upload pipeline

`POST /api/admin/upload` takes a multipart form with the field `file` and
needs an admin session. The handler reads the file and runs
`uploads::store_upload` inside `spawn_blocking`, so decoding never blocks the
server:

1. **Size limit.** `UPLOAD_MAX_MB` (default 25) applies. Rocket's
   `limits.file` uses the same value, and nginx's `client_max_body_size` must
   match it ([deployment.md](./deployment.md)). The error is `413 PAYLOAD_TOO_LARGE`.
2. **Type check.** The client's file extension is checked against an
   allowlist first (`jpg jpeg png webp gif`). Then the real type is
   **sniffed from the bytes**. Only JPEG, PNG, WebP and GIF pass. **SVG is
   always blocked**, because it can carry scripts that would run on our
   origin. The error is `415 UNSUPPORTED_MEDIA_TYPE`.
3. **Pixel limit.** Width and height are read from the header *before*
   decoding. The image is rejected if width × height is greater than
   `IMAGE_MAX_PIXELS` (default 60,000,000), or if either side is greater
   than 30,000 px. This guards against decompression bombs. The error is
   `400 VALIDATION_FAILED` on field `file`.
4. **Original.** The file is stored byte-for-byte as
   `uploads/originals/<uuid>.<ext>`. The client's file name is sanitised and
   kept only for display.
5. **Variants.** The decoder applies the EXIF **orientation**, then encodes
   lossy WebP (quality 80, Lanczos3 resize) at **480, 960, 1600 and 2400 px**
   wide into `uploads/variants/<uuid>-<width>.webp`. Widths larger than the
   image are skipped, so nothing is upscaled. An image narrower than 480 px
   gets one variant at its own width. Variants are re-encoded from pixels, so
   **all EXIF metadata (GPS, camera) is stripped** from them. The original
   keeps its metadata, but pages only link to the original as a fallback.
6. **GIFs** are stored as they are, with no variants, so animation survives.
7. The DB row and its variants are upserted. The response is
   `{ url, image: ImageView }` with the message "Image uploaded. Click Save
   Changes to use it." **Content only changes when the admin saves.**

If any step fails, the original is deleted again, so nothing is left on disk.

### Tables

From migration `2026-12-25-000003_create_uploads_and_revisions`:

- `uploads`: `url` (unique; the string content stores, such as
  `/uploads/originals/<uuid>.png` or a legacy `/uploads/<name>.png`),
  `original_filename`, `stored_path` (relative to `UPLOADS_DIR`), `mime`,
  `width`/`height` (after orientation), `size_bytes`.
- `upload_variants`: `upload_id` (cascade delete), `format` (`webp`),
  `width`, `height`, `path`, `size_bytes`, unique on
  `(upload_id, format, width)`.

Content (hero image, work covers, `images[]`) stores only the **original's
URL**. Variants are looked up from these tables when a page is rendered.

### Folder layout

```
uploads/
├── originals/<uuid>.<ext>          new uploads (since the rebuild)
├── variants/<stem>-<width>.webp    for originals AND legacy files
├── <uuid>.png, ek-lime-cover.png…  legacy files (old admin uploads, Canva port)
└── .gitkeep
```

Legacy top-level files stay where they are, because content links to them.
Their variants use the file stem, so `ek-lime-cover.png` gets
`variants/ek-lime-cover-480.webp` and so on.

## Rendering: `ImageView` and `responsive_image`

`ImageIndex::load` reads all uploads and variants in two queries. For any URL,
`view(url)` returns an `ImageView`:

| Field | Meaning |
|---|---|
| `src` | the original URL (fallback `<img src>`) |
| `srcset` | `"/uploads/variants/x-480.webp 480w, …"`, empty if unknown |
| `width`, `height` | intrinsic size of the oriented original |
| `thumb` | first variant ≥ 480 px (admin thumbnails) |
| `og` | largest variant ≤ 1600 px (used for `og:image`) |
| `size_bytes` | original size (shown in the admin) |

Unknown URLs (external links, files not regenerated yet, the styleguide's
SVG samples) get a plain view with `src` only. They still render, just
without `srcset`.

Page handlers pass an `images` map (`url → ImageView`) built by
`views_for(content)`. The map always contains the key `""`, so templates can
look up `images[x]` without missing-key errors. Templates call the macro:

```jinja
{% import "macros/image.html.tera" as img %}   {# right after {% extends %} #}
{{ img::responsive_image(img=images[w.cover_image], alt=w.title,
     sizes="(min-width: 992px) 30vw, 100vw", class="work-thumb") }}
```

It renders `<picture class="rimg">` with a `<source type="image/webp">` when
there are variants, and an `<img>` with `width`/`height`, which prevents
layout shift. Images get `loading="lazy"` by default. `priority=true` makes an
image eager with `fetchpriority="high"`; use it for the hero image and the
first detail image. `picture.rimg` uses `display: contents`, so it never
changes layout.

The works modal and carousel build the same markup in JS
(`static/sections/works/carousel.js`, `pictureHtml()`) from the `ImageView`s
embedded in each works section's JSON block.

## Maintenance commands

Run these locally with `cargo run -- …`, or on the server from
`/root/lulu-website` with `./target/release/hoopoe-cms …`. Both read `.env`
from the current directory.

### `images regenerate [--missing-only]`

```bash
just images-regenerate                          # = cargo run -- images regenerate
cargo run -- images regenerate --missing-only
```

Processes every image file at the top level of `uploads/` and in
`uploads/originals/`. Variants themselves aren't processed. For each file it
re-encodes the variants and upserts the `uploads` row, replacing that file's
variant rows. It's safe to re-run. `--missing-only` skips files that already
have a row whose variant files all exist, and GIFs that have a row. A file
that fails is reported. The command then exits 1, after processing all the
others.

Use it after a restore without variants, after copying files into
`uploads/` by hand, and after changing the widths or quality.

### `images orphans [--delete]`

```bash
cargo run -- images orphans            # list
cargo run -- images orphans --delete   # remove
```

An orphan is something no content refers to, either in the live content or in
**any saved revision**. That includes source files, their variants, `uploads`
rows, and variant files that no live row lists (for example, old widths).
Files still referenced by a revision are kept, so restoring old content never
breaks images.

`--delete` removes files under `uploads/originals/` and `uploads/variants/`
plus orphaned `uploads` rows. Unreferenced files directly in `uploads/`
(pre-rebuild uploads, e.g. the original Canva port) are only listed as
"unused legacy file" unless you add `--include-legacy`.

**On the server, use the script:** `.\scripts\cleanup-images.ps1` (or
`just cleanup-images` / `cargo xtask cleanup-images [--yes]`). It lists
everything that would go (including legacy files), asks for `yes`, then
runs `images orphans --include-legacy --delete` remotely. Take a backup
first (`.\scripts\backup.ps1`) if you might want the files back.

### Changing widths or quality

1. Edit `VARIANT_WIDTHS` or `WEBP_QUALITY` in `src/services/uploads.rs`.
   `OG_MAX_WIDTH` and `THUMB_WIDTH` are in `src/services/images.rs`.
2. Deploy, then run `images regenerate` (without `--missing-only`) on the
   server.
3. Run `images orphans`, then `--delete`, to remove variant files of
   widths you no longer generate.

## Caching

`src/fairings.rs` sends `Cache-Control: public, max-age=31536000, immutable`
for successful `/uploads/*` responses. New file names are UUIDs, so a URL
never changes content. `/static/*` gets `max-age=3600`, because those files
aren't fingerprinted. If you replace a legacy file in place under the same
name, browsers keep the old copy for up to a year, so upload a new file
instead.

## Uploads and git

- **Nothing under `uploads/` is in git** (the original Canva files were
  untracked on 2026-12-25). `cargo xtask deploy` hard-link-snapshots
  `uploads/` before `git merge` and restores anything the merge removed, so
  untracking commits never delete live images.
- Everything under `uploads/` is ignored (`.gitignore`: `/uploads/*`,
  `uploads/originals/`, `uploads/variants/`; only `.gitkeep` is kept).
  That includes admin uploads, the old app's UUID-named uploads and all
  variants. They live **only on the server and in backups**. See
  [backup-and-restore.md](./backup-and-restore.md).
- A fresh clone therefore lacks most images that the seed content
  references. Run `just backup` and `just restore` to get them.

## Admin

The editor shows the 480 px variant as the thumbnail, plus the original's
dimensions and size (`GET /api/admin/images`, `static/pages/admin/uploads.js`,
`fields.js`).

## Result

Home page, desktop at 1280 px wide, cold cache, measured with
`node e2e/weigh.mjs http://127.0.0.1:8000/`:

| | Transferred | Requests |
|---|---|---|
| Before the rebuild (original PNG/JPEG files) | **6.49 MB** | 17 |
| After (SSR + WebP variants + lazy loading) | **0.35 MB** | 29 |

There are more requests because of separate ES modules and per-section CSS,
but each one is small.

## Tests

- Unit tests (`src/services/uploads.rs`): variant widths without upscaling,
  a small image getting one variant, EXIF orientation applied and metadata
  stripped (original untouched), SVG and unknown types rejected, oversized and
  too-many-pixels files rejected, GIFs kept without variants, file name
  sanitising, and `process_existing` being idempotent.
- `src/services/images.rs`: `srcset`/`thumb`/`og` selection and the fallback for
  unknown URLs.
- `tests/http.rs::upload_stores_original_and_variants`: the end-to-end upload,
  `/api/admin/images`, and SVG returning 415.
