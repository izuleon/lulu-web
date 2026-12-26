//! `cargo xtask <command>` — cross-platform ops scripts (work on Windows
//! without bash, rsync or make). All remote commands use the system `ssh`
//! with the settings in `vps.config.yaml` (gitignored).
//!
//! ```text
//! cargo xtask backup [--keep N]     prod DB + uploads + logs → backups/<timestamp>/
//! cargo xtask restore <DIR>         a backup → local Postgres + local uploads/
//! cargo xtask build-linux           build & verify x86_64 Ubuntu 20.04 binary in Docker
//! cargo xtask deploy [--branch B]   build in Docker (ubuntu:20.04), upload, migrate, restart
//! cargo xtask deploy --local        build in Docker and run locally in Docker (no VPS)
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
        "build-linux" => {
            let bin = build_linux()?;
            println!("✓ built and verified {}", bin.display());
            Ok(())
        }
        "deploy" => {
            let local = rest.iter().any(|a| a == "--local")
                || flag_value(rest, "--mode").as_deref() == Some("local");
            if local {
                deploy_local()
            } else {
                deploy(flag_value(rest, "--branch"))
            }
        }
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
                    .take(11)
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

/// Env-configurable names so a fork can deploy independently without
/// colliding with the running production site or its Docker volumes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct XtaskEnv {
    app_name: String,
    vps_config: String,
    docker_build_image: String,
    docker_local_container: String,
    docker_cargo_registry_volume: String,
    docker_cargo_git_volume: String,
    docker_target_volume: String,
    postgres_user: String,
    postgres_db: String,
    app_port: String,
}

impl XtaskEnv {
    fn load() -> Self {
        Self::from_lookup(dotenv_value)
    }

    fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |key: &str, default: &str| {
            lookup(key)
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| default.to_string())
        };
        let app_name = get("APP_NAME", "hoopoe-cms");
        Self {
            docker_local_container: get("DOCKER_LOCAL_CONTAINER", &format!("{app_name}-local")),
            app_name,
            vps_config: get("VPS_CONFIG", "vps.config.yaml"),
            docker_build_image: get("DOCKER_BUILD_IMAGE", "hoopoe/build-linux"),
            docker_cargo_registry_volume: get(
                "DOCKER_CARGO_REGISTRY_VOLUME",
                "hoopoe-cargo-registry",
            ),
            docker_cargo_git_volume: get("DOCKER_CARGO_GIT_VOLUME", "hoopoe-cargo-git"),
            docker_target_volume: get("DOCKER_TARGET_VOLUME", "hoopoe-target-linux"),
            postgres_user: get("POSTGRES_USER", "hoopoe"),
            postgres_db: get("POSTGRES_DB", "hoopoe"),
            app_port: get("APP_PORT", "8000"),
        }
    }
}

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
    bin_name: String,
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
    let env = XtaskEnv::load();
    let file = CONFIG_FILE.get().map_or(env.vps_config.as_str(), String::as_str);
    let text = fs::read_to_string(file).with_context(|| {
        format!("failed to read {file} (copy it from the owner; vps*.yaml files are gitignored on purpose)")
    })?;
    let map = parse_flat_yaml(&text);
    let get = |k: &str| {
        map.get(k)
            .cloned()
            .with_context(|| format!("{file} is missing `{k}`"))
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
            .unwrap_or_else(|| env.app_port.clone()),
        bin_name: map
            .get("binary_name")
            .cloned()
            .unwrap_or_else(|| env.app_name.clone()),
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

    /// Streams a local file to `remote_path` over SSH (avoids Windows `scp` quoting quirks).
    fn upload_file(&self, local: &Path, remote_path: &str) -> Result<()> {
        let remote_dir = remote_path
            .rsplit_once('/')
            .map(|(dir, _)| dir)
            .unwrap_or(".");
        let mut child = self
            .ssh()
            .arg(format!(
                "mkdir -p {} && cat > {}",
                sh_quote(remote_dir),
                sh_quote(remote_path)
            ))
            .stdin(Stdio::piped())
            .spawn()
            .context("failed to start ssh for file upload")?;
        let mut file = fs::File::open(local)
            .with_context(|| format!("failed to open {}", local.display()))?;
        let mut stdin = child.stdin.take().context("ssh stdin unavailable")?;
        std::io::copy(&mut file, &mut stdin)
            .with_context(|| format!("failed to stream {} over ssh", local.display()))?;
        drop(stdin);
        let status = child.wait().context("ssh upload did not finish")?;
        if !status.success() {
            bail!("upload to {remote_path} failed ({status})");
        }
        Ok(())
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
        .output(&format!(
            "cd {rd} && (cat .deployed-commit 2>/dev/null || git rev-parse HEAD 2>/dev/null || echo unknown)"
        ))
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
            let env = XtaskEnv::load();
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
                    &env.postgres_user,
                    "-d",
                    &env.postgres_db,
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

// ----------------------------------------------------- linux Docker build

const MAX_GLIBC_VERSION: (u32, u32) = (2, 31); // Ubuntu 20.04 LTS

fn rust_toolchain_channel(toml_text: &str) -> Result<String> {
    toml_text
        .lines()
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "channel")
        .map(|(_, v)| v.trim().trim_matches('"').trim_matches('\'').to_string())
        .filter(|v| !v.is_empty())
        .context("rust-toolchain.toml is missing `channel`")
}

/// Verifies ELF64 little-endian x86_64 executable/PIE header bytes.
fn verify_linux_elf(bytes: &[u8]) -> Result<()> {
    if bytes.len() < 20 {
        bail!("binary is too small to be a valid ELF file ({} bytes)", bytes.len());
    }
    if &bytes[0..4] != b"\x7fELF" {
        bail!("binary is not an ELF file (got magic {:?})", &bytes[0..4]);
    }
    if bytes[4] != 2 {
        bail!("binary is not 64-bit ELF (EI_CLASS={})", bytes[4]);
    }
    if bytes[5] != 1 {
        bail!("binary is not little-endian ELF (EI_DATA={})", bytes[5]);
    }
    let e_type = u16::from_le_bytes([bytes[16], bytes[17]]);
    if e_type != 2 && e_type != 3 {
        bail!("binary is not an executable or PIE ELF (e_type={e_type})");
    }
    let e_machine = u16::from_le_bytes([bytes[18], bytes[19]]);
    if e_machine != 62 {
        bail!("binary is not x86_64 (e_machine={e_machine}, expected 62)");
    }
    Ok(())
}

/// Verifies a compiled Linux binary on disk (size + ELF64 x86_64 header).
fn verify_linux_binary(path: &Path) -> Result<()> {
    let meta = fs::metadata(path)
        .with_context(|| format!("missing Linux binary at {}", path.display()))?;
    if meta.len() == 0 {
        bail!("Linux binary at {} is empty", path.display());
    }
    let mut header = [0u8; 64];
    let mut f = fs::File::open(path)
        .with_context(|| format!("failed to open {}", path.display()))?;
    let n = f.read(&mut header)?;
    verify_linux_elf(&header[..n])
}

/// Parses `objdump -T` / `readelf -V` style `GLIBC_X.Y` tokens and returns the highest version.
fn max_glibc_version(text: &str) -> Option<(u32, u32)> {
    let mut max_ver: Option<(u32, u32)> = None;
    let mut rest = text;
    while let Some(idx) = rest.find("GLIBC_") {
        let after = &rest[idx + 6..];
        let digits: String = after
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let mut parts = digits.split('.');
        if let (Some(maj), Some(min)) = (parts.next(), parts.next()) {
            if let (Ok(maj), Ok(min)) = (maj.parse::<u32>(), min.parse::<u32>()) {
                if max_ver.is_none_or(|cur| (maj, min) > cur) {
                    max_ver = Some((maj, min));
                }
            }
        }
        rest = after;
    }
    max_ver
}

/// Builds the release binary inside `ubuntu:20.04` Docker (glibc 2.31) so it runs
/// safely on the VPS without keeping `target/` or running `cargo build` there.
fn build_linux() -> Result<PathBuf> {
    let env = XtaskEnv::load();
    let toolchain_toml =
        fs::read_to_string("rust-toolchain.toml").context("failed to read rust-toolchain.toml")?;
    let rust_ver = rust_toolchain_channel(&toolchain_toml)?;
    let image_tag = format!("{}:{rust_ver}", env.docker_build_image);
    let bin_name = &env.app_name;

    println!("→ ensuring Docker builder image {image_tag} (ubuntu:20.04 / glibc 2.31)");
    let status = Command::new("docker")
        .args([
            "build",
            "--build-arg",
            &format!("RUST_VERSION={rust_ver}"),
            "-t",
            &image_tag,
            "docker/build-linux",
        ])
        .status()
        .context("failed to run docker (is Docker Desktop running?)")?;
    if !status.success() {
        bail!("docker build failed ({status})");
    }

    let cwd = std::env::current_dir()?;
    let mount = format!("{}:/app", cwd.display());
    println!(
        "→ building release binary `{bin_name}` inside Docker (target cached in {})",
        env.docker_target_volume
    );
    let inner = format!(
        r#"set -euo pipefail
BIN={bin}
cargo build --release --locked --bin "$BIN"
mkdir -p /app/target/linux
cp "$CARGO_TARGET_DIR/release/$BIN" "/app/target/linux/$BIN.tmp"
chmod +x "/app/target/linux/$BIN.tmp"
mv -f "/app/target/linux/$BIN.tmp" "/app/target/linux/$BIN"
"/app/target/linux/$BIN" --help >/dev/null
echo "→ glibc versions required:"
readelf -V "/app/target/linux/$BIN" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -n 5 || true
"#,
        bin = sh_quote(bin_name)
    );
    let status = Command::new("docker")
        .args([
            "run",
            "--rm",
            "-v",
            &mount,
            "-v",
            &format!("{}:/usr/local/cargo/registry", env.docker_cargo_registry_volume),
            "-v",
            &format!("{}:/usr/local/cargo/git", env.docker_cargo_git_volume),
            "-v",
            &format!("{}:/cargo-target", env.docker_target_volume),
            "-e",
            "CARGO_TARGET_DIR=/cargo-target",
            "-w",
            "/app",
            &image_tag,
            "bash",
            "-c",
            &inner,
        ])
        .status()
        .context("docker run failed")?;
    if !status.success() {
        bail!("Linux release build failed ({status})");
    }

    let out = PathBuf::from(format!("target/linux/{bin_name}"));
    verify_linux_binary(&out)?;

    // Double-check the highest required GLIBC symbol does not exceed Ubuntu 20.04 (2.31).
    let readelf_out = Command::new("docker")
        .args([
            "run",
            "--rm",
            "-v",
            &mount,
            &image_tag,
            "readelf",
            "-V",
            &format!("/app/target/linux/{bin_name}"),
        ])
        .output();
    if let Ok(o) = readelf_out {
        if o.status.success() {
            let text = String::from_utf8_lossy(&o.stdout);
            if let Some(max_ver) = max_glibc_version(&text) {
                if max_ver > MAX_GLIBC_VERSION {
                    bail!(
                        "binary requires GLIBC_{}.{}, newer than Ubuntu 20.04's GLIBC_{}.{}",
                        max_ver.0,
                        max_ver.1,
                        MAX_GLIBC_VERSION.0,
                        MAX_GLIBC_VERSION.1
                    );
                }
                println!("✓ ELF64 x86_64 verified (max GLIBC_{}.{})", max_ver.0, max_ver.1);
            }
        }
    }

    Ok(out)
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

/// Creates a local tar.gz containing the runtime asset directories
/// (`static/`, `templates/`, `locales/`) so the VPS never needs a git checkout.
fn pack_assets(out: &Path) -> Result<()> {
    let status = Command::new("tar")
        .args(["czf"])
        .arg(out)
        .args(["static", "templates", "locales"])
        .status()
        .context("failed to run tar to pack static/templates/locales")?;
    if !status.success() {
        bail!("tar failed while packing runtime assets ({status})");
    }
    Ok(())
}

/// Rewrites localhost database hosts so an app container can reach the host's
/// published Postgres port via `host.docker.internal`.
fn rewrite_database_url_for_docker(url: &str) -> String {
    url.replace("@127.0.0.1:", "@host.docker.internal:")
        .replace("@localhost:", "@host.docker.internal:")
}

/// Builds the Linux binary in Docker and runs it locally in an `ubuntu:20.04`
/// container against local `docker compose` Postgres — never touches the VPS.
fn deploy_local() -> Result<()> {
    let env = XtaskEnv::load();
    let local_bin = build_linux()?;
    let bin_name = &env.app_name;
    let container = &env.docker_local_container;
    let port = &env.app_port;

    println!("→ ensuring local Postgres is running (docker compose up -d db)");
    let status = Command::new("docker")
        .args(["compose", "up", "-d", "db"])
        .status()
        .context("failed to start local Postgres via docker compose")?;
    if !status.success() {
        bail!("docker compose up -d db failed ({status})");
    }

    // Wait briefly for db healthcheck before starting the app container.
    let _ = Command::new("docker")
        .args(["compose", "ps", "db"])
        .status();

    let cwd = std::env::current_dir()?;
    let app_mount = format!("{}:/app", cwd.display());
    let db_url = dotenv_value("DATABASE_URL")
        .map(|u| rewrite_database_url_for_docker(&u))
        .unwrap_or_else(|| {
            format!(
                "postgres://{u}:{u}@host.docker.internal:5432/{d}",
                u = env.postgres_user,
                d = env.postgres_db
            )
        });

    println!("→ replacing local container `{container}` on http://127.0.0.1:{port}");
    let _ = Command::new("docker").args(["rm", "-f", container]).output();

    let inner = format!(
        "set -euo pipefail; BIN={bin}; \"./target/linux/$BIN\" migrate; exec \"./target/linux/$BIN\" serve",
        bin = sh_quote(bin_name)
    );
    let mut cmd = Command::new("docker");
    cmd.args(["run", "-d", "--name", container]);
    cmd.args(["-p", &format!("127.0.0.1:{port}:{port}")]);
    cmd.args(["--add-host", "host.docker.internal:host-gateway"]);
    if Path::new(".env").is_file() {
        cmd.args(["--env-file", ".env"]);
    }
    cmd.args(["-e", "APP_ADDRESS=0.0.0.0"]);
    cmd.args(["-e", &format!("APP_PORT={port}")]);
    cmd.args(["-e", &format!("DATABASE_URL={db_url}")]);
    cmd.args(["-v", &app_mount]);
    cmd.args(["-w", "/app"]);
    cmd.args(["ubuntu:20.04", "bash", "-c", &inner]);
    let status = cmd
        .status()
        .context("failed to start local app container")?;
    if !status.success() {
        bail!("failed to start local container `{container}` ({status})");
    }

    println!("→ waiting for http://127.0.0.1:{port}/healthz");
    for _ in 0..30 {
        let ok = Command::new("curl")
            .args(["-fsS", &format!("http://127.0.0.1:{port}/healthz")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success());
        if ok {
            println!("✓ local deploy healthy: http://127.0.0.1:{port} (container: {container})");
            println!("  stop with: docker rm -f {container}");
            let _ = local_bin;
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }

    eprintln!("✗ local /healthz did not become OK within 30s; container logs:");
    let _ = Command::new("docker")
        .args(["logs", "--tail", "40", container])
        .status();
    bail!("local deploy failed health check")
}

fn deploy_script(
    v: &Vps,
    branch: &str,
    commit: &str,
    expected_bin_sha256: &str,
    expected_assets_sha256: &str,
) -> String {
    format!(
        r#"set -euo pipefail
cd {dir}
echo "→ verifying uploaded binary and assets checksums"
echo "{bin_sha}  target/release/{bin}.upload" | sha256sum -c -
echo "{assets_sha}  .deploy-assets.tar.gz" | sha256sum -c -
chmod +x target/release/{bin}.upload

echo "→ unpacking static/, templates/, locales/"
rm -rf .deploy-assets-tmp && mkdir -p .deploy-assets-tmp
tar xzf .deploy-assets.tar.gz -C .deploy-assets-tmp
for d in static templates locales; do
  rm -rf "$d.old"
  if [ -d "$d" ]; then mv "$d" "$d.old"; fi
  mv ".deploy-assets-tmp/$d" "$d"
  rm -rf "$d.old"
done
rm -rf .deploy-assets-tmp .deploy-assets.tar.gz
printf '%s\n' {commit} > .deployed-commit
echo "  deploying {branch} ({commit})"

BIN=target/release/{bin}
if [ -f "$BIN" ]; then cp "$BIN" "$BIN.prev"; fi

echo "→ stop, swap binary, migrate, start"
{stop}
mv -f "$BIN.upload" "$BIN"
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
        bin = v.bin_name,
        branch = branch,
        commit = sh_quote(commit),
        bin_sha = expected_bin_sha256,
        assets_sha = expected_assets_sha256,
        stop = systemctl(v, "stop"),
        start = systemctl(v, "start"),
        health = health_check_snippet(v),
    )
}

fn deploy(branch: Option<String>) -> Result<()> {
    let v = vps()?;
    let branch = branch.unwrap_or_else(|| v.branch.clone());
    ensure_pushed(&branch)?;
    let commit = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_else(|| "unknown".into());

    let local_bin = build_linux()?;
    let bin_sha = sha256_file(&local_bin)?;
    let size_mb = fs::metadata(&local_bin)?.len() as f64 / (1024.0 * 1024.0);

    let assets_tar = PathBuf::from("target/linux/assets.tar.gz");
    println!("→ packing static/, templates/, locales/");
    pack_assets(&assets_tar)?;
    let assets_sha = sha256_file(&assets_tar)?;
    let assets_kb = fs::metadata(&assets_tar)?.len() as f64 / 1024.0;

    let remote_root = v.remote_dir.trim_end_matches('/');
    let remote_upload = format!("{remote_root}/target/release/{}.upload", v.bin_name);
    let remote_assets = format!("{remote_root}/.deploy-assets.tar.gz");

    println!("→ uploading {size_mb:.1} MB binary to {remote_upload}");
    v.upload_file(&local_bin, &remote_upload)?;
    println!("→ uploading {assets_kb:.0} KB assets archive");
    v.upload_file(&assets_tar, &remote_assets)?;
    let _ = fs::remove_file(&assets_tar);

    let script = deploy_script(&v, &branch, &commit, &bin_sha, &assets_sha);
    v.run_script(&script)?;
    println!("✓ deployed {branch} ({commit}). Add an entry to CHANGELOG.md and tag the release.");
    Ok(())
}

fn rollback() -> Result<()> {
    let v = vps()?;
    let script = format!(
        r#"set -euo pipefail
cd {dir}
BIN=target/release/{bin}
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
        bin = v.bin_name,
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
    let bin = &v.bin_name;
    let list = v.output(&format!(
        "cd {dir} && ./target/release/{bin} images orphans --include-legacy"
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
        "cd {dir} && ./target/release/{bin} images orphans --include-legacy --delete | tail -1"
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

/// Rasterises `static/shared/img/favicon.svg` (a rounded square with a
/// generic geometric frame-and-square mark, 64×64 units) without an SVG
/// renderer: draw at 4× and downscale for anti-aliasing.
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
            // Outer frame (16..48, stroke 6)
            (16.0, 16.0, 32.0, 6.0),
            (16.0, 42.0, 32.0, 6.0),
            (16.0, 22.0, 6.0, 20.0),
            (42.0, 22.0, 6.0, 20.0),
            // Center square (28..36)
            (28.0, 28.0, 8.0, 8.0),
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

    fn make_elf_header(class: u8, data: u8, e_type: u16, e_machine: u16) -> [u8; 64] {
        let mut h = [0u8; 64];
        h[0..4].copy_from_slice(b"\x7fELF");
        h[4] = class;
        h[5] = data;
        h[16..18].copy_from_slice(&e_type.to_le_bytes());
        h[18..20].copy_from_slice(&e_machine.to_le_bytes());
        h
    }

    #[test]
    fn verify_linux_elf_accepts_x86_64_pie_and_exec() {
        assert!(verify_linux_elf(&make_elf_header(2, 1, 2, 62)).is_ok());
        assert!(verify_linux_elf(&make_elf_header(2, 1, 3, 62)).is_ok());
    }

    #[test]
    fn verify_linux_elf_rejects_windows_pe_and_wrong_arch() {
        // Truncated
        assert!(verify_linux_elf(b"\x7fELF").is_err());
        // Windows MZ / PE header
        let mut mz = [0u8; 64];
        mz[0..2].copy_from_slice(b"MZ");
        assert!(verify_linux_elf(&mz).is_err());
        // 32-bit ELF
        assert!(verify_linux_elf(&make_elf_header(1, 1, 3, 62)).is_err());
        // Big-endian ELF
        assert!(verify_linux_elf(&make_elf_header(2, 2, 3, 62)).is_err());
        // Shared object / relocatable (e_type = 1)
        assert!(verify_linux_elf(&make_elf_header(2, 1, 1, 62)).is_err());
        // ARM64 (e_machine = 183)
        assert!(verify_linux_elf(&make_elf_header(2, 1, 3, 183)).is_err());
    }

    #[test]
    fn verify_linux_binary_checks_file_on_disk() {
        let dir = std::env::temp_dir().join(format!("xtask_elf_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let good = dir.join("hoopoe-cms");
        let empty = dir.join("empty");
        fs::write(&good, make_elf_header(2, 1, 3, 62)).unwrap();
        fs::write(&empty, []).unwrap();

        assert!(verify_linux_binary(&good).is_ok());
        assert!(verify_linux_binary(&empty).is_err());
        assert!(verify_linux_binary(&dir.join("missing")).is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_max_glibc_version() {
        let sample = "  0x0010: Rev: 1  Flags: none  Index: 2  Cnt: 1  Name: GLIBC_2.2.5\n  0x0020: Name: GLIBC_2.17\n  0x0030: Name: GLIBC_2.31\n";
        assert_eq!(max_glibc_version(sample), Some((2, 31)));
        assert_eq!(max_glibc_version("no glibc here"), None);
    }

    #[test]
    fn parses_rust_toolchain_channel() {
        let toml = "[toolchain]\nchannel = \"1.99.0\"\ncomponents = [\"rustfmt\"]\n";
        assert_eq!(rust_toolchain_channel(toml).unwrap(), "1.99.0");
    }

    #[test]
    fn deploy_script_skips_remote_cargo_build_and_git_and_verifies_sha() {
        let v = Vps {
            host: "1.2.3.4".into(),
            port: "22".into(),
            user: "root".into(),
            ssh_key: None,
            remote_dir: "/root/second-site".into(),
            branch: "master".into(),
            service: "second-site".into(),
            app_port: "8001".into(),
            bin_name: "second-cms".into(),
        };
        let s = deploy_script(&v, "master", "abc1234", "deadbeef", "cafebabe");
        assert!(!s.contains("cargo build"));
        assert!(!s.contains("git fetch"));
        assert!(!s.contains("git merge"));
        assert!(!s.contains("hoopoe-cms"));
        assert!(s.contains("deadbeef  target/release/second-cms.upload"));
        assert!(s.contains("BIN=target/release/second-cms"));
        assert!(s.contains("cafebabe  .deploy-assets.tar.gz"));
        assert!(s.contains("sha256sum -c -"));
        assert!(s.contains("tar xzf .deploy-assets.tar.gz"));
        assert!(s.contains("mv -f \"$BIN.upload\" \"$BIN\""));
        assert!(s.contains("\"$BIN\" migrate"));
        assert!(s.contains(".deployed-commit"));
    }

    #[test]
    fn xtask_env_defaults_and_overrides() {
        let defaults = XtaskEnv::from_lookup(|_| None);
        assert_eq!(defaults.app_name, "hoopoe-cms");
        assert_eq!(defaults.vps_config, "vps.config.yaml");
        assert_eq!(defaults.docker_local_container, "hoopoe-cms-local");
        assert_eq!(defaults.docker_target_volume, "hoopoe-target-linux");
        assert_eq!(defaults.postgres_user, "hoopoe");
        assert_eq!(defaults.postgres_db, "hoopoe");

        let custom = XtaskEnv::from_lookup(|k| match k {
            "APP_NAME" => Some("studio-b".into()),
            "VPS_CONFIG" => Some("vps.studio-b.yaml".into()),
            "DOCKER_BUILD_IMAGE" => Some("studio-b/build".into()),
            "DOCKER_TARGET_VOLUME" => Some("studio-b-target".into()),
            "POSTGRES_USER" => Some("studiob".into()),
            "POSTGRES_DB" => Some("studiob_db".into()),
            "APP_PORT" => Some("8001".into()),
            _ => None,
        });
        assert_eq!(custom.app_name, "studio-b");
        assert_eq!(custom.docker_local_container, "studio-b-local");
        assert_eq!(custom.vps_config, "vps.studio-b.yaml");
        assert_eq!(custom.docker_build_image, "studio-b/build");
        assert_eq!(custom.docker_target_volume, "studio-b-target");
        assert_eq!(custom.postgres_user, "studiob");
        assert_eq!(custom.postgres_db, "studiob_db");
        assert_eq!(custom.app_port, "8001");
    }

    #[test]
    fn rewrites_database_url_for_docker() {
        assert_eq!(
            rewrite_database_url_for_docker("postgres://u:p@127.0.0.1:5432/db"),
            "postgres://u:p@host.docker.internal:5432/db"
        );
        assert_eq!(
            rewrite_database_url_for_docker("postgres://u:p@localhost:5432/db"),
            "postgres://u:p@host.docker.internal:5432/db"
        );
        assert_eq!(
            rewrite_database_url_for_docker("postgres://u:p@db.internal:5432/db"),
            "postgres://u:p@db.internal:5432/db"
        );
    }
}
