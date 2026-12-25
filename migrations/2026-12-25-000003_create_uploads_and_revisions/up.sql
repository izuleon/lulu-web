-- Every image file we know about. `url` is what content stores
-- (e.g. /uploads/originals/<uuid>.png or a legacy /uploads/<name>.png).
CREATE TABLE uploads (
    id                 SERIAL PRIMARY KEY,
    url                TEXT NOT NULL UNIQUE,
    original_filename  TEXT NOT NULL DEFAULT '',
    stored_path        TEXT NOT NULL,          -- relative to UPLOADS_DIR
    mime               TEXT NOT NULL,
    width              INT,
    height             INT,
    size_bytes         BIGINT NOT NULL,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT diesel_manage_updated_at('uploads');

CREATE TABLE upload_variants (
    id          SERIAL PRIMARY KEY,
    upload_id   INT  NOT NULL REFERENCES uploads(id) ON DELETE CASCADE,
    format      TEXT NOT NULL,                 -- 'webp'
    width       INT  NOT NULL,
    height      INT  NOT NULL,
    path        TEXT NOT NULL,                 -- relative to UPLOADS_DIR
    size_bytes  BIGINT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (upload_id, format, width)
);

-- Full snapshot of SiteContent after every save (history / undo).
-- The live content stays in the normalised tables above.
CREATE TABLE content_revisions (
    id        SERIAL PRIMARY KEY,
    snapshot  JSONB NOT NULL,
    saved_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    saved_by  TEXT NOT NULL DEFAULT '',
    note      TEXT NOT NULL DEFAULT ''
);
CREATE INDEX content_revisions_saved_at_idx ON content_revisions (saved_at DESC);
