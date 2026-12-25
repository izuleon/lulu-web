//! Upload pipeline and image maintenance.
//!
//! On upload (run inside `spawn_blocking`):
//!
//! 1. size limit (`UPLOAD_MAX_MB`) and **type sniffing from the bytes**
//!    (JPEG, PNG, WebP, GIF only — SVG is always blocked: it can carry
//!    scripts);
//! 2. pixel limit (`IMAGE_MAX_PIXELS`) checked from the header *before*
//!    decoding (decompression-bomb guard);
//! 3. the **original** is stored untouched in `uploads/originals/<uuid>.<ext>`;
//! 4. EXIF orientation is applied, then lossy **WebP variants** are encoded
//!    at [`VARIANT_WIDTHS`] (never upscaled) into
//!    `uploads/variants/<stem>-<width>.webp`. Re-encoding from pixels drops
//!    all EXIF metadata (GPS etc.) from the variants;
//! 5. GIFs are kept as-is with no variants (animation).
//!
//! `hoopoe-cms images regenerate` runs step 4 for every existing file and
//! `hoopoe-cms images orphans` finds files no content refers to. See
//! `context/images.md`.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};

use crate::db::models::{NewUpload, NewVariant};
use crate::db::repo::{ContentRepo, RevisionRepo, UploadRepo};
use crate::error::UploadError;
use crate::models::SiteContent;

/// Widths of the generated WebP variants.
pub const VARIANT_WIDTHS: &[u32] = &[480, 960, 1600, 2400];
/// Lossy WebP quality (0–100).
pub const WEBP_QUALITY: f32 = 80.0;
/// Where originals of new uploads go (inside `UPLOADS_DIR`).
pub const ORIGINALS_DIR: &str = "originals";
/// Where variants go (inside `UPLOADS_DIR`).
pub const VARIANTS_DIR: &str = "variants";

/// Limits and paths for the pipeline.
#[derive(Debug, Clone)]
pub struct UploadSettings {
    /// `UPLOADS_DIR`
    pub uploads_dir: PathBuf,
    /// `UPLOAD_MAX_MB` in bytes.
    pub max_bytes: u64,
    /// `IMAGE_MAX_PIXELS`
    pub max_pixels: u64,
}

impl UploadSettings {
    /// From the app config.
    pub fn from_config(cfg: &crate::config::AppConfig) -> Self {
        UploadSettings {
            uploads_dir: cfg.uploads_dir.clone(),
            max_bytes: cfg.upload_max_bytes(),
            max_pixels: cfg.image_max_pixels,
        }
    }
}

/// Allowed image types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    /// image/jpeg
    Jpeg,
    /// image/png
    Png,
    /// image/webp
    Webp,
    /// image/gif (kept as-is, no variants)
    Gif,
}

impl ImageKind {
    /// Sniffs the type from the file's bytes (the client's file name and
    /// `Content-Type` are not trusted).
    pub fn detect(bytes: &[u8]) -> Result<Self, UploadError> {
        match image::guess_format(bytes) {
            Ok(ImageFormat::Jpeg) => Ok(ImageKind::Jpeg),
            Ok(ImageFormat::Png) => Ok(ImageKind::Png),
            Ok(ImageFormat::WebP) => Ok(ImageKind::Webp),
            Ok(ImageFormat::Gif) => Ok(ImageKind::Gif),
            Ok(other) => Err(UploadError::Unsupported(
                format!("{other:?}").to_lowercase(),
            )),
            Err(_) => {
                let head = String::from_utf8_lossy(&bytes[..bytes.len().min(512)]).to_lowercase();
                if head.contains("<svg") || head.contains("<?xml") {
                    Err(UploadError::Unsupported("svg".into()))
                } else {
                    Err(UploadError::Unsupported("unknown".into()))
                }
            }
        }
    }

    /// File extension used when storing.
    pub fn ext(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "jpg",
            ImageKind::Png => "png",
            ImageKind::Webp => "webp",
            ImageKind::Gif => "gif",
        }
    }

    /// MIME type.
    pub fn mime(self) -> &'static str {
        match self {
            ImageKind::Jpeg => "image/jpeg",
            ImageKind::Png => "image/png",
            ImageKind::Webp => "image/webp",
            ImageKind::Gif => "image/gif",
        }
    }

    fn format(self) -> ImageFormat {
        match self {
            ImageKind::Jpeg => ImageFormat::Jpeg,
            ImageKind::Png => ImageFormat::Png,
            ImageKind::Webp => ImageFormat::WebP,
            ImageKind::Gif => ImageFormat::Gif,
        }
    }
}

/// Extension whitelist for a client-provided file name (first, cheap check;
/// the bytes are sniffed afterwards anyway).
pub fn extension_allowed(file_name: &str) -> bool {
    let ext = Path::new(file_name)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase());
    matches!(
        ext.as_deref(),
        None | Some("jpg" | "jpeg" | "png" | "webp" | "gif")
    )
}

/// A stored file plus its variants, ready for [`UploadRepo::upsert_upload`].
#[derive(Debug, Clone)]
pub struct StoredImage {
    /// The `uploads` row.
    pub upload: NewUpload,
    /// The `upload_variants` rows.
    pub variants: Vec<NewVariant>,
}

/// Reads width/height from the header without decoding the pixels and
/// enforces the pixel limit.
pub fn check_dimensions(
    bytes: &[u8],
    kind: ImageKind,
    max_pixels: u64,
) -> Result<(u32, u32), UploadError> {
    let reader = ImageReader::with_format(Cursor::new(bytes), kind.format());
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| UploadError::Corrupt(e.to_string()))?;
    if u64::from(w) * u64::from(h) > max_pixels || w > 30_000 || h > 30_000 {
        return Err(UploadError::TooManyPixels {
            width: w,
            height: h,
        });
    }
    Ok((w, h))
}

/// Decodes with limits and applies the EXIF orientation.
fn decode_oriented(
    bytes: &[u8],
    kind: ImageKind,
    max_pixels: u64,
) -> Result<DynamicImage, UploadError> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), kind.format());
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(max_pixels.saturating_mul(8)); // generous for RGBA16
    reader.limits(limits);
    let mut decoder = reader
        .into_decoder()
        .map_err(|e| UploadError::Corrupt(e.to_string()))?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img =
        DynamicImage::from_decoder(decoder).map_err(|e| UploadError::Corrupt(e.to_string()))?;
    img.apply_orientation(orientation);
    Ok(img)
}

/// Encodes WebP variants of `img` into `uploads_dir/variants/<stem>-<w>.webp`.
/// Widths larger than the image are skipped (never upscale); an image
/// narrower than the smallest width gets a single variant at its own width.
pub fn write_variants(
    uploads_dir: &Path,
    img: &DynamicImage,
    stem: &str,
) -> Result<Vec<NewVariant>, UploadError> {
    let dir = uploads_dir.join(VARIANTS_DIR);
    fs::create_dir_all(&dir)?;

    let (ow, oh) = (img.width(), img.height());
    let mut widths: Vec<u32> = VARIANT_WIDTHS
        .iter()
        .copied()
        .filter(|w| *w <= ow)
        .collect();
    if widths.is_empty() {
        widths.push(ow);
    }

    let mut out = Vec::with_capacity(widths.len());
    for w in widths {
        let h = ((u64::from(oh) * u64::from(w)) / u64::from(ow.max(1))).max(1) as u32;
        let resized = if w == ow {
            img.clone()
        } else {
            img.resize_exact(w, h, FilterType::Lanczos3)
        };
        let encoded = if resized.color().has_alpha() {
            let buf = resized.to_rgba8();
            webp::Encoder::from_rgba(buf.as_raw(), w, h)
                .encode_simple(false, WEBP_QUALITY)
                .map(|m| m.to_vec())
        } else {
            let buf = resized.to_rgb8();
            webp::Encoder::from_rgb(buf.as_raw(), w, h)
                .encode_simple(false, WEBP_QUALITY)
                .map(|m| m.to_vec())
        }
        .map_err(|e| UploadError::Encode(format!("{e:?}")))?;

        let rel = format!("{VARIANTS_DIR}/{stem}-{w}.webp");
        fs::write(uploads_dir.join(&rel), &encoded)?;
        out.push(NewVariant {
            format: "webp".into(),
            width: w as i32,
            height: h as i32,
            path: rel,
            size_bytes: encoded.len() as i64,
        });
    }
    Ok(out)
}

/// Full pipeline for a new upload. On any failure nothing is left on disk.
pub fn store_upload(
    settings: &UploadSettings,
    bytes: &[u8],
    original_filename: &str,
) -> Result<StoredImage, UploadError> {
    if bytes.len() as u64 > settings.max_bytes {
        return Err(UploadError::TooLarge);
    }
    if !extension_allowed(original_filename) {
        let ext = Path::new(original_filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("unknown")
            .to_ascii_lowercase();
        return Err(UploadError::Unsupported(ext));
    }
    let kind = ImageKind::detect(bytes)?;
    let (w, h) = check_dimensions(bytes, kind, settings.max_pixels)?;

    let stem = uuid::Uuid::new_v4().to_string();
    let rel = format!("{ORIGINALS_DIR}/{stem}.{}", kind.ext());
    let dest = settings.uploads_dir.join(&rel);
    fs::create_dir_all(settings.uploads_dir.join(ORIGINALS_DIR))?;
    fs::write(&dest, bytes)?;

    let result = (|| {
        if kind == ImageKind::Gif {
            return Ok(((w, h), vec![]));
        }
        let img = decode_oriented(bytes, kind, settings.max_pixels)?;
        let dims = (img.width(), img.height());
        let variants = write_variants(&settings.uploads_dir, &img, &stem)?;
        Ok::<_, UploadError>((dims, variants))
    })();

    match result {
        Ok(((w, h), variants)) => Ok(StoredImage {
            upload: NewUpload {
                url: format!("/uploads/{rel}"),
                original_filename: sanitize_original_name(original_filename),
                stored_path: rel,
                mime: kind.mime().into(),
                width: Some(w as i32),
                height: Some(h as i32),
                size_bytes: bytes.len() as i64,
            },
            variants,
        }),
        Err(e) => {
            if let Err(rm) = fs::remove_file(&dest) {
                tracing::warn!("could not remove failed upload {}: {rm}", dest.display());
            }
            Err(e)
        }
    }
}

/// Keeps only the last path component and printable characters, for display.
fn sanitize_original_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    base.chars().filter(|c| !c.is_control()).take(200).collect()
}

/// Runs the variant step for a file that is already in `uploads_dir`
/// (`rel_path` like `hero-portrait.png` or `originals/<uuid>.png`). The file
/// itself is not moved or changed.
pub fn process_existing(
    settings: &UploadSettings,
    rel_path: &str,
) -> Result<StoredImage, UploadError> {
    let path = settings.uploads_dir.join(rel_path);
    let bytes = fs::read(&path)?;
    let kind = ImageKind::detect(&bytes)?;
    let (mut w, mut h) = check_dimensions(&bytes, kind, settings.max_pixels)?;
    let stem = variant_stem(rel_path);
    let variants = if kind == ImageKind::Gif {
        vec![]
    } else {
        let img = decode_oriented(&bytes, kind, settings.max_pixels)?;
        w = img.width();
        h = img.height();
        write_variants(&settings.uploads_dir, &img, &stem)?
    };
    let file_name = Path::new(rel_path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(rel_path)
        .to_string();
    Ok(StoredImage {
        upload: NewUpload {
            url: format!("/uploads/{}", rel_path.replace('\\', "/")),
            original_filename: file_name,
            stored_path: rel_path.replace('\\', "/"),
            mime: kind.mime().into(),
            width: Some(w as i32),
            height: Some(h as i32),
            size_bytes: bytes.len() as i64,
        },
        variants,
    })
}

/// `originals/<uuid>.png` → `<uuid>`; `ek-lime-cover.png` → `ek-lime-cover`.
pub fn variant_stem(rel_path: &str) -> String {
    let p = Path::new(rel_path);
    p.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image")
        .to_string()
}

/// Image files in `uploads_dir` (top level and `originals/`), as relative
/// paths with `/` separators. Variants are not included.
pub fn list_source_files(uploads_dir: &Path) -> std::io::Result<Vec<String>> {
    let mut out = Vec::new();
    for (sub, prefix) in [
        (uploads_dir.to_path_buf(), ""),
        (uploads_dir.join(ORIGINALS_DIR), "originals/"),
    ] {
        if !sub.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&sub)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            out.push(format!("{prefix}{name}"));
        }
    }
    out.sort();
    Ok(out)
}

/// Summary of a `regenerate` run.
#[derive(Debug, Default)]
pub struct RegenerateReport {
    /// Files processed.
    pub processed: usize,
    /// Files skipped (`--missing-only` and already complete).
    pub skipped: usize,
    /// `(path, error)` for files that failed.
    pub failed: Vec<(String, String)>,
}

/// `hoopoe-cms images regenerate [--missing-only]`. Safe to re-run.
pub fn regenerate<R: UploadRepo + ?Sized>(
    repo: &mut R,
    settings: &UploadSettings,
    missing_only: bool,
    mut progress: impl FnMut(&str),
) -> anyhow::Result<RegenerateReport> {
    let mut report = RegenerateReport::default();
    let known = repo.list_uploads()?;
    for rel in list_source_files(&settings.uploads_dir)? {
        let url = format!("/uploads/{rel}");
        if missing_only {
            let complete = known.iter().any(|(u, vars)| {
                u.url == url
                    && (u.mime == "image/gif" || !vars.is_empty())
                    && vars
                        .iter()
                        .all(|v| settings.uploads_dir.join(&v.path).is_file())
            });
            if complete {
                report.skipped += 1;
                continue;
            }
        }
        progress(&rel);
        match process_existing(settings, &rel) {
            Ok(stored) => {
                repo.upsert_upload(&stored.upload, &stored.variants)?;
                report.processed += 1;
            }
            Err(e) => report.failed.push((rel, e.to_string())),
        }
    }
    Ok(report)
}

/// Every `/uploads/...` string referenced by current content or any stored
/// revision.
pub fn referenced_urls<R: ContentRepo + RevisionRepo + ?Sized>(
    repo: &mut R,
) -> anyhow::Result<HashSet<String>> {
    let mut set = HashSet::new();
    if let Some(c) = repo.load_site()? {
        set.extend(c.image_urls().into_iter().map(String::from));
    }
    for rev in repo.list_revisions(i64::MAX)? {
        collect_upload_strings(&rev.snapshot, &mut set);
    }
    Ok(set)
}

fn collect_upload_strings(v: &serde_json::Value, out: &mut HashSet<String>) {
    match v {
        serde_json::Value::String(s) if s.starts_with("/uploads/") => {
            out.insert(s.clone());
        }
        serde_json::Value::Array(a) => a.iter().for_each(|x| collect_upload_strings(x, out)),
        serde_json::Value::Object(o) => o.values().for_each(|x| collect_upload_strings(x, out)),
        _ => {}
    }
}

/// Result of an orphan scan.
#[derive(Debug, Default)]
pub struct OrphanReport {
    /// Files (relative to `UPLOADS_DIR`) not referenced anywhere, including
    /// variants of orphaned or unknown files.
    pub files: BTreeSet<String>,
    /// `uploads` row ids whose URL is not referenced.
    pub rows: Vec<(i32, String)>,
    /// Unreferenced files directly in `UPLOADS_DIR` (pre-rebuild uploads,
    /// some tracked in git). Reported but **never deleted** automatically:
    /// removing a git-tracked file on the server would show up as a local
    /// change and fight the next `git pull`. Delete them by hand if needed.
    pub legacy_files: BTreeSet<String>,
}

/// `hoopoe-cms images orphans [--delete]`.
pub fn find_orphans<R: ContentRepo + RevisionRepo + UploadRepo + ?Sized>(
    repo: &mut R,
    uploads_dir: &Path,
) -> anyhow::Result<OrphanReport> {
    let referenced = referenced_urls(repo)?;
    let uploads = repo.list_uploads()?;
    let mut report = OrphanReport::default();

    let mut live_variants: HashSet<String> = HashSet::new();
    for (u, vars) in &uploads {
        if referenced.contains(&u.url) {
            live_variants.extend(vars.iter().map(|v| v.path.clone()));
        } else {
            report.rows.push((u.id, u.url.clone()));
        }
    }
    for rel in list_source_files(uploads_dir)? {
        if !referenced.contains(&format!("/uploads/{rel}")) {
            if rel.contains('/') {
                report.files.insert(rel);
            } else {
                report.legacy_files.insert(rel);
            }
        }
    }
    let vdir = uploads_dir.join(VARIANTS_DIR);
    if vdir.is_dir() {
        for entry in fs::read_dir(&vdir)? {
            let entry = entry?;
            let rel = format!("{VARIANTS_DIR}/{}", entry.file_name().to_string_lossy());
            if !live_variants.contains(&rel) {
                report.files.insert(rel);
            }
        }
    }
    Ok(report)
}

/// Deletes what [`find_orphans`] found.
pub fn delete_orphans<R: UploadRepo + ?Sized>(
    repo: &mut R,
    uploads_dir: &Path,
    report: &OrphanReport,
) -> anyhow::Result<()> {
    for (id, _) in &report.rows {
        repo.delete_upload(*id)?;
    }
    for rel in &report.files {
        let p = uploads_dir.join(rel);
        fs::remove_file(&p)
            .map_err(|e| anyhow::anyhow!("failed to delete {}: {e}", p.display()))?;
    }
    Ok(())
}

/// Missing local files referenced by `content` (for restore warnings).
pub fn missing_files(content: &SiteContent, uploads_dir: &Path) -> Vec<String> {
    let mut seen = HashSet::new();
    content
        .image_urls()
        .into_iter()
        .filter_map(|u| u.strip_prefix("/uploads/").map(|rel| (u, rel)))
        .filter(|(_, rel)| !rel.contains("..") && !uploads_dir.join(rel).is_file())
        .filter(|(u, _)| seen.insert(u.to_string()))
        .map(|(u, _)| u.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb, RgbImage};

    fn settings(dir: &Path) -> UploadSettings {
        UploadSettings {
            uploads_dir: dir.to_path_buf(),
            max_bytes: 25 * 1024 * 1024,
            max_pixels: 60_000_000,
        }
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img: RgbImage =
            ImageBuffer::from_fn(w, h, |x, y| Rgb([(x % 255) as u8, (y % 255) as u8, 90]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// A JPEG with an EXIF APP1 segment saying "rotate 90° CW" (orientation 6)
    /// and a GPS-ish marker string we can search for.
    fn jpeg_with_exif_orientation(w: u32, h: u32) -> Vec<u8> {
        let img: RgbImage = ImageBuffer::from_fn(w, h, |x, _| Rgb([(x % 255) as u8, 10, 10]));
        let mut jpg = Cursor::new(Vec::new());
        img.write_to(&mut jpg, ImageFormat::Jpeg).unwrap();
        let jpg = jpg.into_inner();

        // TIFF header (big endian) + IFD0 with 1 entry: 0x0112 SHORT 1 = 6.
        let mut tiff = vec![b'M', b'M', 0, 42, 0, 0, 0, 8];
        tiff.extend_from_slice(&[0, 1]); // 1 entry
        tiff.extend_from_slice(&[0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0]);
        tiff.extend_from_slice(&[0, 0, 0, 0]); // next IFD
        tiff.extend_from_slice(b"SECRET-GPS-MARKER");
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);
        let len = (app1.len() + 2) as u16;

        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpg[2..]); // skip original SOI
        out
    }

    #[test]
    fn large_png_gets_variants_without_upscaling() {
        let tmp = tempfile::tempdir().unwrap();
        let stored = store_upload(&settings(tmp.path()), &png(1700, 850), "big.PNG").unwrap();
        let widths: Vec<i32> = stored.variants.iter().map(|v| v.width).collect();
        assert_eq!(
            widths,
            [480, 960, 1600],
            "2400 must not be generated (no upscaling)"
        );
        assert_eq!(stored.variants[0].height, 240);
        assert!(stored.upload.url.starts_with("/uploads/originals/"));
        assert!(stored.upload.url.ends_with(".png"));
        assert_eq!(stored.upload.width, Some(1700));
        for v in &stored.variants {
            let bytes = fs::read(tmp.path().join(&v.path)).unwrap();
            assert_eq!(image::guess_format(&bytes).unwrap(), ImageFormat::WebP);
        }
        assert!(tmp.path().join(&stored.upload.stored_path).is_file());
    }

    #[test]
    fn small_image_gets_one_variant_at_own_width() {
        let tmp = tempfile::tempdir().unwrap();
        let stored = store_upload(&settings(tmp.path()), &png(300, 200), "s.png").unwrap();
        assert_eq!(stored.variants.len(), 1);
        assert_eq!(stored.variants[0].width, 300);
    }

    #[test]
    fn exif_orientation_is_applied_and_metadata_stripped() {
        let tmp = tempfile::tempdir().unwrap();
        let bytes = jpeg_with_exif_orientation(600, 300);
        assert!(bytes.windows(17).any(|w| w == b"SECRET-GPS-MARKER"));
        let stored = store_upload(&settings(tmp.path()), &bytes, "photo.jpg").unwrap();
        // Rotated 90°: 600x300 becomes 300x600.
        assert_eq!(
            (stored.upload.width, stored.upload.height),
            (Some(300), Some(600))
        );
        let v = &stored.variants[0];
        assert_eq!((v.width, v.height), (300, 600));
        let vbytes = fs::read(tmp.path().join(&v.path)).unwrap();
        assert!(
            !vbytes.windows(4).any(|w| w == b"Exif"),
            "EXIF leaked into variant"
        );
        assert!(!vbytes.windows(17).any(|w| w == b"SECRET-GPS-MARKER"));
        // The original is kept untouched.
        let orig = fs::read(tmp.path().join(&stored.upload.stored_path)).unwrap();
        assert_eq!(orig, bytes);
    }

    #[test]
    fn svg_and_unknown_types_are_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
        assert!(matches!(
            store_upload(&settings(tmp.path()), svg, "x.png"),
            Err(UploadError::Unsupported(s)) if s == "svg"
        ));
        assert!(matches!(
            store_upload(&settings(tmp.path()), &png(10, 10), "x.svg"),
            Err(UploadError::Unsupported(_))
        ));
        assert!(matches!(
            store_upload(&settings(tmp.path()), b"hello world", "x.jpg"),
            Err(UploadError::Unsupported(_))
        ));
        assert!(
            list_source_files(tmp.path()).unwrap().is_empty(),
            "nothing left on disk"
        );
    }

    #[test]
    fn oversized_and_too_many_pixels_are_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = settings(tmp.path());
        s.max_bytes = 100;
        assert!(matches!(
            store_upload(&s, &png(50, 50), "a.png"),
            Err(UploadError::TooLarge)
        ));
        let mut s = settings(tmp.path());
        s.max_pixels = 1000;
        assert!(matches!(
            store_upload(&s, &png(50, 50), "a.png"),
            Err(UploadError::TooManyPixels {
                width: 50,
                height: 50
            })
        ));
    }

    #[test]
    fn gif_is_kept_without_variants() {
        let tmp = tempfile::tempdir().unwrap();
        let img: RgbImage = ImageBuffer::from_fn(20, 10, |_, _| Rgb([1, 2, 3]));
        let mut gif = Cursor::new(Vec::new());
        img.write_to(&mut gif, ImageFormat::Gif).unwrap();
        let stored = store_upload(&settings(tmp.path()), gif.get_ref(), "a.gif").unwrap();
        assert!(stored.variants.is_empty());
        assert_eq!(stored.upload.mime, "image/gif");
    }

    #[test]
    fn original_name_is_sanitized() {
        assert_eq!(sanitize_original_name("../../etc/passwd"), "passwd");
        assert_eq!(sanitize_original_name("C:\\x\\photo.jpg"), "photo.jpg");
    }

    #[test]
    fn process_existing_is_idempotent() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("legacy.png"), png(1000, 500)).unwrap();
        let a = process_existing(&settings(tmp.path()), "legacy.png").unwrap();
        let b = process_existing(&settings(tmp.path()), "legacy.png").unwrap();
        assert_eq!(a.upload.url, "/uploads/legacy.png");
        assert_eq!(a.variants, b.variants);
        assert_eq!(a.variants[0].path, "variants/legacy-480.webp");
    }

    #[test]
    fn missing_files_lists_only_absent_local_uploads() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("here.png"), b"x").unwrap();
        let mut c = SiteContent::placeholder();
        c.hero.image = "/uploads/here.png".into();
        c.sections.push(crate::models::DynamicSection {
            id: "w".into(),
            section_type: "works".into(),
            works: vec![crate::models::WorkItem {
                cover_image: "/uploads/gone.png".into(),
                images: vec![
                    "https://example.com/x.png".into(),
                    "/uploads/gone.png".into(),
                ],
                ..Default::default()
            }],
            ..Default::default()
        });
        assert_eq!(missing_files(&c, tmp.path()), ["/uploads/gone.png"]);
    }
}
