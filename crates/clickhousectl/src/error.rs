#[cfg(unix)]
use crate::init::ProjectRoot;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
#[cfg(unix)]
use std::{fmt, str::FromStr};
use thiserror::Error;

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkStage {
    BuildProbe,
    VersionFallback,
    VersionList,
    DownloadHeaders,
    DownloadBody,
    Download,
}

#[cfg(unix)]
impl fmt::Display for NetworkStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let stage = match self {
            Self::BuildProbe => "build probe",
            Self::VersionFallback => "version fallback",
            Self::VersionList => "version list",
            Self::DownloadHeaders => "download headers",
            Self::DownloadBody => "download body",
            Self::Download => "download",
        };
        f.write_str(stage)
    }
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkCategory {
    Timeout,
    Connection,
    Transport,
    InvalidResponse,
    Forbidden,
    NotFound,
    RateLimited,
    ClientError,
    ServerError,
    UnexpectedStatus,
}

#[cfg(unix)]
impl NetworkCategory {
    pub(crate) const fn priority(self) -> u8 {
        match self {
            Self::RateLimited => 7,
            Self::ServerError => 6,
            Self::Timeout => 5,
            Self::Connection => 4,
            Self::Transport => 3,
            Self::InvalidResponse => 2,
            Self::ClientError | Self::UnexpectedStatus => 1,
            Self::Forbidden | Self::NotFound => 0,
        }
    }
}

#[cfg(unix)]
impl fmt::Display for NetworkCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let category = match self {
            Self::Timeout => "timeout",
            Self::Connection => "connection",
            Self::Transport => "transport",
            Self::InvalidResponse => "invalid-response",
            Self::Forbidden => "forbidden",
            Self::NotFound => "not-found",
            Self::RateLimited => "rate-limited",
            Self::ClientError => "client-error",
            Self::ServerError => "server-error",
            Self::UnexpectedStatus => "unexpected-status",
        };
        f.write_str(category)
    }
}

#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkFailure {
    pub stage: NetworkStage,
    pub host: String,
    pub category: NetworkCategory,
    pub attempts: Option<usize>,
}

#[cfg(unix)]
impl NetworkFailure {
    pub(crate) fn new(stage: NetworkStage, url: &str, category: NetworkCategory) -> Self {
        let host = url::Url::from_str(url)
            .ok()
            .and_then(|url| url.host_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "unknown-host".to_string());
        Self {
            stage,
            host,
            category,
            attempts: None,
        }
    }

    pub(crate) fn after_attempts(mut self, attempts: usize) -> Self {
        self.attempts = Some(attempts);
        self
    }
}

#[cfg(unix)]
impl fmt::Display for NetworkFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} request to {} failed ({})",
            self.stage, self.host, self.category
        )?;
        if let Some(attempts) = self.attempts {
            write!(f, " after {attempts} attempts")?;
        }
        Ok(())
    }
}

#[cfg(unix)]
impl std::error::Error for NetworkFailure {}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortKind {
    Http,
    Tcp,
    Postgres,
}

#[cfg(unix)]
impl PortKind {
    fn human_guidance(self) -> &'static str {
        match self {
            Self::Postgres => "; choose another --port or omit --port to auto-select a free port",
            Self::Http | Self::Tcp => "",
        }
    }
}

#[cfg(unix)]
impl fmt::Display for PortKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Http => "HTTP",
            Self::Tcp => "TCP",
            Self::Postgres => "Postgres",
        })
    }
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupKind {
    ClickHouse,
    Postgres,
}

#[cfg(unix)]
impl fmt::Display for StartupKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ClickHouse => "ClickHouse",
            Self::Postgres => "Postgres",
        })
    }
}

/// Why a selected native binary cannot be launched, decided *before* the
/// `exec()` handoff so the failure is an ordinary error rather than a censored
/// telemetry handoff attempt (#471).
///
/// A closed vocabulary, deliberately: the resulting message is this CLI's own
/// text end to end (path plus one of these phrases plus remediation), which is
/// what lets it render at parity in structured output instead of being redacted
/// like [`Error::Exec`]'s foreign subprocess text.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryLaunchProblem {
    /// Nothing at the path (a build removed after version resolution).
    Missing,
    /// A directory, device or socket where the binary should be.
    NotAFile,
    /// A regular file with no execute bit for anyone.
    NotExecutable,
    /// The path could not be inspected at all (permissions on a parent, …).
    Unreadable,
}

#[cfg(unix)]
impl BinaryLaunchProblem {
    /// The shell command that repairs the build, which depends on what is at
    /// the path. `local install --force` renames a fresh binary over whatever
    /// is there, which works for a missing or non-executable *file* but fails
    /// with EISDIR when the path is a directory — that case has to go through
    /// `local remove` first.
    pub fn repair_command(&self, version: &str) -> String {
        match self {
            Self::NotAFile => {
                format!(
                    "clickhousectl local remove {version} && clickhousectl local install {version}"
                )
            }
            Self::Missing | Self::NotExecutable | Self::Unreadable => {
                format!("clickhousectl local install --force {version}")
            }
        }
    }
}

#[cfg(unix)]
impl fmt::Display for BinaryLaunchProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Missing => "the file does not exist",
            Self::NotAFile => "it is not a regular file",
            Self::NotExecutable => "it is not executable",
            Self::Unreadable => "its metadata could not be read",
        })
    }
}

#[cfg(unix)]
#[derive(Debug)]
pub enum ManagedClientErrorKind {
    ServerNotFound,
    ServerNotRunning,
    BinaryNotFound,
    ProjectStateUnavailable(Box<Error>),
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedClientSelection {
    Default,
    Named,
}

#[cfg(unix)]
impl ManagedClientSelection {
    fn start_command(self) -> &'static str {
        match self {
            Self::Default => "clickhousectl local clickhouse start",
            Self::Named => "clickhousectl local clickhouse start <name>",
        }
    }
}

#[cfg(unix)]
#[derive(Debug)]
pub struct ManagedClientError {
    pub kind: ManagedClientErrorKind,
    pub project: ProjectRoot,
    pub selection: ManagedClientSelection,
    pub server_name: String,
    pub binary_version: Option<String>,
}

#[cfg(unix)]
impl fmt::Display for ManagedClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ManagedClientErrorKind::ServerNotFound => {
                writeln!(
                    f,
                    "Managed client mode: server '{}' was not found in project '{}'.",
                    self.server_name,
                    self.project.dir.display()
                )?;
                if !self.project.is_marked() {
                    writeln!(f, "{NO_PROJECT_FOUND}")?;
                }
                write!(
                    f,
                    "Run `clickhousectl local clickhouse list`; start it with `{}`, or use direct mode with `clickhousectl local client --host <host> --port <port>`.",
                    self.selection.start_command()
                )
            }
            ManagedClientErrorKind::ServerNotRunning => {
                writeln!(
                    f,
                    "Managed client mode: server '{}' is not running in project '{}'.",
                    self.server_name,
                    self.project.dir.display()
                )?;
                write!(
                    f,
                    "Run `clickhousectl local clickhouse list`, then `{}`; or use direct mode with `clickhousectl local client --host <host> --port <port>`.",
                    self.selection.start_command()
                )
            }
            ManagedClientErrorKind::BinaryNotFound => {
                let version = self.binary_version.as_deref().unwrap_or("unknown");
                writeln!(
                    f,
                    "Managed client mode: server '{}' in project '{}' selected ClickHouse version '{}', but its client binary is missing.",
                    self.server_name,
                    self.project.dir.display(),
                    version
                )?;
                write!(
                    f,
                    "Run `clickhousectl local clickhouse list` and install the selected version with `clickhousectl local install <version>`, or use direct mode with `clickhousectl local client --host <host> --port <port>`."
                )
            }
            ManagedClientErrorKind::ProjectStateUnavailable(source) => {
                writeln!(
                    f,
                    "Managed client mode: server '{}' could not be resolved because state in project '{}' is unavailable: {source}",
                    self.server_name,
                    self.project.dir.display()
                )?;
                write!(
                    f,
                    "Repair the project state error above, then run `clickhousectl local clickhouse list`; or use direct mode with `clickhousectl local client --host <host> --port <port>`."
                )
            }
        }
    }
}

#[cfg(unix)]
impl std::error::Error for ManagedClientError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match &self.kind {
            ManagedClientErrorKind::ProjectStateUnavailable(source) => Some(source.as_ref()),
            _ => None,
        }
    }
}

#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectServerCommand {
    Stop,
    Remove,
}

#[cfg(unix)]
impl fmt::Display for ProjectServerCommand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Stop => "stop",
            Self::Remove => "remove",
        })
    }
}

#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectServerNotFound {
    pub command: ProjectServerCommand,
    pub project: ProjectRoot,
    pub server_name: String,
}

#[cfg(unix)]
impl fmt::Display for ProjectServerNotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Server '{}' was not found in project '{}'.",
            self.server_name,
            self.project.dir.display()
        )?;
        if self.project.is_marked() {
            write!(
                f,
                "Run `clickhousectl local clickhouse list` to see this project's servers; use `clickhousectl local clickhouse list --global` to locate running servers in other projects"
            )?;
        } else {
            writeln!(f, "{NO_PROJECT_FOUND}")?;
            write!(
                f,
                "Change to a directory inside the project where the server was started and run `clickhousectl local clickhouse list`; use `clickhousectl local clickhouse list --global` to locate running servers in other projects"
            )?;
        }
        if self.command == ProjectServerCommand::Stop {
            write!(
                f,
                "; after confirming the project, use `clickhousectl local clickhouse stop <name> --global --project <project-root>`"
            )?;
        }
        write!(f, ".")
    }
}

#[cfg(unix)]
impl std::error::Error for ProjectServerNotFound {}

#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectServerStateMissing {
    pub command: ProjectServerCommand,
    pub project_dir: PathBuf,
}

#[cfg(unix)]
impl fmt::Display for ProjectServerStateMissing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "No project-local server state to {} in '{}'.",
            self.command,
            self.project_dir.display()
        )?;
        writeln!(f, "{NO_PROJECT_FOUND}")?;
        write!(
            f,
            "Change to a directory inside the project where the server was started and run `clickhousectl local clickhouse list`; use `clickhousectl local clickhouse list --global` to locate running servers in other projects."
        )
    }
}

#[cfg(unix)]
impl std::error::Error for ProjectServerStateMissing {}

/// Why an unmarked project root is the current directory.
#[cfg(unix)]
pub(crate) const NO_PROJECT_FOUND: &str = "No `.clickhouse` project directory was found here or in a parent directory (`~/.clickhouse` is global, not a project); `clickhousectl local init` creates one.";

#[derive(Error, Debug)]
pub enum Error {
    #[error("IO error: {0}")]
    Io(std::io::Error),

    /// `CLICKHOUSECTL_PROJECT_DIR` was set to a directory that cannot be the
    /// project root (#250). Raised inside `init::project_root`'s
    /// `io::Result` and split out of [`Error::Io`] by `From`.
    #[error(transparent)]
    InvalidProjectDir(crate::init::ProjectDirOverrideError),

    #[error("HTTP request failed: {0}")]
    Http(#[from] reqwest::Error),

    #[error("JSON parsing failed: {0}")]
    Json(#[from] serde_json::Error),

    #[cfg(not(unix))]
    #[error(
        "clickhousectl local is not supported on Windows. Please use the Unix build in WSL instead for local commands."
    )]
    LocalUnsupportedOnWindows,

    #[cfg(unix)]
    #[error("Version {0} not found")]
    VersionNotFound(String),

    #[cfg(unix)]
    #[error("No default version set. Run: clickhousectl local use <version>")]
    NoDefaultVersion,

    #[cfg(unix)]
    #[error(
        "No ClickHouse client versions are installed. Run `clickhousectl local install <version>` before making a direct connection."
    )]
    NoClientVersionInstalled,

    #[cfg(unix)]
    #[error(
        "Multiple ClickHouse client versions are installed, but no default is set. Pass `--version <version>` (see `clickhousectl local list`) or run `clickhousectl local use <version>`."
    )]
    AmbiguousClientVersion,

    #[cfg(unix)]
    #[error(
        "Default ClickHouse version '{0}' is not installed. Repair it with `clickhousectl local use <version>`, or bypass it for this direct connection with `--version <installed-version>`."
    )]
    StaleDefaultVersion(String),

    #[cfg(unix)]
    #[error(
        "ClickHouse client version '{0}' is not installed. Run `clickhousectl local install {0}`, or choose an installed version with `clickhousectl local list`."
    )]
    ClientVersionNotInstalled(String),

    #[cfg(unix)]
    #[error(
        "ClickHouse client version '{version}' does not support repeated --query values. Use ClickHouse {minimum} or newer, or send one --query value."
    )]
    RepeatedClientQueryUnsupported {
        version: String,
        minimum: &'static str,
    },

    /// `cloud clickhouse client` signs in with the native client's `--login`,
    /// which older builds do not have.
    #[cfg(unix)]
    #[error(
        "ClickHouse client version '{version}' cannot sign in to ClickHouse Cloud with --login. Install ClickHouse {minimum} or newer with `clickhousectl local install latest`, then pass `--version <version>` or run `clickhousectl local use latest`."
    )]
    ClientLoginUnsupported {
        version: String,
        minimum: &'static str,
    },

    #[cfg(unix)]
    #[error(
        "Server '{name}' last ran ClickHouse {version}, which is not installed. Reinstall it with `clickhousectl local install {version}`, or pass `--version <version>` to run this server's data on another version."
    )]
    ServerVersionNotInstalled { name: String, version: String },

    #[cfg(unix)]
    #[error("Version {0} is already installed")]
    VersionAlreadyInstalled(String),

    /// `local install --binary` was given a file that is not a runnable
    /// ClickHouse build (#129); nothing was installed. `reason` can carry the
    /// file's own `--version` output, so JSON puts it in `details`.
    #[cfg(unix)]
    #[error("{path} is not a usable ClickHouse binary ({reason}); nothing was installed")]
    NotAClickHouseBinary { path: String, reason: String },

    /// `local remove` was asked to delete a version that a running server was
    /// started from. The blocking servers are named with their project root
    /// because the check spans every project, not just the current directory:
    /// deleting the binary breaks a server started elsewhere just as badly.
    #[cfg(unix)]
    #[error(
        "Version {version} is in use by running server(s), in this project or another: {servers}. \
         Stop them first (`clickhousectl local clickhouse stop --global <name>`), or pass --force to stop them and remove the version."
    )]
    VersionInUse { version: String, servers: String },

    /// The process table could not be read, so which ClickHouse servers are
    /// running is unknown. Kept apart from an empty result, which would be
    /// mistaken for "nothing is running" (issue #1301).
    #[cfg(unix)]
    #[error("Could not scan running processes for ClickHouse servers: {0}")]
    ProcessScan(#[source] std::io::Error),

    /// `local remove` was asked to delete the version named by the
    /// `~/.clickhouse/default` marker. Removing it clears that marker and the
    /// global `~/.local/bin/clickhouse` symlink, and the deleted build is not
    /// always re-downloadable (builds.clickhouse.com does not serve every exact
    /// build), so the default is protected unless `--force` is passed.
    #[cfg(unix)]
    #[error(
        "Version {version} is the current default (~/.clickhouse/default) and is linked as ~/.local/bin/clickhouse; removing it would clear both, and the exact build may not be re-downloadable.\n\
         Switch the default first with `{recovery_command}`, or pass --force to remove it and clear the default marker and the global symlink."
    )]
    VersionIsDefault {
        version: String,
        recovery_command: String,
    },

    #[error("Unsupported platform: {os}/{arch}")]
    UnsupportedPlatform { os: String, arch: String },

    #[cfg_attr(not(unix), allow(dead_code))]
    #[error("Failed to create directory '{}': {source}", path.display())]
    CreateDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Download failed: {0}")]
    Download(String),

    /// `update` could not determine the latest release. Not a download
    /// failure: `update --check` downloads nothing. `failure` is classified
    /// from the request that failed, never from `message` (#1312).
    #[error("{message}")]
    UpdateCheck {
        message: String,
        failure: crate::failure::FailureKind,
    },

    /// `update` refused to replace a binary that a package manager installed
    /// and tracks; `command` is that manager's upgrade command (#1305).
    #[error(
        "clickhousectl was installed with {manager}, which manages its files, so `update` will not replace it.\nUpgrade with `{command}`."
    )]
    PackageManagedInstall {
        manager: &'static str,
        command: &'static str,
    },

    /// `update` downloaded a release archive that its release's `SHA256SUMS`
    /// does not vouch for, and replaced nothing (#1307).
    #[error("Release archive verification failed: {0}")]
    ArchiveVerification(String),

    #[cfg(unix)]
    #[error("{0}")]
    Network(#[from] NetworkFailure),

    #[cfg(unix)]
    #[error("{probe}; fallback also failed: {fallback}")]
    VersionResolutionFallback {
        probe: NetworkFailure,
        fallback: Box<Error>,
    },

    #[cfg(unix)]
    #[error("No matching version found for: {0}")]
    NoMatchingVersion(String),

    #[cfg(unix)]
    #[error(
        "build {version} is no longer available for download.\nNearest available in the {series} series: {available} (try `clickhousectl local install {series}`)"
    )]
    ExactVersionUnavailable {
        version: String,
        series: String,
        available: String,
    },

    #[cfg(unix)]
    #[error("build {0} exists, but its release channel could not be determined")]
    UnknownVersionChannel(String),

    #[cfg(unix)]
    #[error("{0}")]
    InvalidVersion(String),

    #[cfg(unix)]
    #[error("Failed to execute ClickHouse: {0}")]
    Exec(String),

    /// The selected native binary cannot be launched, detected before the
    /// `exec()` handoff (#471). Also self-composed — see
    /// [`BinaryLaunchProblem`] — so it renders in full, unlike
    /// [`Error::Exec`], which reports what the OS said when a launch that
    /// looked viable still failed. The repair is reason-specific — see
    /// [`BinaryLaunchProblem::repair_command`].
    #[cfg(unix)]
    #[error(
        "ClickHouse build {version} cannot be launched: {problem} ({path})\nReinstall it with `{}`",
        problem.repair_command(version)
    )]
    BinaryNotLaunchable {
        version: String,
        problem: BinaryLaunchProblem,
        path: String,
    },

    #[cfg(unix)]
    #[error("{kind} port {port} is already in use{}", kind.human_guidance())]
    PortInUse { kind: PortKind, port: u16 },

    #[cfg(unix)]
    #[error("Could not find a free {0} port")]
    PortUnavailable(PortKind),

    /// A stopped Postgres container keeps the host port it was created with,
    /// so a resume cannot move to another port (#1227).
    #[cfg(unix)]
    #[error(
        "Postgres port {port} stored for server '{name}' is already in use; a resume keeps its stored port, so free port {port} and start the server again"
    )]
    PostgresResumePortInUse { name: String, port: u16 },

    /// Docker started the container without publishing its host port, so the
    /// stored port would point at whatever else holds it (#1227).
    #[cfg(unix)]
    #[error(
        "Docker started Postgres server '{name}' without publishing port {port}, so it was stopped; free port {port} and start the server again"
    )]
    PostgresPortNotPublished { name: String, port: u16 },

    #[cfg(unix)]
    #[error("{details}")]
    StartupExit {
        kind: StartupKind,
        name: String,
        details: String,
    },

    #[cfg(unix)]
    #[error("{details}")]
    StartupTimeout {
        kind: StartupKind,
        name: String,
        seconds: u64,
        details: String,
    },

    /// Postgres failure text clickhousectl does not control (currently the OS
    /// error from a failed `psql` exec). Summarized in structured output.
    #[cfg(unix)]
    #[error("Postgres error: {0}")]
    Postgres(String),

    /// SQL file paths and OS errors stay in human diagnostics only.
    #[cfg_attr(not(unix), allow(dead_code))]
    #[error("could not open SQL file {path:?}: {source}")]
    SqlInputOpen {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[cfg_attr(not(unix), allow(dead_code))]
    #[error("could not read SQL input: {0}")]
    SqlInputRead(#[source] std::io::Error),

    /// A Postgres validation or state error whose text clickhousectl composes
    /// itself, including its recovery guidance. Kept separate from
    /// [`Error::Postgres`] so structured output can render it verbatim.
    #[cfg(unix)]
    #[error("Postgres error: {0}")]
    PostgresUsage(String),

    /// A child process whose status must be returned unchanged. This is
    /// intentionally not printed as a clickhousectl error by `run_parsed`.
    #[cfg_attr(not(unix), allow(dead_code))]
    #[error("child process exited with code {0}")]
    ChildExit(i32),

    #[error("Extraction failed: {0}")]
    Extract(String),

    #[cfg(unix)]
    #[error(
        "Failed to extract archive '{}' to '{}': {source}",
        archive.display(),
        destination.display()
    )]
    ExtractArchive {
        archive: PathBuf,
        destination: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[cfg(unix)]
    #[error("Server '{0}' is not running")]
    ServerNotRunning(String),

    #[cfg(unix)]
    #[error("Server '{0}' not found")]
    ServerNotFound(String),

    #[cfg(unix)]
    #[error("{0}")]
    ProjectServerNotFound(ProjectServerNotFound),

    #[cfg(unix)]
    #[error("{0}")]
    ProjectServerStateMissing(ProjectServerStateMissing),

    #[cfg(unix)]
    #[error("{0}")]
    ManagedClient(ManagedClientError),

    /// A name was omitted and this project has several servers of the engine,
    /// none named `default` (#1064). `usage` is the command with a `<name>`
    /// placeholder.
    #[cfg(unix)]
    #[error(
        "No server name was provided and none of this project's {} servers is named `default` (available: {}). Pass a name with `{usage}`.",
        engine.label(),
        names.join(", ")
    )]
    ServerSelectionRequired {
        engine: crate::local::server::Engine,
        names: Vec<String>,
        usage: &'static str,
    },

    /// `clickhouse stop --global <name>` matched running servers in more than one
    /// project, so `--project` is needed to pick one. Self-composed guidance
    /// (the project roots come from process discovery, not foreign output), so
    /// structured output renders it verbatim.
    #[cfg(unix)]
    #[error(
        "Server '{name}' exists in multiple projects: {projects}. Use --project to specify which one."
    )]
    ServerInMultipleProjects { name: String, projects: String },

    #[cfg(unix)]
    #[error(
        "No server name was provided and the default ClickHouse server does not exist (custom ClickHouse servers available: {available}); no server was removed. Inspect them with `clickhousectl local clickhouse list`; to remove one, pass its name with `clickhousectl local clickhouse remove <name>`."
    )]
    ServerRemoveSelectionRequired { available: usize },

    #[cfg(unix)]
    #[error("Server '{0}' is already running")]
    ServerAlreadyRunning(String),

    #[cfg(unix)]
    #[error("Server '{name}' is running; stop it first with `{command}`")]
    ServerRunningCannotRemove { name: String, command: String },

    #[cfg(unix)]
    #[error(
        "Permission denied reading server metadata '{}': {source}. Check ownership and file permissions, then retry.",
        path.display()
    )]
    ServerMetadataPermission {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[cfg(unix)]
    #[error(
        "Failed to read server metadata '{}': {source}. Check that the file is readable, then retry.",
        path.display()
    )]
    ServerMetadataRead {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[cfg(unix)]
    #[error(
        "Server metadata '{}' is not valid UTF-8: {source}. Repair or remove the metadata file, then retry.",
        path.display()
    )]
    ServerMetadataUtf8 {
        path: PathBuf,
        #[source]
        source: std::string::FromUtf8Error,
    },

    #[cfg(unix)]
    #[error(
        "Server metadata '{}' is not valid JSON: {source}. Repair the metadata file, then retry.",
        path.display()
    )]
    ServerMetadataParse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    #[cfg(unix)]
    #[error("Failed to durably update server metadata '{}': {source}", path.display())]
    ServerMetadataWrite {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[cfg(unix)]
    #[error("Could not {operation} at '{}': {source}. {remediation}", path.display())]
    ServerLock {
        operation: &'static str,
        path: PathBuf,
        remediation: &'static str,
        #[source]
        source: std::io::Error,
    },

    /// A Cloud runtime failure with its machine-readable detail (#644).
    ///
    /// Human mode prints the detail's own message, so the two modes never
    /// disagree; `--json` emits the detail instead of the prose.
    #[error("{}", .0.message)]
    CloudDetailed(Box<crate::cloud::output::CloudErrorDetail>),

    /// A clap usage failure found while reading command inputs.
    #[error(transparent)]
    Usage(Box<clap::Error>),

    #[error("{0}")]
    AuthRequired(String),

    #[error("Cancelled")]
    Cancelled,

    #[error("{0}")]
    Skills(String),

    /// `feedback` could not deliver the message (network, timeout, or a
    /// rejection by the feedback service).
    #[cfg(feature = "feedback")]
    #[error("{0}")]
    Feedback(String),

    #[cfg(unix)]
    #[error("Invalid server name '{0}': must not contain path separators or '..'")]
    InvalidServerName(String),

    #[cfg(unix)]
    #[error("{0}")]
    ConfigNotFound(String),

    #[cfg(unix)]
    #[error(
        "Invalid config name '{0}': must be a file in the configs dir, not a path (no '/', '\\', or '..')"
    )]
    InvalidConfigName(String),

    /// `udf.json` is not JSON at all. Structured output keeps the path and
    /// position in its own message and carries serde's text in `details`.
    #[cfg(unix)]
    #[error("UDF definition '{}' is not valid JSON: {source}", path.display())]
    UdfDefinitionParse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    /// `udf.json` parsed but fails the shared shape check or the local typed
    /// schema. Self-composed guidance, rendered verbatim.
    #[cfg(unix)]
    #[error("UDF definition '{}' is invalid: {reason}", path.display())]
    UdfDefinitionInvalid { path: PathBuf, reason: String },

    /// The UDF source directory cannot be deployed: missing, missing its
    /// definition or entrypoint, or containing a symbolic link.
    #[cfg(unix)]
    #[error("UDF source directory '{}' {reason}", path.display())]
    UdfSourceInvalid { path: PathBuf, reason: String },

    /// A path the server's `sh -c` command must carry contains a single
    /// quote or is not UTF-8. `role` names which path it is.
    #[cfg(unix)]
    #[error(
        "{} '{}' contains a single quote or invalid UTF-8, which the server's shell command \
         cannot carry; {}",
        role.label(),
        path.display(),
        role.remedy()
    )]
    UdfPathUnquotable { role: UdfCommandPath, path: PathBuf },

    #[cfg(unix)]
    #[error("UDF '{name}' is not deployed to server '{server}'")]
    UdfNotFound { name: String, server: String },

    #[cfg(unix)]
    #[error("{0}")]
    UdfInterpreterNotFound(String),

    /// The local server answered a UDF query with an error. The details are
    /// ClickHouse's response text, which structured output keeps out of
    /// `message` and carries in `details`.
    #[cfg(unix)]
    #[error("ClickHouse server '{server}' rejected the query: {details}")]
    UdfQueryFailed { server: String, details: String },

    /// The local server's HTTP port did not answer a UDF statement. The
    /// details are the HTTP client's text, which structured output carries in
    /// `details` rather than `message`.
    #[cfg(unix)]
    #[error("Could not reach server '{server}' on port {port}: {details}")]
    UdfServerUnreachable {
        server: String,
        port: u16,
        details: String,
    },

    /// `deploy` found no `<parent>/<name>/`. `scaffold_here` is true when
    /// `parent` is where `local udf init` scaffolds, so init creates it.
    #[cfg(unix)]
    #[error("UDF source directory '{}' {}", path.display(), udf_source_missing_reason(name, *scaffold_here))]
    UdfSourceMissing {
        path: PathBuf,
        name: String,
        scaffold_here: bool,
    },

    /// The named server has neither metadata nor a data directory in the
    /// project. `local udf` never creates servers. `project_has_state` is true
    /// when `project_dir` is a project (a `.clickhouse/` marker was found) or
    /// holds the `clickhouse/` scaffold, so starting the server there is the
    /// remedy; otherwise no project was found from the current directory, and
    /// `clickhouse start` would begin a new one there.
    #[cfg(unix)]
    #[error("{}", udf_server_not_found_message(name, project_dir, *project_has_state))]
    UdfServerNotFound {
        name: String,
        project_dir: PathBuf,
        project_has_state: bool,
    },

    /// `local udf reload` needs a running server. Unlike
    /// [`Error::ServerNotRunning`], the name is always a ClickHouse server, so
    /// the remedy names `local clickhouse start`.
    #[cfg(unix)]
    #[error(
        "Server '{0}' is not running; start it with `clickhousectl local clickhouse start {0}`"
    )]
    UdfServerNotRunning(String),

    /// Native UDFs are Linux amd64/arm64 binaries; this host cannot run them.
    #[cfg(unix)]
    #[error("{0}")]
    UdfRuntimeUnsupported(String),

    /// A running server accepted the files but never listed the function.
    /// Names the log file, never its contents.
    #[cfg(unix)]
    #[error(
        "UDF {name} was deployed to server {server} but ClickHouse did not load it; the reason is in {}",
        log_path.display()
    )]
    UdfNotLoaded {
        name: String,
        server: String,
        log_path: PathBuf,
        /// The `local udf deploy` command that reruns this deployment.
        deploy_command: String,
    },

    /// The running server rejected a function reload after a deployment, and
    /// `name` is broken or could not be confirmed to run its new definition.
    /// The files stay deployed. ClickHouse loads each function file on its
    /// own, so other functions still load, but every later reload on the
    /// server fails until the broken function is fixed or removed. `blocking`
    /// names the deployed functions found broken, which need not include
    /// `name`; empty when it could not tell. `details` is ClickHouse's response text, which
    /// structured output carries in `details` rather than `message`.
    #[cfg(unix)]
    #[error("{}\nClickHouse error: {}", udf_rejected_message(.0), .0.details)]
    UdfRejected(Box<UdfRejection>),

    /// A function reload was rejected because a deployed function is broken:
    /// the one after `remove` deleted `removed`'s files, or a `reload` with no
    /// target (`removed` is `None`). `blocking` names the broken functions
    /// when ClickHouse identified them. `details` is ClickHouse's response
    /// text, which structured output carries in `details` rather than
    /// `message`.
    #[cfg(unix)]
    #[error(
        "{}\nClickHouse error: {details}",
        udf_reload_blocked_message(.removed.as_deref(), .server, .blocking)
    )]
    UdfReloadBlocked {
        removed: Option<String>,
        server: String,
        blocking: Vec<String>,
        details: String,
    },

    #[cfg(unix)]
    #[error("Docker is not available: {0}")]
    DockerNotAvailable(String),

    #[cfg(unix)]
    #[error("Docker error: {0}")]
    #[allow(clippy::enum_variant_names)]
    DockerError(String),

    /// A container name held by a container clickhousectl does not manage.
    /// Kept separate from [`Error::DockerError`], whose payload is daemon text,
    /// so structured output can render this self-composed guidance verbatim.
    #[cfg(unix)]
    #[error(
        "Docker error: container '{0}' already exists but is not managed by clickhousectl. \
         Remove it manually or pick a different name."
    )]
    ContainerNameConflict(String),

    #[cfg(unix)]
    #[error("{primary}\nPostgres startup rollback incomplete: {cleanup}")]
    PostgresStartupRollback {
        #[source]
        primary: Box<Error>,
        cleanup: String,
    },
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(unix)]
fn udf_source_missing_reason(name: &str, scaffold_here: bool) -> String {
    if scaffold_here {
        format!(
            "{}; create it with `clickhousectl local udf init {name}`",
            crate::udf::SOURCE_DIR_MISSING
        )
    } else {
        format!(
            "{}; `clickhousectl local udf init {name}` scaffolds one in {}",
            crate::udf::SOURCE_DIR_MISSING,
            crate::udf::DEFAULT_UDF_PARENT
        )
    }
}

#[cfg(unix)]
fn udf_server_not_found_message(name: &str, project_dir: &Path, project_has_state: bool) -> String {
    if project_has_state {
        format!(
            "Server '{name}' not found in project '{}'; start it with \
             `clickhousectl local clickhouse start {name}`",
            project_dir.display()
        )
    } else {
        format!(
            "No server '{name}' found: '{}' is not inside a project (no `.clickhouse` directory \
             here or in a parent directory); run this from inside the project where the server \
             was started",
            project_dir.display()
        )
    }
}

/// The self-composed JSON message of [`Error::UdfDefinitionParse`]: the file
/// and, when serde knows it, the position. Serde's own text goes to `details`.
#[cfg(unix)]
pub(crate) fn udf_definition_parse_message(path: &Path, source: &serde_json::Error) -> String {
    let path = path.display();
    match source.line() {
        0 => format!("UDF definition '{path}' is not valid JSON"),
        line => format!(
            "UDF definition '{path}' is not valid JSON at line {line} column {}",
            source.column()
        ),
    }
}

/// Which path of a `python3.11` UDF's shell command [`Error::UdfPathUnquotable`]
/// is about.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UdfCommandPath {
    /// The Python interpreter, from `--python` or `PATH`.
    Interpreter,
    /// `main.py` as copied under the server's `.clickhouse/` data directory.
    StagedScript,
}

#[cfg(unix)]
impl UdfCommandPath {
    fn label(self) -> &'static str {
        match self {
            Self::Interpreter => "Python interpreter path",
            Self::StagedScript => "Staged script path",
        }
    }

    fn remedy(self) -> &'static str {
        match self {
            Self::Interpreter => "pass --python with a path that has none",
            Self::StagedScript => "move the project to a directory whose path has none",
        }
    }
}

/// The payload of [`Error::UdfRejected`], boxed to keep [`Error`] small.
#[cfg(unix)]
#[derive(Debug)]
pub struct UdfRejection {
    pub name: String,
    pub server: String,
    pub source_dir: PathBuf,
    /// The `local udf deploy` command that reruns this deployment.
    pub deploy_command: String,
    /// Deployed functions ClickHouse reported as broken; empty when unknown.
    pub blocking: Vec<String>,
    /// ClickHouse's response text.
    pub details: String,
}

/// The self-composed part of [`Error::UdfRejected`], shared by human and
/// structured output. Blames `name` only when ClickHouse reported it broken.
#[cfg(unix)]
pub(crate) fn udf_rejected_message(rejection: &UdfRejection) -> String {
    let UdfRejection {
        name,
        server,
        source_dir,
        deploy_command,
        blocking,
        ..
    } = rejection;
    if blocking.iter().any(|culprit| culprit == name) {
        let others: Vec<String> = blocking
            .iter()
            .filter(|culprit| *culprit != name)
            .cloned()
            .collect();
        let also = if others.is_empty() {
            String::new()
        } else {
            format!(" {} also broken.", udf_names_verb(&others))
        };
        return format!(
            "ClickHouse rejected UDF {name} on server {server}. Its files stay deployed, and \
             function reloads on this server fail until it is fixed or removed, though other UDFs \
             still load. Fix {} and rerun \
             `{deploy_command}`, restore the previous working copy and rerun it, or remove it with \
             `clickhousectl local udf remove {name} --server {server}`.{also}",
            source_dir.display()
        );
    }
    match blocking.first() {
        // Only a server without per-function load status leaves `name`
        // loaded but unconfirmed.
        Some(culprit) => format!(
            "ClickHouse rejected the function reload on server {server} because {} broken. \
             UDF {name} is deployed and loaded, but this server (ClickHouse before 26.2) does \
             not report whether it runs the new definition or the previous one. Fix and \
             redeploy the broken UDF, or remove it with \
             `clickhousectl local udf remove {culprit} --server {server}`, then rerun \
             `{deploy_command}`.",
            udf_names_verb(blocking)
        ),
        None => format!(
            "ClickHouse rejected the function reload on server {server} after UDF {name} was \
             deployed. Its files stay deployed. A broken definition, this one or another deployed \
             UDF, makes function reloads on this server fail until it is fixed or removed, though \
             other UDFs still load; `clickhousectl local udf list --server {server}` shows which \
             UDFs are not loaded."
        ),
    }
}

/// The self-composed part of [`Error::UdfReloadBlocked`], shared by human and
/// structured output. Never blames a function ClickHouse did not report.
#[cfg(unix)]
pub(crate) fn udf_reload_blocked_message(
    removed: Option<&str>,
    server: &str,
    blocking: &[String],
) -> String {
    let lead = match removed {
        Some(name) => {
            format!("Removed UDF {name} from server {server}, but the function reload still fails")
        }
        None => format!("ClickHouse rejected the function reload on server {server}"),
    };
    match (removed, blocking.first()) {
        (_, Some(culprit)) => format!(
            "{lead} because {} broken. Fix and redeploy it, or remove it with \
             `clickhousectl local udf remove {culprit} --server {server}`.",
            udf_names_verb(blocking)
        ),
        (Some(_), None) => format!(
            "{lead} because another deployed UDF is broken. \
             `clickhousectl local udf list --server {server}` shows which UDFs are not loaded; \
             fix and redeploy it, or remove it."
        ),
        (None, None) => format!(
            "{lead}. A broken definition makes function reloads on this server fail until it is \
             fixed or removed, though other UDFs still load; \
             `clickhousectl local udf list --server {server}` shows which UDFs are not loaded."
        ),
    }
}

/// "UDF a" or "UDFs a, b".
#[cfg(unix)]
fn udf_names(names: &[String]) -> String {
    match names {
        [one] => format!("UDF {one}"),
        many => format!("UDFs {}", many.join(", ")),
    }
}

/// "UDF a is" or "UDFs a, b are".
#[cfg(unix)]
fn udf_names_verb(names: &[String]) -> String {
    match names {
        [_] => format!("{} is", udf_names(names)),
        _ => format!("{} are", udf_names(names)),
    }
}

/// Every `?` on an `io::Error` lands here, so a refused project-dir override
/// keeps its own variant however many `io::Result` layers it crossed.
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        type Refusal = crate::init::ProjectDirOverrideError;
        if !error.get_ref().is_some_and(|inner| inner.is::<Refusal>()) {
            return Error::Io(error);
        }
        let refusal = error
            .into_inner()
            .and_then(|inner| inner.downcast::<Refusal>().ok())
            .expect("checked to hold a project-dir refusal");
        Error::InvalidProjectDir(*refusal)
    }
}

impl Error {
    /// A usage error found after clap parsed the command line: rendered like
    /// clap's own errors (on stderr, ending in a newline) and exiting 2.
    pub fn usage(kind: clap::error::ErrorKind, message: impl Into<String>) -> Self {
        let mut message = message.into();
        if !message.ends_with('\n') {
            message.push('\n');
        }
        Error::Usage(Box::new(clap::Error::raw(kind, message)))
    }

    /// Process exit code: `0` success, `1` error, `3` cancelled,
    /// `4` auth required. Clap reserves `2` for usage errors.
    pub fn exit_code(&self) -> i32 {
        match self {
            Error::Usage(error) => error.exit_code(),
            Error::AuthRequired(_) => 4,
            Error::Cancelled => 3,
            Error::ChildExit(code) => *code,
            _ => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_required_maps_to_4() {
        assert_eq!(Error::AuthRequired("nope".into()).exit_code(), 4);
    }

    #[test]
    fn cancelled_maps_to_3() {
        assert_eq!(Error::Cancelled.exit_code(), 3);
    }

    #[test]
    fn generic_errors_map_to_1() {
        assert_eq!(Error::Skills("boom".into()).exit_code(), 1);
        #[cfg(not(unix))]
        assert_eq!(Error::LocalUnsupportedOnWindows.exit_code(), 1);
        #[cfg(unix)]
        {
            assert_eq!(Error::VersionNotFound("25.12".into()).exit_code(), 1);
            assert_eq!(
                Error::VersionInUse {
                    version: "25.12".into(),
                    servers: "default".into(),
                }
                .exit_code(),
                1
            );
            assert_eq!(
                Error::VersionIsDefault {
                    version: "25.12".into(),
                    recovery_command: "clickhousectl local use latest".into(),
                }
                .exit_code(),
                1
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn version_is_default_error_names_the_marker_the_symlink_and_both_ways_forward() {
        let message = Error::VersionIsDefault {
            version: "26.9.1.217".into(),
            recovery_command: "clickhousectl local use 25.12.9.61".into(),
        }
        .to_string();

        for required in [
            "26.9.1.217",
            "~/.clickhouse/default",
            "~/.local/bin/clickhouse",
            "`clickhousectl local use 25.12.9.61`",
            "--force",
        ] {
            assert!(
                message.contains(required),
                "missing {required:?}: {message}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn exact_version_unavailable_error_has_an_actionable_retry() {
        let error = Error::ExactVersionUnavailable {
            version: "26.2.8.7".into(),
            series: "26.2".into(),
            available: "26.2.20.4".into(),
        };

        // The message names the missing build, the nearest one and the retry.
        let message = error.to_string();
        for required in [
            "26.2.8.7",
            "26.2.20.4",
            "`clickhousectl local install 26.2`",
        ] {
            assert!(
                message.contains(required),
                "missing {required:?}: {message}"
            );
        }
        assert_eq!(error.exit_code(), 1);
    }

    #[test]
    fn child_exit_codes_pass_through_without_changing_normal_mappings() {
        assert_eq!(Error::ChildExit(42).exit_code(), 42);
        assert_eq!(Error::ChildExit(255).exit_code(), 255);
        assert_eq!(Error::Skills("boom".into()).exit_code(), 1);
        assert_eq!(Error::Cancelled.exit_code(), 3);
        assert_eq!(Error::AuthRequired("nope".into()).exit_code(), 4);
    }

    #[test]
    fn create_dir_error_includes_path_and_permission_cause() {
        let error = Error::CreateDir {
            path: PathBuf::from("/read-only/clickhouse/versions"),
            source: std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "permission denied by test",
            ),
        };

        // The path, then the io error's own text.
        let message = error.to_string();
        assert!(
            message.contains("'/read-only/clickhouse/versions'"),
            "{message}"
        );
        assert!(
            message.ends_with(": permission denied by test"),
            "{message}"
        );
    }

    #[cfg(not(unix))]
    #[test]
    fn local_unsupported_on_windows_points_to_wsl_and_exits_1() {
        let error = Error::LocalUnsupportedOnWindows;
        let message = error.to_string();
        assert!(message.contains("Windows"), "{message}");
        assert!(message.contains("WSL"), "{message}");
        assert_eq!(error.exit_code(), 1);
    }
}
