Last verified: 2026-12-25

# Error page (404 / 500 / other HTML errors)

When a page request fails, the visitor gets a themed page with the status,
a friendly message, a link home and an **Error ref** (the request ID) they
can send to the developer. API requests never get this page. They get the
JSON error envelope instead.

| | |
|---|---|
| URL | Any non-API path that fails: an unknown route, an unknown `/work/<slug>`, a 500 |
| Handler | `default_catcher` → `render_error_page` in `src/routes/catchers.rs` |
| Template | `templates/pages/error.html.tera` extends `layouts/base.html.tera` |
| Partials | `partials/nav` (with brand placeholder, no section links) |
| CSS | theme tokens, `base.css`, `pages/error/error.css`, theme overrides |
| JS | none (only the Bootstrap bundle from the layout) |

## How a request ends up here

`default_catcher` handles every status:

1. It logs **once**. If a guard or handler stored an `AppError`, that error
   is logged. Otherwise a 5xx is logged at `error` (saved to disk) and a 4xx
   at `warn` (console only).
2. Paths under `/api/` and `/healthz` get the JSON envelope
   (`{ ok: false, error: { code, message, request_id } }`).
3. A `401` on `/admin…` redirects to `/admin` (the login view).
4. Everything else renders this template with `status`, `reason`, `message`
   and `request_id`. The message comes from the stored error's public
   message, or a default for the status code. **5xx pages never show
   internal error text.**

If the template itself fails to render, `plain_error` returns a minimal
unstyled HTML page with the same information, so an error page can't cause
another error.

## Data it reads

- No database. The brand comes from `SiteContent::placeholder()` and the
  theme from the active theme (or the built-in fallback).
- Meta: title "404 — Not Found" and so on, plus `noindex`.
- UI strings: `error.not_found_title`, `error.home`, `error.ref` in
  `locales/en.toml`.

## Tests

- `tests/http.rs::unknown_pages_404_with_html_and_api_with_json`:
  `/work/does-not-exist` gives a 404 with `text/html`, and `/api/nope` gives a
  404 JSON with `NOT_FOUND` and a `request_id` that matches the `X-Request-Id`
  header.
- `e2e/tests/home.spec.mjs`: "unknown page shows the themed 404".
- `tests/registry.rs::all_templates_parse` includes `pages/error.html.tera`.

## Gotchas

- The page shows placeholder branding, not the live brand name, because it
  deliberately doesn't touch the DB (the DB may be the reason for the error).
- To trace a report, search the error log for the Error ref:
  `just errors-remote` on the server log, or grep `logs/error.*.log`.
