use crate::cloud::output::{CloudErrorCode, CloudErrorDetail};
use crate::dotenv::DotenvVars;
use crate::failure::{ApiFailure, FailureKind, FailureStage};
use std::env;

pub(crate) const DEFAULT_BASE_URL: &str = "https://api.clickhouse.cloud/v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudErrorKind {
    #[default]
    Generic,
    Auth,
    Usage,
}

#[derive(Debug)]
pub struct CloudError {
    pub message: String,
    pub kind: CloudErrorKind,
    /// Structural failure classification (derived from typed error variants, never message text).
    /// Defaults to [`FailureKind::Other`] in [`CloudError::at_stage`] when `None`.
    pub failure: Option<ApiFailure>,
    /// Optional machine-readable error detail emitted in `--json` mode instead of bare prose.
    pub details: Option<Box<CloudErrorDetail>>,
    /// The delay a rate-limited (429) response asked for in `Retry-After`. Only the wait loop
    /// reads it; it never reaches a message, a JSON error or telemetry. Boundaries that
    /// rewrite an error carry it across with `..error`, as they do `failure`.
    pub retry_after: Option<std::time::Duration>,
}

impl CloudError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: CloudErrorKind::Generic,
            failure: None,
            details: None,
            retry_after: None,
        }
    }

    pub fn auth(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            kind: CloudErrorKind::Auth,
            failure: None,
            details: None,
            retry_after: None,
        }
    }

    pub fn usage(message: impl Into<String>) -> Self {
        Self {
            kind: CloudErrorKind::Usage,
            ..Self::new(message)
        }
    }

    pub fn with_failure(mut self, failure: ApiFailure) -> Self {
        self.failure = Some(failure);
        self
    }

    pub fn with_details(mut self, details: CloudErrorDetail) -> Self {
        self.details = Some(Box::new(details));
        self
    }

    /// The `error.code` this error prints in JSON mode.
    pub(crate) fn code(&self) -> CloudErrorCode {
        match (self.kind, &self.details) {
            (CloudErrorKind::Auth, _) => CloudErrorCode::AuthRequired,
            (_, Some(details)) => details.code,
            (_, None) => CloudErrorCode::from_failure(
                self.failure
                    .map_or(FailureKind::Other, |failure| failure.kind),
            ),
        }
    }

    /// Record this error's failure classification against `stage` and return it unchanged.
    /// Recording is first-write-wins, so outer boundaries can safely wrap already-classified errors.
    pub fn at_stage(self, stage: FailureStage) -> Self {
        crate::failure::record(
            stage,
            self.failure
                .unwrap_or_else(|| ApiFailure::new(FailureKind::Other)),
        );
        self
    }
}

impl std::fmt::Display for CloudError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for CloudError {}

impl From<std::io::Error> for CloudError {
    fn from(error: std::io::Error) -> Self {
        Self::new(error.to_string()).with_failure(ApiFailure::new(FailureKind::Io))
    }
}

impl CloudError {
    pub fn file_read(flag: &str, path: &std::path::Path, error: std::io::Error) -> Self {
        Self::new(format!(
            "failed to read {flag} '{}': {error}",
            path.display()
        ))
        .with_failure(ApiFailure::new(FailureKind::Io))
    }
}

pub(crate) fn read_flag_file(flag: &str, path: impl AsRef<std::path::Path>) -> Result<String> {
    let path = path.as_ref();
    std::fs::read_to_string(path).map_err(|error| CloudError::file_read(flag, path, error))
}

pub(crate) fn read_flag_file_bytes(
    flag: &str,
    path: impl AsRef<std::path::Path>,
) -> Result<Vec<u8>> {
    let path = path.as_ref();
    std::fs::read(path).map_err(|error| CloudError::file_read(flag, path, error))
}

impl From<serde_json::Error> for CloudError {
    fn from(error: serde_json::Error) -> Self {
        Self::new(error.to_string()).with_failure(ApiFailure::new(FailureKind::Other))
    }
}

pub type Result<T> = std::result::Result<T, CloudError>;

enum AuthMode {
    Basic { key: String, secret: String },
    Bearer { token: String },
}

/// Owned copy of [`AuthMode`] for raw `reqwest` requests outside the typed API client (e.g. `cloud access request`).
pub(crate) enum RequestAuth {
    Basic { key: String, secret: String },
    Bearer { token: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthSource {
    /// `--api-key` / `--api-secret` CLI flags
    CliFlags,
    /// Project-local `.clickhouse/credentials.json`
    CredentialsFile,
    /// `CLICKHOUSE_CLOUD_API_KEY` / `CLICKHOUSE_CLOUD_API_SECRET` env vars
    EnvVars,
    /// OAuth tokens saved by `cloud auth login` (`~/.clickhouse/tokens.json`)
    OAuthTokens,
}

enum ResolvedCreds {
    Basic { key: String, secret: String },
    Bearer { token: String },
}

struct ResolvedAuth {
    creds: ResolvedCreds,
    source: AuthSource,
    base_url: String,
}

type EnvLookup<'a> = &'a dyn Fn(&str) -> Option<String>;

fn real_env_lookup(key: &str) -> Option<String> {
    env::var(key).ok()
}

type CredentialsLookup<'a> = &'a dyn Fn() -> Result<Option<crate::cloud::credentials::Credentials>>;

type TokensLookup<'a> = &'a dyn Fn() -> std::result::Result<
    Option<crate::cloud::auth::TokenStore>,
    crate::cloud::auth::UnusableTokens,
>;

/// Collapse empty values (`KEY=`) to `None` so resolution, provenance, and `auth status` stay consistent.
fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|v| !v.is_empty())
}

fn env_or_dotenv(key: &str, dotenv: &DotenvVars, env_lookup: EnvLookup<'_>) -> Option<String> {
    non_empty(env_lookup(key)).or_else(|| non_empty(dotenv.get(key).map(String::from)))
}

fn resolve_auth(
    api_key: Option<&str>,
    api_secret: Option<&str>,
    url_override: Option<&str>,
) -> Result<ResolvedAuth> {
    resolve_auth_with_sources(
        api_key,
        api_secret,
        url_override,
        crate::dotenv::get(),
        &real_env_lookup,
        &crate::cloud::credentials::try_load_credentials,
        &crate::cloud::auth::load_tokens,
    )
}

/// Resolve credentials in precedence order: CLI flags -> credentials file -> env/`.env` -> OAuth tokens.
/// Source loaders are injected so unit tests stay isolated from process env and disk files.
fn resolve_auth_with_sources(
    api_key: Option<&str>,
    api_secret: Option<&str>,
    url_override: Option<&str>,
    dotenv: &DotenvVars,
    env_lookup: EnvLookup<'_>,
    load_credentials: CredentialsLookup<'_>,
    load_tokens: TokensLookup<'_>,
) -> Result<ResolvedAuth> {
    let normalized_default = || {
        url_override
            .map(crate::cloud::auth::normalize_api_url)
            .unwrap_or_else(|| DEFAULT_BASE_URL.to_string())
    };

    if api_key.is_some() || api_secret.is_some() {
        let key = api_key.map(String::from).ok_or_else(|| {
            CloudError::auth("API key required when --api-key or --api-secret is set")
        })?;
        let secret = api_secret.map(String::from).ok_or_else(|| {
            CloudError::auth("API secret required when --api-key or --api-secret is set")
        })?;
        return Ok(ResolvedAuth {
            creds: ResolvedCreds::Basic { key, secret },
            source: AuthSource::CliFlags,
            base_url: normalized_default(),
        });
    }

    if let Some(creds) = load_credentials()?
        && let Some((key, secret)) = creds.api_credentials()
    {
        return Ok(ResolvedAuth {
            creds: ResolvedCreds::Basic {
                key: key.to_owned(),
                secret: secret.to_owned(),
            },
            source: AuthSource::CredentialsFile,
            base_url: saved_key_base_url(&creds, url_override)?,
        });
    }

    let env_key = env_or_dotenv("CLICKHOUSE_CLOUD_API_KEY", dotenv, env_lookup);
    let env_secret = env_or_dotenv("CLICKHOUSE_CLOUD_API_SECRET", dotenv, env_lookup);
    if let (Some(key), Some(secret)) = (env_key, env_secret) {
        return Ok(ResolvedAuth {
            creds: ResolvedCreds::Basic { key, secret },
            source: AuthSource::EnvVars,
            base_url: normalized_default(),
        });
    }

    let tokens =
        load_tokens().map_err(|_| CloudError::auth(crate::cloud::auth::OAUTH_LOGIN_REQUIRED))?;
    if let Some(tokens) = tokens {
        if !crate::cloud::auth::is_token_valid(&tokens) {
            return Err(CloudError::auth(crate::cloud::auth::OAUTH_LOGIN_EXPIRED));
        }
        let base_url = url_override
            .map(crate::cloud::auth::normalize_api_url)
            .unwrap_or(tokens.api_url);
        return Ok(ResolvedAuth {
            creds: ResolvedCreds::Bearer {
                token: tokens.access_token,
            },
            source: AuthSource::OAuthTokens,
            base_url,
        });
    }

    Err(CloudError::auth(
        "No credentials found. Run `clickhousectl cloud auth login` (OAuth, read-only), `clickhousectl cloud auth login --api-key KEY --api-secret SECRET` (read/write), set CLICKHOUSE_CLOUD_API_KEY + CLICKHOUSE_CLOUD_API_SECRET (also picked up from a `.env` file in the current directory or the project root), or use --api-key/--api-secret.\n\nLearn how to create API keys: https://clickhouse.com/docs/cloud/manage/openapi?referrer=clickhousectl",
    ))
}

/// Resolve the saved key's API URL, rejecting a `--url` mismatch rather than falling through.
fn saved_key_base_url(
    creds: &crate::cloud::credentials::Credentials,
    url_override: Option<&str>,
) -> Result<String> {
    let saved = creds.api_base_url();
    match url_override.map(crate::cloud::auth::normalize_api_url) {
        Some(requested) if requested != saved => Err(CloudError::auth(format!(
            "The API key in {} is for {saved}, not {requested}. \
             Pass `--url {saved}` to use it, or save a key for this endpoint with \
             `clickhousectl cloud auth login --api-key KEY --api-secret SECRET --url {requested}`.",
            crate::cloud::credentials::credentials_path()?.display()
        ))),
        _ => Ok(saved),
    }
}

pub(crate) fn stored_api_url_notice(
    source: AuthSource,
    url_override: Option<&str>,
    base_url: &str,
) -> Option<String> {
    (source == AuthSource::CredentialsFile
        && url_override.is_none()
        && base_url != DEFAULT_BASE_URL)
        .then(|| format!("note: using {base_url}, the API saved with this project's API key"))
}

pub fn resolve_active_auth_source(
    api_key: Option<&str>,
    api_secret: Option<&str>,
) -> Option<AuthSource> {
    resolve_auth(api_key, api_secret, None)
        .ok()
        .map(|r| r.source)
}

/// Path of the `.env` file that supplied env-tier credentials, or `None` if either
/// variable came from the process environment (avoids misattributing mixed sources).
pub fn dotenv_env_provenance() -> Option<std::path::PathBuf> {
    dotenv_env_provenance_with_sources(crate::dotenv::get(), &real_env_lookup)
}

fn dotenv_env_provenance_with_sources(
    dotenv: &DotenvVars,
    env_lookup: EnvLookup<'_>,
) -> Option<std::path::PathBuf> {
    let real_key = non_empty(env_lookup("CLICKHOUSE_CLOUD_API_KEY")).is_some();
    let real_secret = non_empty(env_lookup("CLICKHOUSE_CLOUD_API_SECRET")).is_some();
    let dotenv_key = non_empty(dotenv.get("CLICKHOUSE_CLOUD_API_KEY").map(String::from)).is_some();
    let dotenv_secret =
        non_empty(dotenv.get("CLICKHOUSE_CLOUD_API_SECRET").map(String::from)).is_some();
    if !real_key && !real_secret && dotenv_key && dotenv_secret {
        dotenv.source_path().map(|p| p.to_path_buf())
    } else {
        None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvCredPresence {
    pub key: bool,
    pub secret: bool,
}

pub fn env_cred_presence() -> EnvCredPresence {
    env_cred_presence_with_sources(crate::dotenv::get(), &real_env_lookup)
}

fn env_cred_presence_with_sources(
    dotenv: &DotenvVars,
    env_lookup: EnvLookup<'_>,
) -> EnvCredPresence {
    EnvCredPresence {
        key: env_or_dotenv("CLICKHOUSE_CLOUD_API_KEY", dotenv, env_lookup).is_some(),
        secret: env_or_dotenv("CLICKHOUSE_CLOUD_API_SECRET", dotenv, env_lookup).is_some(),
    }
}

impl AuthSource {
    pub fn describe(&self) -> String {
        match self {
            AuthSource::CliFlags => "CLI flags (--api-key, --api-secret)".to_string(),
            AuthSource::CredentialsFile => match crate::cloud::credentials::credentials_path() {
                Ok(path) => format!("credentials file ({})", path.display()),
                Err(_) => "credentials file (.clickhouse/credentials.json)".to_string(),
            },
            AuthSource::EnvVars => {
                let base =
                    "environment variables (CLICKHOUSE_CLOUD_API_KEY, CLICKHOUSE_CLOUD_API_SECRET)";
                match dotenv_env_provenance() {
                    Some(path) => format!("{base} (loaded from {})", path.display()),
                    None => base.to_string(),
                }
            }
            AuthSource::OAuthTokens => format!(
                "OAuth tokens ({})",
                crate::cloud::auth::tokens_path()
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|_| "~/.clickhouse/tokens.json".to_string())
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceKind {
    Service,
    PostgresService,
    Organization,
    Backup,
    Snapshot,
    ClickPipe,
    ReversePrivateEndpoint,
    SavedQuery,
    QueryApiEndpoint,
    ClickHouseSetting,
    JwtProvider,
    Udf,
    Member,
    Invitation,
    ApiKey,
    OrganizationRole,
    OrganizationPreview,
    Warehouse,
    Byoc,
    Activity,
    ClickStackSource,
    ClickStackRole,
    ClickStackDashboard,
    ClickStackAlert,
    ClickStackWebhook,
    ClickStackSavedSearch,
    ClickStackApp,
}

impl ResourceKind {
    pub const fn noun(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::PostgresService => "Postgres service",
            Self::Organization => "organization",
            Self::Backup => "backup",
            Self::Snapshot => "snapshot",
            Self::ClickPipe => "ClickPipe",
            Self::ReversePrivateEndpoint => "reverse private endpoint",
            Self::SavedQuery => "saved query",
            Self::QueryApiEndpoint => "Query API endpoint",
            Self::ClickHouseSetting => "ClickHouse setting",
            Self::JwtProvider => "JWT provider",
            Self::Udf => "UDF",
            Self::Member => "member",
            Self::Invitation => "invitation",
            Self::ApiKey => "API key",
            Self::OrganizationRole => "organization role",
            Self::OrganizationPreview => "preview feature",
            Self::Warehouse => "warehouse",
            Self::Byoc => "BYOC infrastructure",
            Self::Activity => "activity",
            Self::ClickStackSource => "ClickStack source",
            Self::ClickStackRole => "ClickStack role",
            Self::ClickStackDashboard => "ClickStack dashboard",
            Self::ClickStackAlert => "ClickStack alert",
            Self::ClickStackWebhook => "ClickStack webhook",
            Self::ClickStackSavedSearch => "ClickStack saved search",
            Self::ClickStackApp => "ClickStack app",
        }
    }

    /// Base list command for each kind (BYOC infrastructure has no list endpoint, so it points to `org get`).
    const fn list_base(self) -> &'static str {
        match self {
            Self::Service => "clickhousectl cloud clickhouse list",
            Self::PostgresService => "clickhousectl cloud postgres list",
            Self::Organization => "clickhousectl cloud org list",
            Self::Backup => "clickhousectl cloud backup list",
            Self::Snapshot => "clickhousectl cloud clickhouse snapshot list",
            Self::ClickPipe => "clickhousectl cloud clickpipe list",
            Self::ReversePrivateEndpoint => {
                "clickhousectl cloud clickpipe reverse-private-endpoint list"
            }
            Self::SavedQuery => "clickhousectl cloud saved-query list",
            Self::QueryApiEndpoint => "clickhousectl cloud query-api-endpoint list",
            Self::ClickHouseSetting => "clickhousectl cloud clickhouse settings list",
            Self::JwtProvider => "clickhousectl cloud clickhouse jwt-provider list",
            Self::Udf => "clickhousectl cloud udf list",
            Self::Member => "clickhousectl cloud member list",
            Self::Invitation => "clickhousectl cloud invitation list",
            Self::ApiKey => "clickhousectl cloud key list",
            Self::OrganizationRole => "clickhousectl cloud org role list",
            Self::OrganizationPreview => "clickhousectl cloud org preview list",
            Self::Warehouse => "clickhousectl cloud org warehouse list",
            Self::Byoc => "clickhousectl cloud org get",
            Self::Activity => "clickhousectl cloud activity list",
            Self::ClickStackSource => "clickhousectl cloud clickstack source list",
            Self::ClickStackRole => "clickhousectl cloud clickstack role list",
            Self::ClickStackDashboard => "clickhousectl cloud clickstack dashboard list",
            Self::ClickStackAlert => "clickhousectl cloud clickstack alert list",
            Self::ClickStackWebhook => "clickhousectl cloud clickstack webhook list",
            Self::ClickStackSavedSearch => "clickhousectl cloud clickstack saved-search list",
            Self::ClickStackApp => "clickhousectl cloud clickstack app list",
        }
    }

    pub fn list_command(self, scope: Scope<'_>) -> String {
        let base = self.list_base();
        match scope {
            // Keyed on the kind too: organizations are listed without a
            // scope flag whatever scope the caller recorded.
            _ if self == Self::Organization => base.to_string(),
            Scope::Account => base.to_string(),
            Scope::Organization(org_id) => format!("{base} --org {org_id}"),
            // Every service-scoped kind is a child of a ClickHouse service.
            Scope::Service { org_id, service_id } => {
                format!("{base} --clickhouse {service_id} --org {org_id}")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope<'a> {
    Account,
    Organization(&'a str),
    Service {
        org_id: &'a str,
        service_id: &'a str,
    },
}

impl Scope<'_> {
    fn clause(self) -> String {
        match self {
            Scope::Account => String::new(),
            Scope::Organization(org_id) => format!(" (organization {org_id})"),
            Scope::Service { org_id, service_id } => {
                format!(" (service {service_id}, organization {org_id})")
            }
        }
    }
}

pub fn name_not_found(kind: ResourceKind, scope: Scope<'_>, name: &str) -> CloudError {
    let message = format!("no {} found matching '{name}'", kind.noun());
    CloudError::new(message.clone()).with_details(CloudErrorDetail {
        code: CloudErrorCode::ResourceNotFound,
        message,
        host: None,
        port: None,
        command: Some(kind.list_command(scope)),
        api_key_id: None,
    })
}

pub struct ResourceLookup<'a> {
    kind: ResourceKind,
    id: &'a str,
    scope: Scope<'a>,
}

impl<'a> ResourceLookup<'a> {
    pub fn in_org(kind: ResourceKind, id: &'a str, org_id: &'a str) -> Self {
        Self {
            kind,
            id,
            scope: Scope::Organization(org_id),
        }
    }

    pub fn in_service(
        kind: ResourceKind,
        id: &'a str,
        org_id: &'a str,
        service_id: &'a str,
    ) -> Self {
        Self {
            kind,
            id,
            scope: Scope::Service { org_id, service_id },
        }
    }

    pub fn organization(id: &'a str) -> Self {
        Self {
            kind: ResourceKind::Organization,
            id,
            scope: Scope::Account,
        }
    }

    fn org_id(&self) -> &'a str {
        match self.scope {
            Scope::Account => self.id,
            Scope::Organization(org_id) | Scope::Service { org_id, .. } => org_id,
        }
    }

    /// True when the API returned 400/404 for a path whose identifiers are all valid UUIDs
    /// (some endpoints return 400 `Invalid <thing> id` for nonexistent UUIDs; malformed IDs stay verbatim).
    /// Use only when the request has no other user-controlled input that could cause a 400.
    pub fn rejected_well_formed_ids(&self, err: &clickhouse_cloud_api::Error) -> bool {
        matches!(
            err,
            clickhouse_cloud_api::Error::Api {
                status: 400 | 404,
                ..
            }
        ) && self
            .identifiers()
            .all(|id| uuid::Uuid::parse_str(id).is_ok())
    }

    /// Omit scope for `Organization` so errors never read "organization X (organization X)".
    fn scope_clause(&self) -> String {
        match self.kind {
            ResourceKind::Organization => String::new(),
            _ => self.scope.clause(),
        }
    }

    fn identifiers(&self) -> impl Iterator<Item = &str> {
        let (org_id, service_id) = match self.scope {
            Scope::Account => (None, None),
            Scope::Organization(org_id) => (Some(org_id), None),
            Scope::Service { org_id, service_id } => (Some(org_id), Some(service_id)),
        };
        std::iter::once(self.id).chain(org_id).chain(service_id)
    }
}

pub(crate) fn is_not_found(err: &clickhouse_cloud_api::Error) -> bool {
    matches!(err, clickhouse_cloud_api::Error::Api { status: 404, .. })
}

pub struct LookupPage<T> {
    pub items: Vec<T>,
    pub total_count: Option<i64>,
    pub next_cursor: Option<String>,
}

enum PinDir {
    Project,
    /// Avoid reading a developer's real pin file in unit tests.
    #[cfg(test)]
    Off,
    #[cfg(test)]
    Dir(std::path::PathBuf),
}

pub struct CloudClient {
    /// `--org`: an organization ID, or an exact name to look up.
    org_selector: Option<String>,
    resolved_organization_id: tokio::sync::OnceCell<String>,
    pin_dir: PinDir,
    /// The project's `cloud use` pins, loaded on first use.
    pins: std::sync::OnceLock<Option<crate::cloud::context::ProjectPins>>,
    /// Pin slots this run has consumed; each notes its use on stderr once.
    pins_used: std::sync::Mutex<std::collections::BTreeSet<crate::cloud::context::PinSlot>>,
    lib_client: clickhouse_cloud_api::Client,
    auth_mode: AuthMode,
    auth_source: AuthSource,
    base_url: String,
}

/// Strip `/v1` because `clickhouse_cloud_api::Client` prepends `/v1` itself.
fn lib_base_url(cli_base_url: &str) -> String {
    cli_base_url
        .strip_suffix("/v1")
        .unwrap_or(cli_base_url)
        .to_string()
}

impl CloudClient {
    pub(super) fn with_org(mut self, org: Option<String>) -> Self {
        self.org_selector = org;
        self.resolved_organization_id = tokio::sync::OnceCell::new();
        self
    }

    /// The `--org` value as given.
    pub(super) fn org_selector(&self) -> Option<&str> {
        self.org_selector.as_deref()
    }

    #[cfg(test)]
    pub(crate) fn with_pin_dir(mut self, dir: &std::path::Path) -> Self {
        self.pin_dir = PinDir::Dir(dir.to_path_buf());
        self
    }

    fn project_pins(&self) -> Result<Option<&crate::cloud::context::ProjectPins>> {
        if let Some(pins) = self.pins.get() {
            return Ok(pins.as_ref());
        }
        let dir = match &self.pin_dir {
            PinDir::Project => Some(crate::init::local_dir()?),
            #[cfg(test)]
            PinDir::Off => None,
            #[cfg(test)]
            PinDir::Dir(dir) => Some(dir.clone()),
        };
        let loaded = match dir {
            Some(dir) => crate::cloud::context::project_pins(&dir, &self.base_url)?,
            None => None,
        };
        Ok(self.pins.get_or_init(|| loaded).as_ref())
    }

    /// The ID pinned in `slot` by `cloud use`, noting its use on stderr once per run.
    pub(crate) fn pinned(&self, slot: crate::cloud::context::PinSlot) -> Result<Option<String>> {
        let Some(pins) = self.project_pins()? else {
            return Ok(None);
        };
        let Some(id) = pins.get(slot) else {
            return Ok(None);
        };
        let first_use = self
            .pins_used
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(slot);
        if first_use {
            crate::cloud::context::note_pin_used(slot, id, pins);
        }
        Ok(Some(id.to_string()))
    }

    #[cfg(test)]
    pub(crate) fn used_pins(&self) -> Vec<crate::cloud::context::PinSlot> {
        self.pins_used.lock().unwrap().iter().copied().collect()
    }

    /// The pins file and ID of `slot` when this run took the value from the pin.
    fn used_pin(
        &self,
        slot: crate::cloud::context::PinSlot,
    ) -> Option<(&str, &crate::cloud::context::ProjectPins)> {
        let used = self
            .pins_used
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .contains(&slot);
        let pins = self.pins.get()?.as_ref()?;
        used.then(|| pins.get(slot).map(|id| (id, pins))).flatten()
    }

    /// If `error` is a 400/403/404 under a pinned org, annotate it when the pin is stale
    /// ([`Self::explain_if_org_pin_is_stale`]); any other error is returned unchanged.
    pub(super) async fn explain_pinned_org_error(&self, error: CloudError) -> CloudError {
        let refused = matches!(
            error.failure.and_then(|failure| failure.http_status),
            Some(400 | 403 | 404)
        );
        if refused {
            self.explain_if_org_pin_is_stale(error).await
        } else {
            error
        }
    }

    /// If this run took the org from the pin, confirm via `list_organizations` whether the
    /// pin is stale and annotate `error`; keep it unchanged if still listed or listing fails.
    /// For a failure whose status the caller cannot see; else [`Self::explain_pinned_org_error`].
    pub(super) async fn explain_if_org_pin_is_stale(&self, error: CloudError) -> CloudError {
        use crate::cloud::context::PinSlot;
        let Some((pinned, pins)) = self.used_pin(PinSlot::Org) else {
            return error;
        };
        let Ok(organizations) = self.list_organizations().await else {
            return error;
        };
        // A row without an ID could be the pinned organization.
        let absent = organizations.iter().all(|organization| {
            organization
                .id
                .is_some_and(|id| !id.to_string().eq_ignore_ascii_case(pinned))
        });
        if absent {
            crate::cloud::context::stale_pin_error(error, PinSlot::Org, pinned, pins)
        } else {
            error
        }
    }

    /// Lazily resolve and cache the org ID: `--org` (an ID, else an exact name) -> project
    /// pin -> usage error. An organization is never chosen from what the credentials can see.
    pub(super) async fn resolve_organization_id(&self) -> Result<String> {
        self.resolved_organization_id
            .get_or_try_init(|| async {
                match &self.org_selector {
                    Some(value) => {
                        crate::cloud::selectors::ORG
                            .resolve(Scope::Account, value, || async {
                                let rows = self.list_organizations().await?;
                                Ok(rows.into_iter().map(|row| (row.name, row.id)).collect())
                            })
                            .await
                    }
                    None => match self.pinned(crate::cloud::context::PinSlot::Org)? {
                        Some(id) => Ok(id),
                        None => Err(crate::cloud::selectors::missing_organization()),
                    },
                }
            })
            .await
            .cloned()
    }

    pub fn new(
        api_key: Option<&str>,
        api_secret: Option<&str>,
        url_override: Option<&str>,
    ) -> Result<Self> {
        Self::from_resolved_auth(resolve_auth(api_key, api_secret, url_override)?, None)
    }

    pub(crate) fn new_with_timeout(
        api_key: Option<&str>,
        api_secret: Option<&str>,
        url_override: Option<&str>,
        timeout: std::time::Duration,
    ) -> Result<Self> {
        Self::from_resolved_auth(
            resolve_auth(api_key, api_secret, url_override)?,
            Some(timeout),
        )
    }

    /// Build a client for this exact API key pair, bypassing credential precedence.
    pub(crate) fn for_api_key(
        key: &str,
        secret: &str,
        url_override: Option<&str>,
        timeout: std::time::Duration,
    ) -> Result<Self> {
        let resolved = ResolvedAuth {
            creds: ResolvedCreds::Basic {
                key: key.to_owned(),
                secret: secret.to_owned(),
            },
            source: AuthSource::CliFlags,
            base_url: url_override
                .map(crate::cloud::auth::normalize_api_url)
                .unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
        };
        Self::from_resolved_auth(resolved, Some(timeout))
    }

    /// A client for exactly the saved project key pair, bypassing the
    /// precedence ladder: `cloud trial claim` and `cloud trial status` authenticate only with
    /// the key `cloud trial start` saved. Like the credentials-file tier, a `--url` naming
    /// another API than the key's is refused. `timeout` bounds each request,
    /// as the claim handlers hold the credentials lock across it.
    #[cfg(feature = "experimental-claimable")]
    pub(crate) fn for_saved_credentials(
        creds: &crate::cloud::credentials::Credentials,
        url_override: Option<&str>,
        timeout: std::time::Duration,
    ) -> Result<Self> {
        let (key, secret) = creds
            .api_credentials()
            .ok_or_else(|| CloudError::new("the saved credentials have no API key pair"))?;
        let resolved = ResolvedAuth {
            creds: ResolvedCreds::Basic {
                key: key.to_owned(),
                secret: secret.to_owned(),
            },
            source: AuthSource::CredentialsFile,
            base_url: saved_key_base_url(creds, url_override)?,
        };
        Self::from_resolved_auth(resolved, Some(timeout))
    }

    /// Build a client for these exact OAuth tokens, bypassing credential precedence.
    pub(crate) fn for_oauth_tokens(
        tokens: &crate::cloud::auth::TokenStore,
        timeout: std::time::Duration,
    ) -> Result<Self> {
        let resolved = ResolvedAuth {
            creds: ResolvedCreds::Bearer {
                token: tokens.access_token.clone(),
            },
            source: AuthSource::OAuthTokens,
            base_url: crate::cloud::auth::normalize_api_url(&tokens.api_url),
        };
        Self::from_resolved_auth(resolved, Some(timeout))
    }

    /// Access negotiation identifies the user, never a previously issued API key.
    pub(super) async fn for_access(url_override: Option<&str>) -> Result<Self> {
        // Quiet refresh: this path requires OAuth regardless of any configured API key.
        crate::cloud::auth::ensure_fresh_tokens(true)
            .await
            .map_err(|error| {
                CloudError::auth(format!(
                    "Unable to refresh OAuth identity: {error}. Run `clickhousectl cloud auth login` to re-authenticate."
                ))
            })?;
        Self::from_access_tokens(
            crate::cloud::auth::load_tokens()
                .map_err(|_| CloudError::auth(crate::cloud::auth::OAUTH_LOGIN_REQUIRED))?,
            url_override,
            // Match the handshake's per-operation timeout for typed discovery calls too.
            Some(crate::cloud::access::OPERATION_TIMEOUT),
        )
    }

    fn from_access_tokens(
        tokens: Option<crate::cloud::auth::TokenStore>,
        url_override: Option<&str>,
        timeout: Option<std::time::Duration>,
    ) -> Result<Self> {
        let tokens = tokens
            .filter(crate::cloud::auth::is_token_valid)
            .ok_or_else(|| {
                CloudError::auth(
                    "Access negotiation requires OAuth identity. Run `clickhousectl cloud auth login` to authenticate. API keys cannot be used for access negotiation.",
                )
            })?;
        Self::from_resolved_auth(
            ResolvedAuth {
                creds: ResolvedCreds::Bearer {
                    token: tokens.access_token,
                },
                source: AuthSource::OAuthTokens,
                base_url: crate::cloud::auth::normalize_api_url(
                    url_override.unwrap_or(&tokens.api_url),
                ),
            },
            timeout,
        )
    }

    fn from_resolved_auth(
        resolved: ResolvedAuth,
        timeout: Option<std::time::Duration>,
    ) -> Result<Self> {
        let mut builder = crate::http::clickhouse_client_builder();
        if let Some(timeout) = timeout {
            builder = builder.timeout(timeout);
        }
        let http = builder
            .build()
            .map_err(|e| CloudError::new(format!("Failed to create HTTP client: {}", e)))?;

        let lib_url = lib_base_url(&resolved.base_url);
        let (lib_client, auth_mode) = match resolved.creds {
            ResolvedCreds::Basic { key, secret } => (
                clickhouse_cloud_api::Client::with_http_client(
                    http,
                    lib_url,
                    key.clone(),
                    secret.clone(),
                ),
                AuthMode::Basic { key, secret },
            ),
            ResolvedCreds::Bearer { token } => (
                clickhouse_cloud_api::Client::with_http_client_bearer(http, lib_url, token.clone()),
                AuthMode::Bearer { token },
            ),
        };

        Ok(Self {
            lib_client,
            org_selector: None,
            resolved_organization_id: tokio::sync::OnceCell::new(),
            pin_dir: PinDir::Project,
            pins: std::sync::OnceLock::new(),
            pins_used: Default::default(),
            auth_mode,
            auth_source: resolved.source,
            base_url: resolved.base_url,
        })
    }

    #[cfg(test)]
    pub(crate) fn for_tests(base_url: &str, query_host: Option<&str>) -> Self {
        let http = reqwest::Client::builder().build().unwrap();
        let mut lib_client = clickhouse_cloud_api::Client::with_http_client(
            http,
            lib_base_url(base_url),
            "test_key",
            "test_secret",
        );
        if let Some(query_host) = query_host {
            lib_client = lib_client.with_query_host(query_host);
        }
        Self {
            lib_client,
            org_selector: None,
            resolved_organization_id: tokio::sync::OnceCell::new(),
            pin_dir: PinDir::Off,
            pins: std::sync::OnceLock::new(),
            pins_used: Default::default(),
            auth_mode: AuthMode::Basic {
                key: "test_key".into(),
                secret: "test_secret".into(),
            },
            auth_source: AuthSource::CliFlags,
            base_url: base_url.to_string(),
        }
    }

    #[cfg(test)]
    pub(crate) fn for_tests_saved_key(base_url: &str) -> Self {
        Self {
            auth_source: AuthSource::CredentialsFile,
            ..Self::for_tests(base_url, None)
        }
    }

    #[cfg(test)]
    pub(crate) fn for_tests_bearer(base_url: &str) -> Self {
        let http = reqwest::Client::builder().build().unwrap();
        Self {
            lib_client: clickhouse_cloud_api::Client::with_http_client_bearer(
                http,
                lib_base_url(base_url),
                "test_token",
            ),
            org_selector: None,
            resolved_organization_id: tokio::sync::OnceCell::new(),
            pin_dir: PinDir::Off,
            pins: std::sync::OnceLock::new(),
            pins_used: Default::default(),
            auth_mode: AuthMode::Bearer {
                token: "test_token".into(),
            },
            auth_source: AuthSource::OAuthTokens,
            base_url: base_url.to_string(),
        }
    }

    pub fn is_bearer_auth(&self) -> bool {
        matches!(&self.auth_mode, AuthMode::Bearer { .. })
    }

    pub(crate) fn basic_auth_credentials(&self) -> Option<(&str, &str)> {
        match &self.auth_mode {
            AuthMode::Basic { key, secret } => Some((key, secret)),
            AuthMode::Bearer { .. } => None,
        }
    }

    pub(crate) fn request_auth(&self) -> RequestAuth {
        match &self.auth_mode {
            AuthMode::Basic { key, secret } => RequestAuth::Basic {
                key: key.clone(),
                secret: secret.clone(),
            },
            AuthMode::Bearer { token } => RequestAuth::Bearer {
                token: token.clone(),
            },
        }
    }

    pub fn auth_source(&self) -> AuthSource {
        self.auth_source
    }

    /// Normalized API base URL including the `/v1` suffix.
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn api(&self) -> &clickhouse_cloud_api::Client {
        &self.lib_client
    }

    pub fn unwrap_response<T>(response: clickhouse_cloud_api::models::ApiResponse<T>) -> Result<T> {
        response
            .result
            .ok_or_else(|| CloudError::new("Empty response from API"))
    }

    /// Drain all cursor-paginated pages until `nextCursor` is `None`.
    /// Empty pages or empty cursors are not terminators (cursors are opaque); repeated cursors error.
    pub async fn collect_cursor_pages<T, F, Fut>(noun: &str, mut fetch: F) -> Result<Vec<T>>
    where
        F: FnMut(Option<String>) -> Fut,
        Fut:
            std::future::Future<Output = Result<clickhouse_cloud_api::models::ApiResponse<Vec<T>>>>,
    {
        let mut items = Vec::new();
        let mut cursor = None;
        let mut seen_cursors = std::collections::HashSet::new();
        loop {
            let mut response = fetch(cursor.take()).await?;
            let next = response.next_cursor.take();
            items.extend(Self::unwrap_response(response)?);
            match next {
                None => return Ok(items),
                Some(next) if !seen_cursors.insert(next.clone()) => {
                    return Err(CloudError::new(format!(
                        "{noun} list returned a repeated cursor"
                    )));
                }
                Some(next) => cursor = Some(next),
            }
        }
    }

    /// Drain all cursor pages for an exhaustive name lookup, failing on missing/duplicate IDs
    /// or inconsistent `totalCount` so uniqueness claims remain sound.
    pub async fn collect_lookup_pages<T, Id, F, Fut>(
        noun: &str,
        mut fetch: F,
        id_of: impl Fn(&T) -> Option<Id>,
    ) -> Result<Vec<T>>
    where
        Id: Eq + std::hash::Hash,
        F: FnMut(Option<String>) -> Fut,
        Fut: std::future::Future<Output = Result<LookupPage<T>>>,
    {
        let mut items = Vec::new();
        let mut cursor = None;
        let mut seen_cursors = std::collections::HashSet::new();
        let mut seen_ids = std::collections::HashSet::new();
        let mut total_count = None;
        loop {
            let page = fetch(cursor.take()).await?;
            for item in &page.items {
                let id = id_of(item)
                    .ok_or_else(|| CloudError::new(format!("{noun} list contains a missing ID")))?;
                if !seen_ids.insert(id) {
                    return Err(CloudError::new(format!(
                        "{noun} list repeated a resource ID"
                    )));
                }
            }
            items.extend(page.items);
            if let Some(total) = page.total_count {
                if total < 0 || total_count.is_some_and(|previous| previous != total) {
                    return Err(CloudError::new(format!(
                        "{noun} list returned an inconsistent totalCount"
                    )));
                }
                total_count = Some(total);
            }
            match page.next_cursor {
                None => {
                    if total_count.is_some_and(|total| total as usize != items.len()) {
                        return Err(CloudError::new(format!(
                            "{noun} list ended before all records were received"
                        )));
                    }
                    return Ok(items);
                }
                Some(next) if !seen_cursors.insert(next.clone()) => {
                    return Err(CloudError::new(format!(
                        "{noun} list returned a repeated cursor"
                    )));
                }
                Some(next) => cursor = Some(next),
            }
        }
    }

    pub fn convert_error(&self, err: clickhouse_cloud_api::Error) -> CloudError {
        self.convert_error_with_organization(err, None)
    }

    pub fn convert_error_for_organization(
        &self,
        err: clickhouse_cloud_api::Error,
        org_id: &str,
    ) -> CloudError {
        self.convert_error_with_organization(err, Some(org_id))
    }

    /// Convert a by-identifier lookup error, rewriting 400/404 on valid UUIDs via
    /// [`ResourceLookup::rejected_well_formed_ids`] while preserving the server message and failure classification.
    pub fn convert_error_for_lookup(
        &self,
        err: clickhouse_cloud_api::Error,
        lookup: ResourceLookup<'_>,
    ) -> CloudError {
        if lookup.rejected_well_formed_ids(&err) {
            self.not_found_error(err, &lookup)
        } else {
            self.convert_error_for_organization(err, lookup.org_id())
        }
    }

    /// Convert a resource error, rewriting HTTP 404 (never 400) as not-found.
    /// Use [`Self::convert_error_in_service`] for resources nested inside a service.
    pub fn convert_error_for_resource(
        &self,
        err: clickhouse_cloud_api::Error,
        lookup: ResourceLookup<'_>,
    ) -> CloudError {
        if is_not_found(&err) {
            self.not_found_error(err, &lookup)
        } else {
            self.convert_error_for_organization(err, lookup.org_id())
        }
    }

    /// Like [`Self::convert_error_for_resource`] for service-scoped resources: on 404, fetches
    /// the service to distinguish a missing service from a missing subresource.
    pub async fn convert_error_in_service(
        &self,
        err: clickhouse_cloud_api::Error,
        lookup: ResourceLookup<'_>,
    ) -> CloudError {
        let Scope::Service { org_id, service_id } = lookup.scope else {
            return self.convert_error_for_resource(err, lookup);
        };
        self.convert_error_under_service(err, org_id, service_id, Some(&lookup))
            .await
    }

    pub async fn request_in_service<T>(
        &self,
        lookup: ResourceLookup<'_>,
        request: impl std::future::Future<Output = std::result::Result<T, clickhouse_cloud_api::Error>>,
    ) -> Result<T> {
        match request.await {
            Ok(response) => Ok(response),
            Err(error) => Err(self.convert_error_in_service(error, lookup).await),
        }
    }

    /// Send a service-path request whose body may reference other resources; on 404, only
    /// reports the service missing after confirming via a service GET.
    pub async fn request_on_service<T>(
        &self,
        org_id: &str,
        service_id: &str,
        request: impl std::future::Future<Output = std::result::Result<T, clickhouse_cloud_api::Error>>,
    ) -> Result<T> {
        match request.await {
            Ok(response) => Ok(response),
            Err(error) => Err(self
                .convert_error_under_service(error, org_id, service_id, None)
                .await),
        }
    }

    async fn convert_error_under_service(
        &self,
        err: clickhouse_cloud_api::Error,
        org_id: &str,
        service_id: &str,
        leaf: Option<&ResourceLookup<'_>>,
    ) -> CloudError {
        if !is_not_found(&err) {
            return self.convert_error_for_organization(err, org_id);
        }
        match (self.get_service_if_exists(org_id, service_id).await, leaf) {
            (Ok(None), _) => self.not_found_error(
                err,
                &ResourceLookup::in_org(ResourceKind::Service, service_id, org_id),
            ),
            (Ok(Some(_)), Some(leaf)) => self.not_found_error(err, leaf),
            _ => self.convert_error_for_organization(err, org_id),
        }
    }

    fn not_found_error(
        &self,
        err: clickhouse_cloud_api::Error,
        lookup: &ResourceLookup<'_>,
    ) -> CloudError {
        // The lookup message supplies its own scope; leave the server detail
        // untouched rather than appending the organization a second time.
        let error = self.convert_error_with_organization(err, None);
        let message = format!(
            "No such {}: {}{}. The API rejected the identifier: {}",
            lookup.kind.noun(),
            lookup.id,
            lookup.scope_clause(),
            error.message,
        );
        let error = CloudError {
            message: message.clone(),
            ..error
        }
        .with_details(CloudErrorDetail {
            code: CloudErrorCode::ResourceNotFound,
            message,
            host: None,
            port: None,
            command: Some(lookup.kind.list_command(lookup.scope)),
            api_key_id: None,
        });
        self.explain_pinned_service_error(error, lookup)
    }

    /// A missing service whose ID came from a `cloud use` pin names the pin and how to clear it.
    fn explain_pinned_service_error(
        &self,
        error: CloudError,
        lookup: &ResourceLookup<'_>,
    ) -> CloudError {
        use crate::cloud::context::PinSlot;
        let slot = match lookup.kind {
            ResourceKind::Service => PinSlot::Clickhouse,
            ResourceKind::PostgresService => PinSlot::Postgres,
            _ => return error,
        };
        match self.used_pin(slot) {
            Some((pinned, pins)) if pinned.eq_ignore_ascii_case(lookup.id) => {
                crate::cloud::context::stale_pin_error(error, slot, pinned, pins)
            }
            _ => error,
        }
    }

    /// Single conversion boundary from `clickhouse_cloud_api::Error`, attaching its variant-derived `ApiFailure`.
    fn convert_error_with_organization(
        &self,
        err: clickhouse_cloud_api::Error,
        org_id: Option<&str>,
    ) -> CloudError {
        let failure = crate::failure::classify_api_error(&err);
        let retry_after = match &err {
            clickhouse_cloud_api::Error::RateLimited { retry_after, .. } => *retry_after,
            _ => None,
        };
        CloudError {
            retry_after,
            ..self
                .convert_error_message(err, org_id)
                .with_failure(failure)
        }
    }

    fn convert_error_message(
        &self,
        err: clickhouse_cloud_api::Error,
        org_id: Option<&str>,
    ) -> CloudError {
        match &err {
            clickhouse_cloud_api::Error::Api { status, message }
            | clickhouse_cloud_api::Error::UdfAttachmentUnavailable {
                status, message, ..
            } => {
                let mut msg = message.clone();
                let trimmed_message = message.trim();
                if *status == 404
                    && matches!(
                        trimmed_message.to_ascii_uppercase().as_str(),
                        "NOT_FOUND" | "NOT FOUND" | "NOT_FOUND: NOT FOUND"
                    )
                    && let Some(org_id) = org_id
                {
                    msg = format!("{trimmed_message}: request scoped to organization {org_id}");
                }
                // Only 401 indicates rejected credentials; 403 stays generic http_4xx (OAuth writes are blocked earlier in dispatch).
                if *status == 401 {
                    CloudError::auth(msg)
                } else {
                    CloudError::new(msg)
                }
            }
            // A 429 reads as the bare API message, as it did when it arrived as `Error::Api`.
            clickhouse_cloud_api::Error::RateLimited { message, .. } => {
                CloudError::new(message.clone())
            }
            other => CloudError::new(other.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT_LIB_BASE_URL: &str = "https://api.clickhouse.cloud";

    #[tokio::test]
    async fn access_client_applies_the_access_operation_bound_to_discovery() {
        use std::time::Duration;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v1/organizations"))
            .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(60)))
            .mount(&server)
            .await;
        let tokens = serde_json::from_value(serde_json::json!({
            "access_token": "test-token", "refresh_token": "unused",
            "expires_at": 4102444800_i64,
            "api_url": format!("{}/v1", server.uri()),
            "auth_config": {"auth_url": server.uri(), "client_id": "test-client"},
        }))
        .unwrap();
        let client =
            CloudClient::from_access_tokens(Some(tokens), None, Some(Duration::from_millis(300)))
                .unwrap();
        let error = client
            .api()
            .organization_get_list(None, None)
            .await
            .map(|_| ())
            .map_err(|error| client.convert_error(error))
            .unwrap_err();
        assert!(
            matches!(
                error.failure.as_ref().map(|f| &f.kind),
                Some(crate::failure::FailureKind::Timeout)
            ),
            "expected a timeout classification: {error}"
        );
    }

    #[test]
    fn access_client_uses_explicit_or_saved_api_base() {
        for (saved, explicit, expected) in [
            (
                "https://saved.example/v1/",
                None,
                "https://saved.example/v1",
            ),
            (
                "https://saved.example/v1",
                Some("http://localhost:2023/"),
                "http://localhost:2023/v1",
            ),
            (DEFAULT_BASE_URL, None, DEFAULT_BASE_URL),
        ] {
            let value = serde_json::json!({
                "access_token": "test-token", "refresh_token": "unused",
                "expires_at": 4102444800_i64,
                "api_url": saved,
                "auth_config": {"auth_url": "https://auth.example.com", "client_id": "test-client"},
            });
            let tokens = serde_json::from_value(value).unwrap();
            let client = CloudClient::from_access_tokens(Some(tokens), explicit, None).unwrap();
            assert_eq!(client.base_url(), expected);
            assert_eq!(client.auth_source(), AuthSource::OAuthTokens);
            assert!(client.is_bearer_auth());
            assert!(client.basic_auth_credentials().is_none());
        }
    }

    #[test]
    fn typed_udf_dependency_error_keeps_message_and_http_classification() {
        let error =
            test_client().convert_error(clickhouse_cloud_api::Error::UdfAttachmentUnavailable {
                status: 424,
                message: "service unavailable".into(),
                response: Box::default(),
            });
        assert_eq!(error.to_string(), "service unavailable");
        assert_eq!(
            error.failure.unwrap().kind,
            crate::failure::FailureKind::Http4xx
        );
    }

    fn test_client() -> CloudClient {
        let http = reqwest::Client::builder().build().unwrap();
        let lib_client = clickhouse_cloud_api::Client::with_http_client(
            http,
            DEFAULT_LIB_BASE_URL,
            "test_key",
            "test_secret",
        );
        CloudClient {
            lib_client,
            org_selector: None,
            resolved_organization_id: tokio::sync::OnceCell::new(),
            pin_dir: PinDir::Off,
            pins: std::sync::OnceLock::new(),
            pins_used: Default::default(),
            auth_mode: AuthMode::Basic {
                key: "test_key".into(),
                secret: "test_secret".into(),
            },
            auth_source: AuthSource::CliFlags,
            base_url: DEFAULT_BASE_URL.to_string(),
        }
    }

    #[tokio::test]
    async fn an_organization_name_is_looked_up_lazily_and_once() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let organization = "00000000-0000-0000-0000-000000000001";
        Mock::given(method("GET"))
            .and(path("/v1/organizations"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": [{"id": organization, "name": "acme"}]
            })))
            .expect(1)
            .mount(&server)
            .await;
        let client = CloudClient::for_tests(&server.uri(), None).with_org(Some("acme".into()));
        assert!(server.received_requests().await.unwrap().is_empty());
        for _ in 0..2 {
            assert_eq!(
                client.resolve_organization_id().await.unwrap(),
                organization
            );
        }
        let explicit = "00000000-0000-0000-0000-000000000002";
        let client = client.with_org(Some(explicit.into()));
        assert_eq!(client.resolve_organization_id().await.unwrap(), explicit);
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn organization_precedence_is_flag_then_pin_then_a_usage_error() {
        use crate::cloud::context::tests::pin;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let only = "00000000-0000-0000-0000-000000000001";
        let flag = "00000000-0000-0000-0000-000000000002";
        // The credentials see exactly one organization: it is still never chosen.
        Mock::given(method("GET"))
            .and(path("/v1/organizations"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": [{"id": only, "name": "only"}]
            })))
            .mount(&server)
            .await;
        let tmp = tempfile::tempdir().unwrap();
        let client = || CloudClient::for_tests(&server.uri(), None).with_pin_dir(tmp.path());
        let assert_unselected = |error: CloudError| {
            assert_eq!(error.kind, CloudErrorKind::Usage);
            for identifier in [
                "--org <ID_OR_NAME>",
                "clickhousectl cloud use --org <ID_OR_NAME>",
                "clickhousectl cloud org list",
            ] {
                assert!(error.message.contains(identifier), "{error}");
            }
        };

        let unpinned = client();
        assert_unselected(unpinned.resolve_organization_id().await.unwrap_err());
        assert!(unpinned.used_pins().is_empty());

        pin(tmp.path(), &server.uri(), "pinned-org");
        let flagged = client().with_org(Some(flag.into()));
        assert_eq!(flagged.resolve_organization_id().await.unwrap(), flag);
        assert!(flagged.used_pins().is_empty());
        let pinned = client();
        assert_eq!(
            pinned.resolve_organization_id().await.unwrap(),
            "pinned-org"
        );
        assert_eq!(pinned.used_pins(), [crate::cloud::context::PinSlot::Org]);
        assert!(server.received_requests().await.unwrap().is_empty());

        // A name is looked up even with a pin.
        let named = client().with_org(Some("only".into()));
        assert_eq!(named.resolve_organization_id().await.unwrap(), only);
        assert!(named.used_pins().is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 1);

        // A pin set against another API does not select an organization here.
        pin(
            tmp.path(),
            "https://api.control-plane.example.com",
            "pinned-org",
        );
        let other_api = client();
        assert_unselected(other_api.resolve_organization_id().await.unwrap_err());
        assert!(other_api.used_pins().is_empty());
        assert_eq!(server.received_requests().await.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_refusal_under_a_stale_pin_names_the_pin_and_how_to_clear_it() {
        use crate::cloud::context::tests::pin;
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let server = MockServer::start().await;
        let tmp = tempfile::tempdir().unwrap();
        let pinned = "00000000-0000-0000-0000-00000000000a";
        let other = "00000000-0000-0000-0000-00000000000b";
        let refused = |status| {
            CloudError::new("REFUSED")
                .with_failure(ApiFailure::with_status(FailureKind::Http4xx, status))
        };
        let listed = |ids: &[&str]| {
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": ids.iter().map(|id| serde_json::json!({"id": id})).collect::<Vec<_>>()
            }))
        };
        let forbidden = ResponseTemplate::new(403).set_body_json(serde_json::json!({
            "status": 403, "error": "FORBIDDEN"
        }));
        for (original, list, stale) in [
            (404, listed(&[other]), true),
            (403, listed(&[]), true),
            (403, listed(&[other, pinned]), false),
            (404, forbidden.clone(), false),
            (403, forbidden.clone(), false),
        ] {
            server.reset().await;
            Mock::given(method("GET"))
                .and(path("/v1/organizations"))
                .respond_with(list)
                .expect(1)
                .mount(&server)
                .await;
            pin(tmp.path(), &server.uri(), pinned);
            let client = CloudClient::for_tests(&server.uri(), None).with_pin_dir(tmp.path());
            client.resolve_organization_id().await.unwrap();

            let error = client.explain_pinned_org_error(refused(original)).await;
            assert_eq!(error.kind, CloudErrorKind::Generic);
            assert_eq!(error.failure, refused(original).failure);
            assert_eq!(
                error.message.contains("cloud use --clear"),
                stale,
                "{error}"
            );
            assert_eq!(error.message.contains(pinned), stale, "{error}");
            if !stale {
                assert_eq!(error.message, "REFUSED");
            }
            server.verify().await;
        }

        let client = CloudClient::for_tests(&server.uri(), None)
            .with_pin_dir(tmp.path())
            .with_org(Some(other.into()));
        client.resolve_organization_id().await.unwrap();
        let error = client.explain_pinned_org_error(refused(404)).await;
        assert_eq!(error.message, "REFUSED");
    }

    #[test]
    fn is_bearer_auth_returns_true_for_bearer() {
        let http = reqwest::Client::builder().build().unwrap();
        let lib_client = clickhouse_cloud_api::Client::with_http_client_bearer(
            http,
            DEFAULT_LIB_BASE_URL,
            "test_token",
        );
        let client = CloudClient {
            lib_client,
            org_selector: None,
            resolved_organization_id: tokio::sync::OnceCell::new(),
            pin_dir: PinDir::Off,
            pins: std::sync::OnceLock::new(),
            pins_used: Default::default(),
            auth_mode: AuthMode::Bearer {
                token: "test_token".into(),
            },
            auth_source: AuthSource::OAuthTokens,
            base_url: DEFAULT_BASE_URL.to_string(),
        };
        assert!(client.is_bearer_auth());
    }

    #[test]
    fn is_bearer_auth_returns_false_for_basic() {
        let client = test_client();
        assert!(!client.is_bearer_auth());
    }

    #[test]
    fn basic_auth_credentials_returns_the_active_pair() {
        let client = test_client();
        assert_eq!(
            client.basic_auth_credentials(),
            Some(("test_key", "test_secret"))
        );
    }

    #[test]
    fn lib_base_url_strips_v1_suffix() {
        assert_eq!(
            lib_base_url("https://api.clickhouse.cloud/v1"),
            "https://api.clickhouse.cloud"
        );
    }

    #[test]
    fn lib_base_url_preserves_url_without_v1() {
        assert_eq!(
            lib_base_url("https://api.clickhouse.cloud"),
            "https://api.clickhouse.cloud"
        );
    }

    #[test]
    fn lib_base_url_strips_v1_from_staging() {
        assert_eq!(
            lib_base_url("https://api.control-plane.clickhouse-staging.com/v1"),
            "https://api.control-plane.clickhouse-staging.com"
        );
    }

    #[test]
    fn unwrap_response_extracts_result() {
        let response = clickhouse_cloud_api::models::ApiResponse {
            status: Some(200),
            request_id: None,
            result: Some(vec!["hello".to_string()]),
            error: None,
            ..Default::default()
        };
        let result = CloudClient::unwrap_response(response).unwrap();
        assert_eq!(result, vec!["hello".to_string()]);
    }

    fn cursor_page(
        result: Vec<u8>,
        next: Option<&str>,
    ) -> Result<clickhouse_cloud_api::models::ApiResponse<Vec<u8>>> {
        Ok(clickhouse_cloud_api::models::ApiResponse {
            result: Some(result),
            next_cursor: next.map(str::to_owned),
            ..Default::default()
        })
    }

    #[tokio::test]
    async fn collect_cursor_pages_follows_opaque_cursors_until_absent() {
        let mut requested = Vec::new();
        let items = CloudClient::collect_cursor_pages("thing", |cursor| {
            requested.push(cursor.clone());
            let page = match cursor.as_deref() {
                None => cursor_page(vec![1], Some("")),
                Some("") => cursor_page(vec![], Some("last")),
                Some("last") => cursor_page(vec![2, 3], None),
                Some(other) => panic!("unexpected cursor {other}"),
            };
            async move { page }
        })
        .await
        .unwrap();
        assert_eq!(items, vec![1, 2, 3]);
        assert_eq!(
            requested,
            vec![None, Some(String::new()), Some("last".to_owned())]
        );
    }

    #[tokio::test]
    async fn collect_cursor_pages_rejects_repeats_and_propagates_errors() {
        let mut calls = 0;
        let error = CloudClient::collect_cursor_pages("thing", |_| {
            calls += 1;
            // Guard against infinite paging on regression.
            assert!(calls <= 2, "paged past a repeated cursor");
            async { cursor_page(vec![], Some("same")) }
        })
        .await
        .unwrap_err();
        assert!(error.message.contains("thing"), "{error}");
        assert_eq!(calls, 2);

        let error = CloudClient::collect_cursor_pages::<u8, _, _>("thing", |cursor| async move {
            match cursor {
                None => cursor_page(vec![1], Some("next")),
                Some(_) => Err(CloudError::new("page two failed")),
            }
        })
        .await
        .unwrap_err();
        assert_eq!(error.message, "page two failed");

        let error = CloudClient::collect_cursor_pages::<u8, _, _>("thing", |_| async {
            Ok(clickhouse_cloud_api::models::ApiResponse::default())
        })
        .await
        .unwrap_err();
        let unwrap_error = CloudClient::unwrap_response(
            clickhouse_cloud_api::models::ApiResponse::<Vec<u8>>::default(),
        )
        .unwrap_err();
        assert_eq!(error.message, unwrap_error.message);
        assert_eq!(error.kind, CloudErrorKind::Generic);
    }

    fn lookup_page(
        ids: &[Option<u8>],
        total_count: Option<i64>,
        next: Option<&str>,
    ) -> Result<LookupPage<Option<u8>>> {
        Ok(LookupPage {
            items: ids.to_vec(),
            total_count,
            next_cursor: next.map(str::to_owned),
        })
    }

    #[tokio::test]
    async fn collect_lookup_pages_follows_an_empty_cursor_as_a_token() {
        let mut requested = Vec::new();
        let items = CloudClient::collect_lookup_pages(
            "thing",
            |cursor| {
                requested.push(cursor.clone());
                let page = match cursor.as_deref() {
                    None => lookup_page(&[Some(1)], Some(3), Some("")),
                    Some("") => lookup_page(&[], Some(3), Some("-last")),
                    Some("-last") => lookup_page(&[Some(2), Some(3)], Some(3), None),
                    Some(other) => panic!("unexpected cursor {other}"),
                };
                async move { page }
            },
            |id| *id,
        )
        .await
        .unwrap();
        assert_eq!(items, vec![Some(1), Some(2), Some(3)]);
        assert_eq!(
            requested,
            vec![None, Some(String::new()), Some("-last".to_owned())]
        );
    }

    #[tokio::test]
    async fn collect_lookup_pages_rejects_incomplete_or_inconsistent_lists() {
        type Pages = Vec<Result<LookupPage<Option<u8>>>>;
        let cases: Vec<(&str, Pages)> = vec![
            (
                "repeated cursor",
                vec![
                    lookup_page(&[Some(1)], None, Some("same")),
                    lookup_page(&[Some(2)], None, Some("same")),
                ],
            ),
            (
                "repeated empty cursor",
                vec![
                    lookup_page(&[Some(1)], None, Some("")),
                    lookup_page(&[Some(2)], None, Some("")),
                ],
            ),
            ("missing ID", vec![lookup_page(&[None], None, None)]),
            (
                "repeated ID",
                vec![
                    lookup_page(&[Some(1)], None, Some("next")),
                    lookup_page(&[Some(1)], None, None),
                ],
            ),
            ("negative total", vec![lookup_page(&[], Some(-1), None)]),
            (
                "changed total",
                vec![
                    lookup_page(&[Some(1)], Some(2), Some("next")),
                    lookup_page(&[Some(2)], Some(3), None),
                ],
            ),
            ("short list", vec![lookup_page(&[Some(1)], Some(2), None)]),
            (
                "later page error",
                vec![
                    lookup_page(&[Some(1)], None, Some("next")),
                    Err(CloudError::new("page two failed")),
                ],
            ),
        ];
        for (case, pages) in cases {
            let page_count = pages.len();
            let mut pages = pages.into_iter();
            let mut calls = 0;
            let error = CloudClient::collect_lookup_pages(
                "thing",
                |_| {
                    calls += 1;
                    let page = pages
                        .next()
                        .unwrap_or_else(|| panic!("{case}: paged past the end"));
                    async move { page }
                },
                |id| *id,
            )
            .await
            .unwrap_err();
            assert_eq!(calls, page_count, "{case}");
            assert_eq!(error.kind, CloudErrorKind::Generic, "{case}");
        }
    }

    #[test]
    fn unwrap_response_errors_on_empty_result() {
        let response: clickhouse_cloud_api::models::ApiResponse<String> =
            clickhouse_cloud_api::models::ApiResponse {
                status: Some(200),
                request_id: None,
                result: None,
                error: None,
                ..Default::default()
            };
        let err = CloudClient::unwrap_response(response).unwrap_err();
        assert_eq!(err.kind, CloudErrorKind::Generic);
        assert_eq!(err.failure, None);
    }

    #[test]
    fn convert_error_reports_403_as_a_generic_refusal() {
        let http = reqwest::Client::builder().build().unwrap();
        let bearer = CloudClient {
            lib_client: clickhouse_cloud_api::Client::with_http_client_bearer(
                http,
                DEFAULT_LIB_BASE_URL,
                "test_token",
            ),
            org_selector: None,
            resolved_organization_id: tokio::sync::OnceCell::new(),
            pin_dir: PinDir::Off,
            pins: std::sync::OnceLock::new(),
            pins_used: Default::default(),
            auth_mode: AuthMode::Bearer {
                token: "test_token".into(),
            },
            auth_source: AuthSource::OAuthTokens,
            base_url: DEFAULT_BASE_URL.to_string(),
        };
        for client in [test_client(), bearer] {
            let err = client.convert_error(clickhouse_cloud_api::Error::Api {
                status: 403,
                message: "FORBIDDEN: quota".into(),
            });
            assert_eq!(err.kind, CloudErrorKind::Generic);
            assert_eq!(err.message, "FORBIDDEN: quota");
            assert_eq!(
                err.failure,
                Some(ApiFailure::with_status(FailureKind::Http4xx, 403))
            );
        }
    }

    #[test]
    fn auth_source_describe_names_the_source() {
        let cli = AuthSource::CliFlags.describe();
        assert!(
            cli.contains("--api-key") && cli.contains("--api-secret"),
            "{cli}"
        );
        let env = AuthSource::EnvVars.describe();
        assert!(
            env.contains("CLICKHOUSE_CLOUD_API_KEY") && env.contains("CLICKHOUSE_CLOUD_API_SECRET"),
            "{env}"
        );
        let file = AuthSource::CredentialsFile.describe();
        let path = crate::cloud::credentials::credentials_path().unwrap();
        assert!(file.contains(&path.display().to_string()), "{file}");
        let tokens = AuthSource::OAuthTokens.describe();
        assert!(tokens.contains("tokens.json"), "{tokens}");
    }

    #[test]
    fn auth_source_accessor_returns_cli_flags_default_in_test_client() {
        let client = test_client();
        assert_eq!(client.auth_source(), AuthSource::CliFlags);
        assert_eq!(client.base_url(), DEFAULT_BASE_URL);
    }

    #[test]
    fn convert_error_flags_401_as_auth() {
        let err = test_client().convert_error(clickhouse_cloud_api::Error::Api {
            status: 401,
            message: "Unauthorized".into(),
        });
        assert_eq!(err.kind, CloudErrorKind::Auth);
    }

    #[test]
    fn convert_error_treats_other_status_as_generic() {
        let err = test_client().convert_error(clickhouse_cloud_api::Error::Api {
            status: 500,
            message: "Internal Server Error".into(),
        });
        assert_eq!(err.kind, CloudErrorKind::Generic);
    }

    #[test]
    fn convert_error_treats_a_rate_limit_as_the_429_it_was() {
        let client = test_client();
        let as_api = client.convert_error(clickhouse_cloud_api::Error::Api {
            status: 429,
            message: "TOO_MANY_REQUESTS".into(),
        });
        for retry_after in [None, Some(std::time::Duration::from_secs(30))] {
            let err = client.convert_error(clickhouse_cloud_api::Error::RateLimited {
                message: "TOO_MANY_REQUESTS".into(),
                retry_after,
            });
            assert_eq!(err.message, as_api.message);
            assert_eq!(err.kind, as_api.kind);
            assert_eq!(err.failure, as_api.failure);
            assert_eq!(err.details, as_api.details);
            assert_eq!(err.kind, CloudErrorKind::Generic);
            assert_eq!(
                err.retry_after, retry_after,
                "the delay is kept for the wait loop"
            );
        }
        assert_eq!(as_api.retry_after, None);
    }

    #[test]
    fn a_rewritten_lookup_error_keeps_the_rate_limit_delay() {
        let delay = Some(std::time::Duration::from_secs(7));
        let err = test_client().convert_error_for_resource(
            clickhouse_cloud_api::Error::RateLimited {
                message: "TOO_MANY_REQUESTS".into(),
                retry_after: delay,
            },
            ResourceLookup::in_org(ResourceKind::Service, "svc-1", "org-1"),
        );
        assert_eq!(err.retry_after, delay);
        assert_eq!(err.failure.unwrap().kind, FailureKind::RateLimited);
    }

    #[test]
    fn convert_error_attaches_the_failure_classification() {
        let err = test_client().convert_error(clickhouse_cloud_api::Error::Api {
            status: 429,
            message: "TOO_MANY_REQUESTS".into(),
        });
        assert_eq!(
            err.failure,
            Some(ApiFailure::with_status(FailureKind::RateLimited, 429))
        );

        assert_eq!(CloudError::new("boom").failure, None);
        assert_eq!(
            CloudError::from(std::io::Error::other("disk gone")).failure,
            Some(ApiFailure::new(FailureKind::Io))
        );
    }

    #[test]
    fn flag_file_read_errors_name_the_flag_and_path_and_stay_io() {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("missing.pem");
        for error in [
            read_flag_file("--ca-certificate", &missing).unwrap_err(),
            read_flag_file_bytes("--ca-certificate", &missing).unwrap_err(),
        ] {
            assert_eq!(error.kind, CloudErrorKind::Generic);
            assert_eq!(error.failure, Some(ApiFailure::new(FailureKind::Io)));
            assert!(error.message.contains("--ca-certificate"), "{error}");
            assert!(error.message.contains(missing.to_str().unwrap()), "{error}");
        }
    }

    #[test]
    fn convert_error_adds_organization_scope_to_bare_not_found() {
        let err = test_client().convert_error_for_organization(
            clickhouse_cloud_api::Error::Api {
                status: 404,
                message: " NOT_FOUND\n".into(),
            },
            "00000000-0000-4000-8000-000000000001",
        );
        assert!(err.message.starts_with("NOT_FOUND"), "{}", err.message);
        assert!(
            err.message.contains("00000000-0000-4000-8000-000000000001"),
            "{}",
            err.message
        );
        assert!(!err.message.contains('\n'), "{}", err.message);
        assert_eq!(err.kind, CloudErrorKind::Generic);
    }

    #[test]
    fn convert_error_preserves_detailed_not_found() {
        let err = test_client().convert_error_for_organization(
            clickhouse_cloud_api::Error::Api {
                status: 404,
                message: "Service svc-1 not found".into(),
            },
            "org-1",
        );
        assert_eq!(err.message, "Service svc-1 not found");
    }

    const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";
    const ORG_UUID: &str = "00000000-0000-4000-8000-000000000001";

    fn invalid_id_400(thing: &str, id: &str) -> clickhouse_cloud_api::Error {
        clickhouse_cloud_api::Error::Api {
            status: 400,
            message: format!("BAD_REQUEST: Invalid {thing} id string:\"{id}\""),
        }
    }

    fn assert_missing_resource(err: &CloudError, scope: &[&str], server: &str, command: &str) {
        let details = err.details.as_deref().expect("a structured detail");
        assert_eq!(details.code, CloudErrorCode::ResourceNotFound);
        assert_eq!(details.command.as_deref(), Some(command));
        assert_eq!(err.message.matches(NIL_UUID).count(), 2, "{}", err.message);
        for id in scope {
            assert_eq!(err.message.matches(id).count(), 1, "{}", err.message);
        }
        let id_at = err.message.find(NIL_UUID).unwrap();
        let server_at = err.message.find(server).expect("server text kept");
        assert!(id_at < server_at, "{}", err.message);
        assert!(
            err.message.ends_with(&format!("{server}{NIL_UUID}\"")),
            "{}",
            err.message
        );
    }

    #[test]
    fn lookup_400_over_well_formed_ids_reads_as_a_missing_service() {
        let err = test_client().convert_error_for_lookup(
            invalid_id_400("service", NIL_UUID),
            ResourceLookup::in_org(ResourceKind::Service, NIL_UUID, ORG_UUID),
        );
        assert_missing_resource(
            &err,
            &[ORG_UUID],
            "BAD_REQUEST: Invalid service id string:\"",
            &format!("clickhousectl cloud clickhouse list --org {ORG_UUID}"),
        );
        assert_eq!(err.kind, CloudErrorKind::Generic);
    }

    #[test]
    fn lookup_400_over_well_formed_ids_reads_as_a_missing_postgres_service() {
        let err = test_client().convert_error_for_lookup(
            invalid_id_400("Postgres service", NIL_UUID),
            ResourceLookup::in_org(ResourceKind::PostgresService, NIL_UUID, ORG_UUID),
        );
        assert_missing_resource(
            &err,
            &[ORG_UUID],
            "BAD_REQUEST: Invalid Postgres service id string:\"",
            &format!("clickhousectl cloud postgres list --org {ORG_UUID}"),
        );
    }

    #[test]
    fn lookup_400_over_a_well_formed_id_reads_as_a_missing_organization() {
        let err = test_client().convert_error_for_lookup(
            invalid_id_400("organization", NIL_UUID),
            ResourceLookup::organization(NIL_UUID),
        );
        assert_missing_resource(
            &err,
            &[],
            "BAD_REQUEST: Invalid organization id string:\"",
            "clickhousectl cloud org list",
        );
    }

    #[test]
    fn an_organization_lookup_never_names_a_scope() {
        let client = test_client();
        for lookup in [
            ResourceLookup::organization(NIL_UUID),
            ResourceLookup::in_org(ResourceKind::Organization, NIL_UUID, ORG_UUID),
        ] {
            let err =
                client.convert_error_for_lookup(invalid_id_400("organization", NIL_UUID), lookup);
            assert_missing_resource(
                &err,
                &[],
                "BAD_REQUEST: Invalid organization id string:\"",
                "clickhousectl cloud org list",
            );
            assert!(!err.message.contains(ORG_UUID), "{}", err.message);
        }
    }

    #[test]
    fn lookup_refinement_keeps_the_failure_classification() {
        let err = test_client().convert_error_for_lookup(
            invalid_id_400("service", NIL_UUID),
            ResourceLookup::in_org(ResourceKind::Service, NIL_UUID, ORG_UUID),
        );
        assert_eq!(
            err.failure,
            Some(ApiFailure::with_status(FailureKind::Http4xx, 400))
        );
    }

    #[test]
    fn lookup_refinement_carries_a_structured_detail() {
        let client = test_client();
        let err = client.convert_error_for_lookup(
            invalid_id_400("Postgres service", NIL_UUID),
            ResourceLookup::in_org(ResourceKind::PostgresService, NIL_UUID, ORG_UUID),
        );
        let details = err.details.as_deref().expect("a structured detail");
        assert_eq!(details.code, CloudErrorCode::ResourceNotFound);
        assert_eq!(details.message, err.message);
        assert_eq!(
            details.command.as_deref(),
            Some(format!("clickhousectl cloud postgres list --org {ORG_UUID}").as_str())
        );
        assert_eq!(details.api_key_id, None);

        let err = client.convert_error_for_lookup(
            invalid_id_400("organization", NIL_UUID),
            ResourceLookup::organization(NIL_UUID),
        );
        assert_eq!(
            err.details.as_deref().unwrap().command.as_deref(),
            Some("clickhousectl cloud org list")
        );
    }

    #[test]
    fn lookup_400_over_a_malformed_id_is_left_alone() {
        let err = test_client().convert_error_for_lookup(
            invalid_id_400("service", "not-a-uuid"),
            ResourceLookup::in_org(ResourceKind::Service, "not-a-uuid", ORG_UUID),
        );
        assert_eq!(
            err.message,
            "BAD_REQUEST: Invalid service id string:\"not-a-uuid\""
        );
        assert!(err.details.is_none());
    }

    #[test]
    fn lookup_400_with_a_malformed_organization_is_left_alone() {
        let err = test_client().convert_error_for_lookup(
            invalid_id_400("organization", "org-1"),
            ResourceLookup::in_org(ResourceKind::Service, NIL_UUID, "org-1"),
        );
        assert_eq!(
            err.message,
            "BAD_REQUEST: Invalid organization id string:\"org-1\""
        );
        assert!(err.details.is_none());
    }

    #[test]
    fn lookup_404_refines_only_well_formed_ids_and_preserves_typed_failure() {
        for message in ["NOT_FOUND: Not Found", "deleted", "arbitrary server detail"] {
            for kind in [
                ResourceKind::Service,
                ResourceKind::PostgresService,
                ResourceKind::Organization,
            ] {
                let lookup = if kind == ResourceKind::Organization {
                    ResourceLookup::organization(NIL_UUID)
                } else {
                    ResourceLookup::in_org(kind, NIL_UUID, ORG_UUID)
                };
                let err = test_client().convert_error_for_lookup(
                    clickhouse_cloud_api::Error::Api {
                        status: 404,
                        message: message.into(),
                    },
                    lookup,
                );
                let detail = err.details.expect("structured missing resource");
                assert_eq!(detail.code, CloudErrorCode::ResourceNotFound);
                assert!(detail.message.contains(message));
                assert_eq!(
                    err.failure,
                    Some(ApiFailure::with_status(FailureKind::Http4xx, 404))
                );
            }
        }
        for (id, org_id) in [("service-name", ORG_UUID), (NIL_UUID, "org-name")] {
            let err = test_client().convert_error_for_lookup(
                clickhouse_cloud_api::Error::Api {
                    status: 404,
                    message: "original detail".into(),
                },
                ResourceLookup::in_org(ResourceKind::Service, id, org_id),
            );
            assert!(err.details.is_none());
            assert_eq!(err.message, "original detail");
        }
    }

    #[test]
    fn lookup_refusals_are_not_missing_resources_even_with_not_found_text() {
        for (status, kind) in [(401, CloudErrorKind::Auth), (403, CloudErrorKind::Generic)] {
            let err = test_client().convert_error_for_lookup(
                clickhouse_cloud_api::Error::Api {
                    status,
                    message: "NOT_FOUND: Not Found".into(),
                },
                ResourceLookup::in_org(ResourceKind::Service, NIL_UUID, ORG_UUID),
            );
            assert_eq!(err.kind, kind);
            assert!(err.details.is_none());
            assert_eq!(
                err.failure,
                Some(ApiFailure::with_status(FailureKind::Http4xx, status))
            );
        }
    }

    #[test]
    fn lookup_leaves_every_other_status_unchanged() {
        let client = test_client();
        let lookup = || ResourceLookup::in_org(ResourceKind::Service, NIL_UUID, ORG_UUID);

        let err = client.convert_error_for_lookup(
            clickhouse_cloud_api::Error::Api {
                status: 500,
                message: "Internal Server Error".into(),
            },
            lookup(),
        );
        assert_eq!(err.message, "Internal Server Error");
        assert!(err.details.is_none());

        let err = client.convert_error_for_lookup(
            clickhouse_cloud_api::Error::AuthMismatch("nope".into()),
            lookup(),
        );
        assert!(err.details.is_none());
        assert_eq!(
            err.message,
            clickhouse_cloud_api::Error::AuthMismatch("nope".into()).to_string()
        );
    }

    fn not_found_404() -> clickhouse_cloud_api::Error {
        clickhouse_cloud_api::Error::Api {
            status: 404,
            message: format!("NOT_FOUND: {NIL_UUID}"),
        }
    }

    #[test]
    fn a_missing_service_from_a_pin_names_the_pin_and_how_to_clear_it() {
        use crate::cloud::context::PinSlot;
        use crate::cloud::context::tests::{pin, pin_service};
        const OTHER: &str = "00000000-0000-4000-8000-0000000000c2";
        let tmp = tempfile::tempdir().unwrap();
        let api = "http://127.0.0.1:1";
        pin(tmp.path(), api, ORG_UUID);
        pin_service(tmp.path(), api, PinSlot::Clickhouse, NIL_UUID);
        pin_service(tmp.path(), api, PinSlot::Postgres, NIL_UUID);
        let missing = |client: &CloudClient, kind, id| {
            client.convert_error_for_lookup(
                not_found_404(),
                ResourceLookup::in_org(kind, id, ORG_UUID),
            )
        };
        let client = CloudClient::for_tests(api, None).with_pin_dir(tmp.path());
        // A pin this run has not read explains nothing.
        let error = missing(&client, ResourceKind::Service, NIL_UUID);
        assert!(!error.message.contains("cloud use"), "{error}");

        assert_eq!(
            client.pinned(PinSlot::Clickhouse).unwrap().as_deref(),
            Some(NIL_UUID)
        );
        let error = missing(&client, ResourceKind::Service, NIL_UUID);
        for identifier in ["cloud use --clear clickhouse", "context.json", NIL_UUID] {
            assert!(error.message.contains(identifier), "{error}");
        }
        assert_eq!(
            error.failure,
            Some(ApiFailure::with_status(FailureKind::Http4xx, 404))
        );
        let detail = error.details.unwrap();
        assert_eq!(detail.code, CloudErrorCode::ResourceNotFound);
        assert!(detail.message.contains("cloud use --clear clickhouse"));
        for (kind, id) in [
            (ResourceKind::Service, OTHER),
            (ResourceKind::PostgresService, NIL_UUID),
            (ResourceKind::Backup, NIL_UUID),
        ] {
            let error = missing(&client, kind, id);
            assert!(!error.message.contains("cloud use"), "{kind:?}: {error}");
        }
        client.pinned(PinSlot::Postgres).unwrap();
        let error = missing(&client, ResourceKind::PostgresService, NIL_UUID);
        assert!(
            error.message.contains("cloud use --clear postgres"),
            "{error}"
        );
    }

    #[test]
    fn resource_404_is_missing_but_400_is_not() {
        let lookup = || ResourceLookup::in_org(ResourceKind::Member, NIL_UUID, ORG_UUID);
        let client = test_client();
        let missing = client.convert_error_for_resource(not_found_404(), lookup());
        let detail = missing
            .details
            .as_deref()
            .expect("structured missing resource");
        assert_eq!(detail.code, CloudErrorCode::ResourceNotFound);
        assert_eq!(
            detail.command.as_deref(),
            Some(format!("clickhousectl cloud member list --org {ORG_UUID}").as_str())
        );
        assert_eq!(
            missing.failure,
            Some(ApiFailure::with_status(FailureKind::Http4xx, 404))
        );
        let rejected =
            client.convert_error_for_resource(invalid_id_400("member", NIL_UUID), lookup());
        assert!(rejected.details.is_none());
        assert_eq!(
            rejected.failure,
            Some(ApiFailure::with_status(FailureKind::Http4xx, 400))
        );
    }

    const ALL_KINDS: [ResourceKind; 27] = [
        ResourceKind::Service,
        ResourceKind::PostgresService,
        ResourceKind::Organization,
        ResourceKind::Backup,
        ResourceKind::Snapshot,
        ResourceKind::ClickPipe,
        ResourceKind::ReversePrivateEndpoint,
        ResourceKind::SavedQuery,
        ResourceKind::QueryApiEndpoint,
        ResourceKind::ClickHouseSetting,
        ResourceKind::JwtProvider,
        ResourceKind::Udf,
        ResourceKind::Member,
        ResourceKind::Invitation,
        ResourceKind::ApiKey,
        ResourceKind::OrganizationRole,
        ResourceKind::OrganizationPreview,
        ResourceKind::Warehouse,
        ResourceKind::Byoc,
        ResourceKind::Activity,
        ResourceKind::ClickStackSource,
        ResourceKind::ClickStackRole,
        ResourceKind::ClickStackDashboard,
        ResourceKind::ClickStackAlert,
        ResourceKind::ClickStackWebhook,
        ResourceKind::ClickStackSavedSearch,
        ResourceKind::ClickStackApp,
    ];

    fn call_site_scope(kind: ResourceKind) -> Scope<'static> {
        use ResourceKind::*;
        let service = Scope::Service {
            org_id: ORG_UUID,
            service_id: NIL_UUID,
        };
        match kind {
            Organization => Scope::Account,
            Backup
            | Snapshot
            | ClickPipe
            | ReversePrivateEndpoint
            | SavedQuery
            | QueryApiEndpoint
            | ClickHouseSetting
            | JwtProvider
            | ClickStackSource
            | ClickStackRole
            | ClickStackDashboard
            | ClickStackAlert
            | ClickStackWebhook
            | ClickStackSavedSearch
            | ClickStackApp => service,
            Service | PostgresService | Udf | Member | Invitation | ApiKey | OrganizationRole
            | OrganizationPreview | Warehouse | Byoc | Activity => Scope::Organization(ORG_UUID),
        }
    }

    #[test]
    fn every_list_command_parses_through_clap() {
        use crate::cli::Cli;
        use clap::Parser;
        for (i, kind) in ALL_KINDS.into_iter().enumerate() {
            assert_eq!(kind as usize, i, "{kind:?} is out of declaration order");
            let command = kind.list_command(call_site_scope(kind));
            if let Err(error) = Cli::try_parse_from(command.split_whitespace()) {
                panic!("{kind:?}: `{command}` does not parse: {error}");
            }
        }
    }

    #[test]
    fn organizations_are_listed_without_a_scope_flag() {
        let service = Scope::Service {
            org_id: ORG_UUID,
            service_id: NIL_UUID,
        };
        for scope in [Scope::Account, Scope::Organization(ORG_UUID), service] {
            assert_eq!(
                ResourceKind::Organization.list_command(scope),
                ResourceKind::Organization.list_command(Scope::Account)
            );
        }
    }

    #[tokio::test]
    async fn a_404_under_a_service_names_only_what_a_read_confirms_missing() {
        use wiremock::matchers::{method, path};
        use wiremock::{Mock, MockServer, ResponseTemplate};
        let service_path = format!("/v1/organizations/{ORG_UUID}/services/{NIL_UUID}");
        let leaf =
            || ResourceLookup::in_service(ResourceKind::ClickPipe, NIL_UUID, ORG_UUID, NIL_UUID);
        for (service_status, leaf_command, service_level_command) in [
            (
                404,
                Some(format!(
                    "clickhousectl cloud clickhouse list --org {ORG_UUID}"
                )),
                Some(format!(
                    "clickhousectl cloud clickhouse list --org {ORG_UUID}"
                )),
            ),
            (
                200,
                Some(format!(
                    "clickhousectl cloud clickpipe list --clickhouse {NIL_UUID} --org {ORG_UUID}"
                )),
                None,
            ),
            (500, None, None),
        ] {
            let server = MockServer::start().await;
            Mock::given(method("GET"))
                .and(path(service_path.clone()))
                .respond_with(
                    ResponseTemplate::new(service_status)
                        .set_body_json(serde_json::json!({"result": {"id": NIL_UUID}})),
                )
                .mount(&server)
                .await;
            let client = CloudClient::for_tests(&server.uri(), None);
            let command = |error: CloudError| {
                assert_eq!(
                    error.failure,
                    Some(ApiFailure::with_status(FailureKind::Http4xx, 404))
                );
                error.details.and_then(|detail| detail.command)
            };
            let in_service = client
                .convert_error_in_service(not_found_404(), leaf())
                .await;
            assert_eq!(command(in_service), leaf_command, "{service_status}");
            let on_service = client
                .request_on_service(ORG_UUID, NIL_UUID, async { Err::<(), _>(not_found_404()) })
                .await
                .unwrap_err();
            assert_eq!(
                command(on_service),
                service_level_command,
                "{service_status}"
            );
        }
    }

    #[test]
    fn convert_error_treats_non_api_error_as_generic() {
        let err =
            test_client().convert_error(clickhouse_cloud_api::Error::AuthMismatch("nope".into()));
        assert_eq!(err.kind, CloudErrorKind::Generic);
    }

    fn dotenv_with(pairs: &[(&str, &str)]) -> DotenvVars {
        let mut map = std::collections::HashMap::new();
        for (k, v) in pairs {
            map.insert(k.to_string(), v.to_string());
        }
        DotenvVars::from_map_for_tests(map, Some(std::path::PathBuf::from("/synthetic/.env")))
    }

    fn env_map(pairs: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn lookup_from(
        map: &std::collections::HashMap<String, String>,
    ) -> impl Fn(&str) -> Option<String> + '_ {
        move |k: &str| map.get(k).cloned()
    }

    fn no_credentials() -> Result<Option<crate::cloud::credentials::Credentials>> {
        Ok(None)
    }

    fn no_tokens() -> std::result::Result<
        Option<crate::cloud::auth::TokenStore>,
        crate::cloud::auth::UnusableTokens,
    > {
        Ok(None)
    }

    fn some_credentials() -> Result<Option<crate::cloud::credentials::Credentials>> {
        Ok(Some(crate::cloud::credentials::Credentials {
            api_key: Some("file_k".to_string()),
            api_secret: Some("file_s".to_string()),
            ..Default::default()
        }))
    }

    #[test]
    fn unusable_credentials_file_does_not_fall_through() {
        let env = env_map(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "env_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "env_s"),
        ]);
        let corrupt = || Err(CloudError::new("failed to parse credentials.json"));
        let error = resolve_auth_with_sources(
            None,
            None,
            None,
            &dotenv_with(&[]),
            &lookup_from(&env),
            &corrupt,
            &no_tokens,
        )
        .err()
        .expect("a corrupt credentials file must not resolve to env credentials");
        assert_eq!(error.kind, CloudErrorKind::Generic);
        assert_eq!(error.message, "failed to parse credentials.json");
        let flags = resolve_auth_with_sources(
            Some("k"),
            Some("s"),
            None,
            &dotenv_with(&[]),
            &lookup_from(&env),
            &corrupt,
            &no_tokens,
        )
        .unwrap();
        assert_eq!(flags.source, AuthSource::CliFlags);
    }

    #[test]
    fn expired_oauth_login_reports_expiry_not_missing_credentials() {
        let expired = || {
            serde_json::from_value(serde_json::json!({
                "access_token": "expired", "refresh_token": "", "expires_at": 1,
                "api_url": DEFAULT_BASE_URL,
                "auth_config": {"auth_url": "https://auth.example", "client_id": "client"}
            }))
            .map(Some)
            .map_err(|_| crate::cloud::auth::UnusableTokens)
        };
        let dotenv = dotenv_with(&[]);
        let resolve = |tokens: TokensLookup<'_>| {
            resolve_auth_with_sources(
                None,
                None,
                None,
                &dotenv,
                &|_| None,
                &no_credentials,
                tokens,
            )
            .err()
            .expect("no usable credentials")
        };
        let error = resolve(&expired);
        assert_eq!(error.kind, CloudErrorKind::Auth);
        assert_eq!(error.message, crate::cloud::auth::OAUTH_LOGIN_EXPIRED);
        let error = resolve(&no_tokens);
        assert_eq!(error.kind, CloudErrorKind::Auth);
        assert_ne!(error.message, crate::cloud::auth::OAUTH_LOGIN_EXPIRED);
    }

    #[test]
    fn empty_saved_credentials_do_not_shadow_usable_sources() {
        for (key, secret) in [("", ""), ("", "file_s"), ("file_k", "")] {
            let saved = || {
                Ok(Some(crate::cloud::credentials::Credentials {
                    api_key: Some(key.to_owned()),
                    api_secret: Some(secret.to_owned()),
                    ..Default::default()
                }))
            };
            let dotenv = dotenv_with(&[]);
            let env = env_map(&[
                ("CLICKHOUSE_CLOUD_API_KEY", "env_k"),
                ("CLICKHOUSE_CLOUD_API_SECRET", "env_s"),
            ]);
            let resolved = resolve_auth_with_sources(
                None,
                None,
                None,
                &dotenv,
                &lookup_from(&env),
                &saved,
                &no_tokens,
            )
            .unwrap();
            assert_eq!(resolved.source, AuthSource::EnvVars);
            let ResolvedCreds::Basic { key, secret } = resolved.creds else {
                panic!("expected environment API key credentials");
            };
            assert_eq!(key, "env_k");
            assert_eq!(secret, "env_s");
            let result =
                resolve_auth_with_sources(None, None, None, &dotenv, &|_| None, &saved, &no_tokens);
            assert!(matches!(
                result,
                Err(CloudError {
                    kind: CloudErrorKind::Auth,
                    ..
                })
            ));
        }
    }

    #[test]
    fn credentials_file_overrides_env() {
        let dotenv = dotenv_with(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "dot_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "dot_s"),
        ]);
        let env = env_map(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "shell_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "shell_s"),
        ]);
        let lookup = lookup_from(&env);
        let resolved = resolve_auth_with_sources(
            None,
            None,
            None,
            &dotenv,
            &lookup,
            &some_credentials,
            &no_tokens,
        )
        .unwrap();
        assert_eq!(resolved.source, AuthSource::CredentialsFile);
        match resolved.creds {
            ResolvedCreds::Basic { key, secret } => {
                assert_eq!(key, "file_k");
                assert_eq!(secret, "file_s");
            }
            _ => panic!("expected Basic creds"),
        }
    }

    const DEV_URL: &str = "https://api.control-plane.clickhouse-dev.com/v1";

    fn saved_key_for(api_url: Option<&str>) -> crate::cloud::credentials::Credentials {
        crate::cloud::credentials::Credentials {
            api_key: Some("file_k".to_string()),
            api_secret: Some("file_s".to_string()),
            api_url: api_url.map(String::from),
            ..Default::default()
        }
    }

    #[test]
    fn saved_key_goes_only_to_the_api_it_was_saved_for() {
        let other = "https://api.control-plane.clickhouse-staging.com/v1";
        let cases: [(Option<&str>, Option<&str>, Option<&str>); 7] = [
            (None, None, Some(DEFAULT_BASE_URL)),
            (
                None,
                Some("https://api.clickhouse.cloud"),
                Some(DEFAULT_BASE_URL),
            ),
            (None, Some(DEV_URL), None),
            (Some(DEV_URL), None, Some(DEV_URL)),
            (
                Some(DEV_URL),
                Some("https://api.control-plane.clickhouse-dev.com/"),
                Some(DEV_URL),
            ),
            (Some(DEV_URL), Some(other), None),
            (Some(DEV_URL), Some(DEFAULT_BASE_URL), None),
        ];
        // Populated env vars verify a URL mismatch refuses rather than falling through.
        let env = env_map(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "env_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "env_s"),
        ]);
        for (saved_url, url_override, expected) in cases {
            let saved = || Ok(Some(saved_key_for(saved_url)));
            let result = resolve_auth_with_sources(
                None,
                None,
                url_override,
                &dotenv_with(&[]),
                &lookup_from(&env),
                &saved,
                &no_tokens,
            );
            match expected {
                Some(base_url) => {
                    let resolved = result.unwrap_or_else(|error| {
                        panic!("{saved_url:?} with {url_override:?}: {error}")
                    });
                    assert_eq!(resolved.source, AuthSource::CredentialsFile);
                    assert_eq!(resolved.base_url, base_url);
                }
                None => {
                    let Err(error) = result else {
                        panic!("{saved_url:?} with {url_override:?} was not refused");
                    };
                    assert_eq!(error.kind, CloudErrorKind::Auth);
                }
            }
        }
    }

    #[test]
    fn unsaved_keys_ignore_a_saved_api_url() {
        let env = env_map(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "env_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "env_s"),
        ]);
        let saved = || Ok(Some(saved_key_for(Some(DEV_URL))));
        let flags = resolve_auth_with_sources(
            Some("k"),
            Some("s"),
            None,
            &dotenv_with(&[]),
            &lookup_from(&env),
            &saved,
            &no_tokens,
        )
        .unwrap();
        assert_eq!(flags.source, AuthSource::CliFlags);
        assert_eq!(flags.base_url, DEFAULT_BASE_URL);
        let env_tier = resolve_auth_with_sources(
            None,
            None,
            None,
            &dotenv_with(&[]),
            &lookup_from(&env),
            &no_credentials,
            &no_tokens,
        )
        .unwrap();
        assert_eq!(env_tier.source, AuthSource::EnvVars);
        assert_eq!(env_tier.base_url, DEFAULT_BASE_URL);
    }

    #[test]
    fn stored_api_url_notice_only_for_an_implicit_non_prod_saved_key() {
        assert!(stored_api_url_notice(AuthSource::CredentialsFile, None, DEV_URL).is_some());
        for (source, url_override, base_url) in [
            (AuthSource::CredentialsFile, None, DEFAULT_BASE_URL),
            (AuthSource::CredentialsFile, Some(DEV_URL), DEV_URL),
            (AuthSource::EnvVars, None, DEV_URL),
            (AuthSource::OAuthTokens, None, DEV_URL),
        ] {
            assert!(
                stored_api_url_notice(source, url_override, base_url).is_none(),
                "{source:?} {url_override:?} {base_url}"
            );
        }
    }

    #[test]
    fn dotenv_only_resolves_to_env_source() {
        let dotenv = dotenv_with(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "dot_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "dot_s"),
        ]);
        let env = env_map(&[]);
        let lookup = lookup_from(&env);
        let resolved = resolve_auth_with_sources(
            None,
            None,
            None,
            &dotenv,
            &lookup,
            &no_credentials,
            &no_tokens,
        )
        .unwrap();
        assert_eq!(resolved.source, AuthSource::EnvVars);
        match resolved.creds {
            ResolvedCreds::Basic { key, secret } => {
                assert_eq!(key, "dot_k");
                assert_eq!(secret, "dot_s");
            }
            _ => panic!("expected Basic creds"),
        }
        assert_eq!(
            dotenv_env_provenance_with_sources(&dotenv, &lookup)
                .unwrap()
                .display()
                .to_string(),
            "/synthetic/.env"
        );
    }

    #[test]
    fn real_env_overrides_dotenv() {
        let dotenv = dotenv_with(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "dot_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "dot_s"),
        ]);
        let env = env_map(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "shell_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "shell_s"),
        ]);
        let lookup = lookup_from(&env);
        let resolved = resolve_auth_with_sources(
            None,
            None,
            None,
            &dotenv,
            &lookup,
            &no_credentials,
            &no_tokens,
        )
        .unwrap();
        match resolved.creds {
            ResolvedCreds::Basic { key, secret } => {
                assert_eq!(key, "shell_k");
                assert_eq!(secret, "shell_s");
            }
            _ => panic!("expected Basic creds"),
        }
        assert!(dotenv_env_provenance_with_sources(&dotenv, &lookup).is_none());
    }

    #[test]
    fn mixed_real_and_dotenv() {
        let dotenv = dotenv_with(&[("CLICKHOUSE_CLOUD_API_SECRET", "dot_s")]);
        let env = env_map(&[("CLICKHOUSE_CLOUD_API_KEY", "shell_k")]);
        let lookup = lookup_from(&env);
        let resolved = resolve_auth_with_sources(
            None,
            None,
            None,
            &dotenv,
            &lookup,
            &no_credentials,
            &no_tokens,
        )
        .unwrap();
        match resolved.creds {
            ResolvedCreds::Basic { key, secret } => {
                assert_eq!(key, "shell_k");
                assert_eq!(secret, "dot_s");
            }
            _ => panic!("expected Basic creds"),
        }
        assert!(dotenv_env_provenance_with_sources(&dotenv, &lookup).is_none());
    }

    #[test]
    fn empty_shell_does_not_shadow_dotenv() {
        let dotenv = dotenv_with(&[
            ("CLICKHOUSE_CLOUD_API_KEY", "dot_k"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "dot_s"),
        ]);
        let env = env_map(&[
            ("CLICKHOUSE_CLOUD_API_KEY", ""),
            ("CLICKHOUSE_CLOUD_API_SECRET", ""),
        ]);
        let lookup = lookup_from(&env);
        let resolved = resolve_auth_with_sources(
            None,
            None,
            None,
            &dotenv,
            &lookup,
            &no_credentials,
            &no_tokens,
        )
        .unwrap();
        match resolved.creds {
            ResolvedCreds::Basic { key, secret } => {
                assert_eq!(key, "dot_k");
                assert_eq!(secret, "dot_s");
            }
            _ => panic!("expected Basic creds"),
        }
        assert_eq!(
            dotenv_env_provenance_with_sources(&dotenv, &lookup)
                .unwrap()
                .display()
                .to_string(),
            "/synthetic/.env"
        );
        let presence = env_cred_presence_with_sources(&dotenv, &lookup);
        assert!(presence.key && presence.secret);
    }

    #[test]
    fn empty_dotenv_value_is_absent() {
        let dotenv = dotenv_with(&[
            ("CLICKHOUSE_CLOUD_API_KEY", ""),
            ("CLICKHOUSE_CLOUD_API_SECRET", "dot_s"),
        ]);
        let env = env_map(&[]);
        let lookup = lookup_from(&env);
        assert!(dotenv_env_provenance_with_sources(&dotenv, &lookup).is_none());
        let presence = env_cred_presence_with_sources(&dotenv, &lookup);
        assert!(!presence.key);
        assert!(presence.secret);
    }

    #[test]
    fn all_empty_registers_as_absent() {
        let dotenv = dotenv_with(&[("CLICKHOUSE_CLOUD_API_KEY", "")]);
        let env = env_map(&[("CLICKHOUSE_CLOUD_API_SECRET", "")]);
        let lookup = lookup_from(&env);
        let presence = env_cred_presence_with_sources(&dotenv, &lookup);
        assert!(!presence.key);
        assert!(!presence.secret);
        assert!(dotenv_env_provenance_with_sources(&dotenv, &lookup).is_none());
    }
}
