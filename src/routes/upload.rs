//! `POST /api/admin/upload` (multipart, field `file`).

use rocket::form::{Errors, Form, FromForm};
use rocket::fs::TempFile;
use rocket::http::Status;
use rocket::tokio::io::AsyncReadExt;
use rocket::{post, routes, Route, State};
use serde::Serialize;

use crate::auth::AdminSession;
use crate::db::repo::UploadRepo;
use crate::db::Db;
use crate::error::{AppError, UploadError, ValidationError};
use crate::response::{ApiResponse, ApiResult};
use crate::services::images::{ImageIndex, ImageView};
use crate::services::uploads::{self, UploadSettings};

/// Routes in this module.
pub fn routes() -> Vec<Route> {
    routes![upload_image]
}

/// Multipart form.
#[derive(FromForm)]
pub struct UploadForm<'r> {
    /// The image.
    pub file: TempFile<'r>,
}

/// Upload response.
#[derive(Debug, Serialize)]
pub struct UploadResult {
    /// URL to store in content (the original).
    pub url: String,
    /// Thumbnail / size info for the admin.
    pub image: ImageView,
}

/// `POST /api/admin/upload`
#[post("/api/admin/upload", data = "<form>")]
pub async fn upload_image(
    admin: AdminSession,
    form: Result<Form<UploadForm<'_>>, Errors<'_>>,
    settings: &State<UploadSettings>,
    db: Db,
) -> ApiResult<UploadResult> {
    let form = form.map_err(|errs| {
        if errs.status() == Status::PayloadTooLarge {
            AppError::PayloadTooLarge
        } else {
            AppError::Validation(ValidationError::single(
                "file",
                "Choose an image file to upload.",
            ))
        }
    })?;
    let file = &form.file;
    if file.len() > settings.max_bytes {
        return Err(UploadError::TooLarge.into());
    }
    let name = file
        .raw_name()
        .map(|n| n.dangerous_unsafe_unsanitized_raw().as_str().to_string())
        .unwrap_or_default();

    let mut bytes = Vec::with_capacity(file.len() as usize);
    file.open().await?.read_to_end(&mut bytes).await?;

    let s = settings.inner().clone();
    let stored =
        rocket::tokio::task::spawn_blocking(move || uploads::store_upload(&s, &bytes, &name))
            .await??;

    let rows = (stored.upload.clone(), stored.variants.clone());
    let url = stored.upload.url.clone();
    let image = db
        .run(move |c| -> Result<ImageView, AppError> {
            c.upsert_upload(&rows.0, &rows.1)?;
            Ok(ImageIndex::load(c)?.view(&rows.0.url))
        })
        .await?;
    tracing::info!(user = %admin.username, %url, variants = stored.variants.len(), "image uploaded");
    Ok(ApiResponse::ok(UploadResult { url, image })
        .with_message("Image uploaded. Click Save Changes to use it.")
        .json())
}
