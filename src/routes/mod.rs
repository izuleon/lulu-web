//! HTTP routes. Handlers are thin: parse input, call a service, return
//! `ApiResult<T>` (JSON) or rendered HTML. No SQL here.

use rocket::{Catcher, Route};

pub mod admin;
pub mod catchers;
pub mod pages;
pub mod public;
pub mod upload;

/// Every route, mounted at `/`.
pub fn all() -> Vec<Route> {
    let mut r = Vec::new();
    r.extend(public::routes());
    r.extend(admin::routes());
    r.extend(upload::routes());
    r.extend(pages::routes());
    r
}

/// Every catcher.
pub fn catchers() -> Vec<Catcher> {
    catchers::all()
}
