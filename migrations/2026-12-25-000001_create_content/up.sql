-- Normalised site content. The admin still edits the whole document at once;
-- ContentRepo::save_site replaces these rows in one transaction.

-- ---------------------------------------------------------------- singletons
CREATE TABLE site_settings (
    id              INT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    brand_name      TEXT NOT NULL DEFAULT '',
    brand_sub       TEXT NOT NULL DEFAULT '',
    footer          TEXT NOT NULL DEFAULT '',
    active_theme    TEXT NOT NULL DEFAULT 'dark-studio',
    default_locale  TEXT NOT NULL DEFAULT 'en',
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT diesel_manage_updated_at('site_settings');

CREATE TABLE hero (
    id                  INT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    eyebrow             TEXT NOT NULL DEFAULT '',
    title_line1         TEXT NOT NULL DEFAULT '',
    title_line2         TEXT NOT NULL DEFAULT '',
    tagline             TEXT NOT NULL DEFAULT '',
    description         TEXT NOT NULL DEFAULT '',
    primary_cta_text    TEXT NOT NULL DEFAULT '',
    primary_cta_link    TEXT NOT NULL DEFAULT '',
    secondary_cta_text  TEXT NOT NULL DEFAULT '',
    secondary_cta_link  TEXT NOT NULL DEFAULT '',
    image               TEXT NOT NULL DEFAULT '',
    created_at          TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT diesel_manage_updated_at('hero');

CREATE TABLE contact (
    id                INT PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    label             TEXT NOT NULL DEFAULT '',
    title             TEXT NOT NULL DEFAULT '',
    lead              TEXT NOT NULL DEFAULT '',
    cta_text          TEXT NOT NULL DEFAULT '',
    cta_link          TEXT NOT NULL DEFAULT '',
    location          TEXT NOT NULL DEFAULT '',
    phone_display     TEXT NOT NULL DEFAULT '',
    phone_link        TEXT NOT NULL DEFAULT '',
    email             TEXT NOT NULL DEFAULT '',
    instagram_handle  TEXT NOT NULL DEFAULT '',
    instagram_link    TEXT NOT NULL DEFAULT '',
    created_at        TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT diesel_manage_updated_at('contact');

-- ------------------------------------------------------------------ sections
CREATE TABLE sections (
    id             SERIAL PRIMARY KEY,
    anchor_id      TEXT NOT NULL UNIQUE,
    section_type   TEXT NOT NULL CHECK (section_type IN ('about', 'works', 'services', 'text')),
    nav_label      TEXT NOT NULL DEFAULT '',
    label          TEXT NOT NULL DEFAULT '',
    title          TEXT NOT NULL DEFAULT '',
    lead           TEXT NOT NULL DEFAULT '',
    process_label  TEXT NOT NULL DEFAULT '',
    process_title  TEXT NOT NULL DEFAULT '',
    position       INT  NOT NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);
SELECT diesel_manage_updated_at('sections');

CREATE TABLE section_paragraphs (
    id          SERIAL PRIMARY KEY,
    section_id  INT  NOT NULL REFERENCES sections(id) ON DELETE CASCADE,
    position    INT  NOT NULL,
    body        TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX section_paragraphs_section_idx ON section_paragraphs (section_id, position);
SELECT diesel_manage_updated_at('section_paragraphs');

CREATE TABLE process_steps (
    id           SERIAL PRIMARY KEY,
    section_id   INT  NOT NULL REFERENCES sections(id) ON DELETE CASCADE,
    position     INT  NOT NULL,
    num          TEXT NOT NULL DEFAULT '',
    title        TEXT NOT NULL DEFAULT '',
    description  TEXT NOT NULL DEFAULT '',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX process_steps_section_idx ON process_steps (section_id, position);
SELECT diesel_manage_updated_at('process_steps');

CREATE TABLE services (
    id           SERIAL PRIMARY KEY,
    section_id   INT  NOT NULL REFERENCES sections(id) ON DELETE CASCADE,
    position     INT  NOT NULL,
    num          TEXT NOT NULL DEFAULT '',
    title        TEXT NOT NULL DEFAULT '',
    description  TEXT NOT NULL DEFAULT '',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX services_section_idx ON services (section_id, position);
SELECT diesel_manage_updated_at('services');

CREATE TABLE work_categories (
    id          SERIAL PRIMARY KEY,
    section_id  INT  NOT NULL REFERENCES sections(id) ON DELETE CASCADE,
    position    INT  NOT NULL,
    key         TEXT NOT NULL,
    label       TEXT NOT NULL DEFAULT '',
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (section_id, key)
);
SELECT diesel_manage_updated_at('work_categories');

CREATE TABLE works (
    id            SERIAL PRIMARY KEY,
    section_id    INT  NOT NULL REFERENCES sections(id) ON DELETE CASCADE,
    position      INT  NOT NULL,
    -- One slug per work for /work/<slug>. Becomes UNIQUE (locale, slug) once
    -- translations exist (see context/i18n.md).
    slug          TEXT NOT NULL UNIQUE,
    category_key  TEXT NOT NULL DEFAULT '',
    tag           TEXT NOT NULL DEFAULT '',
    title         TEXT NOT NULL DEFAULT '',
    summary       TEXT NOT NULL DEFAULT '',
    details       TEXT NOT NULL DEFAULT '',
    approach      TEXT NOT NULL DEFAULT '',
    deliverables  TEXT NOT NULL DEFAULT '',
    year          TEXT NOT NULL DEFAULT '',
    client        TEXT NOT NULL DEFAULT '',
    cover_image   TEXT NOT NULL DEFAULT '',
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX works_section_idx ON works (section_id, position);
SELECT diesel_manage_updated_at('works');

-- Position 0 is the main modal image; 1.. are extra carousel slides.
CREATE TABLE work_images (
    id          SERIAL PRIMARY KEY,
    work_id     INT  NOT NULL REFERENCES works(id) ON DELETE CASCADE,
    position    INT  NOT NULL,
    url         TEXT NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX work_images_work_idx ON work_images (work_id, position);
SELECT diesel_manage_updated_at('work_images');
