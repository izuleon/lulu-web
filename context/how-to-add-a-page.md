Last verified: 2026-12-25

# How to add a page

Public pages are rendered on the server: a Rocket handler loads data through
the service layer and renders a Tera template. JS only adds behaviour. The
example below adds a public `/about` page.

## 1. Route handler: `src/routes/pages.rs`

Add a handler next to `home` and `work_detail`, and list it in `routes![…]`
at the top of the file.

```rust
/// `GET /about`
#[get("/about")]
pub async fn about(
    tpl: &State<Templates>,
    themes: &State<ThemeState>,
    cfg: &State<AppConfig>,
    db: Db,
) -> Result<RawHtml<String>, AppError> {
    let content = db.run(content::load_or_placeholder).await?;   // service call, no SQL here
    let base = Base {
        theme: themes.active(),
        content: &content,
        cfg,
        nav_prefix: "/",            // nav links become "/#section-id" off the home page
        page: "about",              // → <body class="page-about">
        title: format!("About — {}", content.brand.name),
        description: content.hero.description.clone(),
        og_image: String::new(),    // or an ImageView's `.og` (absolute URL is built for you)
        canonical: "/about".into(),
        noindex: false,
    };
    let mut ctx = base.context();   // theme, brand, nav, footer, meta, locale, section_types
    ctx.insert("contact", &content.contact);
    Ok(RawHtml(tpl.render("pages/about.html.tera", &ctx)?))
}
```

Rules:

- **No database code in the handler.** Call a service or repository function
  inside `db.run(…)`. If you need new queries, add them to a repo trait
  (`src/db/repo/`) and a service (`src/services/`). See `CONTRIBUTING.md`.
- Return `AppError` for failures. `AppError::NotFound("…")` renders the
  themed 404 page through the catcher.
- Admin-only page: take `_admin: AdminSession` as a parameter, and add a
  `rank = 2` fallback route that redirects to `/admin`, like
  `styleguide_login` does. Without a session, `/admin/*` paths get a 401,
  which the catcher redirects to `/admin`.
- If the page shows images, build `ImageIndex::load(c)?` and
  `index.views_for(&content)`, and pass the map as `images` (see `home` /
  `render_home`).

## 2. Template: `templates/pages/about.html.tera`

```jinja
{% extends "layouts/base.html.tera" %}
{% import "macros/image.html.tera" as img %}
{# /about. Doc: context/pages/about.md #}
{% block styles %}
  <link rel="stylesheet" href="/static/pages/about/about.css" />
{% endblock styles %}
{% block body %}
  {% include "partials/nav.html.tera" %}
  <main id="main"> … </main>
  {% include "partials/footer.html.tera" %}
{% endblock body %}
{% block scripts %}
  <script type="module" src="/static/pages/about/about.js"></script>
{% endblock scripts %}
```

- **Import macros right after `{% extends %}`.** Included partials share the
  page's macro namespace. For example, `partials/hero.html.tera` calls
  `img::responsive_image` and only works if the including page imported
  `img`. Section partials are the exception: they're rendered separately, so
  they import the macro themselves.
- Blocks in `layouts/base.html.tera`: `styles` (after `base.css`, before the
  theme's `overrides.css`), `banner`, `body`, `scripts` (after Bootstrap JS)
  and `og_type` (defaults to `website`).
- `<main id="main">` is the target of the skip link. Keep it.
- No inline `<script>` code (blocked by the CSP) and no `style=""` for
  colours. Use classes and tokens.
- Autoescaping is on. Use `| safe` only for HTML the server has already
  rendered.

## 3. Static files: `static/pages/about/`

- `about.css` holds page-only styles, using tokens only (`just lint-css`).
  Shared styles go in `static/shared/css/base.css`, and section styles go in
  the section folder.
- `about.js` (optional) is an ES module entry point that imports from
  `static/shared/` or `static/sections/`. Don't use `window` globals. Use
  delegated listeners.

## 4. Meta tags and sitemap

`Base` fills `<title>`, the meta description, canonical, and the OpenGraph
and Twitter tags. Relative `og_image` and `canonical` are made absolute with
`SITE_URL`.

For a public page, add its URL to the `sitemap` handler in
`src/routes/pages.rs`:

```rust
urls.push(format!("{}/about", cfg.site_url));
```

`robots.txt` disallows `/admin` and `/api/`. Set `noindex: true` for anything
that shouldn't be indexed.

## 5. UI strings (i18n)

Put fixed UI text in `locales/en.toml` and use `{{ t(key="about.heading") }}`.
Content text belongs in the database. `tests/registry.rs` fails if a template
uses a key that's missing from `en.toml`.

## 6. Tests and docs

- **Template parses:** add `"pages/about.html.tera"` to the list in
  `tests/registry.rs::all_templates_parse`.
- **HTTP test** in `tests/http.rs` (see `public_pages_render`): `GET /about`
  returns 200 with `text/html` and contains the seeded brand name. If you
  changed the sitemap, assert that it lists the URL. For an admin page,
  assert the redirect without a session.
- **Playwright:** add the path to the list in `e2e/tests/console.spec.mjs`
  (it catches CSP violations, broken imports and missing assets), and add a
  behaviour test if the page has JS.
- **Page doc:** create `context/pages/about.md` with the URL, template, data,
  JS/CSS, behaviour and tests. Copy an existing page doc. Link it from
  `context/ui-and-design.md`.
- Run `just lint` and `cargo test --workspace`, then `just e2e`.
