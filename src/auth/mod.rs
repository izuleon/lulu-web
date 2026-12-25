//! Authentication building blocks: password hashing, session tokens, the
//! [`AdminSession`] request guard, CSRF guards and login rate limiting.
//! The login / logout / change-password flows are in
//! [`crate::services::auth`].

pub mod guard;
pub mod password;
pub mod rate_limit;
pub mod token;

pub use guard::{AdminSession, JsonBody, SameOrigin};

/// Name of the session cookie.
pub const SESSION_COOKIE: &str = "hoopoe_session";
