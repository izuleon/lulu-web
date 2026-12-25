//! Logging setup.
//!
//! **Rule: only `ERROR` is saved.** Two layers:
//!
//! * **Saved error log** — hard-filtered to `ERROR` (no env var can make it
//!   save more), written to `logs/error.<YYYY-MM-DD>.log`, rotated daily,
//!   `LOG_RETENTION_DAYS` files kept, non-blocking writer.
//! * **Console** — level from `LOG_LEVEL` / `RUST_LOG` (default `info` in
//!   development, `error` in production, because journald saves stdout).
//!
//! See `context/logging.md` for what is logged at which level.

use std::fs;
use std::io::Write as _;
use std::path::Path;

use anyhow::Context as _;
use tracing::level_filters::LevelFilter;
use tracing::Subscriber;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder as RollingBuilder, Rotation};
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::time::FormatTime;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

use crate::config::{AppConfig, LogFormat};

/// Keeps the background log writer alive; drop it only at exit (dropping it
/// flushes pending lines).
pub struct LoggingGuard {
    _file: WorkerGuard,
}

/// Local-time timestamps (`2026-12-25T14:03:11.123+07:00`).
#[derive(Debug, Clone, Copy, Default)]
pub struct LocalTime;

impl FormatTime for LocalTime {
    fn format_time(&self, w: &mut Writer<'_>) -> std::fmt::Result {
        write!(
            w,
            "{}",
            chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%.3f%:z")
        )
    }
}

/// The saved-error-log layer for any writer. Always filtered to `ERROR`.
///
/// Public so the filter can be tested with an in-memory writer.
pub fn error_file_layer<S, W>(writer: W, format: LogFormat) -> Box<dyn Layer<S> + Send + Sync>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    W: for<'w> MakeWriter<'w> + Send + Sync + 'static,
{
    let base = tracing_subscriber::fmt::layer()
        .with_writer(writer)
        .with_ansi(false)
        .with_timer(LocalTime)
        .with_target(true)
        .with_file(true)
        .with_line_number(true);
    match format {
        LogFormat::Pretty => base.with_filter(file_filter()).boxed(),
        LogFormat::Json => base
            .json()
            .flatten_event(true)
            .with_filter(file_filter())
            .boxed(),
    }
}

/// `ERROR` only, minus Rocket's own log lines (forwarded through the `log`
/// crate). Rocket reports "No matching routes" (a plain 404) at error
/// level; our catchers and [`crate::error::AppError`] already log every
/// real failure once, with a request id, so Rocket's copy would only be
/// noise in the file the owner reads.
fn file_filter() -> Targets {
    Targets::new()
        .with_default(LevelFilter::ERROR)
        .with_target("rocket", LevelFilter::OFF)
        .with_target("_", LevelFilter::OFF)
}

/// Console filter: `LOG_LEVEL`, plus Rocket's per-request chatter capped at
/// `warn` unless `LOG_LEVEL` mentions `rocket` itself.
fn console_directives(log_level: &str) -> String {
    if log_level.contains("rocket") {
        log_level.to_owned()
    } else {
        format!("{log_level},rocket=warn,_=warn")
    }
}

/// Creates `dir` and checks we can write to it, with a clear error if not.
pub fn ensure_writable_dir(dir: &Path) -> anyhow::Result<()> {
    fs::create_dir_all(dir)
        .with_context(|| format!("failed to create log directory {}", dir.display()))?;
    let probe = dir.join(".write-test");
    fs::File::create(&probe)
        .and_then(|mut f| f.write_all(b"ok"))
        .with_context(|| format!("log directory {} is not writable", dir.display()))?;
    fs::remove_file(&probe).with_context(|| format!("failed to clean up {}", probe.display()))?;
    Ok(())
}

/// Initialises tracing once for the process. Returns a guard that must be
/// kept alive until exit.
pub fn init(cfg: &AppConfig) -> anyhow::Result<LoggingGuard> {
    ensure_writable_dir(&cfg.logs_dir)?;

    let appender = RollingBuilder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("error")
        .filename_suffix("log")
        .max_log_files(cfg.log_retention_days.max(1))
        .build(&cfg.logs_dir)
        .with_context(|| format!("failed to open error log in {}", cfg.logs_dir.display()))?;
    let (writer, guard) = tracing_appender::non_blocking(appender);

    let console_filter = EnvFilter::try_new(console_directives(&cfg.log_level))
        .with_context(|| format!("invalid LOG_LEVEL `{}`", cfg.log_level))?;
    let console = tracing_subscriber::fmt::layer()
        .with_timer(LocalTime)
        .with_target(false)
        .with_filter(console_filter);

    tracing_subscriber::registry()
        .with(console)
        .with(error_file_layer(writer, cfg.log_format))
        .try_init()
        .context("failed to initialise logging")?;

    Ok(LoggingGuard { _file: guard })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct MemWriter(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for MemWriter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    impl<'a> MakeWriter<'a> for MemWriter {
        type Writer = MemWriter;
        fn make_writer(&'a self) -> Self::Writer {
            self.clone()
        }
    }

    fn capture(format: LogFormat, f: impl FnOnce()) -> String {
        let mem = MemWriter::default();
        let subscriber = tracing_subscriber::registry().with(error_file_layer(mem.clone(), format));
        tracing::subscriber::with_default(subscriber, f);
        let bytes = mem.0.lock().unwrap().clone();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn only_errors_are_saved() {
        let out = capture(LogFormat::Pretty, || {
            tracing::trace!("trace-line");
            tracing::debug!("debug-line");
            tracing::info!("info-line");
            tracing::warn!("warn-line");
        });
        assert!(out.is_empty(), "non-error events were saved: {out}");

        let out = capture(LogFormat::Pretty, || {
            tracing::error!(request_id = "abc123", "boom happened");
        });
        assert!(out.contains("boom happened"));
        assert!(out.contains("request_id=\"abc123\"") || out.contains("request_id=abc123"));
        assert!(out.contains("ERROR"));
        assert!(
            out.contains("logging.rs"),
            "should include source file: {out}"
        );
    }

    #[test]
    fn rocket_404_noise_is_not_saved() {
        let out = capture(LogFormat::Pretty, || {
            tracing::error!(target: "rocket::server", "No matching routes for GET /nope.");
            tracing::error!(target: "_", "indented rocket line");
        });
        assert!(out.is_empty(), "rocket lines were saved: {out}");
    }

    #[test]
    fn console_caps_rocket_unless_asked() {
        assert_eq!(console_directives("info"), "info,rocket=warn,_=warn");
        assert_eq!(console_directives("debug,rocket=info"), "debug,rocket=info");
    }

    #[test]
    fn json_format_is_one_object_per_line() {
        let out = capture(LogFormat::Json, || {
            tracing::warn!("ignored");
            tracing::error!(request_id = "r1", "json boom");
        });
        let lines: Vec<_> = out.lines().collect();
        assert_eq!(lines.len(), 1);
        let v: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(v["level"], "ERROR");
        assert_eq!(v["request_id"], "r1");
    }

    #[test]
    fn ensure_writable_dir_creates_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("a/b/logs");
        ensure_writable_dir(&dir).unwrap();
        assert!(dir.is_dir());
    }
}
