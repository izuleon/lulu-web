//! The success envelope shared by every JSON endpoint.
//!
//! Errors use [`crate::error::ErrorEnvelope`] instead, so a client can always
//! check `ok` first.

use rocket::serde::json::Json;
use serde::Serialize;

/// `{ "ok": true, "message"?: "...", "data"?: ... }`
///
/// ```
/// use hoopoe_cms::response::ApiResponse;
///
/// let res = ApiResponse::ok(42).with_message("Saved");
/// let json = serde_json::to_value(&res).unwrap();
/// assert_eq!(json["ok"], true);
/// assert_eq!(json["data"], 42);
/// assert_eq!(json["message"], "Saved");
/// ```
#[derive(Debug, Serialize)]
pub struct ApiResponse<T: Serialize> {
    /// Always `true` (errors use `ErrorEnvelope`).
    pub ok: bool,
    /// Optional human-readable message, shown in the admin toast.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Optional payload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<T>,
}

impl<T: Serialize> ApiResponse<T> {
    /// Success with data.
    pub fn ok(data: T) -> Self {
        ApiResponse {
            ok: true,
            message: None,
            data: Some(data),
        }
    }

    /// Adds a message.
    pub fn with_message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Wraps in Rocket's `Json` responder.
    pub fn json(self) -> Json<Self> {
        Json(self)
    }
}

impl ApiResponse<()> {
    /// Success with only a message.
    ///
    /// ```
    /// let res = hoopoe_cms::response::ApiResponse::message("Logged out");
    /// assert_eq!(serde_json::to_string(&res).unwrap(), r#"{"ok":true,"message":"Logged out"}"#);
    /// ```
    pub fn message(message: impl Into<String>) -> Self {
        ApiResponse {
            ok: true,
            message: Some(message.into()),
            data: None,
        }
    }
}

/// What every JSON handler returns.
pub type ApiResult<T> = Result<Json<ApiResponse<T>>, crate::error::AppError>;
