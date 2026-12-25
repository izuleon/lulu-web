Last verified: 2026-12-25

# Content history (revisions, preview, restore)

Every content save is kept as a full snapshot, so the owner can look at an older version and bring it back. Code: `src/services/revisions.rs`, `write_revision` in `src/db/repo/content.rs`, `src/db/repo/revisions.rs`, and the admin tab `static/pages/admin/history.js`.

## How revisions are saved

- The table is `content_revisions(id, snapshot JSONB, saved_at, saved_by, note)`.
- `ContentRepo::save_site` writes the normalised tables **and** a revision row **in the same transaction**. Either both are written or neither is. The live site always reads the normalised tables. The JSONB copy is only for history.
- `snapshot` is the full `SiteContent` after normalisation (generated slugs included), as JSON.
- Every path that writes content creates a revision:

| Source | `saved_by` | `note` |
|---|---|---|
| Admin "Save Changes" (`PUT /api/admin/content?note=…`) | admin username | Optional text from the note box next to Save (max 200 chars) |
| Restore | admin username | `Restored revision #<id>` |
| `hoopoe-cms seed` | `cli:seed` | `Seeded from <file>` |

Theme changes (`site_settings.active_theme`) are not content and create no revision.

## Retention

`CONTENT_REVISIONS_KEEP` (default `100`, minimum 1) is the number of newest revisions to keep. After inserting a revision, rows older than the newest N are deleted **in the same transaction**. The History list also shows at most N entries. Snapshots are small (tens of KB), so 100 is cheap.

## Admin History tab

`/admin`, History tab (calls `GET /api/admin/revisions`):

- One row per revision, newest first: id, time, who, note, and the number of sections and works. The newest row is marked **current**.
- **Preview ↗** opens `/admin/history/<id>/preview` in a new tab. The revision is rendered with the public home templates and the active theme, under a banner "Preview of revision #id — this is not the live site." The page is `noindex`. It needs an admin session, and without one it redirects to `/admin`.
- **Restore** (not shown on the current row) asks for confirmation and warns if there are unsaved edits, which are discarded. It then calls `POST /api/admin/revisions/<id>/restore` with body `{}` and reloads the editor from `/api/content`.

## Restore

`services::revisions::restore`:

1. Loads the snapshot and parses it with the **current** model. Fields added since then get their `#[serde(default)]`, so old snapshots keep working after schema changes. Then it normalises.
2. Checks which `/uploads/...` images the snapshot references that no longer exist on disk (`uploads::missing_files`).
3. Calls `content::save` (validate + `save_site`) in one transaction. **This writes a new revision**, so a restore can itself be undone by restoring the revision before it.
4. Returns `{ new_revision, missing_images }`.

If validation fails (e.g. a rule was tightened since that save), the restore is rejected with `VALIDATION_FAILED` and nothing changes. Missing images **do not** fail the restore. The response message says "Restored revision #id. N image(s) it uses no longer exist." and the admin shows it as a warning toast. Fix it by re-uploading those images, or restore the files from a backup.

An unknown id gives 404 `NOT_FOUND` ("Revision not found."). A snapshot that can't be parsed gives a 500, with the cause logged as `corrupt stored data: revision <id>: …`.

## Related

- Images referenced by *any* revision are not reported as orphans by `hoopoe-cms images orphans`, so a restore can't point at a deleted file because of that command ([images.md](images.md)).
- Tests: `save_validates_and_creates_revisions` and `restore_brings_back_old_content` (incl. preview) in `tests/http.rs`, `revisions_are_pruned_to_keep` in `tests/repo.rs`.
