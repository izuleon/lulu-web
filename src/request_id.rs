//! Per-request ID.
//!
//! Every request gets a short random ID. It is returned in the
//! `X-Request-Id` response header, included in every JSON error body, shown
//! in the admin error toast ("Error ref: …") and written on every saved
//! error-log line, so a user's bug report can be matched to a log line.

use rocket::fairing::{Fairing, Info, Kind};
use rocket::http::Header;
use rocket::request::{FromRequest, Outcome};
use rocket::{Data, Request, Response};

/// The ID of the current request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestId(String);

impl RequestId {
    fn generate() -> Self {
        // 12 hex chars is plenty to find a line in a small site's log.
        let id = uuid::Uuid::new_v4().simple().to_string();
        RequestId(id[..12].to_string())
    }

    /// The ID for `req` (created on first use).
    pub fn of<'a>(req: &'a Request<'_>) -> &'a RequestId {
        req.local_cache(RequestId::generate)
    }

    /// The ID as a string.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for RequestId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[rocket::async_trait]
impl<'r> FromRequest<'r> for &'r RequestId {
    type Error = std::convert::Infallible;
    async fn from_request(req: &'r Request<'_>) -> Outcome<Self, Self::Error> {
        Outcome::Success(RequestId::of(req))
    }
}

/// Fairing that assigns the ID and adds the `X-Request-Id` header.
pub struct RequestIdFairing;

#[rocket::async_trait]
impl Fairing for RequestIdFairing {
    fn info(&self) -> Info {
        Info {
            name: "Request ID",
            kind: Kind::Request | Kind::Response,
        }
    }

    async fn on_request(&self, req: &mut Request<'_>, _: &mut Data<'_>) {
        let _ = RequestId::of(req); // infallible: just initialises the cache
    }

    async fn on_response<'r>(&self, req: &'r Request<'_>, res: &mut Response<'r>) {
        res.set_header(Header::new(
            "X-Request-Id",
            RequestId::of(req).as_str().to_string(),
        ));
    }
}
