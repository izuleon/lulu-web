//! Response-header fairings: security headers and cache headers.

use rocket::fairing::{Fairing, Info, Kind};
use rocket::http::Header;
use rocket::{Request, Response};

/// Content-Security-Policy: only self, the Bootstrap CDN and Google Fonts.
///
/// `style-src 'unsafe-inline'` is needed for `style="…"` attributes that
/// Bootstrap's JS and a few templates set; scripts are never inline.
pub const CSP: &str = "default-src 'self'; \
    script-src 'self' https://cdn.jsdelivr.net; \
    style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net https://fonts.googleapis.com; \
    font-src 'self' https://fonts.gstatic.com https://cdn.jsdelivr.net; \
    img-src 'self' data: https:; \
    connect-src 'self'; \
    frame-ancestors 'none'; \
    base-uri 'self'; \
    form-action 'self'; \
    object-src 'none'";

/// Adds security headers to every response and long-lived cache headers to
/// `/uploads/*` (file names are UUIDs, so they never change).
pub struct SecurityHeaders {
    /// Send `Strict-Transport-Security` (only once HTTPS is confirmed).
    pub hsts: bool,
}

#[rocket::async_trait]
impl Fairing for SecurityHeaders {
    fn info(&self) -> Info {
        Info {
            name: "Security + cache headers",
            kind: Kind::Response,
        }
    }

    async fn on_response<'r>(&self, req: &'r Request<'_>, res: &mut Response<'r>) {
        res.adjoin_header(Header::new("Content-Security-Policy", CSP));
        res.set_header(Header::new("X-Content-Type-Options", "nosniff"));
        res.set_header(Header::new(
            "Referrer-Policy",
            "strict-origin-when-cross-origin",
        ));
        res.set_header(Header::new("X-Frame-Options", "DENY"));
        if self.hsts {
            res.set_header(Header::new(
                "Strict-Transport-Security",
                "max-age=31536000; includeSubDomains",
            ));
        }

        let path = req.uri().path();
        if res.status().class().is_success() {
            if path.starts_with("/uploads/") {
                res.set_header(Header::new(
                    "Cache-Control",
                    "public, max-age=31536000, immutable",
                ));
            } else if path.starts_with("/static/") {
                // Not fingerprinted, so keep it short.
                res.set_header(Header::new("Cache-Control", "public, max-age=3600"));
            } else if path.starts_with("/api/") || path.starts_with("/admin") {
                res.set_header(Header::new("Cache-Control", "no-store"));
            }
        }
    }
}
