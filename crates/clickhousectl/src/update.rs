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
/// Holds the latest release tag (`vX.Y.Z`). The release workflow's
/// `publish-latest` job writes it after each release.
const LATEST_MANIFEST_URL: &str = "https://builds.clickhouse.com/clickhousectl/latest.txt";
/// Fallback when `latest.txt` is unavailable: GitHub's web redirect to the
/// latest release, which is not subject to the REST API's 60 requests/hour
/// unauthenticated limit.
const LATEST_RELEASE_PAGE_URL: &str = "https://github.com/ClickHouse/clickhousectl/releases/latest";
/// Where each release's `SHA256SUMS` is read: the GitHub release, not
/// builds.clickhouse.com, so the server that serves an archive cannot also
/// vouch for it (#1307).
const RELEASE_DOWNLOAD_BASE_URL: &str =
    "https://github.com/ClickHouse/clickhousectl/releases/download";
const CHECKSUMS_FILE: &str = "SHA256SUMS";
/// How long a completed update check holds before the next one.
const CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;
/// How long a failed update check waits before it is retried (#1306).
const FAILED_RETRY_INTERVAL_SECS: u64 = 60 * 60;

/// Set to `npm` by the npm package's launcher (`npm/bin/cli.js`) on the
/// binary it spawns, so `update` knows npm owns this install (#1305).
const INSTALL_CHANNEL_ENV: &str = "CLICKHOUSECTL_INSTALL_CHANNEL";

/// How this binary was installed, which decides whether `update` may replace
/// it. Only the tarball channels (install script, manual download,
/// cargo-binstall, `cargo install`) are self-updatable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InstallChannel {
    Standalone,
    Npm,
    /// The PyPI wheel, installed by pip, uv or pipx.
    Pip(PipTool),
    /// A Homebrew Cask or Formula install.
    Homebrew(HomebrewTap),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PipTool {
    Pip,
    Uv,
    Pipx,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HomebrewTap {
    /// Installed from `clickhouse/tap` (default when tap metadata is absent or custom).
    ClickHouseTap,
    /// Installed from `homebrew/cask` or `homebrew/core`.
    Official,
}

impl InstallChannel {
    /// The channel of the running binary: npm marks the environment of the
    /// binary it spawns; Homebrew and pip/uv/pipx installs are detected from
    /// the canonical executable's path and sibling package-manager metadata so
    /// every channel ships the exact same signed binary as the release archives.
    fn current() -> Self {
        let exe = std::env::current_exe()
            .ok()
            .map(|exe| fs::canonicalize(&exe).unwrap_or(exe));
        Self::detect(
            std::env::var_os(INSTALL_CHANNEL_ENV).as_deref(),
            exe.as_deref(),
            crate::build_info::VERSION,
        )
    }

    fn detect(marker: Option<&std::ffi::OsStr>, exe: Option<&Path>, version: &str) -> Self {
        if let Some(tap) = exe.and_then(HomebrewTap::detect_from_exe) {
            return Self::Homebrew(tap);
        }
        if let Some(tool) = exe.and_then(|exe| PipTool::detect_from_exe(exe, version)) {
            return Self::Pip(tool);
        }
        match marker.and_then(|marker| marker.to_str()) {
            Some("npm") => Self::Npm,
            _ => Self::Standalone,
        }
    }

    /// The package manager that owns the install, if any.
    fn manager(self) -> Option<&'static str> {
        match self {
            Self::Standalone => None,
            Self::Npm => Some("npm"),
            Self::Pip(PipTool::Pip) => Some("pip"),
            Self::Pip(PipTool::Uv) => Some("uv"),
            Self::Pip(PipTool::Pipx) => Some("pipx"),
            Self::Homebrew(_) => Some("homebrew"),
        }
    }

    /// The command that upgrades this install.
    fn upgrade_command(self) -> &'static str {
        match self {
            Self::Standalone => "clickhousectl update",
            Self::Npm => "npm install -g clickhousectl@latest",
            Self::Pip(PipTool::Pip) => "pip install --upgrade clickhousectl",
            Self::Pip(PipTool::Uv) => "uv tool upgrade clickhousectl",
            Self::Pip(PipTool::Pipx) => "pipx upgrade clickhousectl",
            Self::Homebrew(HomebrewTap::ClickHouseTap) => {
                "brew upgrade clickhouse/tap/clickhousectl"
            }
            Self::Homebrew(HomebrewTap::Official) => "brew upgrade clickhousectl",
        }
    }

    /// `Ok` when `update` may replace the binary, else the refusal that names
    /// the package manager's upgrade command.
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

impl HomebrewTap {
    /// Detect a Homebrew Cask or Formula install from the canonicalized
    /// executable path:
    /// - Cask: `<prefix>/Caskroom/clickhousectl/<version>/...` with a sibling
    ///   `<prefix>/Caskroom/clickhousectl/.metadata/<version>/` directory.
    /// - Formula: `<prefix>/Cellar/clickhousectl/<version>/bin/<exe>` with a
    ///   sibling `<prefix>/Cellar/clickhousectl/<version>/INSTALL_RECEIPT.json`
    ///   file.
    fn detect_from_exe(exe: &Path) -> Option<Self> {
        Self::detect_cask(exe).or_else(|| Self::detect_formula(exe))
    }

    fn detect_cask(exe: &Path) -> Option<Self> {
        let mut child = exe.parent()?;
        while let Some(cask_dir) = child.parent() {
            if cask_dir.file_name() == Some(std::ffi::OsStr::new("clickhousectl"))
                && cask_dir.parent().and_then(Path::file_name)
                    == Some(std::ffi::OsStr::new("Caskroom"))
            {
                let cask_version = child.file_name()?;
                if cask_version != std::ffi::OsStr::new(".metadata") {
                    let metadata_root = cask_dir.join(".metadata");
                    if fs::metadata(metadata_root.join(cask_version))
                        .is_ok_and(|meta| meta.is_dir())
                    {
                        return Some(Self::from_receipt(
                            &metadata_root.join("INSTALL_RECEIPT.json"),
                        ));
                    }
                }
            }
            child = cask_dir;
        }
        None
    }

    fn detect_formula(exe: &Path) -> Option<Self> {
        let bin_dir = exe.parent()?;
        if bin_dir.file_name() != Some(std::ffi::OsStr::new("bin")) {
            return None;
        }
        let version_dir = bin_dir.parent()?;
        let formula_dir = version_dir.parent()?;
        let cellar_dir = formula_dir.parent()?;
        if formula_dir.file_name() != Some(std::ffi::OsStr::new("clickhousectl"))
            || cellar_dir.file_name() != Some(std::ffi::OsStr::new("Cellar"))
        {
            return None;
        }
        let receipt_path = version_dir.join("INSTALL_RECEIPT.json");
        if !fs::metadata(&receipt_path).is_ok_and(|meta| meta.is_file()) {
            return None;
        }
        Some(Self::from_receipt(&receipt_path))
    }

    fn from_receipt(receipt_path: &Path) -> Self {
        let Ok(contents) = fs::read_to_string(receipt_path) else {
            return Self::ClickHouseTap;
        };
        let Ok(json) = serde_json::from_str::<serde_json::Value>(&contents) else {
            return Self::ClickHouseTap;
        };
        match json
            .get("source")
            .and_then(|source| source.get("tap"))
            .and_then(serde_json::Value::as_str)
        {
            Some("homebrew/core" | "homebrew/cask") => Self::Official,
            _ => Self::ClickHouseTap,
        }
    }
}

impl PipTool {
    /// Detect a Python wheel install from the canonicalized executable path:
    /// uv and pipx keep each tool in its own environment under a directory
    /// that names them; plain pip installs sit in `<prefix>/bin/clickhousectl`
    /// and are recorded with matching size and SHA-256 in a sibling
    /// `<prefix>/lib[64]/python*/{site,dist}-packages/clickhousectl-<version>.dist-info/RECORD`.
    fn detect_from_exe(exe: &Path, version: &str) -> Option<Self> {
        let components: Vec<_> = exe
            .components()
            .filter_map(|component| component.as_os_str().to_str())
            .collect();
        let under = |parent: &str, child: &str| {
            components
                .windows(2)
                .any(|pair| pair[0] == parent && pair[1] == child)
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

/// True when `exe` lives in `<prefix>/bin/` and `<prefix>` contains a
/// `clickhousectl-<version>.dist-info/RECORD` under Python's site/dist-packages
/// whose entry resolves to `exe` with a matching byte size and SHA-256 digest.
///
/// Checking the version and `RECORD` digest prevents a standalone binary
/// installed into a shared prefix (such as `~/.local/bin` from `install.sh`,
/// which overlaps with `pip install --user`) from being misdetected as
/// pip-managed due to a leftover `.dist-info` directory.
fn has_matching_dist_info_record(exe: &Path, version: &str) -> bool {
    let Some(bin_dir) = exe.parent() else {
        return false;
    };
    if bin_dir.file_name() != Some(std::ffi::OsStr::new("bin")) {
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
    let canonical_exe = fs::canonicalize(exe).unwrap_or_else(|_| exe.to_path_buf());
    let dist_info_name = format!("clickhousectl-{version}.dist-info");
    // Hash the binary lazily, only if a RECORD entry matches both path and size.
    let mut cached_sha256: Option<Option<String>> = None;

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
                let pkg_dir = python_dir.join(pkg_dir_name);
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
        }
    }
    false
}

/// True when `record` (PEP 376 CSV) contains an entry that resolves from
/// `pkg_dir` to `canonical_exe` with matching byte size and `sha256=` digest.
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

/// Parse a single PEP 376 `RECORD` CSV row (`path,hash,size`).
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

/// Check whether `recorded_path` (relative to `pkg_dir`, or absolute) resolves
/// to `canonical_exe`. Normalizes `..` lexically first to match how `pip` /
/// `installer` construct relative `RECORD` paths with `os.path.relpath`, then
/// falls back to direct canonicalization.
fn record_path_matches_exe(pkg_dir: &Path, recorded_path: &str, canonical_exe: &Path) -> bool {
    let joined = pkg_dir.join(recorded_path);
    let lexical = normalize_lexical(&joined);
    if fs::canonicalize(&lexical).ok().as_deref() == Some(canonical_exe) {
        return true;
    }
    fs::canonicalize(&joined).ok().as_deref() == Some(canonical_exe)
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

/// Compute a file's PEP 376 `RECORD` digest (`sha256=<urlsafe-base64-no-pad>`).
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

    /// Inert result for experimental builds: never checks the network or
    /// replaces the binary, and always reports the running experimental version
    /// as up to date.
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

/// The platform target triple used in release artifact names.
fn target_triple() -> Result<&'static str> {
    let os = std::env::consts::OS;
    let arch = std::env::consts::ARCH;
    match (os, arch) {
        ("macos", "x86_64") => Ok("x86_64-apple-darwin"),
        ("macos", "aarch64") => Ok("aarch64-apple-darwin"),
        ("linux", "x86_64") => Ok("x86_64-unknown-linux-musl"),
        ("linux", "aarch64") => Ok("aarch64-unknown-linux-musl"),
        _ => Err(Error::UnsupportedPlatform {
            os: os.to_string(),
            arch: arch.to_string(),
        }),
    }
}

/// Parse a version tag like "v0.1.17" into a comparable tuple.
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

/// Returns true if `latest` is newer than `current`.
fn is_newer(current: &str, latest: &str) -> bool {
    match (parse_version(current), parse_version(latest)) {
        (Some(c), Some(l)) => l > c,
        _ => false,
    }
}

/// Parse a release tag such as `v0.5.0`, as written to `latest.txt`.
fn parse_release_tag(text: &str) -> Option<String> {
    let tag = text.trim();
    (tag.starts_with('v') && parse_version(tag).is_some()).then(|| tag.to_owned())
}

/// Take the tag from the `Location` of GitHub's `releases/latest` redirect,
/// e.g. `https://github.com/ClickHouse/clickhousectl/releases/tag/v0.5.0`.
fn tag_from_release_location(location: &str) -> Option<String> {
    let (_, tag) = location
        .trim_end_matches('/')
        .rsplit_once("/releases/tag/")?;
    parse_release_tag(tag)
}

/// Why one source of the latest release tag failed: the text for the human
/// message, and its class for the `--json` code (#1312).
#[derive(Debug)]
struct TagSourceError {
    message: String,
    failure: FailureKind,
}

impl TagSourceError {
    /// A response that arrived but held no release tag.
    fn no_tag(message: String) -> Self {
        Self {
            message,
            failure: FailureKind::Other,
        }
    }

    /// A response whose status says why it held no release tag.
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
    /// Classified from the error's own kind, never its text.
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

/// Read the tag from the `releases/latest` redirect without following it.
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

/// Resolve the latest release tag from `latest.txt`, falling back to the
/// GitHub release redirect when the manifest is missing or invalid.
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
            // The fallback ran last; the manifest's class stands in only when
            // the fallback's failure has none.
            failure: match redirect_err.failure {
                FailureKind::Other => manifest_err.failure,
                failure => failure,
            },
        })
}

/// Fetch the latest release tag, bounding the whole lookup (manifest plus any
/// fallback) by `timeout`.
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

/// Extract the `clickhousectl` binary from a `.tar.gz` release archive.
///
/// The release workflow packages the binary at
/// `clickhousectl-<target>-v<version>/clickhousectl` inside the tarball, so we
/// match on the entry's file name rather than the full path.
fn extract_binary_from_archive(archive_bytes: &[u8]) -> Result<Vec<u8>> {
    let decoder = GzDecoder::new(Cursor::new(archive_bytes));
    let mut archive = Archive::new(decoder);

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
        if path.file_name().and_then(|n| n.to_str()) == Some("clickhousectl") {
            let mut buf = Vec::new();
            io::copy(&mut entry, &mut buf).map_err(|e| {
                Error::Extract(format!("Failed to extract binary from archive: {}", e))
            })?;
            return Ok(buf);
        }
    }

    Err(Error::Extract(
        "Release archive did not contain a clickhousectl binary".into(),
    ))
}

/// Timeout for explicit user-initiated commands (update, update --check).
const EXPLICIT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const BACKGROUND_TIMEOUT_MS: u64 = 400;
/// Timeout for the implicit cache refresh (background and `--version`).
const BACKGROUND_TIMEOUT: std::time::Duration =
    std::time::Duration::from_millis(BACKGROUND_TIMEOUT_MS);
/// How long `main` waits for the background refresh after the command ends: the
/// request timeout plus headroom for the cache write.
pub const BACKGROUND_JOIN_TIMEOUT: std::time::Duration =
    std::time::Duration::from_millis(BACKGROUND_TIMEOUT_MS + 100);

/// Check for updates and retain both versions even when no update is available.
/// Uses the explicit (longer) timeout since this is called from user-initiated commands.
pub async fn check_for_update() -> Result<UpdateResult> {
    if cfg!(feature = "experimental") {
        return Ok(UpdateResult::experimental_inert());
    }
    let current = crate::build_info::VERSION;
    let latest = &fetch_latest_tag(EXPLICIT_TIMEOUT).await?;
    let display = latest.strip_prefix('v').unwrap_or(latest);

    // An explicit check always refreshes the cache and resets the staleness
    // timer, so subsequent commands reflect what we just learned.
    let _ = save_update_check(display);

    let mut result = UpdateResult::checked(current, latest);
    result.upgrade_command = InstallChannel::current().upgrade_command();
    Ok(result)
}

/// Download the latest release and replace the current binary. A binary a
/// package manager installed is refused before any network access, since
/// replacing it would leave the manager's records wrong (#1305).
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
        // Refresh the cache with the network truth so a stale "update available"
        // notice can't keep nagging after the user explicitly checked.
        let _ = save_update_check(display);
        return Ok(result);
    }

    let target = target_triple()?;
    let archive_name = format!("clickhousectl-{}-{}.tar.gz", target, latest);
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
    let binary_bytes = extract_binary_from_archive(&archive_bytes)?;

    // Get the path to the currently running binary
    let current_exe = std::env::current_exe().map_err(|e| {
        Error::Io(std::io::Error::new(
            e.kind(),
            format!("Could not determine current executable path: {}", e),
        ))
    })?;

    // Resolve symlinks to get the actual binary path
    let actual_path = fs::canonicalize(&current_exe).unwrap_or(current_exe);
    replace_binary(&actual_path, &binary_bytes, PROBE_TIMEOUT).await?;

    // Clear the check cache so the update notice disappears immediately.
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

/// Download the release archive and check it against the release's
/// `SHA256SUMS`. Missing sums, a missing entry or a different digest is an
/// error, so nothing unverified reaches the binary swap (#1307).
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

/// The lowercase hex SHA-256 that `sums`, in `sha256sum` output form
/// (`<digest>  <name>` or `<digest> *<name>` per line), lists for `file`.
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

/// How long the downloaded binary has to answer `--version`.
const PROBE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

/// Replace `target` with `binary`: write it to a uniquely named file in the
/// same directory, check that it runs, then rename it over `target`. A failure
/// at any step leaves `target` untouched and removes the new file.
async fn replace_binary(
    target: &Path,
    binary: &[u8],
    probe_timeout: std::time::Duration,
) -> Result<()> {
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
    let mut file = tempfile::Builder::new()
        .prefix(".clickhousectl-update-")
        .tempfile_in(dir)
        .map_err(write_error)?;
    file.write_all(binary).map_err(write_error)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o755))
            .map_err(|e| Error::Download(format!("Failed to set executable permissions: {}", e)))?;
    }
    // Close the file before running it: Linux refuses to execute a file that
    // is open for writing. The path is still removed on drop.
    let candidate = file.into_temp_path();

    probe_binary(&candidate, probe_timeout).await?;

    candidate.persist(target).map_err(|e| {
        Error::Download(format!(
            "Failed to replace binary at {}: {}. Check file permissions.",
            target.display(),
            e.error
        ))
    })?;
    Ok(())
}

/// Run `<binary> --version` and require it to succeed, so a download that
/// cannot run on this machine never replaces a working binary. The probe makes
/// no network request and sends no telemetry.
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

/// Spawn `command`, retrying briefly while the file is busy: another thread's
/// fork can still hold the just-closed write handle open (`ETXTBSY`).
fn spawn_retrying_busy(command: &mut tokio::process::Command) -> io::Result<tokio::process::Child> {
    let mut attempts = 0;
    loop {
        match command.spawn() {
            #[cfg(unix)]
            Err(e) if e.raw_os_error() == Some(libc::ETXTBSY) && attempts < 20 => {
                attempts += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            result => return result,
        }
    }
}

// --- Background update check with caching ---

/// Set to anything but empty, `0` or `false` to turn the implicit update check
/// off: no background or `--version` request and no notice. The `update`
/// command itself still goes to the network.
const NO_UPDATE_CHECK_ENV: &str = "CLICKHOUSECTL_NO_UPDATE_CHECK";

/// Whether the implicit update check is turned off, given the value of
/// [`NO_UPDATE_CHECK_ENV`]. Same truthiness as `DO_NOT_TRACK`.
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

/// The cached result of the last update check.
///
/// On disk: the check's Unix timestamp, then the latest known version, each on
/// its own line, then an optional `failed` line when that check did not reach
/// the release server. Binaries before #1306 read only the first two lines, so
/// the file stays readable in both directions.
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

    /// Whether this entry warrants a new network check at `now`. A completed
    /// check holds for [`CHECK_INTERVAL_SECS`]; a failed one is retried after
    /// [`FAILED_RETRY_INTERVAL_SECS`].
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

/// Record a completed check: `latest_version` is what the release server said.
fn save_update_check(latest_version: &str) -> Result<()> {
    write_update_check(&UpdateCheck {
        checked_at: now_secs(),
        latest_version: latest_version.to_string(),
        failed: false,
    })
}

/// Read the cached update check, if there is a valid one.
fn read_update_check() -> Option<UpdateCheck> {
    let path = update_check_path().ok()?;
    UpdateCheck::parse(&fs::read_to_string(path).ok()?)
}

/// Remove the cached update check. Used after a successful self-update so the
/// notice disappears immediately. Missing file is not an error.
fn clear_update_check() -> Result<()> {
    let path = update_check_path()?;
    match fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::Io(e)),
    }
}

/// Whether the cache is stale enough to warrant a network refresh. A missing
/// cache is always stale.
fn cache_is_stale(cache: Option<&UpdateCheck>, now: u64) -> bool {
    cache.is_none_or(|check| check.is_stale(now))
}

/// Print an update notice from cached data only. No network, no async. Called
/// after the command's own output so the two never interleave. Silent when
/// [`NO_UPDATE_CHECK_ENV`] turns the check off.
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

/// Hit the network and refresh the cache. Never prints. A failure is recorded
/// as such, so it is retried after [`FAILED_RETRY_INTERVAL_SECS`] rather than a
/// full day, and a previously-cached "update available" version is kept so a
/// known update is not hidden.
async fn do_refresh_update_cache(timeout: std::time::Duration) {
    let current = crate::build_info::VERSION;
    match fetch_latest_tag(timeout).await {
        Ok(latest) => {
            let display = latest.strip_prefix('v').unwrap_or(&latest);
            let _ = save_update_check(display);
        }
        Err(_) => {
            // Fall back to the current version when nothing is cached yet.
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

/// Refresh the update cache if stale. Never prints. Skips the network entirely
/// when the cache is still fresh or [`NO_UPDATE_CHECK_ENV`] turns the check off.
/// Used in the background by every command and, awaited, by `--version`.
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
    // No time allowed means no request: subprocess tests turn the background
    // check off. The `update` command's explicit check is unaffected.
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
        // Only the exact marker counts.
        for marker in ["", "NPM", "pip", "tarball"] {
            assert_eq!(
                detect(Some(OsStr::new(marker)), Some(&plain), VERSION),
                InstallChannel::Standalone,
                "{marker:?}"
            );
        }
        // uv and pipx tool paths are detected directly from their path.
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

        // Plain pip installs are detected by a matching clickhousectl-<version>.dist-info/RECORD
        // across standard venv, macOS --user, Debian dist-packages, lib64, and PyPy layouts.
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

        // CSV-quoted and absolute RECORD paths are also accepted.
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

        // Unrelated dist-info directories or non-bin parents do not trigger pip.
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

        // Stale dist-info from an older pip install in the same prefix (e.g. ~/.local).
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

        // Same-version dist-info whose RECORD has a different byte size.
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

        // Same-version dist-info whose RECORD has the same byte size but a different digest.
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

        // Same-version dist-info with no RECORD file.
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

        // Same-version dist-info whose RECORD lists a different target file.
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

    fn write_homebrew_cask_layout(
        prefix: &Path,
        cask_version: &str,
        rel_binary: &str,
        metadata_version: Option<&str>,
        receipt_tap: Option<&str>,
    ) -> PathBuf {
        let cask_dir = prefix.join("Caskroom/clickhousectl");
        let exe = cask_dir.join(cask_version).join(rel_binary);
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"fake clickhousectl binary").unwrap();
        if let Some(meta_ver) = metadata_version {
            let meta_dir = cask_dir
                .join(".metadata")
                .join(meta_ver)
                .join("20261201000000.000/Casks");
            fs::create_dir_all(&meta_dir).unwrap();
            fs::write(
                meta_dir.join("clickhousectl.rb"),
                "cask \"clickhousectl\" do\nend\n",
            )
            .unwrap();
        }
        if let Some(tap) = receipt_tap {
            let meta_root = cask_dir.join(".metadata");
            fs::create_dir_all(&meta_root).unwrap();
            let receipt = serde_json::json!({
                "homebrew_version": "7.0.0",
                "source": { "tap": tap, "version": cask_version }
            });
            fs::write(
                meta_root.join("INSTALL_RECEIPT.json"),
                serde_json::to_string(&receipt).unwrap(),
            )
            .unwrap();
        }
        exe
    }

    fn write_homebrew_cellar_layout(
        prefix: &Path,
        formula_version: &str,
        receipt: Option<&str>,
    ) -> PathBuf {
        let version_dir = prefix.join("Cellar/clickhousectl").join(formula_version);
        let bin_dir = version_dir.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();
        let exe = bin_dir.join("clickhousectl");
        fs::write(&exe, b"fake clickhousectl binary").unwrap();
        if let Some(contents) = receipt {
            fs::write(version_dir.join("INSTALL_RECEIPT.json"), contents).unwrap();
        }
        exe
    }

    #[test]
    fn homebrew_cask_and_cellar_installs_are_detected_across_prefixes() {
        use std::ffi::OsStr;
        const VERSION: &str = "0.6.1";

        // Caskroom across macOS Apple Silicon, macOS Intel, Linuxbrew, and custom prefixes.
        for (rel_prefix, rel_binary) in [
            (
                "opt/homebrew",
                "clickhousectl-aarch64-apple-darwin-v0.6.1/clickhousectl",
            ),
            (
                "usr/local",
                "clickhousectl-x86_64-apple-darwin-v0.6.1/clickhousectl",
            ),
            (
                "home/linuxbrew/.linuxbrew",
                "clickhousectl-x86_64-unknown-linux-musl-v0.6.1/clickhousectl",
            ),
            ("custom/brew-prefix", "clickhousectl"),
        ] {
            let root = tempfile::tempdir().unwrap();
            let prefix = root.path().join(rel_prefix);
            let exe = write_homebrew_cask_layout(
                &prefix,
                VERSION,
                rel_binary,
                Some(VERSION),
                Some("clickhouse/tap"),
            );
            // Path-based Homebrew detection wins over an inherited npm marker.
            assert_eq!(
                InstallChannel::detect(Some(OsStr::new("npm")), Some(&exe), VERSION),
                InstallChannel::Homebrew(HomebrewTap::ClickHouseTap),
                "{rel_prefix}"
            );
        }

        // Caskroom without INSTALL_RECEIPT.json (older Homebrew) still detects the tap cask.
        let older_cask = tempfile::tempdir().unwrap();
        let exe = write_homebrew_cask_layout(
            older_cask.path(),
            VERSION,
            "clickhousectl-aarch64-apple-darwin-v0.6.1/clickhousectl",
            Some(VERSION),
            None,
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Homebrew(HomebrewTap::ClickHouseTap)
        );

        // Caskroom installed from homebrew/cask uses the unqualified upgrade command.
        let official_cask = tempfile::tempdir().unwrap();
        let exe = write_homebrew_cask_layout(
            official_cask.path(),
            VERSION,
            "clickhousectl-aarch64-apple-darwin-v0.6.1/clickhousectl",
            Some(VERSION),
            Some("homebrew/cask"),
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Homebrew(HomebrewTap::Official)
        );

        // Cellar formula install from clickhouse/tap (e.g. legacy v0.3.1).
        let tap_cellar = tempfile::tempdir().unwrap();
        let exe = write_homebrew_cellar_layout(
            tap_cellar.path(),
            "0.3.1",
            Some(r#"{"homebrew_version":"4.4.0","source":{"tap":"clickhouse/tap"}}"#),
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), "0.3.1"),
            InstallChannel::Homebrew(HomebrewTap::ClickHouseTap)
        );

        // Cellar formula install from homebrew/core uses the unqualified upgrade command.
        let core_cellar = tempfile::tempdir().unwrap();
        let exe = write_homebrew_cellar_layout(
            core_cellar.path(),
            VERSION,
            Some(r#"{"homebrew_version":"7.0.0","source":{"tap":"homebrew/core"}}"#),
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Homebrew(HomebrewTap::Official)
        );
    }

    #[test]
    fn non_homebrew_directories_named_caskroom_or_cellar_are_not_misdetected() {
        const VERSION: &str = "0.6.1";

        // Caskroom path without .metadata/<version>/ directory.
        let no_metadata = tempfile::tempdir().unwrap();
        let exe = write_homebrew_cask_layout(
            no_metadata.path(),
            VERSION,
            "clickhousectl-aarch64-apple-darwin-v0.6.1/clickhousectl",
            None,
            None,
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        // Caskroom path where only a different version has .metadata/.
        let mismatched_metadata = tempfile::tempdir().unwrap();
        let exe = write_homebrew_cask_layout(
            mismatched_metadata.path(),
            VERSION,
            "clickhousectl-aarch64-apple-darwin-v0.6.1/clickhousectl",
            Some("0.6.0"),
            Some("clickhouse/tap"),
        );
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        // Caskroom path where .metadata/<version> is a file rather than a directory.
        let file_metadata = tempfile::tempdir().unwrap();
        let exe =
            write_homebrew_cask_layout(file_metadata.path(), VERSION, "clickhousectl", None, None);
        let meta_root = file_metadata
            .path()
            .join("Caskroom/clickhousectl/.metadata");
        fs::create_dir_all(&meta_root).unwrap();
        fs::write(meta_root.join(VERSION), b"not a dir").unwrap();
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        // Binary placed inside .metadata itself is not a staged cask binary.
        let inside_metadata = tempfile::tempdir().unwrap();
        let meta_exe = inside_metadata
            .path()
            .join("Caskroom/clickhousectl/.metadata/0.6.1/clickhousectl");
        fs::create_dir_all(meta_exe.parent().unwrap()).unwrap();
        fs::write(&meta_exe, b"fake").unwrap();
        assert_eq!(
            InstallChannel::detect(None, Some(&meta_exe), VERSION),
            InstallChannel::Standalone
        );

        // Cellar path without INSTALL_RECEIPT.json.
        let no_receipt = tempfile::tempdir().unwrap();
        let exe = write_homebrew_cellar_layout(no_receipt.path(), VERSION, None);
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        // Cellar path where INSTALL_RECEIPT.json is a directory rather than a file.
        let dir_receipt = tempfile::tempdir().unwrap();
        let exe = write_homebrew_cellar_layout(dir_receipt.path(), VERSION, None);
        fs::create_dir_all(
            dir_receipt
                .path()
                .join("Cellar/clickhousectl")
                .join(VERSION)
                .join("INSTALL_RECEIPT.json"),
        )
        .unwrap();
        assert_eq!(
            InstallChannel::detect(None, Some(&exe), VERSION),
            InstallChannel::Standalone
        );

        // Cellar path outside bin/ does not match formula detection.
        let non_bin_cellar = tempfile::tempdir().unwrap();
        let non_bin_exe = non_bin_cellar
            .path()
            .join("Cellar/clickhousectl")
            .join(VERSION)
            .join("libexec/clickhousectl");
        fs::create_dir_all(non_bin_exe.parent().unwrap()).unwrap();
        fs::write(&non_bin_exe, b"fake").unwrap();
        fs::write(
            non_bin_cellar
                .path()
                .join("Cellar/clickhousectl")
                .join(VERSION)
                .join("INSTALL_RECEIPT.json"),
            r#"{"source":{"tap":"clickhouse/tap"}}"#,
        )
        .unwrap();
        assert_eq!(
            InstallChannel::detect(None, Some(&non_bin_exe), VERSION),
            InstallChannel::Standalone
        );

        // Standalone ~/.local/bin install.
        let standalone = tempfile::tempdir().unwrap();
        let standalone_exe = standalone.path().join(".local/bin/clickhousectl");
        fs::create_dir_all(standalone_exe.parent().unwrap()).unwrap();
        fs::write(&standalone_exe, b"fake").unwrap();
        assert_eq!(
            InstallChannel::detect(None, Some(&standalone_exe), VERSION),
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
            (
                InstallChannel::Homebrew(HomebrewTap::ClickHouseTap),
                "homebrew",
                "brew upgrade clickhouse/tap/clickhousectl",
            ),
            (
                InstallChannel::Homebrew(HomebrewTap::Official),
                "homebrew",
                "brew upgrade clickhousectl",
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
        // Missing cache is always stale.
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
        // A clock that went backwards does not make the cache stale.
        assert!(!cache_is_stale(Some(&check(now + 10, true)), now));
    }

    #[test]
    fn cache_file_reads_old_two_line_entries_and_round_trips_failures() {
        // Written by binaries before #1306: a completed check.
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
            // Old binaries read the first two lines only.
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
        // Should return something valid on macOS/Linux test hosts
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
        // The not-found branch, which names the binary it looked for.
        assert!(matches!(&err, Error::Extract(_)), "got: {err:?}");
        assert!(err.to_string().contains("clickhousectl"), "got: {err}");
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
        // No release yet: GitHub redirects to the releases list.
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

        /// Every file in `dir`, so a leftover temporary file shows up.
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
        // `sha256sum` prints lowercase hex; this is the digest of no bytes.
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    /// `update` checks the archive against the release's `SHA256SUMS` before
    /// anything is extracted or swapped, and fails closed (#1307).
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
            // The fallback's class wins: it is the last request made.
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

        /// Each source's failure is classified from the request, so `update
        /// --check --json` reports `transport`/`timeout` (#1312).
        #[tokio::test]
        async fn source_failures_keep_their_class() {
            let failure = |result: Result<String>| match result.unwrap_err() {
                Error::UpdateCheck { failure, .. } => failure,
                other => panic!("got: {other:?}"),
            };

            // Answers without a tag fall back to the manifest's class.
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
