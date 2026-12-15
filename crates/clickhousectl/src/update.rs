use crate::error::{Error, Result};
use crate::failure::FailureKind;
use crate::paths;
use flate2::read::GzDecoder;
use serde::Serialize;
use std::fs;
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tar::Archive;

const BUILDS_BASE_URL: &str = "https://builds.clickhouse.com/clickhousectl";
/// Latest release tag (`vX.Y.Z`), written by `release.yml`'s `publish-latest` job.
const LATEST_MANIFEST_URL: &str = "https://builds.clickhouse.com/clickhousectl/latest.txt";
/// Fallback using GitHub's web redirect rather than the rate-limited REST API.
const LATEST_RELEASE_PAGE_URL: &str = "https://github.com/ClickHouse/clickhousectl/releases/latest";
/// Read `SHA256SUMS` from GitHub rather than `builds.clickhouse.com` so the
/// archive host cannot also vouch for its own checksums.
const RELEASE_DOWNLOAD_BASE_URL: &str =
    "https://github.com/ClickHouse/clickhousectl/releases/download";
const CHECKSUMS_FILE: &str = "SHA256SUMS";
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
const FAILED_RETRY_INTERVAL_SECS: u64 = 60 * 60;

/// Set to `npm` by `npm/bin/cli.js` when spawning the platform binary.
const INSTALL_CHANNEL_ENV: &str = "CLICKHOUSECTL_INSTALL_CHANNEL";

/// Only `Standalone` installs (install script, tarball, cargo) are self-updatable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallChannel {
    Standalone,
    Npm,
    Pip(PipTool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PipTool {
    Pip,
    Uv,
    Pipx,
}

impl InstallChannel {
    /// Detect install channel from `INSTALL_CHANNEL_ENV` (npm) or canonical
    /// executable path + `.dist-info/RECORD` (pip/uv/pipx), so PyPI wheels ship
    /// the identical binary as release archives.
    fn current() -> Self {
        let exe = std::env::current_exe()
            .ok()
            .map(|exe| dunce::canonicalize(&exe).unwrap_or(exe));
        Self::detect(
            std::env::var_os(INSTALL_CHANNEL_ENV).as_deref(),
            exe.as_deref(),
            crate::build_info::VERSION,
        )
    }

    fn detect(marker: Option<&std::ffi::OsStr>, exe: Option<&Path>, version: &str) -> Self {
        if let Some(tool) = exe.and_then(|exe| PipTool::detect_from_exe(exe, version)) {
            return Self::Pip(tool);
        }
        match marker.and_then(|marker| marker.to_str()) {
            Some("npm") => Self::Npm,
            _ => Self::Standalone,
        }
    }

    fn manager(self) -> Option<&'static str> {
        match self {
            Self::Standalone => None,
            Self::Npm => Some("npm"),
            Self::Pip(PipTool::Pip) => Some("pip"),
            Self::Pip(PipTool::Uv) => Some("uv"),
            Self::Pip(PipTool::Pipx) => Some("pipx"),
        }
    }

    fn upgrade_command(self) -> &'static str {
        match self {
            Self::Standalone => "clickhousectl update",
            Self::Npm => "npm install -g clickhousectl@latest",
            Self::Pip(PipTool::Pip) => "pip install --upgrade clickhousectl",
            Self::Pip(PipTool::Uv) => "uv tool upgrade clickhousectl",
            Self::Pip(PipTool::Pipx) => "pipx upgrade clickhousectl",
        }
    }

    fn ensure_self_updatable(self) -> Result<()> {
        match self.manager() {
            None => Ok(()),
            Some(manager) => Err(Error::PackageManagedInstall {
                manager,
                command: self.upgrade_command(),
            }),
        }
    }
}

impl PipTool {
    /// Detect uv/pipx from tool env path components, or plain pip via a sibling
    /// `.dist-info/RECORD` entry matching `exe`'s size and SHA-256.
    fn detect_from_exe(exe: &Path, version: &str) -> Option<Self> {
        let components: Vec<_> = exe
            .components()
            .filter_map(|component| component.as_os_str().to_str())
            .collect();
        let eq = |actual: &str, expected: &str| {
            if cfg!(windows) {
                actual.eq_ignore_ascii_case(expected)
            } else {
                actual == expected
            }
        };
        let under = |parent: &str, child: &str| {
            components
                .windows(2)
                .any(|pair| eq(pair[0], parent) && eq(pair[1], child))
        };
        if under("uv", "tools") {
            Some(Self::Uv)
        } else if under("pipx", "venvs") {
            Some(Self::Pipx)
        } else if has_matching_dist_info_record(exe, version) {
            Some(Self::Pip)
        } else {
            None
        }
    }
}

/// Checks version, size, and `RECORD` SHA-256 so a standalone binary in a
/// shared prefix (e.g. `~/.local/bin`, overlapping with `pip install --user`)
/// is not misdetected from a leftover `.dist-info` directory.
fn has_matching_dist_info_record(exe: &Path, version: &str) -> bool {
    let Some(bin_dir) = exe.parent() else {
        return false;
    };
    let is_script_dir = bin_dir
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            name.eq_ignore_ascii_case("bin") || name.eq_ignore_ascii_case("scripts")
        });
    if !is_script_dir {
        return false;
    }
    let Some(prefix) = bin_dir.parent() else {
        return false;
    };
    let Ok(exe_meta) = fs::metadata(exe) else {
        return false;
    };
    if !exe_meta.is_file() {
        return false;
    }
    let exe_size = exe_meta.len();
    let canonical_exe = dunce::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let dist_info_name = format!("clickhousectl-{version}.dist-info");
    // Hash the binary lazily, only if a RECORD entry matches both path and size.
    let mut cached_sha256: Option<Option<String>> = None;

    let mut pkg_dirs = Vec::new();
    for lib_name in ["lib", "lib64"] {
        let Ok(lib_entries) = fs::read_dir(prefix.join(lib_name)) else {
            continue;
        };
        for lib_entry in lib_entries.flatten() {
            let name = lib_entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !name.starts_with("python") && !name.starts_with("pypy") {
                continue;
            }
            let python_dir = lib_entry.path();
            for pkg_dir_name in ["site-packages", "dist-packages"] {
                pkg_dirs.push(python_dir.join(pkg_dir_name));
            }
        }
    }
    // Windows CPython/venv (`<prefix>\Lib\site-packages`) and `pip install --user`
    // (`%APPDATA%\Python\PythonXY\site-packages`).
    pkg_dirs.push(prefix.join("Lib").join("site-packages"));
    pkg_dirs.push(prefix.join("lib").join("site-packages"));
    pkg_dirs.push(prefix.join("site-packages"));

    for pkg_dir in pkg_dirs {
        let record_path = pkg_dir.join(&dist_info_name).join("RECORD");
        let Ok(record) = fs::read_to_string(&record_path) else {
            continue;
        };
        if record_owns_exe(
            &record,
            &pkg_dir,
            &canonical_exe,
            exe_size,
            &mut cached_sha256,
        ) {
            return true;
        }
    }
    false
}

fn record_owns_exe(
    record: &str,
    pkg_dir: &Path,
    canonical_exe: &Path,
    exe_size: u64,
    cached_sha256: &mut Option<Option<String>>,
) -> bool {
    for line in record.lines() {
        let Some((recorded_path, hash_str, size_str)) = parse_record_line(line) else {
            continue;
        };
        if size_str.parse::<u64>().ok() != Some(exe_size) {
            continue;
        }
        if !hash_str.starts_with("sha256=") {
            continue;
        }
        if !record_path_matches_exe(pkg_dir, &recorded_path, canonical_exe) {
            continue;
        }
        let actual = cached_sha256.get_or_insert_with(|| file_sha256_record(canonical_exe));
        if actual.as_deref() == Some(hash_str) {
            return true;
        }
    }
    false
}

fn parse_record_line(line: &str) -> Option<(String, &str, &str)> {
    let (rest, size_str) = line.rsplit_once(',')?;
    let (path_field, hash_str) = rest.rsplit_once(',')?;
    let path = if let Some(inner) = path_field
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
    {
        inner.replace("\"\"", "\"")
    } else {
        path_field.to_owned()
    };
    if path.is_empty() {
        return None;
    }
    Some((path, hash_str, size_str))
}

/// Normalize `..` lexically first to match how `pip` builds relative `RECORD`
/// paths with `os.path.relpath`, falling back to direct canonicalization.
fn record_path_matches_exe(pkg_dir: &Path, recorded_path: &str, canonical_exe: &Path) -> bool {
    let recorded = Path::new(recorded_path);
    let joined = if recorded.is_absolute() {
        recorded.to_path_buf()
    } else {
        // PEP 376 RECORD entries use `/` separators; split explicitly so Windows
        // paths join native components cleanly.
        let mut path = dunce::simplified(pkg_dir).to_path_buf();
        for segment in recorded_path.split(['/', '\\']) {
            if !segment.is_empty() {
                path.push(segment);
            }
        }
        path
    };
    let lexical = normalize_lexical(&joined);
    if dunce::canonicalize(&lexical).ok().as_deref() == Some(canonical_exe) {
        return true;
    }
    dunce::canonicalize(&joined).ok().as_deref() == Some(canonical_exe)
}

fn normalize_lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::RootDir) => {}
                _ => out.push(component.as_os_str()),
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn file_sha256_record(path: &Path) -> Option<String> {
    use base64::Engine as _;
    use sha2::{Digest, Sha256};
    use std::io::Read as _;

    let mut file = fs::File::open(path).ok()?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hasher.finalize());
    Some(format!("sha256={encoded}"))
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum UpdateAction {
    UpToDate,
    UpdateAvailable,
    Updated,
}

#[derive(Serialize)]
pub struct UpdateResult {
    current_version: String,
    latest_version: String,
    action: UpdateAction,
    #[serde(skip)]
    upgrade_command: &'static str,
}

impl UpdateResult {
    fn checked(current: &str, latest: &str) -> Self {
        Self {
            current_version: current.to_owned(),
            latest_version: latest.strip_prefix('v').unwrap_or(latest).to_owned(),
            action: if is_newer(current, latest) {
                UpdateAction::UpdateAvailable
            } else {
                UpdateAction::UpToDate
            },
            upgrade_command: InstallChannel::Standalone.upgrade_command(),
        }
    }

    /// Experimental builds never check the network or self-update.
    fn experimental_inert() -> Self {
        Self {
            current_version: crate::build_info::VERSION.to_owned(),
            latest_version: crate::build_info::VERSION.to_owned(),
            action: UpdateAction::UpToDate,
            upgrade_command: InstallChannel::Standalone.upgrade_command(),
        }
    }

    pub fn write(&self, output: &mut dyn Write, json: bool) -> Result<()> {
        if json {
            writeln!(output, "{}", serde_json::to_string_pretty(self)?)?;
        } else {
            match self.action {
                UpdateAction::UpToDate => {
                    writeln!(output, "Already up to date (v{}).", self.current_version)?;
                }
                UpdateAction::UpdateAvailable => {
                    writeln!(
                        output,
                        "Update available: v{} → v{}",
                        self.current_version, self.latest_version
                    )?;
                    writeln!(output, "Run `{}` to upgrade.", self.upgrade_command)?;
                }
                UpdateAction::Updated => {
                    writeln!(
                        output,
                        "Updated clickhousectl: v{} → v{}",
                        self.current_version, self.latest_version
                    )?;
                }
            }
        }
        Ok(())
    }
}

fn target_triple() -> Result<&'static str> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    match (os, arch) {
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-musl"),
        ("windows", "x86_64") => Ok("x86_64-pc-windows-msvc"),
        ("windows", "aarch64") => Ok("aarch64-pc-windows-msvc"),
        _ => Err(Error::UnsupportedPlatform {
            os: os.to_string(),
            arch: arch.to_string(),
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveFormat {
    TarGz,
    Zip,
}

impl ArchiveFormat {
    fn for_target(target: &str) -> Self {
        if target.contains("windows") {
            Self::Zip
        } else {
            Self::TarGz
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::TarGz => "tar.gz",
            Self::Zip => "zip",
        }
    }

    fn binary_name(self) -> &'static str {
        match self {
            Self::TarGz => "clickhousectl",
            Self::Zip => "clickhousectl.exe",
        }
    }
}

/// The release archive filename for `target` at tag `latest`.
fn release_archive_name(target: &str, latest: &str) -> String {
    format!(
        "clickhousectl-{}-{}.{}",
        target,
        latest,
        ArchiveFormat::for_target(target).extension()
    )
}

fn parse_version(tag: &str) -> Option<(u32, u32, u32)> {
    let v = tag.strip_prefix('v').unwrap_or(tag);
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() == 3 {
        Some((
            parts[0].parse().ok()?,
            parts[1].parse().ok()?,
            parts[2].parse().ok()?,
        ))
    } else {
        None
    }
}

fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_version(current), parse_version(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

fn parse_release_tag(text: &str) -> Option<String> {
    let tag = text.trim();
    (tag.starts_with('v') && parse_version(tag).is_some()).then(|| tag.to_owned())
}

fn tag_from_release_location(location: &str) -> Option<String> {
    let (_, tag) = location
        .trim_end_matches('/')
        .rsplit_once("/releases/tag/")?;
    parse_release_tag(tag)
}

/// Tag-lookup failure carrying a structured `FailureKind` classified from the
/// HTTP error/status rather than parsed from `message`.
#[derive(Debug)]
struct TagSourceError {
    message: String,
    failure: FailureKind,
}

impl TagSourceError {
    fn no_tag(message: String) -> Self {
        Self {
            message,
            failure: FailureKind::Other,
        }
    }

    fn status(message: String, status: reqwest::StatusCode) -> Self {
        let failure = if status.is_client_error() || status.is_server_error() {
            crate::failure::status_kind(status.as_u16())
        } else {
            FailureKind::Other
        };
        Self { message, failure }
    }
}

impl From<reqwest::Error> for TagSourceError {
    fn from(error: reqwest::Error) -> Self {
        let failure = if error.is_timeout() {
            FailureKind::Timeout
        } else if let Some(status) = error.status() {
            crate::failure::status_kind(status.as_u16())
        } else {
            FailureKind::Transport
        };
        Self {
            message: error.to_string(),
            failure,
        }
    }
}

/// Read `latest.txt`. builds.clickhouse.com caches every path for days, so a
/// unique query string makes the CDN fetch it from the bucket.
async fn fetch_manifest_tag(
    client: &reqwest::Client,
    url: &str,
) -> std::result::Result<String, TagSourceError> {
    let url = format!("{}?t={}", url, now_secs());
    let response = client
        .get(&url)
        .send()
        .await
        .and_then(|r| r.error_for_status())?;
    let body = response.text().await?;
    parse_release_tag(&body)
        .ok_or_else(|| TagSourceError::no_tag(format!("{} did not contain a release tag", url)))
}

async fn fetch_release_redirect_tag(
    client: &reqwest::Client,
    url: &str,
) -> std::result::Result<String, TagSourceError> {
    let response = client.get(url).send().await?;
    response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|location| location.to_str().ok())
        .filter(|_| response.status().is_redirection())
        .and_then(tag_from_release_location)
        .ok_or_else(|| {
            TagSourceError::status(
                format!(
                    "{} returned {} without a release tag redirect",
                    url,
                    response.status()
                ),
                response.status(),
            )
        })
}

async fn resolve_latest_tag(
    client: &reqwest::Client,
    manifest_url: &str,
    release_page_url: &str,
) -> Result<String> {
    let manifest_err = match fetch_manifest_tag(client, manifest_url).await {
        Ok(tag) => return Ok(tag),
        Err(e) => e,
    };
    fetch_release_redirect_tag(client, release_page_url)
        .await
        .map_err(|redirect_err| Error::UpdateCheck {
            message: format!(
                "Could not determine the latest clickhousectl version: {}; {}",
                manifest_err.message, redirect_err.message
            ),
            // Prefer the fallback's class unless it is unclassified (`Other`).
            failure: match redirect_err.failure {
                FailureKind::Other => manifest_err.failure,
                failure => failure,
            },
        })
}

async fn fetch_latest_tag(timeout: std::time::Duration) -> Result<String> {
    let client = crate::http::client_builder()
        .timeout(timeout)
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    tokio::time::timeout(
        timeout,
        resolve_latest_tag(&client, LATEST_MANIFEST_URL, LATEST_RELEASE_PAGE_URL),
    )
    .await
    .map_err(|_| Error::UpdateCheck {
        message: "Timed out determining the latest clickhousectl version".into(),
        failure: FailureKind::Timeout,
    })?
}

/// Match on entry file name (`clickhousectl`) since release tarballs nest it
/// under `clickhousectl-<target>-v<version>/`.
fn extract_binary_from_archive(archive_bytes: &[u8]) -> Result<Vec<u8>> {
    let decoder = GzDecoder::new(Cursor::new(archive_bytes));
    let mut archive = Archive::new(decoder);
    let binary_name = ArchiveFormat::TarGz.binary_name();

    for entry in archive
        .entries()
        .map_err(|e| Error::Extract(format!("Failed to read release archive: {}", e)))?
    {
        let mut entry =
            entry.map_err(|e| Error::Extract(format!("Failed to read archive entry: {}", e)))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|e| Error::Extract(format!("Failed to read archive entry path: {}", e)))?;
        if path.file_name().and_then(|n| n.to_str()) == Some(binary_name) {
            let mut buf = Vec::new();
            io::copy(&mut entry, &mut buf).map_err(|e| {
                Error::Extract(format!("Failed to extract binary from archive: {}", e))
            })?;
            return Ok(buf);
        }
    }

    Err(Error::Extract(format!(
        "Release archive did not contain a {binary_name} binary"
    )))
}

/// Upper bound on an extracted `clickhousectl` release binary (512 MiB),
/// matching `scripts/check-release-assets.py`.
const MAX_ARCHIVE_BINARY: u64 = 512 * 1024 * 1024;

/// Extract the `clickhousectl.exe` binary from a `.zip` release archive.
///
/// The release workflow packages the binary at
/// `clickhousectl-<target>-v<version>/clickhousectl.exe` inside the zip, so we
/// match on the entry's final segment while rejecting parent traversal and
/// duplicate binary entries.
fn extract_binary_from_zip(archive_bytes: &[u8]) -> Result<Vec<u8>> {
    use std::io::Read as _;

    let mut archive = zip::ZipArchive::new(Cursor::new(archive_bytes))
        .map_err(|e| Error::Extract(format!("Failed to read release archive: {}", e)))?;
    let binary_name = ArchiveFormat::Zip.binary_name();
    let mut extracted: Option<Vec<u8>> = None;

    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| Error::Extract(format!("Failed to read archive entry: {}", e)))?;
        if !entry.is_file() {
            continue;
        }
        let name = entry
            .name()
            .map_err(|e| Error::Extract(format!("Failed to read archive entry path: {}", e)))?;
        let segments: Vec<&str> = name.split(['/', '\\']).collect();
        if segments.contains(&"..") {
            return Err(Error::Extract(format!(
                "Release archive entry '{}' contains a parent-directory segment",
                name
            )));
        }
        if segments.last().copied() == Some(binary_name) {
            if extracted.is_some() {
                return Err(Error::Extract(format!(
                    "Release archive contained more than one {binary_name} binary"
                )));
            }
            let mut buf = Vec::new();
            let mut limited = entry.take(MAX_ARCHIVE_BINARY + 1);
            io::copy(&mut limited, &mut buf).map_err(|e| {
                Error::Extract(format!("Failed to extract binary from archive: {}", e))
            })?;
            if buf.len() as u64 > MAX_ARCHIVE_BINARY {
                return Err(Error::Extract(format!(
                    "Release archive {binary_name} exceeds maximum allowed size"
                )));
            }
            extracted = Some(buf);
        }
    }

    extracted.ok_or_else(|| {
        Error::Extract(format!(
            "Release archive did not contain a {binary_name} binary"
        ))
    })
}

/// Extract the `clickhousectl` binary from a release archive using the format
/// matching `target`.
fn extract_binary_for_target(target: &str, archive_bytes: &[u8]) -> Result<Vec<u8>> {
    match ArchiveFormat::for_target(target) {
        ArchiveFormat::TarGz => extract_binary_from_archive(archive_bytes),
        ArchiveFormat::Zip => extract_binary_from_zip(archive_bytes),
    }
}

const EXPLICIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const BACKGROUND_TIMEOUT_MS: u64 = 400;
const BACKGROUND_TIMEOUT: std::time::Duration =
    std::time::Duration::from_millis(BACKGROUND_TIMEOUT_MS);
/// Background-task join budget in `main`: request timeout plus headroom to write the cache.
pub const BACKGROUND_JOIN_TIMEOUT: std::time::Duration =
    std::time::Duration::from_millis(BACKGROUND_TIMEOUT_MS + 100);

pub async fn check_for_update() -> Result<UpdateResult> {
    if cfg!(feature = "experimental") {
        return Ok(UpdateResult::experimental_inert());
    }
    let current = crate::build_info::VERSION;
    let latest = &fetch_latest_tag(EXPLICIT_TIMEOUT).await?;
    let display = latest.strip_prefix('v').unwrap_or(latest);

    // Reset the staleness cache so subsequent commands reflect this explicit check.
    let _ = save_update_check(display);

    let mut result = UpdateResult::checked(current, latest);
    result.upgrade_command = InstallChannel::current().upgrade_command();
    Ok(result)
}

/// Download the latest release and replace the running binary, refusing
/// package-managed installs before any network access.
pub async fn perform_update(json: bool) -> Result<UpdateResult> {
    if cfg!(feature = "experimental") {
        return Ok(UpdateResult::experimental_inert());
    }
    InstallChannel::current().ensure_self_updatable()?;

    let current = crate::build_info::VERSION;
    let latest = &fetch_latest_tag(EXPLICIT_TIMEOUT).await?;
    let mut result = UpdateResult::checked(current, latest);

    if matches!(result.action, UpdateAction::UpToDate) {
        let display = latest.strip_prefix('v').unwrap_or(latest);
        // Refresh the cache so a stale notice cannot keep nagging.
        let _ = save_update_check(display);
        return Ok(result);
    }

    let target = target_triple()?;
    let archive_name = release_archive_name(target, latest);
    let download_url = format!("{}/{}", BUILDS_BASE_URL, archive_name);

    let display = latest.strip_prefix('v').unwrap_or(latest);
    if !json {
        println!("Downloading clickhousectl v{}...", display);
    }

    let sums_url = format!(
        "{}/{}/{}",
        RELEASE_DOWNLOAD_BASE_URL, latest, CHECKSUMS_FILE
    );
    let client = crate::http::client_builder()
        .timeout(std::time::Duration::from_secs(300))
        .build()?;
    let archive_bytes =
        download_verified_archive(&client, &download_url, &sums_url, &archive_name).await?;
    let binary_bytes = extract_binary_for_target(target, &archive_bytes)?;

    let current_exe = std::env::current_exe().map_err(|e| {
        Error::Io(std::io::Error::new(
            e.kind(),
            format!("Could not determine current executable path: {}", e),
        ))
    })?;

    // `dunce` keeps `\\?\` verbatim paths out of replace_binary's error messages.
    let actual_path = dunce::canonicalize(&current_exe).unwrap_or(current_exe);
    replace_binary(&actual_path, &binary_bytes, PROBE_TIMEOUT).await?;

    let _ = clear_update_check();
    result.action = UpdateAction::Updated;
    Ok(result)
}

async fn download(client: &reqwest::Client, url: &str) -> Result<Vec<u8>> {
    let response = client
        .get(url)
        .send()
        .await?
        .error_for_status()
        .map_err(|e| Error::Download(format!("Download failed: {}", e)))?;
    Ok(response.bytes().await?.to_vec())
}

/// Download the archive and verify its SHA-256 against the release's `SHA256SUMS`
/// (fails closed on missing checksums, missing entry, or mismatch).
async fn download_verified_archive(
    client: &reqwest::Client,
    archive_url: &str,
    sums_url: &str,
    archive_name: &str,
) -> Result<Vec<u8>> {
    let sums = download(client, sums_url).await?;
    let expected =
        expected_sha256(&String::from_utf8_lossy(&sums), archive_name).ok_or_else(|| {
            Error::ArchiveVerification(format!("{} has no SHA-256 for {}", sums_url, archive_name))
        })?;
    let archive = download(client, archive_url).await?;
    let actual = sha256_hex(&archive);
    if actual != expected {
        return Err(Error::ArchiveVerification(format!(
            "{} does not match {}: expected SHA-256 {}, got {}",
            archive_name, sums_url, expected, actual
        )));
    }
    Ok(archive)
}

/// Parse `sha256sum` lines (`<digest>  <name>` or `<digest> *<name>`) for `file`.
fn expected_sha256(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (digest, name) = line.trim_end_matches('\r').split_once(' ')?;
        let name = name.strip_prefix([' ', '*'])?;
        (name == file && digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()))
            .then(|| digest.to_ascii_lowercase())
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Stage `binary` in `target`'s directory, verify it runs `--version`, then
/// atomically rename it over `target` (leaving `target` untouched on failure).
async fn replace_binary(
    target: &Path,
    binary: &[u8],
    probe_timeout: std::time::Duration,
) -> Result<()> {
    replace_binary_with_probe(target, binary, |candidate| async move {
        probe_binary(&candidate, probe_timeout).await
    })
    .await
}

async fn replace_binary_with_probe<F, Fut>(target: &Path, binary: &[u8], probe: F) -> Result<()>
where
    F: FnOnce(PathBuf) -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let dir = target.parent().ok_or_else(|| {
        Error::Download(format!(
            "Cannot replace {}: it has no parent directory",
            target.display()
        ))
    })?;
    let write_error = |e: io::Error| {
        Error::Download(format!(
            "Failed to write update to {}: {}. Check file permissions.",
            dir.display(),
            e
        ))
    };
    let mut builder = tempfile::Builder::new();
    builder.prefix(".clickhousectl-update-");
    #[cfg(not(unix))]
    builder.suffix(".exe");
    let mut file = builder.tempfile_in(dir).map_err(write_error)?;
    file.write_all(binary).map_err(write_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))
            .map_err(|e| Error::Download(format!("Failed to set executable permissions: {}", e)))?;
    }
    // Close the file before running it: Linux refuses to execute a file that
    // is open for writing, and Windows refuses to execute a file with an open
    // write handle. The path is still removed on drop.
    let candidate = file.into_temp_path();

    probe(candidate.to_path_buf()).await?;

    #[cfg(unix)]
    {
        candidate.persist(target).map_err(|e| {
            Error::Download(format!(
                "Failed to replace binary at {}: {}. Check file permissions.",
                target.display(),
                e.error
            ))
        })?;
    }
    #[cfg(not(unix))]
    {
        replace_binary_windows(dir, target, candidate)?;
    }
    Ok(())
}

/// Swap a Windows executable in place: Windows forbids overwriting a running
/// `.exe`, but allows renaming it out of the way first.
#[cfg(not(unix))]
fn replace_binary_windows(dir: &Path, target: &Path, candidate: tempfile::TempPath) -> Result<()> {
    sweep_stale_windows_backups(dir, target);

    let backup = choose_windows_backup_path(target);
    fs::rename(target, &backup).map_err(|e| {
        Error::Download(format!(
            "Failed to move existing binary {} to {}: {}. Check file permissions.",
            target.display(),
            backup.display(),
            e
        ))
    })?;

    if let Err(e) = persist_windows_candidate(candidate, target) {
        if let Err(rollback_err) = fs::rename(&backup, target) {
            return Err(Error::Download(format!(
                "Failed to replace binary at {}: {} (and restoring previous binary from {} also failed: {}). \
                 Move {} back to {} manually.",
                target.display(),
                e,
                backup.display(),
                rollback_err,
                backup.display(),
                target.display(),
            )));
        }
        return Err(Error::Download(format!(
            "Failed to replace binary at {}: {}. Check file permissions.",
            target.display(),
            e
        )));
    }

    // Best-effort cleanup: remains on disk if the current process still holds
    // the renamed image mapped, and will be swept on the next update.
    let _ = remove_file_clearing_readonly(&backup);
    Ok(())
}

#[cfg(not(unix))]
fn remove_file_clearing_readonly(path: &Path) -> bool {
    if fs::remove_file(path).is_ok() {
        return true;
    }
    if let Ok(mut perms) = fs::metadata(path).map(|m| m.permissions())
        && perms.readonly()
    {
        // Only compiled under `#[cfg(not(unix))]`, where `readonly` clears
        // Windows `FILE_ATTRIBUTE_READONLY` rather than setting Unix 0o666.
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        let _ = fs::set_permissions(path, perms);
        return fs::remove_file(path).is_ok();
    }
    false
}

#[cfg(not(unix))]
fn sweep_stale_windows_backups(dir: &Path, target: &Path) {
    let Some(base_name) = target.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let plain_old = format!("{base_name}.old");
    let pid_prefix = format!("{base_name}.");
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let is_backup = name == plain_old
            || (name.starts_with(&pid_prefix)
                && name.ends_with(".old")
                && !name[pid_prefix.len()..name.len() - 4].is_empty()
                && name[pid_prefix.len()..name.len() - 4]
                    .chars()
                    .all(|c| c.is_ascii_digit()));
        if is_backup {
            let _ = remove_file_clearing_readonly(&entry.path());
        }
    }
}

#[cfg(not(unix))]
fn choose_windows_backup_path(target: &Path) -> PathBuf {
    let mut plain = target.as_os_str().to_os_string();
    plain.push(".old");
    let plain = PathBuf::from(plain);
    if !plain.exists() || remove_file_clearing_readonly(&plain) {
        return plain;
    }
    let pid = std::process::id();
    for attempt in 0u32..100 {
        let mut alt = target.as_os_str().to_os_string();
        if attempt == 0 {
            alt.push(format!(".{pid}.old"));
        } else {
            alt.push(format!(".{pid}{attempt}.old"));
        }
        let alt = PathBuf::from(alt);
        if !alt.exists() || remove_file_clearing_readonly(&alt) {
            return alt;
        }
    }
    plain
}

#[cfg(not(unix))]
fn persist_windows_candidate(mut candidate: tempfile::TempPath, target: &Path) -> io::Result<()> {
    let mut attempts = 0;
    loop {
        match candidate.persist(target) {
            Ok(()) => return Ok(()),
            Err(e) if attempts < 20 && is_windows_transient_lock(&e.error) => {
                attempts += 1;
                candidate = e.path;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => return Err(e.error),
        }
    }
}

#[cfg(windows)]
fn is_windows_transient_lock(error: &io::Error) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};

    matches!(
        error.raw_os_error(),
        Some(code)
            if code == ERROR_SHARING_VIOLATION as i32 || code == ERROR_ACCESS_DENIED as i32
    )
}

#[cfg(all(not(unix), not(windows)))]
fn is_windows_transient_lock(_error: &io::Error) -> bool {
    false
}

/// Smoke-test `<binary> --version` offline (no network/telemetry) before swap.
async fn probe_binary(binary: &Path, timeout: std::time::Duration) -> Result<()> {
    let failed = |reason: String| {
        Error::Download(format!(
            "The downloaded clickhousectl did not run ({reason}); the installed binary was left unchanged"
        ))
    };
    let mut command = tokio::process::Command::new(binary);
    command
        .arg("--version")
        .env(crate::timing::UPDATE_CHECK_TIMEOUT_ENV, "0")
        .env("DO_NOT_TRACK", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = spawn_retrying_busy(&mut command).map_err(|e| failed(e.to_string()))?;
    match tokio::time::timeout(timeout, child.wait()).await {
        Ok(Ok(status)) if status.success() => Ok(()),
        Ok(Ok(status)) => Err(failed(format!("`--version` exited with {status}"))),
        Ok(Err(e)) => Err(failed(e.to_string())),
        Err(_) => Err(failed(format!(
            "`--version` did not finish within {}s",
            timeout.as_secs()
        ))),
    }
}

/// Spawn `command`, retrying briefly while the file is busy: on Unix, another
/// thread's fork can still hold the just-closed write handle open (`ETXTBSY`).
#[cfg(unix)]
fn spawn_retrying_busy(command: &mut tokio::process::Command) -> io::Result<tokio::process::Child> {
    let mut attempts = 0;
    loop {
        match command.spawn() {
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && attempts < 20 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            result => return result,
        }
    }
}

/// Retry briefly on Windows when AV real-time scanning or image teardown holds
/// a transient lock on the freshly written `.exe`.
#[cfg(not(unix))]
fn spawn_retrying_busy(command: &mut tokio::process::Command) -> io::Result<tokio::process::Child> {
    let mut attempts = 0;
    loop {
        match command.spawn() {
            Err(e) if is_windows_transient_lock(&e) && attempts < 20 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            result => return result,
        }
    }
}

/// Disables implicit update checks and notices (`DO_NOT_TRACK` truthiness);
/// explicit `clickhousectl update` still checks.
const NO_UPDATE_CHECK_ENV: &str = "CLICKHOUSECTL_NO_UPDATE_CHECK";

fn update_check_disabled(value: Option<&str>) -> bool {
    matches!(value, Some(v) if !v.is_empty() && v != "0" && v != "false")
}

fn update_check_disabled_by_env() -> bool {
    let value = std::env::var_os(NO_UPDATE_CHECK_ENV).map(|v| v.to_string_lossy().into_owned());
    update_check_disabled(value.as_deref())
}

fn update_check_path() -> Result<PathBuf> {
    Ok(paths::base_dir()?.join("last_update_check"))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Cached update check: `<unix_ts>\n<latest_version>[\nfailed]`.
/// The optional third line keeps the format compatible with older two-line readers.
#[derive(Debug, Clone, PartialEq, Eq)]
struct UpdateCheck {
    checked_at: u64,
    latest_version: String,
    failed: bool,
}

const FAILED_MARKER: &str = "failed";

impl UpdateCheck {
    fn parse(content: &str) -> Option<Self> {
        let mut lines = content.lines();
        let checked_at = lines.next()?.parse().ok()?;
        let latest_version = lines.next()?.to_string();
        let failed = lines
            .next()
            .is_some_and(|line| line.trim() == FAILED_MARKER);
        Some(Self {
            checked_at,
            latest_version,
            failed,
        })
    }

    fn render(&self) -> String {
        let mut content = format!("{}\n{}", self.checked_at, self.latest_version);
        if self.failed {
            content.push('\n');
            content.push_str(FAILED_MARKER);
        }
        content
    }

    fn is_stale(&self, now: u64) -> bool {
        let interval = if self.failed {
            FAILED_RETRY_INTERVAL_SECS
        } else {
            CHECK_INTERVAL_SECS
        };
        now.saturating_sub(self.checked_at) >= interval
    }
}

fn write_update_check(check: &UpdateCheck) -> Result<()> {
    let path = update_check_path()?;
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(&path, check.render())?;
    Ok(())
}

fn save_update_check(latest_version: &str) -> Result<()> {
    write_update_check(&UpdateCheck {
        checked_at: now_secs(),
        latest_version: latest_version.to_string(),
        failed: false,
    })
}

fn read_update_check() -> Option<UpdateCheck> {
    let path = update_check_path().ok()?;
    UpdateCheck::parse(&fs::read_to_string(path).ok()?)
}

fn clear_update_check() -> Result<()> {
    let path = update_check_path()?;
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::Io(e)),
    }
}

fn cache_is_stale(cache: Option<&UpdateCheck>, now: u64) -> bool {
    cache.is_none_or(|check| check.is_stale(now))
}

/// Print an update notice from cache only (no network).
pub fn print_cached_update_notice() {
    if cfg!(feature = "experimental") || update_check_disabled_by_env() {
        return;
    }
    if let Some(check) = read_update_check() {
        let current = crate::build_info::VERSION;
        if is_newer(current, &check.latest_version) {
            eprintln!(
                "\nThere is a new version of clickhousectl. Update with `{}`.",
                InstallChannel::current().upgrade_command()
            );
        }
    }
}

/// Refresh the cache silently; failed checks keep any previously cached newer
/// version and retry after [`FAILED_RETRY_INTERVAL_SECS`].
async fn do_refresh_update_cache(timeout: std::time::Duration) {
    let current = crate::build_info::VERSION;
    match fetch_latest_tag(timeout).await {
        Ok(latest) => {
            let display = latest.strip_prefix('v').unwrap_or(&latest);
            let _ = save_update_check(display);
        }
        Err(_) => {
            let latest_version = read_update_check()
                .map(|check| check.latest_version)
                .unwrap_or_else(|| current.to_string());
            let _ = write_update_check(&UpdateCheck {
                checked_at: now_secs(),
                latest_version,
                failed: true,
            });
        }
    }
}

/// Refresh the update cache if stale (used in the background and by `--version`).
pub async fn refresh_update_cache() {
    if cfg!(feature = "experimental")
        || update_check_disabled_by_env()
        || !cache_is_stale(read_update_check().as_ref(), now_secs())
    {
        return;
    }
    let timeout = crate::timing::duration_override(
        crate::timing::UPDATE_CHECK_TIMEOUT_ENV,
        BACKGROUND_TIMEOUT,
    );
    // `CHCTL_UPDATE_CHECK_TIMEOUT_MS=0` skips implicit checks (used by subprocess tests).
    if timeout.is_zero() {
        return;
    }
    do_refresh_update_cache(timeout).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_update_check_preserves_the_current_and_actual_latest_versions() {
        for (latest, action) in [
            ("v0.5.0", "update_available"),
            ("v0.4.2", "up_to_date"),
            ("v0.4.1", "up_to_date"),
        ] {
            let result = UpdateResult::checked("0.4.2", latest);
            let mut output = Vec::new();
            result.write(&mut output, true).unwrap();
            let value: serde_json::Value = serde_json::from_slice(&output).unwrap();
            assert_eq!(value["current_version"], "0.4.2");
            assert_eq!(value["latest_version"], latest.trim_start_matches('v'));
            assert_eq!(value["action"], action);
        }
    }

    #[cfg(feature = "experimental")]
    #[tokio::test]
    async fn experimental_update_is_inert_and_reports_up_to_date() {
        for result in [
            check_for_update().await.unwrap(),
            perform_update(true).await.unwrap(),
        ] {
            let mut output = Vec::new();
            result.write(&mut output, true).unwrap();
            let value: serde_json::Value = serde_json::from_slice(&output).unwrap();
            assert_eq!(value["action"], "up_to_date");
            assert_eq!(value["current_version"], crate::build_info::VERSION);
            assert_eq!(value["latest_version"], crate::build_info::VERSION);
            assert!(
                value["current_version"]
                    .as_str()
                    .unwrap()
                    .contains("experimental")
            );
        }
    }

    #[test]
    fn json_update_completion_reports_the_upgrade() {
        let mut result = UpdateResult::checked("0.4.2", "v0.5.0");
        result.action = UpdateAction::Updated;
        let mut output = Vec::new();
        result.write(&mut output, true).unwrap();
        let value: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(value["action"], "updated");
        assert_eq!(value["current_version"], "0.4.2");
        assert_eq!(value["latest_version"], "0.5.0");
    }

    fn write_pip_layout(
        prefix: &Path,
        rel_pkg_dir: &str,
        dist_info_version: &str,
        binary_bytes: &[u8],
        recorded_bytes: Option<&[u8]>,
        recorded_path: &str,
    ) -> PathBuf {
        let bin_dir = prefix.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let exe = bin_dir.join("clickhousectl");
        fs::write(&exe, binary_bytes).unwrap();

        let dist_info_dir = prefix
            .join(rel_pkg_dir)
            .join(format!("clickhousectl-{dist_info_version}.dist-info"));
        fs::create_dir_all(&dist_info_dir).unwrap();
        if let Some(bytes) = recorded_bytes {
            use base64::Engine as _;
            use sha2::{Digest, Sha256};
            let digest =
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(bytes));
            let record = format!(
                "{recorded_path},sha256={digest},{}\nclickhousectl-{dist_info_version}.dist-info/RECORD,,\n",
                bytes.len()
            );
            fs::write(dist_info_dir.join("RECORD"), record).unwrap();
        }
        exe
    }

    #[test]
    fn install_channel_comes_from_the_install_layout_or_the_npm_marker() {
        use std::ffi::OsStr;
        const VERSION: &str = "0.6.1";
        let temp = tempfile::tempdir().unwrap();
        let plain = temp.path().join("bin/clickhousectl");
        let detect = InstallChannel::detect;
        assert_eq!(
            detect(None, Some(&plain), VERSION),
            InstallChannel::Standalone
        );
        assert_eq!(detect(None, None, VERSION), InstallChannel::Standalone);
        assert_eq!(
            detect(Some(OsStr::new("npm")), Some(&plain), VERSION),
            InstallChannel::Npm
        );
        for marker in ["", "NPM", "pip", "tarball"] {
            assert_eq!(
                detect(Some(OsStr::new(marker)), Some(&plain), VERSION),
                InstallChannel::Standalone,
                "{marker:?}"
            );
        }
        for (exe, tool) in [
            (
                "/home/u/.local/share/uv/tools/clickhousectl/bin/clickhousectl",
                PipTool::Uv,
            ),
            (
                "/home/u/.local/share/pipx/venvs/clickhousectl/bin/clickhousectl",
                PipTool::Pipx,
            ),
        ] {
            assert_eq!(
                detect(Some(OsStr::new("npm")), Some(Path::new(exe)), VERSION),
                InstallChannel::Pip(tool),
                "{exe}"
            );
        }

        let payload = b"fake clickhousectl binary bytes";
        for rel_pkg_dir in [
            "lib/python3.12/site-packages",
            "lib/python/site-packages",
            "lib/python3.12/dist-packages",
            "lib64/python3.11/site-packages",
            "lib/pypy3.10/site-packages",
        ] {
            let prefix = tempfile::tempdir().unwrap();
            let exe = write_pip_layout(
                prefix.path(),
                rel_pkg_dir,
                VERSION,
                payload,
                Some(payload),
                "../../../bin/clickhousectl",
            );
            assert_eq!(
                detect(Some(OsStr::new("npm")), Some(&exe), VERSION),
                InstallChannel::Pip(PipTool::Pip),
                "{rel_pkg_dir}"
            );
        }

        let quoted_parent = tempfile::tempdir().unwrap();
        let quoted_prefix = quoted_parent.path().join("with,comma");
        let quoted_exe = write_pip_layout(
            &quoted_prefix,
            "lib/python3.12/site-packages",
            VERSION,
            payload,
            Some(payload),
            &format!("\"{}\"", quoted_prefix.join("bin/clickhousectl").display()),
        );
        assert_eq!(
            detect(None, Some(&quoted_exe), VERSION),
            InstallChannel::Pip(PipTool::Pip)
        );

        let unrelated = tempfile::tempdir().unwrap();
        fs::create_dir_all(unrelated.path().join("bin")).unwrap();
        let unrelated_exe = unrelated.path().join("bin/clickhousectl");
        fs::write(&unrelated_exe, payload).unwrap();
        fs::create_dir_all(
            unrelated
                .path()
                .join("lib/python3.12/site-packages/other-1.0.0.dist-info"),
        )
        .unwrap();
        assert_eq!(
            detect(None, Some(&unrelated_exe), VERSION),
            InstallChannel::Standalone
        );
        let non_bin = tempfile::tempdir().unwrap();
        fs::create_dir_all(non_bin.path().join("vendor")).unwrap();
        let non_bin_exe = non_bin.path().join("vendor/clickhousectl");
        fs::write(&non_bin_exe, payload).unwrap();
        fs::create_dir_all(
            non_bin
                .path()
                .join("lib/python3.12/site-packages/clickhousectl-0.6.1.dist-info"),
        )
        .unwrap();
        assert_eq!(
            detect(None, Some(&non_bin_exe), VERSION),
            InstallChannel::Standalone
        );
    }

    #[test]
    fn leftover_or_mismatched_dist_info_does_not_mark_standalone_binary_as_pip() {
        const VERSION: &str = "0.6.1";
        let standalone = b"standalone clickhousectl binary v0.6.1";

        let older_version = tempfile::tempdir().unwrap();
        let exe = write_pip_layout(
            older_version.path(),
            "lib/python3.12/site-packages",
            "0.6.0",
            standalone,
            Some(standalone),
            "../../../bin/clickhousectl",
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        let wrong_size = tempfile::tempdir().unwrap();
        let exe = write_pip_layout(
            wrong_size.path(),
            "lib/python3.12/site-packages",
            VERSION,
            standalone,
            Some(b"older pip binary"),
            "../../../bin/clickhousectl",
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        let mut altered = standalone.to_vec();
        altered[0] ^= 0xff;
        let wrong_hash = tempfile::tempdir().unwrap();
        let exe = write_pip_layout(
            wrong_hash.path(),
            "lib/python3.12/site-packages",
            VERSION,
            standalone,
            Some(&altered),
            "../../../bin/clickhousectl",
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        let missing_record = tempfile::tempdir().unwrap();
        let exe = write_pip_layout(
            missing_record.path(),
            "lib/python3.12/site-packages",
            VERSION,
            standalone,
            None,
            "../../../bin/clickhousectl",
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        let wrong_target = tempfile::tempdir().unwrap();
        let exe = write_pip_layout(
            wrong_target.path(),
            "lib/python3.12/site-packages",
            VERSION,
            standalone,
            Some(standalone),
            "../../../bin/other-binary",
        );
        fs::write(wrong_target.path().join("bin/other-binary"), standalone).unwrap();
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );
    }

    #[test]
    fn package_managed_channels_refuse_self_update_with_their_upgrade_command() {
        assert!(InstallChannel::Standalone.ensure_self_updatable().is_ok());
        for (channel, manager, command) in [
            (
                InstallChannel::Npm,
                "npm",
                "npm install -g clickhousectl@latest",
            ),
            (
                InstallChannel::Pip(PipTool::Pip),
                "pip",
                "pip install --upgrade clickhousectl",
            ),
            (
                InstallChannel::Pip(PipTool::Uv),
                "uv",
                "uv tool upgrade clickhousectl",
            ),
            (
                InstallChannel::Pip(PipTool::Pipx),
                "pipx",
                "pipx upgrade clickhousectl",
            ),
        ] {
            let err = channel.ensure_self_updatable().unwrap_err();
            assert!(
                matches!(
                    &err,
                    Error::PackageManagedInstall { manager: m, command: c }
                        if *m == manager && *c == command
                ),
                "got: {err:?}"
            );
            assert_eq!(err.exit_code(), 1);
            assert_eq!(channel.upgrade_command(), command);
        }
    }

    #[test]
    fn update_available_names_the_channel_upgrade_command() {
        let mut result = UpdateResult::checked("0.4.2", "v0.5.0");
        result.upgrade_command = InstallChannel::Npm.upgrade_command();
        let mut output = Vec::new();
        result.write(&mut output, false).unwrap();
        let text = String::from_utf8(output).unwrap();
        assert!(
            text.contains("npm install -g clickhousectl@latest"),
            "got: {text}"
        );
    }

    #[test]
    fn test_parse_version() {
        assert_eq!(parse_version("v0.1.17"), Some((0, 1, 17)));
        assert_eq!(parse_version("0.1.17"), Some((0, 1, 17)));
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version("v1.2"), None);
        assert_eq!(parse_version("garbage"), None);
    }

    #[test]
    fn test_is_newer() {
        assert!(is_newer("0.1.17", "v0.2.0"));
        assert!(is_newer("0.1.17", "0.1.18"));
        assert!(is_newer("0.1.17", "1.0.0"));
        assert!(!is_newer("0.1.17", "0.1.17"));
        assert!(!is_newer("0.1.17", "0.1.16"));
        assert!(!is_newer("0.2.0", "0.1.99"));
    }

    fn check(checked_at: u64, failed: bool) -> UpdateCheck {
        UpdateCheck {
            checked_at,
            latest_version: "0.2.0".into(),
            failed,
        }
    }

    #[test]
    fn completed_checks_hold_for_a_day_and_failed_ones_for_an_hour() {
        let now = 1_000_000;
        assert!(cache_is_stale(None, now));
        for (failed, interval) in [
            (false, CHECK_INTERVAL_SECS),
            (true, FAILED_RETRY_INTERVAL_SECS),
        ] {
            assert!(!cache_is_stale(Some(&check(now, failed)), now));
            assert!(!cache_is_stale(
                Some(&check(now - (interval - 1), failed)),
                now
            ));
            assert!(cache_is_stale(Some(&check(now - interval, failed)), now));
        }
        assert!(!cache_is_stale(Some(&check(now + 10, true)), now));
    }

    #[test]
    fn cache_file_reads_old_two_line_entries_and_round_trips_failures() {
        assert_eq!(
            UpdateCheck::parse("1700000000\n0.5.1"),
            Some(check_v(false))
        );
        assert_eq!(
            UpdateCheck::parse("1700000000\n0.5.1\nfailed"),
            Some(check_v(true))
        );
        for entry in [check_v(false), check_v(true)] {
            let rendered = entry.render();
            assert_eq!(UpdateCheck::parse(&rendered), Some(entry));
            let mut lines = rendered.lines();
            assert_eq!(lines.next(), Some("1700000000"));
            assert_eq!(lines.next(), Some("0.5.1"));
        }
        for invalid in ["", "1700000000", "not-a-time\n0.5.1"] {
            assert_eq!(UpdateCheck::parse(invalid), None, "{invalid:?}");
        }
    }

    fn check_v(failed: bool) -> UpdateCheck {
        UpdateCheck {
            checked_at: 1_700_000_000,
            latest_version: "0.5.1".into(),
            failed,
        }
    }

    #[test]
    fn update_check_opt_out_follows_do_not_track_truthiness() {
        for value in ["1", "true", "yes"] {
            assert!(update_check_disabled(Some(value)), "{value:?}");
        }
        for value in [None, Some(""), Some("0"), Some("false")] {
            assert!(!update_check_disabled(value), "{value:?}");
        }
    }

    #[test]
    fn test_target_triple() {
        let target = target_triple().unwrap();
        assert!(target.contains('-'));
    }

    fn build_release_archive(inner_dir: &str, binary_bytes: &[u8]) -> Vec<u8> {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use tar::Builder;

        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut builder = Builder::new(encoder);

        let mut header = tar::Header::new_gnu();
        header
            .set_path(format!("{}/clickhousectl", inner_dir))
            .unwrap();
        header.set_size(binary_bytes.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        builder.append(&header, binary_bytes).unwrap();

        builder.into_inner().unwrap().finish().unwrap()
    }

    #[test]
    fn extracts_clickhousectl_binary_from_release_archive() {
        let payload = b"\x7fELF fake binary contents".as_slice();
        let archive = build_release_archive("clickhousectl-aarch64-apple-darwin-v0.0.1", payload);

        let extracted = extract_binary_from_archive(&archive).unwrap();
        assert_eq!(extracted, payload);
    }

    #[test]
    fn extract_fails_when_archive_has_no_clickhousectl_entry() {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use tar::Builder;
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let builder = Builder::new(encoder);
        let empty = builder.into_inner().unwrap().finish().unwrap();

        let err = extract_binary_from_archive(&empty).unwrap_err();
        assert!(matches!(&err, Error::Extract(_)), "got: {err:?}");
        assert!(err.to_string().contains("clickhousectl"), "got: {err}");
    }

    fn build_zip_release_archive(entries: &[(&str, Option<&[u8]>)]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (name, contents) in entries {
                match contents {
                    Some(bytes) => {
                        writer.start_file(*name, options).unwrap();
                        writer.write_all(bytes).unwrap();
                    }
                    None => {
                        writer.add_directory(*name, options).unwrap();
                    }
                }
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    #[test]
    fn extracts_clickhousectl_exe_from_zip_release_archive() {
        let payload = b"MZ fake windows pe binary".as_slice();
        let archive = build_zip_release_archive(&[
            ("clickhousectl-x86_64-pc-windows-msvc-v0.6.1/", None),
            (
                "clickhousectl-x86_64-pc-windows-msvc-v0.6.1/LICENSE",
                Some(b"Apache-2.0"),
            ),
            (
                "clickhousectl-x86_64-pc-windows-msvc-v0.6.1/clickhousectl.exe",
                Some(payload),
            ),
        ]);

        assert_eq!(extract_binary_from_zip(&archive).unwrap(), payload);
        assert_eq!(
            extract_binary_for_target("x86_64-pc-windows-msvc", &archive).unwrap(),
            payload
        );

        // Windows zip tools may emit backslash separators.
        let backslash_archive = build_zip_release_archive(&[(
            r"clickhousectl-aarch64-pc-windows-msvc-v0.6.1\clickhousectl.exe",
            Some(payload),
        )]);
        assert_eq!(
            extract_binary_from_zip(&backslash_archive).unwrap(),
            payload
        );
    }

    #[test]
    fn extract_from_zip_fails_when_archive_has_no_clickhousectl_exe_entry() {
        for archive in [
            build_zip_release_archive(&[]),
            build_zip_release_archive(&[
                ("clickhousectl-x86_64-pc-windows-msvc-v0.6.1/", None),
                (
                    "clickhousectl-x86_64-pc-windows-msvc-v0.6.1/clickhousectl.exe/",
                    None,
                ),
                (
                    "clickhousectl-x86_64-pc-windows-msvc-v0.6.1/README.md",
                    Some(b"hello"),
                ),
            ]),
        ] {
            let err = extract_binary_from_zip(&archive).unwrap_err();
            assert!(matches!(&err, Error::Extract(_)), "got: {err:?}");
            assert!(err.to_string().contains("clickhousectl.exe"), "got: {err}");
        }

        let err = extract_binary_from_zip(b"not a zip archive").unwrap_err();
        assert!(matches!(&err, Error::Extract(_)), "got: {err:?}");

        let duplicate = build_zip_release_archive(&[
            (
                "clickhousectl-x86_64-pc-windows-msvc-v0.6.1/clickhousectl.exe",
                Some(b"first"),
            ),
            ("other/clickhousectl.exe", Some(b"second")),
        ]);
        assert!(matches!(
            extract_binary_from_zip(&duplicate).unwrap_err(),
            Error::Extract(_)
        ));

        let traversal = build_zip_release_archive(&[("../clickhousectl.exe", Some(b"evil"))]);
        assert!(matches!(
            extract_binary_from_zip(&traversal).unwrap_err(),
            Error::Extract(_)
        ));
    }

    #[test]
    fn windows_scripts_pip_layouts_detect_matching_dist_info_record() {
        for (pkg_rel, record_rel) in [
            ("Lib/site-packages", "../../Scripts/clickhousectl.exe"),
            ("site-packages", "../Scripts/clickhousectl.exe"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let exe = dir.path().join("Scripts").join("clickhousectl.exe");
            let pkg_dir = dir.path().join(pkg_rel);
            let dist_info = pkg_dir.join("clickhousectl-1.2.3.dist-info");
            fs::create_dir_all(exe.parent().unwrap()).unwrap();
            fs::create_dir_all(&dist_info).unwrap();
            let payload = b"MZ fake clickhousectl binary";
            fs::write(&exe, payload).unwrap();
            let digest = file_sha256_record(&exe).unwrap();
            fs::write(
                dist_info.join("RECORD"),
                format!("{record_rel},{digest},{}\n", payload.len()),
            )
            .unwrap();

            assert_eq!(
                PipTool::detect_from_exe(&exe, "1.2.3"),
                Some(PipTool::Pip),
                "layout {pkg_rel}"
            );
        }
    }

    #[test]
    fn release_archive_name_uses_tar_gz_for_unix_and_zip_for_windows() {
        for (target, expected_name, expected_binary) in [
            (
                "x86_64-apple-darwin",
                "clickhousectl-x86_64-apple-darwin-v0.6.1.tar.gz",
                "clickhousectl",
            ),
            (
                "aarch64-apple-darwin",
                "clickhousectl-aarch64-apple-darwin-v0.6.1.tar.gz",
                "clickhousectl",
            ),
            (
                "x86_64-unknown-linux-musl",
                "clickhousectl-x86_64-unknown-linux-musl-v0.6.1.tar.gz",
                "clickhousectl",
            ),
            (
                "aarch64-unknown-linux-musl",
                "clickhousectl-aarch64-unknown-linux-musl-v0.6.1.tar.gz",
                "clickhousectl",
            ),
            (
                "x86_64-pc-windows-msvc",
                "clickhousectl-x86_64-pc-windows-msvc-v0.6.1.zip",
                "clickhousectl.exe",
            ),
            (
                "aarch64-pc-windows-msvc",
                "clickhousectl-aarch64-pc-windows-msvc-v0.6.1.zip",
                "clickhousectl.exe",
            ),
        ] {
            assert_eq!(release_archive_name(target, "v0.6.1"), expected_name);
            assert_eq!(
                ArchiveFormat::for_target(target).binary_name(),
                expected_binary
            );
        }

        let unix_payload = b"\x7fELF fake unix binary".as_slice();
        let tar_archive = build_release_archive(
            "clickhousectl-x86_64-unknown-linux-musl-v0.6.1",
            unix_payload,
        );
        assert_eq!(
            extract_binary_for_target("x86_64-unknown-linux-musl", &tar_archive).unwrap(),
            unix_payload
        );
    }

    #[test]
    fn release_tags_need_a_v_prefix_and_three_numeric_parts() {
        assert_eq!(parse_release_tag("v0.5.0\n").as_deref(), Some("v0.5.0"));
        assert_eq!(parse_release_tag("  v1.2.3  ").as_deref(), Some("v1.2.3"));
        for bad in [
            "",
            "0.5.0",
            "v0.5",
            "v0.5.0-rc1",
            "<html>",
            "v0.5.0\nv0.6.0",
        ] {
            assert_eq!(parse_release_tag(bad), None, "{:?}", bad);
        }
    }

    #[test]
    fn release_location_yields_its_tag() {
        assert_eq!(
            tag_from_release_location(
                "https://github.com/ClickHouse/clickhousectl/releases/tag/v0.5.0"
            )
            .as_deref(),
            Some("v0.5.0")
        );
        assert_eq!(
            tag_from_release_location("https://github.com/ClickHouse/clickhousectl/releases"),
            None
        );
    }

    #[cfg(unix)]
    mod replace {
        use super::super::*;

        const TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

        fn installed(dir: &Path) -> PathBuf {
            let target = dir.join("clickhousectl");
            fs::write(&target, b"old binary").unwrap();
            target
        }

        fn entries(dir: &Path) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        #[tokio::test]
        async fn a_binary_that_runs_replaces_the_target() {
            let dir = tempfile::tempdir().unwrap();
            let target = installed(dir.path());
            let new = b"#!/bin/sh\n[ \"$1\" = --version ] || exit 9\n";

            replace_binary(&target, new, TIMEOUT).await.unwrap();

            assert_eq!(fs::read(&target).unwrap(), new);
            assert_eq!(entries(dir.path()), ["clickhousectl"]);
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&target).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o755);
        }

        #[tokio::test]
        async fn a_binary_that_fails_its_probe_leaves_the_target_alone() {
            let dir = tempfile::tempdir().unwrap();
            let target = installed(dir.path());

            let err = replace_binary(&target, b"#!/bin/sh\nexit 3\n", TIMEOUT)
                .await
                .unwrap_err();

            assert!(matches!(&err, Error::Download(_)), "got: {err:?}");
            assert_eq!(fs::read(&target).unwrap(), b"old binary");
            assert_eq!(entries(dir.path()), ["clickhousectl"]);
        }

        #[tokio::test]
        async fn a_binary_that_hangs_is_abandoned_at_the_timeout() {
            let dir = tempfile::tempdir().unwrap();
            let target = installed(dir.path());

            let err = replace_binary(
                &target,
                b"#!/bin/sh\nexec sleep 30\n",
                std::time::Duration::from_millis(200),
            )
            .await
            .unwrap_err();

            assert!(matches!(&err, Error::Download(_)), "got: {err:?}");
            assert_eq!(fs::read(&target).unwrap(), b"old binary");
            assert_eq!(entries(dir.path()), ["clickhousectl"]);
        }
    }

    #[cfg(not(unix))]
    mod replace_windows {
        use super::super::*;

        fn entries(dir: &Path) -> Vec<String> {
            let mut names: Vec<_> = fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        }

        #[tokio::test]
        async fn swaps_binary_and_clears_readonly_stale_backups() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("clickhousectl.exe");
            let stale = dir.path().join("clickhousectl.exe.old");
            let stale_pid = dir.path().join("clickhousectl.exe.4242.old");
            fs::write(&target, b"old binary").unwrap();
            fs::write(&stale, b"stale old").unwrap();
            fs::write(&stale_pid, b"stale pid old").unwrap();
            let mut perms = fs::metadata(&stale).unwrap().permissions();
            perms.set_readonly(true);
            fs::set_permissions(&stale, perms).unwrap();

            replace_binary_with_probe(&target, b"new binary", |candidate| {
                assert_eq!(
                    candidate.extension().and_then(|e| e.to_str()),
                    Some("exe"),
                    "Windows probe needs an .exe suffix"
                );
                async { Ok(()) }
            })
            .await
            .unwrap();

            assert_eq!(fs::read(&target).unwrap(), b"new binary");
            assert_eq!(entries(dir.path()), ["clickhousectl.exe"]);
        }

        #[tokio::test]
        async fn failed_probe_leaves_target_untouched() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("clickhousectl.exe");
            fs::write(&target, b"old binary").unwrap();

            let err = replace_binary_with_probe(&target, b"bad binary", |_| async {
                Err(Error::Download("probe failed".into()))
            })
            .await
            .unwrap_err();

            assert!(matches!(err, Error::Download(_)));
            assert_eq!(fs::read(&target).unwrap(), b"old binary");
            assert_eq!(entries(dir.path()), ["clickhousectl.exe"]);
        }

        #[tokio::test]
        async fn non_executable_bytes_fail_real_probe_without_replacing_target() {
            let dir = tempfile::tempdir().unwrap();
            let target = dir.path().join("clickhousectl.exe");
            fs::write(&target, b"old binary").unwrap();

            let err = replace_binary(
                &target,
                b"not a valid PE executable",
                std::time::Duration::from_secs(5),
            )
            .await
            .unwrap_err();

            assert!(matches!(err, Error::Download(_)));
            assert_eq!(fs::read(&target).unwrap(), b"old binary");
            assert_eq!(entries(dir.path()), ["clickhousectl.exe"]);
        }
    }

    #[test]
    fn sha256sums_lines_are_matched_by_exact_file_name() {
        let digest = "ab".repeat(32);
        let sums = format!(
            "{d}  other.tar.gz\n{D} *app.tar.gz\r\nnot-hex  app.tar.gz\n",
            d = "cd".repeat(32),
            D = digest.to_uppercase()
        );
        assert_eq!(expected_sha256(&sums, "app.tar.gz"), Some(digest));
        assert_eq!(expected_sha256(&sums, "app.tar"), None);
        assert_eq!(expected_sha256("ab  app.tar.gz\n", "app.tar.gz"), None);
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    mod verify {
        use super::super::*;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        const ARCHIVE: &str = "clickhousectl-x86_64-apple-darwin-v9.9.9.tar.gz";

        async fn serve(server: &MockServer, archive: &[u8], sums: Option<String>, hits: u64) {
            Mock::given(method("GET"))
                .and(path(format!("/{ARCHIVE}")))
                .respond_with(ResponseTemplate::new(200).set_body_bytes(archive.to_vec()))
                .expect(hits)
                .mount(server)
                .await;
            let sums = match sums {
                Some(body) => ResponseTemplate::new(200).set_body_string(body),
                None => ResponseTemplate::new(404),
            };
            Mock::given(method("GET"))
                .and(path("/SHA256SUMS"))
                .respond_with(sums)
                .mount(server)
                .await;
        }

        async fn fetch(server: &MockServer) -> Result<Vec<u8>> {
            download_verified_archive(
                &reqwest::Client::new(),
                &format!("{}/{ARCHIVE}", server.uri()),
                &format!("{}/SHA256SUMS", server.uri()),
                ARCHIVE,
            )
            .await
        }

        #[tokio::test]
        async fn an_archive_matching_its_listed_digest_is_returned() {
            let server = MockServer::start().await;
            let sums = format!("{}  {ARCHIVE}\n", sha256_hex(b"release"));
            serve(&server, b"release", Some(sums), 1).await;
            assert_eq!(fetch(&server).await.unwrap(), b"release");
        }

        #[tokio::test]
        async fn a_different_digest_is_rejected() {
            let server = MockServer::start().await;
            let sums = format!("{}  {ARCHIVE}\n", sha256_hex(b"release"));
            serve(&server, b"tampered", Some(sums), 1).await;
            let err = fetch(&server).await.unwrap_err();
            assert!(matches!(err, Error::ArchiveVerification(_)), "got: {err:?}");
            assert!(err.to_string().contains(ARCHIVE), "got: {err}");
        }

        #[tokio::test]
        async fn missing_sums_or_entry_fails_before_the_archive_download() {
            let server = MockServer::start().await;
            serve(&server, b"release", None, 0).await;
            let err = fetch(&server).await.unwrap_err();
            assert!(matches!(err, Error::Download(_)), "got: {err:?}");

            let server = MockServer::start().await;
            let sums = format!("{}  other.tar.gz\n", sha256_hex(b"release"));
            serve(&server, b"release", Some(sums), 0).await;
            let err = fetch(&server).await.unwrap_err();
            assert!(matches!(err, Error::ArchiveVerification(_)), "got: {err:?}");
        }
    }

    mod resolve {
        use super::super::*;
        use wiremock::matchers::{method, path, query_param_is_missing};
        use wiremock::{Mock, MockServer, ResponseTemplate};

        fn client() -> reqwest::Client {
            reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap()
        }

        async fn resolve(server: &MockServer) -> Result<String> {
            resolve_latest_tag(
                &client(),
                &format!("{}/latest.txt", server.uri()),
                &format!("{}/releases/latest", server.uri()),
            )
            .await
        }

        async fn mount_redirect(server: &MockServer, location: &str) {
            Mock::given(method("GET"))
                .and(path("/releases/latest"))
                .respond_with(ResponseTemplate::new(302).insert_header("location", location))
                .mount(server)
                .await;
        }

        #[tokio::test]
        async fn manifest_is_read_with_a_cache_busting_query() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/latest.txt"))
                .and(query_param_is_missing("t"))
                .respond_with(ResponseTemplate::new(200).set_body_string("v0.0.1\n"))
                .mount(&server)
                .await;
            Mock::given(method("GET"))
                .and(path("/latest.txt"))
                .respond_with(ResponseTemplate::new(200).set_body_string("v9.8.7\n"))
                .mount(&server)
                .await;
            mount_redirect(&server, "/releases/tag/v0.0.2").await;

            assert_eq!(resolve(&server).await.unwrap(), "v9.8.7");
        }

        #[tokio::test]
        async fn missing_or_invalid_manifest_falls_back_to_the_release_redirect() {
            for manifest in [
                ResponseTemplate::new(403),
                ResponseTemplate::new(200).set_body_string("<html>"),
            ] {
                let server = MockServer::start().await;
                Mock::given(method("GET"))
                    .and(path("/latest.txt"))
                    .respond_with(manifest)
                    .mount(&server)
                    .await;
                mount_redirect(
                    &server,
                    "https://github.com/ClickHouse/clickhousectl/releases/tag/v0.6.1",
                )
                .await;

                assert_eq!(resolve(&server).await.unwrap(), "v0.6.1");
            }
        }

        #[tokio::test]
        async fn both_sources_failing_reports_each_failure() {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path("/latest.txt"))
                .respond_with(ResponseTemplate::new(403))
                .mount(&server)
                .await;
            Mock::given(method("GET"))
                .and(path("/releases/latest"))
                .respond_with(ResponseTemplate::new(429))
                .mount(&server)
                .await;

            let err = resolve(&server).await.unwrap_err();
            assert!(
                matches!(
                    &err,
                    Error::UpdateCheck {
                        failure: FailureKind::RateLimited,
                        ..
                    }
                ),
                "got: {err:?}"
            );
            let msg = err.to_string();
            assert!(msg.contains("403"), "got: {}", msg);
            assert!(msg.contains("429"), "got: {}", msg);
        }

        #[tokio::test]
        async fn source_failures_keep_their_class() {
            let failure = |result: Result<String>| match result.unwrap_err() {
                Error::UpdateCheck { failure, .. } => failure,
                other => panic!("got: {other:?}"),
            };

            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(ResponseTemplate::new(200).set_body_string("<html>"))
                .mount(&server)
                .await;
            assert_eq!(failure(resolve(&server).await), FailureKind::Other);
            Mock::given(method("GET"))
                .and(path("/latest.txt"))
                .respond_with(ResponseTemplate::new(503))
                .with_priority(1)
                .mount(&server)
                .await;
            assert_eq!(failure(resolve(&server).await), FailureKind::Http5xx);

            let closed = {
                let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
                format!("http://{}", listener.local_addr().unwrap())
            };
            let unreachable = resolve_latest_tag(
                &client(),
                &format!("{closed}/latest.txt"),
                &format!("{closed}/releases/latest"),
            )
            .await;
            assert_eq!(failure(unreachable), FailureKind::Transport);

            let slow = MockServer::start().await;
            Mock::given(method("GET"))
                .respond_with(
                    ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(5)),
                )
                .mount(&slow)
                .await;
            let impatient = reqwest::Client::builder()
                .timeout(std::time::Duration::from_millis(50))
                .build()
                .unwrap();
            let timed_out = resolve_latest_tag(
                &impatient,
                &format!("{}/latest.txt", slow.uri()),
                &format!("{}/releases/latest", slow.uri()),
            )
            .await;
            assert_eq!(failure(timed_out), FailureKind::Timeout);
        }
    }
}
