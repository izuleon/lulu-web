Last verified: 2026-12-25

# Errors

All of this lives in `src/error.rs` (types, mapping, rendering), `src/routes/catchers.rs` (catchers) and `src/auth/guard.rs` (guards). On the frontend it is `static/shared/js/api.js` and `toast.js`.

## Error types per layer

| Layer | Type | Notes |
|---|---|---|
| Config | `ConfigError` | `Missing(var)`, `Invalid{var, reason}`, `Dotenv`. Always names the variable. |
| Repos | `DbError` | `Connection`, `Query(diesel::Error)`, `Migration`, `Corrupt` |
| Auth | `AuthError` | `InvalidCredentials`, `MissingSession`, `SessionExpired`, `RateLimited` |
| Services | `ValidationError` | A list of `{field, message}`, so **all** problems are returned at once. `field` is a dotted path matching the admin form (`sections.1.works.0.slug`). |
| Uploads | `UploadError` | `Unsupported`, `TooLarge`, `TooManyPixels`, `Corrupt`, `Persist`, `Encode` |
| Content | `ContentError` | `TooManySections`, `UnknownSectionType` (become validation errors) |
| Handlers | **`AppError`** | Wraps all of the above via `From`, so `?` just works |
| CLI / binary / xtask | `anyhow` + `.context("what we were doing")` | Prints `error: failed to …: …` and exits with code 1 |

Unexpected failures become `AppError::Internal(InternalError { source, location })`. `location` is the `?` site, captured with `#[track_caller]`. Use `AppError::internal(e)` to build one by hand.

## JSON error contract

Every error from `/api/*` and `/healthz` has this shape:

```json
{
  "ok": false,
  "error": {
    "code": "VALIDATION_FAILED",
    "message": "Some fields are invalid.",
    "fields": [{ "field": "sections", "message": "Maximum of 10 sections." }],
    "request_id": "3f9a1c0b7e21"
  }
}
```

- `fields` is present only for validation errors. With exactly one field, `message` is that field's message.
- `request_id` equals the `X-Request-Id` response header and appears on the log line.
- **5xx responses never contain internal details.** They carry a generic message, and the cause goes to the log under the same `request_id` (unit test `internal_error_body_never_contains_inner_text`).
- Success responses use `{ ok: true, message?, data? }` (`ApiResponse`), so clients always check `ok` first.

## Error codes

Codes are stable. The admin JS switches on them, so **never rename one**.

| Code | HTTP | Produced by | Example |
|---|---|---|---|
| `VALIDATION_FAILED` | 400 | `AppError::Validation`, `ContentError`, Diesel FK violation, `UploadError::TooManyPixels/Corrupt`, malformed/incomplete JSON body (`JsonBody`), unknown theme, missing upload field, catcher for bare 400/422 | 11 sections, invalid slug, `Invalid JSON: missing field 'brand' at line 1 column 2` |
| `UNAUTHORIZED` | 401 | `AuthError::MissingSession` | No or unknown session cookie on an admin endpoint |
| `SESSION_EXPIRED` | 401 | `AuthError::SessionExpired` | Cookie matches a session past `expires_at` |
| `INVALID_CREDENTIALS` | 401 | `AuthError::InvalidCredentials` | Wrong login password, or wrong current password on change-password (does **not** log you out) |
| `FORBIDDEN` | 403 | `AppError::Forbidden` | Cross-origin or `Sec-Fetch-Site: cross-site` write |
| `NOT_FOUND` | 404 | `AppError::NotFound(what)`, Diesel `NotFound`, unknown route | `"Revision not found."`, `/api/nope` |
| `CONFLICT` | 409 | Diesel unique violation | "Another project already uses this slug." / "…anchor id." / "That username is taken." |
| `PAYLOAD_TOO_LARGE` | 413 | `UploadError::TooLarge`, form/JSON over the Rocket limit | Upload bigger than `UPLOAD_MAX_MB`, JSON body over 2 MiB |
| `UNSUPPORTED_MEDIA_TYPE` | 415 | `AppError::UnsupportedMedia`, `UploadError::Unsupported` | Body not `application/json`, or an SVG/PDF upload |
| `RATE_LIMITED` | 429 | `AppError::RateLimited` / `AuthError::RateLimited` | More than `LOGIN_MAX_ATTEMPTS` failed logins in the window |
| `INTERNAL_ERROR` | 500 | `AppError::Internal` (anyhow, io, serde_json, `JoinError`, other Diesel/DB errors, template render failure) | Bug or unexpected failure. Details are only in the log. |
| `SERVICE_UNAVAILABLE` | 503 | `AppError::Unavailable` (`DbError::Connection`, closed connection, no pooled connection) | Database down |

The front end also creates two codes of its own (never sent by the server): `NETWORK_ERROR` and `BAD_RESPONSE`.

## How a failure becomes a response

| Situation | What happens |
|---|---|
| Handler returns `Err(AppError)` on `/api/*` | The `Responder` logs it once and renders the JSON contract with the right status |
| Handler returns `Err(AppError)` on a page | The error is stored in the request (`GuardFailure::set`) and Rocket calls the catcher with its status. The catcher logs it and renders the themed HTML page (`templates/pages/error.html.tera`) with the message and "Error ref: `<id>`". |
| Guard fails (`AdminSession`, `SameOrigin`, `JsonBody`) | Guards can only return a bare `Status`, so they store the rich `AppError` with `GuardFailure::set`. The catcher picks it up (`GuardFailure::take`), so you get `SESSION_EXPIRED` and not a generic 401. The stored error's status wins (e.g. 400 in place of Rocket's 422). |
| No route matched, or Rocket's own error | The catcher uses `ErrorCode::from_status` and the default message |
| 401 on an `/admin…` page | Redirects to `/admin` (the login screen) and doesn't render an error page |
| Error page template itself fails | Falls back to a plain built-in HTML page (still shows the Error ref) |

`is_api(path)` (`/api/…` or `/healthz`) decides JSON vs HTML, so a malformed body or an unknown endpoint never sends HTML to the admin JS.

### Logging rule

Each error is logged **exactly once**, at the boundary (the responder or the catcher):

- 5xx (`Internal`, `Unavailable`, or a catcher status ≥ 500): `tracing::error!` with `request_id`, method, path, status, `at` (source location) and the full `.context()` chain. It is **saved** to `logs/`.
- 4xx: `tracing::warn!` (console only).

Don't log an error in a service or repo and then return it too. See [logging.md](logging.md).

## Frontend handling (`static/shared/js/api.js`)

`apiFetch(url, { method, body })` is the only way the admin calls the server:

- Plain objects are sent as JSON with `Content-Type: application/json`. `FormData` is sent as multipart. It resolves to the success envelope.
- It throws an `ApiError { code, message, fields, requestId, status }` for anything that isn't `ok`:
  - fetch throws: `NETWORK_ERROR`, "Couldn't reach the server, your changes are not saved."
  - the body is not JSON: `BAD_RESPONSE`, with `requestId` taken from the `X-Request-Id` header
  - otherwise the server's `error` object
- On `UNAUTHORIZED` / `SESSION_EXPIRED` it calls the handler registered with `setAuthLostHandler`. `admin.js` shows the login form and **keeps unsaved edits in memory**.
- On save (`static/pages/admin/editor.js`): `VALIDATION_FAILED` shows each `fields[].message` next to its input (matched by `data-path`) and jumps to the first one. `NETWORK_ERROR`/`BAD_RESPONSE` also write the document to `localStorage`, and the editor offers to restore it on the next load.

### "Error ref" toast

`showError(err)` (`static/shared/js/toast.js`) shows `err.message` plus a line `Error ref: <request_id>`. The HTML error page shows the same id. When someone reports a bug, ask for this ref and find it in the log ([logging.md](logging.md#from-error-ref-to-log-line)).

## Lint rules

These are set in `src/lib.rs`:

- `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]`. They are allowed in `#[cfg(test)]` (and `clippy.toml` allows them in tests).
- No silently ignored results: no `let _ = fallible()` and no `.ok()` on real errors. Use `?`, handle the error, or log it with a comment explaining why ignoring it is safe.
- Use Diesel `.optional()` to tell "not found" from "failed". (The old app's `.ok()` turned DB errors into "no row", which overwrote content and accepted a default password.)
- Passwords, session tokens and file contents never go into error messages.

## Adding a new error

1. **New field problem?** Usually no new type is needed: `ValidationError::single("field.path", "Message.")`, or `add()` several and `into_result()`.
2. **New domain failure?** Add a variant to the area's enum (e.g. `UploadError`) and map it in that enum's `From<…> for AppError`.
3. **New HTTP-level case?** Add an `AppError` variant and update `status()`, `code()`, `public_message()` if needed, and `all_variants()` in the unit tests.
4. **New code?** Add it to `ErrorCode` (+ `as_str`, `from_status`, `default_message`), to the table above, and to the frontend if it needs special handling.
5. Add a test: a unit test in `src/error.rs` for the mapping, and an HTTP test in `tests/http.rs` for the response.
