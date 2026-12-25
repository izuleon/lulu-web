//! `cargo xtask <command>` — cross-platform ops scripts (work on Windows
//! without bash, rsync or make). All remote commands use the system `ssh`
//! with the settings in `vps.config.yaml` (gitignored).
//!
//! ```text
//! cargo xtask backup [--keep N]     prod DB + uploads + logs → backups/<timestamp>/
//! cargo xtask restore <DIR>         a backup → local Postgres + local uploads/
//! cargo xtask deploy [--branch B]   build on the VPS, migrate, restart, health-check
//! cargo xtask rollback              previous binary back, restart, health-check
//! cargo xtask errors [--lines N]    tail of the newest local error log
//! cargo xtask errors-remote [-n N]  same, on the VPS
//! cargo xtask cleanup-images [--yes] delete images no content/revision uses (server)
//! cargo xtask icons                 PNG icons from the favicon geometry
//! (any remote command)  --config F  use F instead of vps.config.yaml
//! ```
//!
//! Docs: `context/deployment.md`, `context/backup-and-restore.md`.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    // Global `--config FILE` (default vps.config.yaml), e.g. a second
    // deployment of the same repo on the same VPS.
    if let Some(i) = args.iter().position(|a| a == "--config") {
        let file = args
            .get(i + 1)
            .cloned()
            .context("--config needs a file name")?;
        args.drain(i..=i + 1);
        CONFIG_FILE.set(file).ok();
    }
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let rest = args.get(1..).unwrap_or(&[]);
    std::env::set_current_dir(project_root()).context("failed to enter the project root")?;
    match cmd {
        "backup" => backup(flag_value(rest, "--keep").map(|v| v.parse()).transpose()?),
        "restore" => {
            let dir = rest
                .first()
                .context("usage: cargo xtask restore backups/<timestamp>")?;
            restore(Path::new(dir), rest.iter().any(|a| a == "--yes"))
        }
        "deploy" => deploy(flag_value(rest, "--branch")),
        "rollback" => rollback(),
        "errors" => errors_local(lines_arg(rest)?),
        "errors-remote" => errors_remote(lines_arg(rest)?),
        "icons" => icons(),
        "cleanup-images" => cleanup_images(rest.iter().any(|a| a == "--yes")),
        _ => {
            println!(
                "{}",
                include_str!("main.rs")
                    .lines()
                    .skip(4)
                    .take(9)
                    .filter(|l| !l.contains("```"))
                    .map(|l| l.trim_start_matches("//! "))
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            Ok(())
        }
    }
}

fn project_root() -> PathBuf {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    here.parent().map(Path::to_path_buf).unwrap_or(here)
}

fn flag_value(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1).cloned())
}

fn lines_arg(args: &[String]) -> Result<usize> {
    flag_value(args, "--lines")
        .or_else(|| flag_value(args, "-n"))
        .map_or(Ok(100), |v| v.parse().context("--lines must be a number"))
}

// ------------------------------------------------------------------ config

/// The keys we use from `vps.config.yaml` (a flat `key: value` file).
struct Vps {
    host: String,
    port: String,
    user: String,
    ssh_key: Option<String>,
    remote_dir: String,
    branch: String,
    service: String,
    app_port: String,
}

/// Minimal parser for flat `key: value` YAML (lists and comments ignored);
/// avoids a YAML dependency for six strings.
fn parse_flat_yaml(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter(|l| !l.starts_with(' ') && !l.starts_with('-') && !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| {
            let v = v
                .split(" #")
                .next()
                .unwrap_or("")
                .trim()
                .trim_matches('"')
                .trim_matches('\'');
            (k.trim().to_string(), v.to_string())
        })
        .filter(|(_, v)| !v.is_empty())
        .collect()
}

static CONFIG_FILE: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn vps() -> Result<Vps> {
    let file = CONFIG_FILE.get().map_or("vps.config.yaml", String::as_str);
    let text = fs::read_to_string(file).with_context(|| {
        format!("failed to read {file} (copy it from the owner; vps*.yaml files are gitignored on purpose)")
    })?;
    let map = parse_flat_yaml(&text);
    let get = |k: &str| {
        map.get(k)
            .cloned()
            .with_context(|| format!("vps.config.yaml is missing `{k}`"))
    };
    Ok(Vps {
        host: get("ip")?,
        port: map.get("port").cloned().unwrap_or_else(|| "22".into()),
        user: get("user")?,
        ssh_key: map.get("ssh_key").cloned(),
        remote_dir: get("remote_dir")?,
        branch: map
            .get("branch")
            .cloned()
            .unwrap_or_else(|| "master".into()),
        service: map
            .get("service_name")
            .cloned()
            .unwrap_or_else(|| "hoopoe".into()),
        app_port: map
            .get("app_port")
            .cloned()
            .unwrap_or_else(|| "8000".into()),
    })
}

impl Vps {
    fn ssh(&self) -> Command {
        let mut c = Command::new("ssh");
        c.args([
            "-p",
            &self.port,
            "-o",
            "BatchMode=yes",
            "-o",
            "ServerAliveInterval=30",
        ]);
        if let Some(key) = &self.ssh_key {
            c.args(["-i", &expand_home(key)]);
        }
        c.arg(format!("{}@{}", self.user, self.host));
        c
    }

    /// Runs a bash script on the server, streaming its output.
    fn run_script(&self, script: &str) -> Result<()> {
        let mut child = self
            .ssh()
            .arg("bash -s")
            .stdin(Stdio::piped())
            .spawn()
            .context("failed to start ssh (is OpenSSH installed and on PATH?)")?;
        child
            .stdin
            .take()
            .context("ssh stdin unavailable")?
            .write_all(script.as_bytes())
            .context("failed to send the script over ssh")?;
        let status = child.wait().context("ssh did not finish")?;
        if !status.success() {
            bail!("remote script failed ({status})");
        }
        Ok(())
    }

    /// Runs a remote command and writes its stdout to `out`.
    fn capture_to(&self, remote: &str, out: &Path) -> Result<u64> {
        let mut child = self
            .ssh()
            .arg(remote)
            .stdout(Stdio::piped())
            .spawn()
            .context("failed to start ssh")?;
        let mut stdout = child.stdout.take().context("ssh stdout unavailable")?;
        let mut file =
            fs::File::create(out).with_context(|| format!("failed to create {}", out.display()))?;
        let n = std::io::copy(&mut stdout, &mut file)
            .with_context(|| format!("failed to write {}", out.display()))?;
        let status = child.wait()?;
        if !status.success() {
            bail!("remote command failed ({status}): {remote}");
        }
        Ok(n)
    }

    fn output(&self, remote: &str) -> Result<String> {
        let out = self
            .ssh()
            .arg(remote)
            .output()
            .context("failed to start ssh")?;
        if !out.status.success() {
            bail!(
                "remote command failed: {remote}\n{}",
                String::from_utf8_lossy(&out.stderr)
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }
}

fn expand_home(p: &str) -> String {
    match (
        p.strip_prefix("~/"),
        std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")),
    ) {
        (Some(rest), Ok(home)) => format!("{home}/{rest}"),
        _ => p.to_string(),
    }
}

/// Single-quotes a string for bash.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

// ------------------------------------------------------------------ backup

fn sha256_file(path: &Path) -> Result<String> {
    let mut f =
        fs::File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(format!("{:x}", h.finalize()))
}

fn count_files(dir: &Path) -> (u64, u64) {
    let mut stack = vec![dir.to_path_buf()];
    let (mut files, mut bytes) = (0, 0);
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                files += 1;
                bytes += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    (files, bytes)
}

fn backup(keep: Option<usize>) -> Result<()> {
    let v = vps()?;
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H%M%S").to_string();
    let dir = PathBuf::from("backups").join(&stamp);
    fs::create_dir_all(&dir).with_context(|| format!("failed to create {}", dir.display()))?;
    let rd = sh_quote(&v.remote_dir);

    println!("→ server commit");
    let commit = v
        .output(&format!("cd {rd} && git rev-parse HEAD"))
        .unwrap_or_else(|_| "unknown".into());

    println!("→ pg_dump (custom format)");
    let db = dir.join("db.dump");
    let db_bytes = v
        .capture_to(&format!("cd {rd} && set -a && . ./.env && set +a && pg_dump -Fc --no-owner \"$DATABASE_URL\""), &db)
        .context("database dump failed")?;
    if db_bytes == 0 {
        bail!("pg_dump produced an empty file");
    }

    println!("→ uploads + logs (tar over ssh)");
    let tarball = dir.join("files.tar.gz");
    v.capture_to(
        &format!("cd {rd} && tar czf - uploads $(test -d logs && echo logs)"),
        &tarball,
    )
    .context("copying uploads failed")?;
    let status = Command::new("tar")
        .args(["xzf", "files.tar.gz"])
        .current_dir(&dir)
        .status()
        .context("failed to run tar (bundled with Windows 10+, macOS and Linux)")?;
    if !status.success() {
        bail!("failed to unpack {}", tarball.display());
    }
    let (files, bytes) = count_files(&dir.join("uploads"));

    let manifest = serde_json::json!({
        "timestamp": stamp,
        "server_commit": commit,
        "db_dump": { "file": "db.dump", "bytes": db_bytes, "sha256": sha256_file(&db)? },
        "files_archive": { "file": "files.tar.gz", "sha256": sha256_file(&tarball)? },
        "uploads": { "files": files, "bytes": bytes },
    });
    fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(&manifest)? + "\n",
    )?;
    println!(
        "✓ backup written to {} ({files} upload files, DB {db_bytes} bytes)",
        dir.display()
    );

    if let Some(keep) = keep {
        prune_backups(keep)?;
    }
    Ok(())
}

fn prune_backups(keep: usize) -> Result<()> {
    let mut dirs: Vec<PathBuf> = fs::read_dir("backups")?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("manifest.json").is_file())
        .collect();
    dirs.sort();
    let excess = dirs.len().saturating_sub(keep.max(1));
    for d in dirs.into_iter().take(excess) {
        println!("→ pruning {}", d.display());
        fs::remove_dir_all(&d).with_context(|| format!("failed to delete {}", d.display()))?;
    }
    Ok(())
}

// ----------------------------------------------------------------- restore

fn dotenv_value(key: &str) -> Option<String> {
    if let Ok(v) = std::env::var(key) {
        return Some(v);
    }
    let text = fs::read_to_string(".env").ok()?;
    text.lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .map(|(_, v)| v.trim().trim_matches('"').to_string())
}

fn copy_dir(from: &Path, to: &Path) -> Result<u64> {
    let mut n = 0;
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)?.flatten() {
        let src = e.path();
        let dst = to.join(e.file_name());
        if src.is_dir() {
            n += copy_dir(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).with_context(|| format!("failed to copy {}", src.display()))?;
            n += 1;
        }
    }
    Ok(n)
}

fn restore(dir: &Path, yes: bool) -> Result<()> {
    let dump = dir.join("db.dump");
    if !dump.is_file() {
        bail!(
            "{} has no db.dump — is this a backup folder?",
            dir.display()
        );
    }
    if dotenv_value("APP_ENV").is_some_and(|v| v.starts_with("prod")) {
        bail!("refusing to restore: APP_ENV is production (restore is for local machines)");
    }
    let url = dotenv_value("DATABASE_URL").context("DATABASE_URL is not set (see .env.example)")?;
    if !yes {
        println!(
            "This replaces ALL content in the local database and copies uploads into ./uploads."
        );
        print!("Type `yes` to continue: ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if answer.trim() != "yes" {
            bail!("aborted");
        }
    }

    println!("→ pg_restore --clean");
    let local = Command::new("pg_restore")
        .args([
            "--clean",
            "--if-exists",
            "--no-owner",
            "--no-privileges",
            "-d",
            &url,
        ])
        .arg(&dump)
        .status();
    match local {
        Ok(s) if s.success() => {}
        Ok(s) => bail!("pg_restore failed ({s})"),
        Err(_) => {
            // No local client tools (typical on Windows): use the compose container.
            println!("  (pg_restore not on PATH, using `docker compose exec db`)");
            let mut child = Command::new("docker")
                .args([
                    "compose",
                    "exec",
                    "-T",
                    "db",
                    "pg_restore",
                    "--clean",
                    "--if-exists",
                    "--no-owner",
                    "--no-privileges",
                    "-U",
                    "hoopoe",
                    "-d",
                    "hoopoe",
                ])
                .stdin(Stdio::piped())
                .spawn()
                .context("neither pg_restore nor docker is available")?;
            let mut f = fs::File::open(&dump)?;
            std::io::copy(
                &mut f,
                child.stdin.as_mut().context("docker stdin unavailable")?,
            )?;
            drop(child.stdin.take());
            let s = child.wait()?;
            if !s.success() {
                bail!("pg_restore in docker failed ({s})");
            }
        }
    }

    let uploads = dir.join("uploads");
    if uploads.is_dir() {
        println!("→ copying uploads");
        let n = copy_dir(&uploads, Path::new("uploads"))?;
        println!("  {n} files");
    }
    println!(
        "✓ restored {}. Start the app with `just dev`.",
        dir.display()
    );
    Ok(())
}

// ------------------------------------------------------------ deploy etc.

fn health_check_snippet(v: &Vps) -> String {
    format!(
        r#"
echo "→ waiting for /healthz"
for i in $(seq 1 30); do
  if curl -fsS "http://127.0.0.1:{port}/healthz" >/dev/null 2>&1; then
    echo "✓ healthy"; exit 0
  fi
  sleep 1
done
echo "✗ /healthz did not become OK within 30s. Last error-log lines:" >&2
tail -n 40 $(ls -1t logs/error.*.log 2>/dev/null | head -1) 2>/dev/null >&2 || true
sudo -n journalctl -u {svc} -n 20 --no-pager >&2 2>/dev/null || journalctl -u {svc} -n 20 --no-pager >&2 || true
exit 1
"#,
        port = v.app_port,
        svc = v.service
    )
}

fn systemctl(v: &Vps, action: &str) -> String {
    let svc = &v.service;
    format!(
        "if [ \"$(id -u)\" = 0 ]; then systemctl {action} {svc}; else sudo -n systemctl {action} {svc}; fi"
    )
}

/// Refuses to deploy when the local branch has commits that are not on
/// GitHub yet: the server builds what is on `origin`, so "deploy" would
/// silently ship an older version.
fn ensure_pushed(branch: &str) -> Result<()> {
    let git = |args: &[&str]| -> Option<String> {
        let out = Command::new("git").args(args).output().ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    };
    let Some(local) = git(&["rev-parse", "--verify", "--quiet", branch]) else {
        return Ok(()); // no local branch of that name: nothing to compare
    };
    println!("→ checking that local {branch} is pushed");
    git(&["fetch", "--quiet", "origin", branch]).context("git fetch origin failed")?;
    let remote =
        git(&["rev-parse", &format!("origin/{branch}")]).context("origin has no such branch")?;
    if local != remote {
        let ahead = git(&["rev-list", "--count", &format!("origin/{branch}..{branch}")])
            .unwrap_or_default();
        if ahead != "0" {
            bail!("local {branch} has {ahead} unpushed commit(s); run `git push origin {branch}` first");
        }
        println!("  note: local {branch} is behind origin; deploying origin/{branch}");
    }
    Ok(())
}

fn deploy(branch: Option<String>) -> Result<()> {
    let v = vps()?;
    let branch = branch.unwrap_or_else(|| v.branch.clone());
    ensure_pushed(&branch)?;
    let script = format!(
        r#"set -euo pipefail
if [ -f "$HOME/.cargo/env" ]; then . "$HOME/.cargo/env"; fi
cd {dir}
echo "→ fetching {branch}"
git fetch --quiet origin {branch}
git checkout --quiet {branch}
# uploads/ is runtime data, not git content. Snapshot it (hard links, no
# extra disk) so a commit that stops tracking files there can never delete
# live images during the merge.
rm -rf .uploads-keep
cp -al uploads .uploads-keep
git merge --ff-only --quiet origin/{branch}
cp -anl .uploads-keep/. uploads/
rm -rf .uploads-keep
echo "  now at $(git log -1 --format='%h %s')"

BIN=target/release/hoopoe-cms
if [ -f "$BIN" ]; then cp "$BIN" "$BIN.prev.pending"; fi

MEM_KB=$(awk '/MemTotal/ {{print $2}}' /proc/meminfo)
if [ "$MEM_KB" -le 1100000 ]; then export CARGO_BUILD_JOBS=1; fi

echo "→ building (the old binary keeps serving meanwhile)"
if ! cargo build --release --locked; then
  rm -f "$BIN.prev.pending"
  echo "✗ build failed — nothing was stopped, the site is still on the old version" >&2
  exit 1
fi
if [ -f "$BIN.prev.pending" ]; then mv "$BIN.prev.pending" "$BIN.prev"; fi

echo "→ stop, migrate, start"
{stop}
if ! "$BIN" migrate; then
  echo "✗ migration failed — starting the PREVIOUS binary again" >&2
  if [ -f "$BIN.prev" ]; then cp "$BIN.prev" "$BIN.rollback" && mv -f "$BIN.rollback" "$BIN"; fi
  {start}
  exit 1
fi
{start}
{health}
"#,
        dir = sh_quote(&v.remote_dir),
        branch = sh_quote(&branch),
        stop = systemctl(&v, "stop"),
        start = systemctl(&v, "start"),
        health = health_check_snippet(&v),
    );
    v.run_script(&script)?;
    println!("✓ deployed {branch}. Add an entry to CHANGELOG.md and tag the release.");
    Ok(())
}

fn rollback() -> Result<()> {
    let v = vps()?;
    let script = format!(
        r#"set -euo pipefail
cd {dir}
BIN=target/release/hoopoe-cms
if [ ! -f "$BIN.prev" ]; then echo "✗ no previous binary ($BIN.prev) to roll back to" >&2; exit 1; fi
cp "$BIN" "$BIN.failed" 2>/dev/null || true
# cp onto a running executable fails with "Text file busy"; copy aside and
# rename (atomic, the running process keeps its old inode).
cp "$BIN.prev" "$BIN.rollback" && mv -f "$BIN.rollback" "$BIN"
echo "→ restarting on the previous binary (DB schema is left as is; migrations are backwards-compatible for one release)"
{restart}
{health}
"#,
        dir = sh_quote(&v.remote_dir),
        restart = systemctl(&v, "restart"),
        health = health_check_snippet(&v),
    );
    v.run_script(&script)?;
    println!("✓ rolled back. The source checkout on the server is unchanged; fix forward and deploy again.");
    Ok(())
}

/// Lists unused images on the server, asks, then deletes them (files and
/// DB rows). "Unused" = not referenced by the live content **or any saved
/// revision**, so History restores keep working.
fn cleanup_images(yes: bool) -> Result<()> {
    let v = vps()?;
    let dir = sh_quote(&v.remote_dir);
    let list = v.output(&format!(
        "cd {dir} && ./target/release/hoopoe-cms images orphans --include-legacy"
    ))?;
    let items: Vec<&str> = list.lines().filter(|l| l.starts_with("orphan")).collect();
    if items.is_empty() {
        println!("✓ no unused images on the server");
        return Ok(());
    }
    for l in &items {
        println!("  {l}");
    }
    let files = items
        .iter()
        .filter(|l| l.starts_with("orphan file"))
        .count();
    println!(
        "{files} unused file(s) and {} DB row(s).",
        items.len() - files
    );
    if !yes {
        println!("Tip: `cargo xtask backup` first if you might want them back.");
        print!("Delete them on the server? Type `yes`: ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        if answer.trim() != "yes" {
            bail!("aborted, nothing deleted");
        }
    }
    let out = v.output(&format!(
        "cd {dir} && ./target/release/hoopoe-cms images orphans --include-legacy --delete | tail -1"
    ))?;
    println!("✓ {out}");
    Ok(())
}

fn errors_local(lines: usize) -> Result<()> {
    let dir = dotenv_value("LOGS_DIR").unwrap_or_else(|| "logs".into());
    let mut logs: Vec<PathBuf> = fs::read_dir(&dir)
        .with_context(|| format!("no {dir}/ directory yet (the app creates it on start)"))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("error."))
        })
        .collect();
    logs.sort();
    let Some(latest) = logs.last() else {
        println!("No error log yet — good news.");
        return Ok(());
    };
    let text = fs::read_to_string(latest)?;
    let all: Vec<&str> = text.lines().collect();
    println!("== {} (last {lines} lines) ==", latest.display());
    for l in all.iter().skip(all.len().saturating_sub(lines)) {
        println!("{l}");
    }
    Ok(())
}

fn errors_remote(lines: usize) -> Result<()> {
    let v = vps()?;
    v.run_script(&format!(
        "cd {} && f=$(ls -1t logs/error.*.log 2>/dev/null | head -1); if [ -n \"$f\" ]; then echo \"== $f ==\"; tail -n {lines} \"$f\"; else echo 'No error log yet.'; fi",
        sh_quote(&v.remote_dir)
    ))
}

// ------------------------------------------------------------------- icons

/// Rasterises `static/shared/img/favicon.svg` (a rounded square with an
/// "H" made of three rectangles, 64×64 units) without an SVG renderer:
/// draw at 4× and downscale for anti-aliasing.
fn icons() -> Result<()> {
    let bg = image::Rgba([0x0f, 0x0f, 0x0f, 0xff]);
    let fg = image::Rgba([0xf5, 0xf5, 0xf5, 0xff]);
    let out_dir = Path::new("static/shared/img");
    for (name, size, padded) in [
        ("apple-touch-icon.png", 180u32, true),
        ("icon-192.png", 192, false),
        ("icon-512.png", 512, false),
    ] {
        let ss = size * 4;
        let scale = ss as f32 / 64.0;
        let radius = if padded { 0.0 } else { 12.0 * scale }; // iOS rounds corners itself
        let mut img = image::RgbaImage::new(ss, ss);
        let bars = [
            (18.0, 14.0, 7.0, 36.0),
            (39.0, 14.0, 7.0, 36.0),
            (25.0, 29.0, 14.0, 6.0),
        ];
        for (x, y, px) in img.enumerate_pixels_mut() {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let s = ss as f32;
            let cx = fx.clamp(radius, s - radius);
            let cy = fy.clamp(radius, s - radius);
            if (fx - cx).powi(2) + (fy - cy).powi(2) > radius * radius {
                continue; // transparent outside the rounded corner
            }
            let (ux, uy) = (fx / scale, fy / scale);
            let on_bar = bars
                .iter()
                .any(|(bx, by, bw, bh)| ux >= *bx && ux < bx + bw && uy >= *by && uy < by + bh);
            *px = if on_bar { fg } else { bg };
        }
        let small =
            image::imageops::resize(&img, size, size, image::imageops::FilterType::Triangle);
        let path = out_dir.join(name);
        small
            .save(&path)
            .with_context(|| format!("failed to write {}", path.display()))?;
        println!("✓ {}", path.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flat_yaml() {
        let m = parse_flat_yaml(
            "ip: 1.2.3.4\nport: 22 # ssh\nbranch: \"main\"\nexclude:\n  - target\n",
        );
        assert_eq!(m.get("ip").map(String::as_str), Some("1.2.3.4"));
        assert_eq!(m.get("port").map(String::as_str), Some("22"));
        assert_eq!(m.get("branch").map(String::as_str), Some("main"));
        assert!(!m.contains_key("exclude"));
    }

    #[test]
    fn quotes_for_bash() {
        assert_eq!(sh_quote("/root/my site"), "'/root/my site'");
        assert_eq!(sh_quote("it's"), r"'it'\''s'");
    }
}
