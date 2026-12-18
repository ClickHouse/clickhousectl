use crate::cloud::backups::{BackupConfigCommands, SnapshotCommands};
use crate::cloud::selectors::{ClickHouseSelector, ExplicitClickHouseSelector};
use crate::cloud::shared::parse_tag_filter;
use crate::cloud::wait::{WAIT_TRIGGER, WaitArgs, wait_trigger_group};
use crate::local::cli::ClientVersionArg;
use clap::builder::NonEmptyStringValueParser;
use clap::builder::PossibleValuesParser;
use clap::{ArgGroup, Subcommand};
use clickhouse_cloud_api::models::QueryEndpointRole;

/// `ServicePostRequest.dataWarehouseName` length bounds from the OpenAPI spec.
const DATA_WAREHOUSE_NAME_MAX_CHARS: usize = 50;

fn parse_data_warehouse_name(value: &str) -> Result<String, String> {
    let length = value.chars().count();
    if !(1..=DATA_WAREHOUSE_NAME_MAX_CHARS).contains(&length) {
        return Err(format!(
            "name is {length} characters; it must be 1 to {DATA_WAREHOUSE_NAME_MAX_CHARS}"
        ));
    }
    Ok(value.to_owned())
}

const QUERY_AFTER_HELP: &str = "\
CONTEXT FOR AGENTS:
  Run one SQL statement; a timeout may follow execution or wake delays, and is never retried.
  With an API key, first use binds the key to the service's Query API endpoint (a write).";
#[derive(Subcommand)]
pub enum ServiceCommands {
    /// List services in the organization
    List {
        /// Filter by resource tag: `tag:KEY=VALUE` or `tag:KEY` (repeatable)
        #[arg(long, value_parser = parse_tag_filter)]
        filter: Vec<String>,
    },

    /// Get service details
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Write the service's connection settings to a .env file
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Writes CLICKHOUSE_HOST, CLICKHOUSE_PORT (native TLS), CLICKHOUSE_HTTP_PORT, CLICKHOUSE_USER and
  CLICKHOUSE_SECURE to .env in the current directory (.env.local with --local).
  No password: the API returns it only once, and `cloud clickhouse create --dotenv` writes it.
  An existing file is edited in place: only these keys are replaced, so a CLICKHOUSE_PASSWORD
  already in it is kept.")]
    Dotenv {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Write to .env.local instead of .env
        #[arg(long)]
        local: bool,
    },

    /// Discover available service profiles
    Profile {
        #[command(subcommand)]
        command: ServiceProfileCommands,
    },

    /// Manage ClickHouse settings
    Settings {
        #[command(subcommand)]
        command: ServiceSettingsCommands,
    },

    /// Manage the service scaling schedule
    #[command(name = "scaling-schedule")]
    ScalingSchedule {
        #[command(subcommand)]
        command: ScalingScheduleCommands,
    },

    /// Create a service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Omitting --ip-allow opens the service to 0.0.0.0/0 (\"Allow all\").
  The password is printed once, before any --wait (`cloud clickhouse reset-password` issues a new one).
  --dotenv writes it and the connection settings to a file instead. Without --wait, poll `next` until `running`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the service is running (progress on stderr)")))]
    Create {
        /// Service name
        #[arg(long)]
        name: String,

        /// Cloud provider: aws, gcp, azure
        #[arg(long, default_value = "aws")]
        provider: String,

        /// Region ID, e.g. us-east-1, eu-west-1, us-central1, eastus
        ///
        /// Any region ID is accepted, including private regions that are not publicly
        /// listed. Cloud validates it.
        #[arg(long, default_value = "us-east-1", value_parser = NonEmptyStringValueParser::new())]
        region: String,

        /// Minimum memory per replica in GB
        ///
        /// A multiple of 4, at least 8. Horizontal autoscaling requires it equal to
        /// --max-replica-memory-gb.
        #[arg(long)]
        min_replica_memory_gb: Option<u32>,

        /// Maximum memory per replica in GB
        ///
        /// A multiple of 4; at most 120 for unpaid and 356 for paid services. Horizontal
        /// autoscaling requires it equal to --min-replica-memory-gb.
        #[arg(long)]
        max_replica_memory_gb: Option<u32>,

        /// Fixed replica count for vertical autoscaling (up to 50)
        ///
        /// The first service in a warehouse needs at least 2; existing warehouses allow 1.
        /// Tier and per-warehouse limits may lower the maximum. Conflicts with the horizontal band.
        #[arg(long, conflicts_with_all = ["min_replicas", "max_replicas"])]
        num_replicas: Option<u32>,

        /// Minimum replicas for horizontal autoscaling (1-50)
        ///
        /// Requires --max-replicas and conflicts with --num-replicas. Needs the horizontal
        /// autoscaling org feature unless the band is equal and the mode is vertical. Tier and
        /// per-warehouse limits may lower the maximum.
        #[arg(long, conflicts_with = "num_replicas")]
        min_replicas: Option<u32>,

        /// Maximum replicas for horizontal autoscaling (1-50)
        ///
        /// Requires --min-replicas and conflicts with --num-replicas. Needs the horizontal
        /// autoscaling org feature unless the band is equal and the mode is vertical. Tier and
        /// per-warehouse limits may lower the maximum.
        #[arg(long, conflicts_with = "num_replicas")]
        max_replicas: Option<u32>,

        /// Autoscaling mode (vertical when omitted)
        ///
        /// vertical scales memory between --min-replica-memory-gb and --max-replica-memory-gb at a
        /// fixed --num-replicas count; horizontal scales replicas between --min-replicas and
        /// --max-replicas at a fixed memory (the two memory flags equal).
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(
                clickhouse_cloud_api::models::AutoscalingMode::VALUES
            )
        )]
        autoscaling_mode: Option<String>,

        /// Allow scale to zero when idle (default: true)
        #[arg(long)]
        idle_scaling: Option<bool>,

        /// Minimum idle timeout in minutes (>= 5)
        #[arg(long)]
        idle_timeout_minutes: Option<u32>,

        /// Allowed IPv4/CIDR, optionally IP_OR_CIDR=DESCRIPTION (repeatable)
        #[arg(long = "ip-allow", value_name = "IP_OR_CIDR[=DESCRIPTION]")]
        ip_allow: Vec<String>,

        /// Backup ID to restore from
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        backup_id: Option<String>,

        /// Backup's encryption_config.json file, or - for stdin (private preview)
        ///
        /// Only with --backup-id, for a backup of a TDE-enabled service in your own
        /// bucket. The restored service has TDE enabled.
        #[arg(long, value_name = "PATH", requires = "backup_id")]
        backup_encryption_config: Option<String>,

        /// Release channel: slow, default, fast (production services only)
        #[arg(long)]
        release_channel: Option<String>,

        /// Existing data warehouse ID to add the service to (for read replicas)
        #[arg(long)]
        data_warehouse_id: Option<String>,

        /// Name of the new data warehouse the service is primary of (1-50 chars)
        ///
        /// Defaults to "<service name> warehouse". Must be unique in the organization,
        /// ignoring case.
        #[arg(
            long,
            value_name = "NAME",
            value_parser = parse_data_warehouse_name,
            conflicts_with_all = ["data_warehouse_id", "readonly"]
        )]
        data_warehouse_name: Option<String>,

        /// Make service read-only (requires --data-warehouse-id)
        #[arg(long)]
        readonly: bool,

        /// Enable Transparent Data Encryption (enterprise only)
        #[arg(long)]
        enable_tde: bool,

        /// Compliance type: hipaa, pci
        #[arg(long)]
        compliance_type: Option<String>,

        /// Instance profile (enterprise only): v1-default, v1-highmem-xs, etc.
        #[arg(long)]
        profile: Option<String>,

        /// BYOC infrastructure ID
        #[arg(long)]
        byoc_id: Option<String>,

        /// Tag to attach to the service. Format: key or key=value (repeatable)
        #[arg(long = "tag", value_name = "KEY[=VALUE]")]
        tag: Vec<String>,

        /// Enable a toggleable endpoint protocol; currently mysql (repeatable)
        #[arg(long = "enable-endpoint")]
        enable_endpoint: Vec<String>,

        /// Disable a toggleable endpoint protocol; currently mysql (repeatable)
        #[arg(long = "disable-endpoint")]
        disable_endpoint: Vec<String>,

        /// Accept private preview terms (needed for the org's first service in a
        /// private preview)
        #[arg(long)]
        private_preview_terms_checked: bool,

        /// Enable or disable service core dump collection
        #[arg(long)]
        enable_core_dumps: Option<bool>,

        /// Turn on deletion protection: delete fails until it is turned off
        #[arg(long)]
        deletion_protection: bool,

        /// Write connection settings and the password to FILE (.env if no FILE)
        ///
        /// An existing file is edited in place: only the CLICKHOUSE_* keys written are replaced.
        #[arg(
            long,
            value_name = "FILE",
            num_args = 0..=1,
            default_missing_value = ".env"
        )]
        dotenv: Option<std::path::PathBuf>,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Delete a service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Irreversible. A running service cannot be deleted: stop it first, or pass --force.
  Deletion protection is refused, and --force does not stop it: turn it off first
    (`cloud clickhouse update --clickhouse <ID_OR_NAME> --deletion-protection false`).
  --force waits for the stop (bounded by --wait-timeout); if it times out (code `timeout`) or the
    service leaves the stop path, nothing is deleted: check `cloud clickhouse get --clickhouse <ID_OR_NAME>`.
  Returns once the deletion is accepted: pass --wait, or poll `next` until `resource_not_found`.")]
    #[command(
        group(wait_trigger_group()),
        mut_arg("wait", |arg| arg.help("Wait until the service is deleted (progress on stderr)"))
    )]
    Delete {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,

        /// Stop the service first if it is running, then delete
        #[arg(long, group = WAIT_TRIGGER)]
        force: bool,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Start a service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Resumes a stopped service; an idle service wakes on its own when queried.
  Returns once the start is accepted: pass --wait, or poll `next` until `running` or `idle`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the service is running or idle (progress on stderr)")))]
    Start {
        #[command(flatten)]
        service: ClickHouseSelector,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Wake an idled service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Wakes an idle service; use `cloud clickhouse start --clickhouse <ID_OR_NAME>` for a stopped service.
  Returns once the wake is accepted: pass --wait, or poll `next` until `running`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the service is running (progress on stderr)")))]
    Wake {
        #[command(flatten)]
        service: ClickHouseSelector,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Stop a service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Idles the service: compute billing stops, data is preserved.
  Returns once the stop is accepted: pass --wait, or poll `next` until `stopped` or `idle`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the service is stopped or idle (progress on stderr)")))]
    Stop {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Update service configuration
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Only the flags you pass are changed; everything else is left as it is.
  --remove-ip-allow/--remove-private-endpoint-id/--remove-tag are idempotent: removing something
    absent exits 0 with a warning on stderr.")]
    Update {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// New service name
        #[arg(long = "new-name", id = "new_name")]
        name: Option<String>,

        /// IPv4/CIDR to add, optionally IP_OR_CIDR=DESCRIPTION (repeatable)
        #[arg(long = "add-ip-allow", value_name = "IP_OR_CIDR[=DESCRIPTION]")]
        add_ip_allow: Vec<String>,

        /// IPv4 or CIDR to remove from the service allow list (repeatable)
        #[arg(long = "remove-ip-allow", value_name = "IP_OR_CIDR")]
        remove_ip_allow: Vec<String>,

        /// Private endpoint ID to add; format-checked before the request (repeatable)
        #[arg(long = "add-private-endpoint-id", value_parser = parse_private_endpoint_id_arg)]
        add_private_endpoint_id: Vec<String>,

        /// Private endpoint ID to remove (repeatable)
        #[arg(long = "remove-private-endpoint-id")]
        remove_private_endpoint_id: Vec<String>,

        /// Release channel: slow, default, fast
        #[arg(long)]
        release_channel: Option<String>,

        /// Enable a toggleable endpoint protocol; currently mysql (repeatable)
        #[arg(long = "enable-endpoint")]
        enable_endpoint: Vec<String>,

        /// Disable a toggleable endpoint protocol; currently mysql (repeatable)
        #[arg(long = "disable-endpoint")]
        disable_endpoint: Vec<String>,

        /// Transparent Data Encryption key ID to rotate to
        #[arg(long)]
        transparent_data_encryption_key_id: Option<String>,

        /// Tag to add (repeatable; cannot be combined with --remove-tag)
        #[arg(
            long = "add-tag",
            value_name = "KEY[=VALUE]",
            conflicts_with = "remove_tag"
        )]
        add_tag: Vec<String>,

        /// Tag to remove (repeatable; cannot be combined with --add-tag)
        #[arg(
            long = "remove-tag",
            value_name = "KEY[=VALUE]",
            conflicts_with = "add_tag"
        )]
        remove_tag: Vec<String>,

        /// Enable or disable service core dump collection
        #[arg(long)]
        enable_core_dumps: Option<bool>,

        /// Turn deletion protection on or off
        ///
        /// Not for ClickStack services: change theirs in the console.
        #[arg(long)]
        deletion_protection: Option<bool>,
    },

    /// Update service scaling and idle behaviour
    Scale {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Minimum memory per replica in GB
        ///
        /// A multiple of 4, at least 8. Horizontal autoscaling requires it equal to
        /// --max-replica-memory-gb.
        #[arg(long)]
        min_replica_memory_gb: Option<u32>,

        /// Maximum memory per replica in GB
        ///
        /// A multiple of 4; at most 120 for unpaid and 356 for paid services. Horizontal
        /// autoscaling requires it equal to --min-replica-memory-gb.
        #[arg(long)]
        max_replica_memory_gb: Option<u32>,

        /// Instance profile (enterprise and BYOC only), e.g. v1-highmem-s
        ///
        /// Omit to keep the current profile. A BYOC profile needs both memory flags equal to its
        /// size; any other profile cannot be combined with a memory change.
        /// `cloud clickhouse profile list` shows the available profiles.
        #[arg(long)]
        profile: Option<String>,

        /// Fixed replica count for vertical autoscaling (up to 50)
        ///
        /// The first service in a warehouse needs at least 2; existing warehouses allow 1.
        /// Tier and per-warehouse limits may lower the maximum. Conflicts with the horizontal band.
        #[arg(long, conflicts_with_all = ["min_replicas", "max_replicas"])]
        num_replicas: Option<u32>,

        /// Minimum replicas for horizontal autoscaling (1-50)
        ///
        /// Requires --max-replicas and conflicts with --num-replicas. Needs the horizontal
        /// autoscaling org feature unless the band is equal and the mode is vertical. Tier and
        /// per-warehouse limits may lower the maximum.
        #[arg(long, conflicts_with = "num_replicas")]
        min_replicas: Option<u32>,

        /// Maximum replicas for horizontal autoscaling (1-50)
        ///
        /// Requires --min-replicas and conflicts with --num-replicas. Needs the horizontal
        /// autoscaling org feature unless the band is equal and the mode is vertical. Tier and
        /// per-warehouse limits may lower the maximum.
        #[arg(long, conflicts_with = "num_replicas")]
        max_replicas: Option<u32>,

        /// Target autoscaling mode
        ///
        /// Omit to keep the service on its current mode. See
        /// `cloud clickhouse create --autoscaling-mode` for what each mode scales.
        #[arg(
            long,
            value_parser = PossibleValuesParser::new(
                clickhouse_cloud_api::models::AutoscalingMode::VALUES
            )
        )]
        autoscaling_mode: Option<String>,

        /// Allow scale to zero when idle
        #[arg(long)]
        idle_scaling: Option<bool>,

        /// Minimum idle timeout in minutes (>= 5)
        #[arg(long)]
        idle_timeout_minutes: Option<u32>,
    },

    /// Reset the default user password
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Omit --new-password-hash and the API generates a password, printed once — save it.
  With --new-password-hash no plaintext is returned; --new-double-sha1-hash alone still triggers
    generation.")]
    ResetPassword {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,

        /// SHA256 password hash encoded as base64
        #[arg(long)]
        new_password_hash: Option<String>,

        /// MySQL-compatible double SHA1 password hash
        #[arg(long)]
        new_double_sha1_hash: Option<String>,
    },

    /// Manage the Query API endpoint
    #[command(
        name = "query-endpoint",
        after_help = "\
CONTEXT FOR AGENTS:
  Only needed to share Query API access with other tools: `cloud clickhouse query` binds the
    authenticated API key itself.
  Hand edits can unbind the key `cloud clickhouse query` uses; the next query rebinds it unless
    `--no-auto-enable` is passed."
    )]
    QueryEndpoint {
        #[command(subcommand)]
        command: QueryEndpointCommands,
    },

    /// Manage private endpoints
    #[command(name = "private-endpoint")]
    PrivateEndpoint {
        #[command(subcommand)]
        command: PrivateEndpointCommands,
    },

    /// Manage service snapshots (Beta)
    Snapshot {
        #[command(subcommand)]
        command: SnapshotCommands,
    },

    /// Manage backup configuration
    #[command(name = "backup-config")]
    BackupConfig {
        #[command(subcommand)]
        command: BackupConfigCommands,
    },

    /// Manage the service upgrade window
    #[command(name = "upgrade-window")]
    UpgradeWindow {
        #[command(subcommand)]
        command: UpgradeWindowCommands,
    },

    /// Manage replica aware routing
    #[command(
        name = "replica-aware-routing",
        after_help = "\
CONTEXT FOR AGENTS:
  With HTTP routing enabled, every HTTP client must send the X-ClickHouse-Replica-Tag header.
  Update needs the organization feature enabled; an omitted flag leaves that protocol unchanged."
    )]
    ReplicaAwareRouting {
        #[command(subcommand)]
        command: ReplicaAwareRoutingCommands,
    },

    /// Manage JWT authentication providers (Beta)
    #[command(
        name = "jwt-provider",
        after_help = "\
CONTEXT FOR AGENTS:
  Enterprise tier only; a service has at most 5 providers.
  Token holders sign in as the `default` user with the roles listed in the token's roles claim.
  Create and update fetch the JWKS URL first: it must be public https:// with an RS256 key,
    or on ClickHouse 26.8+ an ES256/ES384/ES512 (EC) key."
    )]
    JwtProvider {
        #[command(subcommand)]
        command: JwtProviderCommands,
    },

    /// Inspect and manage Query Advisor recommendations (Beta)
    #[command(
        name = "query-advisor",
        after_help = "\
CONTEXT FOR AGENTS:
  Every command needs API key auth, reads included: the Query Advisor API refuses the OAuth login.
  `list` returns active recommendations across all pages; `get` still returns dismissed ones.
  Typical flow: `list` -> `get --recommendation-id <ID>` -> `dismiss --recommendation-id <ID>`."
    )]
    QueryAdvisor {
        #[command(subcommand)]
        command: QueryAdvisorCommands,
    },

    /// Optimize table schemas with Schema Advisor (Beta)
    #[command(
        name = "schema-advisor",
        after_help = "\
CONTEXT FOR AGENTS:
  Every command needs API key auth, reads included: the Schema Advisor API refuses the OAuth login.
  Lifecycle: `recommendation` or `plan generate` -> `plan approve` -> optional `benchmark` ->
    `promotion` (cutover plans only) -> `finalization`.
  Async starts (`recommendation generate-plan`, `plan generate`, `benchmark start`,
    `promotion start`) return on acceptance; pass --wait or poll `next`.
  `finalization apply` and `finalization cleanup` modify or drop tables and require --clickhouse."
    )]
    SchemaAdvisor {
        #[command(subcommand)]
        command: SchemaAdvisorCommands,
    },

    /// Get Prometheus metrics
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Output is always raw Prometheus exposition text; --json is accepted for consistency but ignored.")]
    Prometheus {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Whether to request filtered metrics
        #[arg(long)]
        filtered_metrics: Option<bool>,
    },

    /// Run SQL over HTTP via the Query API
    #[command(after_help = QUERY_AFTER_HELP)]
    Query {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// SQL to run: a single statement, and never read from stdin
        #[arg(long, short, conflicts_with = "queries_file")]
        query: Option<String>,

        /// File containing one SQL statement ("-" reads stdin)
        #[arg(long, conflicts_with = "query")]
        queries_file: Option<String>,

        /// Target database
        #[arg(long)]
        database: Option<String>,

        /// Response format (e.g. JSONEachRow, CSV, TabSeparated, PrettyCompact)
        #[arg(long, conflicts_with = "json")]
        format: Option<String>,

        /// Fail rather than bind the API key to the Query API endpoint
        #[arg(long)]
        no_auto_enable: bool,
    },

    /// Open clickhouse client on the service, signed in through a browser
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Needs a person at a browser: the client signs in as their Cloud user (device flow), no password.
  Not for CI or agents; use `cloud clickhouse query` there. The Cloud credentials only look up the host.
  Needs ClickHouse 25.12+ installed (`clickhousectl local install latest`).")]
    Client(ServiceClientArgs),
}

/// `cloud clickhouse client`: the service, the local build to run, and the
/// native client's own arguments.
#[derive(clap::Args, Debug)]
pub struct ServiceClientArgs {
    #[command(flatten)]
    pub service: ClickHouseSelector,

    /// Installed local client version (25.12+; default: the default version)
    ///
    /// Numeric versions only (25.12, 25.12.9.61). Does not change the default.
    #[arg(long, short = 'v')]
    #[arg(display_order = 3)]
    pub version: Option<ClientVersionArg>,

    /// Execute a SQL query; repeatable
    #[arg(long, short)]
    #[arg(display_order = 4)]
    pub query: Vec<String>,

    /// Native clickhouse-client arguments (require --)
    #[arg(last = true, allow_hyphen_values = true)]
    pub args: Vec<String>,
}

#[derive(Subcommand)]
pub enum QueryEndpointCommands {
    /// Get the Query API endpoint configuration
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Create or update the Query API endpoint
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Existing API keys are preserved unless --replace-open-api-keys is set.
  Roles replace the endpoint-wide role list for every authorized key.
  First creation requires --allowed-origins; use '*' explicitly for all.
  Avoid concurrent changes to the same endpoint.")]
    Create {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Endpoint-wide role to grant (required, repeatable)
        #[arg(long, required = true, value_parser = PossibleValuesParser::new(QueryEndpointRole::VALUES))]
        role: Vec<String>,

        /// API key ID to authorize (repeatable)
        #[arg(long = "open-api-key", value_parser = clap::builder::NonEmptyStringValueParser::new())]
        open_api_key: Vec<String>,

        /// Replace existing API keys (requires --open-api-key)
        #[arg(long, requires = "open_api_key")]
        replace_open_api_keys: bool,

        /// Browser origins; preserve when omitted on an existing endpoint
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        allowed_origins: Option<String>,
    },

    /// Delete the Query API endpoint
    Delete {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,
    },
}

#[derive(Subcommand)]
pub enum PrivateEndpointCommands {
    /// Create a private endpoint connection
    Create {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Private endpoint ID (AWS VPC endpoint ID, GCP PSC connection ID, or
        /// Azure private endpoint Resource ID / resourceGuid)
        #[arg(long, value_parser = parse_private_endpoint_id_arg)]
        endpoint_id: String,

        /// Description
        #[arg(long)]
        description: Option<String>,
    },

    /// Get the private endpoint configuration
    GetConfig {
        #[command(flatten)]
        service: ClickHouseSelector,
    },
}

#[derive(Subcommand)]
pub enum ServiceProfileCommands {
    /// List available service profiles
    List {
        /// Region ID (required without --byoc-id)
        #[arg(long, required_unless_present = "byoc_id")]
        region: Option<String>,

        /// BYOC infrastructure ID (required without --region)
        ///
        /// Cloud validates any supplied region against this infrastructure.
        #[arg(long, required_unless_present = "region")]
        byoc_id: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum ServiceSettingsCommands {
    /// List configured ClickHouse settings
    List {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Get a ClickHouse setting
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Setting name (from `cloud clickhouse settings list`)
        #[arg(long, value_name = "NAME", value_parser = NonEmptyStringValueParser::new())]
        setting: String,
    },

    /// Get the configurable ClickHouse settings schema
    Schema {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Set or reset ClickHouse settings
    #[command(
        group(ArgGroup::new("settings_input").required(true).multiple(true).args(["setting", "settings_file", "reset"])),
        after_help = "\
CONTEXT FOR AGENTS:
  Discover supported names and types with `settings schema`.
  --setting values are JSON literals; quote string values inside the argument.
  --file reads a JSON settings map; `-` reads stdin. --reset restores defaults.
  Only named settings change."
    )]
    Set {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Setting as NAME=JSON_VALUE (repeatable)
        #[arg(long, value_name = "NAME=JSON_VALUE", conflicts_with = "settings_file")]
        setting: Vec<String>,

        /// JSON settings map file (`-` reads stdin)
        #[arg(
            long = "file",
            alias = "settings-file",
            value_name = "PATH",
            conflicts_with = "setting"
        )]
        settings_file: Option<String>,

        /// Setting name to reset to its platform default (repeatable)
        #[arg(long, value_name = "NAME", value_parser = NonEmptyStringValueParser::new())]
        reset: Vec<String>,
    },

    /// Reset a ClickHouse setting to its platform default
    Unset {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Setting name to reset
        #[arg(long, value_name = "NAME", value_parser = NonEmptyStringValueParser::new())]
        setting: String,
    },
}

#[derive(Subcommand)]
pub enum ScalingScheduleCommands {
    /// Get the scaling schedule
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Create or replace the scaling schedule
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  --file is a JSON object with an entries array; '-' reads it from stdin.
  Set replaces every existing entry. Get, edit only entries, then set to preserve other entries.
  Hours and weekdays are UTC.
  Omit response-only baseConfig and each entry's id and isActiveNow when setting a schedule.")]
    Set {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// JSON request file (use "-" for stdin)
        #[arg(long, value_name = "PATH")]
        file: String,
    },

    /// Delete the scaling schedule
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Deletes every scheduled entry. An active entry returns to the service's base scaling config.")]
    Delete {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,
    },
}

#[derive(Subcommand)]
pub enum UpgradeWindowCommands {
    /// Get the service upgrade window
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Set the service upgrade window
    Set {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Start day: 0=Sunday through 6=Saturday
        #[arg(
            long,
            allow_hyphen_values = true,
            value_parser = clap::value_parser!(i64).range(0..=6)
        )]
        weekday: i64,

        /// UTC start hour
        #[arg(long, value_parser = PossibleValuesParser::new(["0", "6", "12", "18"]))]
        start_hour: String,
    },

    /// Delete the service upgrade window
    #[command(
        after_help = "CONTEXT FOR AGENTS:\n  Restores the default upgrade scheduling behaviour."
    )]
    Delete {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,
    },
}

#[derive(Subcommand)]
pub enum ReplicaAwareRoutingCommands {
    /// Get replica aware routing settings
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Update replica aware routing settings
    #[command(group(
        ArgGroup::new("routing_change")
            .required(true)
            .multiple(true)
            .args(["http_enabled", "native_enabled"])
    ))]
    Update {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Turn routing on or off for HTTP connections
        #[arg(long, value_name = "BOOL")]
        http_enabled: Option<bool>,

        /// Turn routing on or off for native protocol connections
        #[arg(long, value_name = "BOOL")]
        native_enabled: Option<bool>,
    },
}

#[derive(Subcommand)]
pub enum JwtProviderCommands {
    /// List JWT providers (Beta)
    List {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Get JWT provider details (Beta)
    Get {
        #[command(flatten)]
        target: JwtProviderTarget,
    },

    /// Create a JWT provider (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Retry-safe: the same name and configuration succeeds unchanged; a different configuration
    under an existing name fails with 409, so change it with `jwt-provider update`.")]
    Create {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// JWT provider name: lowercase letters, digits and hyphens
        #[arg(long, value_parser = parse_jwt_provider_name)]
        name: String,

        /// Expected `iss` claim of the tokens
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        issuer: String,

        /// Expected `aud` claim of the tokens
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        audience: String,

        /// Public https:// URL of the JSON Web Key Set
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        jwks_url: String,

        /// Token claim listing the ClickHouse roles to grant
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        roles_claim: Option<String>,
    },

    /// Replace a JWT provider's configuration (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Replaces the whole configuration, so omitting --roles-claim removes an existing roles claim.
  Typical flow: `jwt-provider get` first, then pass every value to keep.")]
    Update {
        #[command(flatten)]
        target: JwtProviderTarget,

        /// Expected `iss` claim of the tokens
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        issuer: String,

        /// Expected `aud` claim of the tokens
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        audience: String,

        /// Public https:// URL of the JSON Web Key Set
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        jwks_url: String,

        /// Token claim listing roles to grant; omit to remove the existing one
        #[arg(long, value_parser = clap::builder::NonEmptyStringValueParser::new())]
        roles_claim: Option<String>,
    },

    /// Delete a JWT provider (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Tokens issued by the provider are no longer accepted.")]
    Delete {
        #[command(flatten)]
        target: JwtProviderTarget,
    },
}

/// The service plus the provider's natural key.
#[derive(clap::Args)]
pub struct JwtProviderTarget {
    #[command(flatten)]
    pub service: ClickHouseSelector,
    /// JWT provider name (from `cloud clickhouse jwt-provider list`)
    #[arg(long = "jwt-provider", value_name = "NAME", value_parser = parse_jwt_provider_name)]
    pub jwt_provider: String,
}

/// Restricting provider names to `[a-z0-9-]` prevents path-segment traversal
/// (e.g. `..`); length and reserved-prefix checks are left to Cloud.
fn parse_jwt_provider_name(value: &str) -> std::result::Result<String, String> {
    if value.is_empty()
        || !value
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(format!(
            "invalid JWT provider name '{value}': use lowercase letters, digits and hyphens"
        ));
    }
    Ok(value.to_string())
}

impl JwtProviderCommands {
    fn is_write(&self) -> bool {
        match self {
            JwtProviderCommands::List { .. } | JwtProviderCommands::Get { .. } => false,
            JwtProviderCommands::Create { .. }
            | JwtProviderCommands::Update { .. }
            | JwtProviderCommands::Delete { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum QueryAdvisorCommands {
    /// List active Query Advisor recommendations (Beta)
    List {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Filter by exact normalizedQueryHash
        #[arg(long, value_name = "HASH", value_parser = NonEmptyStringValueParser::new())]
        normalized_query_hash: Option<String>,
    },

    /// Get a Query Advisor recommendation (Beta)
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Recommendation ID (from `cloud clickhouse query-advisor list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        recommendation_id: String,
    },

    /// Dismiss a Query Advisor recommendation (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Hides the recommendation from `cloud clickhouse query-advisor list`.
  `cloud clickhouse query-advisor get --recommendation-id <ID>` still returns it as dismissed.")]
    Dismiss {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Recommendation ID (from `cloud clickhouse query-advisor list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        recommendation_id: String,
    },
}

impl QueryAdvisorCommands {
    fn is_write(&self) -> bool {
        match self {
            QueryAdvisorCommands::List { .. } | QueryAdvisorCommands::Get { .. } => false,
            QueryAdvisorCommands::Dismiss { .. } => true,
        }
    }
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaAdvisorBenchmarkTarget {
    #[value(name = "source")]
    Source,
    #[value(name = "ephemeral")]
    Ephemeral,
}

impl SchemaAdvisorBenchmarkTarget {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Ephemeral => "ephemeral",
        }
    }
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaAdvisorPromotionCandidate {
    #[value(name = "auto")]
    Auto,
    #[value(name = "reuseBenchmark")]
    ReuseBenchmark,
    #[value(name = "create")]
    Create,
}

impl SchemaAdvisorPromotionCandidate {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::ReuseBenchmark => "reuseBenchmark",
            Self::Create => "create",
        }
    }
}

#[derive(clap::ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchemaAdvisorPromotionVerification {
    #[value(name = "rowCount")]
    RowCount,
    #[value(name = "checksum")]
    Checksum,
}

impl SchemaAdvisorPromotionVerification {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::RowCount => "rowCount",
            Self::Checksum => "checksum",
        }
    }
}

#[derive(Subcommand)]
pub enum SchemaAdvisorCommands {
    /// Manage table schema recommendations (Beta)
    Recommendation {
        #[command(subcommand)]
        command: SchemaAdvisorRecommendationCommands,
    },

    /// Manage Schema Advisor optimization plans (Beta)
    Plan {
        #[command(subcommand)]
        command: SchemaAdvisorPlanCommands,
    },

    /// Run and inspect Schema Advisor benchmarks (Beta)
    Benchmark {
        #[command(subcommand)]
        command: SchemaAdvisorBenchmarkCommands,
    },

    /// Manage Schema Advisor table promotions (Beta)
    Promotion {
        #[command(subcommand)]
        command: SchemaAdvisorPromotionCommands,
    },

    /// Inspect and execute Schema Advisor finalization (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Always run `get` first: `apply`, `materialize`, and `cleanup` require --expected-sql with the
    exact SQL from `get` (`applySql`, `materializeSql`, or `cleanupSql`).
  `apply` and `cleanup` modify or drop tables and require --clickhouse (ignoring `cloud use`).")]
    Finalization {
        #[command(subcommand)]
        command: SchemaAdvisorFinalizationCommands,
    },
}

impl SchemaAdvisorCommands {
    fn is_write(&self) -> bool {
        match self {
            SchemaAdvisorCommands::Recommendation { command } => command.is_write(),
            SchemaAdvisorCommands::Plan { command } => command.is_write(),
            SchemaAdvisorCommands::Benchmark { command } => command.is_write(),
            SchemaAdvisorCommands::Promotion { command } => command.is_write(),
            SchemaAdvisorCommands::Finalization { command } => command.is_write(),
        }
    }
}

#[derive(Subcommand)]
pub enum SchemaAdvisorRecommendationCommands {
    /// List active table schema recommendations (Beta)
    List {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Filter by table name
        #[arg(long, value_name = "NAME", value_parser = NonEmptyStringValueParser::new())]
        table_name: Option<String>,
    },

    /// Get a table schema recommendation (Beta)
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Recommendation ID (from `cloud clickhouse schema-advisor recommendation list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        recommendation_id: String,
    },

    /// Dismiss a table schema recommendation (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Hides the recommendation from `cloud clickhouse schema-advisor recommendation list`.
  `cloud clickhouse schema-advisor recommendation get --recommendation-id <ID>` still returns it.")]
    Dismiss {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Recommendation ID (from `cloud clickhouse schema-advisor recommendation list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        recommendation_id: String,
    },

    /// Generate an optimization plan from a recommendation (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Starts asynchronous plan generation; pass --wait or poll `next` until `ready` or `plan_waiting_for_approval`.
  If status is `plan_waiting_for_approval`, run `cloud clickhouse schema-advisor plan approve`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until plan generation finishes")))]
    GeneratePlan {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Recommendation ID (from `cloud clickhouse schema-advisor recommendation list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        recommendation_id: String,

        #[command(flatten)]
        wait: WaitArgs,
    },
}

impl SchemaAdvisorRecommendationCommands {
    fn is_write(&self) -> bool {
        match self {
            SchemaAdvisorRecommendationCommands::List { .. }
            | SchemaAdvisorRecommendationCommands::Get { .. } => false,
            SchemaAdvisorRecommendationCommands::Dismiss { .. }
            | SchemaAdvisorRecommendationCommands::GeneratePlan { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum SchemaAdvisorPlanCommands {
    /// List Schema Advisor plans (Beta)
    List {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Get a Schema Advisor plan (Beta)
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,
    },

    /// Generate a Schema Advisor plan from a prompt (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Starts asynchronous plan generation; pass --wait or poll `next` until `ready` or `plan_waiting_for_approval`.
  If status is `plan_waiting_for_approval`, run `cloud clickhouse schema-advisor plan approve`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until plan generation finishes")))]
    Generate {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Source table to optimize
        #[arg(long, value_name = "TABLE", value_parser = NonEmptyStringValueParser::new())]
        table: String,

        /// Natural-language description of the desired optimization
        #[arg(long, value_name = "PROMPT", value_parser = NonEmptyStringValueParser::new())]
        prompt: String,

        /// Source database (default: default)
        #[arg(long, value_name = "DATABASE", value_parser = NonEmptyStringValueParser::new())]
        database: Option<String>,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Approve a Schema Advisor plan (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Approves a plan in `plan_waiting_for_approval` so it can be benchmarked or promoted.")]
    Approve {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,
    },

    /// Dismiss a Schema Advisor plan (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Hides the plan from `cloud clickhouse schema-advisor plan list` and drops its sandbox tables.")]
    Dismiss {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,
    },
}

impl SchemaAdvisorPlanCommands {
    fn is_write(&self) -> bool {
        match self {
            SchemaAdvisorPlanCommands::List { .. } | SchemaAdvisorPlanCommands::Get { .. } => false,
            SchemaAdvisorPlanCommands::Generate { .. }
            | SchemaAdvisorPlanCommands::Approve { .. }
            | SchemaAdvisorPlanCommands::Dismiss { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum SchemaAdvisorBenchmarkCommands {
    /// List benchmarks for a Schema Advisor plan (Beta)
    List {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,
    },

    /// Get a Schema Advisor benchmark and impact analysis (Beta)
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,

        /// Benchmark ID (from `cloud clickhouse schema-advisor benchmark list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        benchmark_id: String,
    },

    /// Start a benchmark for an approved Schema Advisor plan (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Starts asynchronous impact analysis; pass --wait or poll `next` until `completed`.
  `source` runs on the live service; `ephemeral` restores a temporary service from the latest backup.
  A failed or cancelled run can be started again; a completed one cannot.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the benchmark finishes")))]
    Start {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,

        /// Where to run the benchmark
        #[arg(long, value_name = "TARGET", value_enum)]
        target: SchemaAdvisorBenchmarkTarget,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Cancel a running Schema Advisor benchmark (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Cancellation finishes asynchronously; check `cloud clickhouse schema-advisor benchmark get`.")]
    Cancel {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,

        /// Benchmark ID (from `cloud clickhouse schema-advisor benchmark list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        benchmark_id: String,
    },
}

impl SchemaAdvisorBenchmarkCommands {
    fn is_write(&self) -> bool {
        match self {
            SchemaAdvisorBenchmarkCommands::List { .. }
            | SchemaAdvisorBenchmarkCommands::Get { .. } => false,
            SchemaAdvisorBenchmarkCommands::Start { .. }
            | SchemaAdvisorBenchmarkCommands::Cancel { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum SchemaAdvisorPromotionCommands {
    /// Get a Schema Advisor plan's promotion run (Beta)
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,
    },

    /// Start copying the source table into a candidate table (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Only cutover plans are promoted; apply in-place plans directly with `cloud clickhouse schema-advisor finalization`.
  Starts asynchronous table copy; pass --wait or poll `next` until `completed`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the promotion finishes")))]
    Start {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,

        /// Candidate table selection mode (default: auto)
        #[arg(long, value_name = "MODE", value_enum)]
        candidate: Option<SchemaAdvisorPromotionCandidate>,

        /// Data verification mode (default: rowCount)
        #[arg(long, value_name = "MODE", value_enum)]
        verification: Option<SchemaAdvisorPromotionVerification>,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Cancel a running Schema Advisor promotion (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Cancellation finishes asynchronously; check `cloud clickhouse schema-advisor promotion get`.")]
    Cancel {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,
    },
}

impl SchemaAdvisorPromotionCommands {
    fn is_write(&self) -> bool {
        match self {
            SchemaAdvisorPromotionCommands::Get { .. } => false,
            SchemaAdvisorPromotionCommands::Start { .. }
            | SchemaAdvisorPromotionCommands::Cancel { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum SchemaAdvisorFinalizationCommands {
    /// Get finalization state and SQL for a Schema Advisor plan (Beta)
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,
    },

    /// Apply a Schema Advisor plan to the live table (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Modifies or exchanges the live table; on an applied cutover plan, swaps the tables back.
  Pass --expected-sql with exact `applySql` from `cloud clickhouse schema-advisor finalization get`.")]
    Apply {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,

        /// Exact applySql from `cloud clickhouse schema-advisor finalization get`
        #[arg(long, value_name = "SQL", value_parser = NonEmptyStringValueParser::new())]
        expected_sql: String,
    },

    /// Materialize existing rows for an applied in-place plan (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  In-place plans only, once applied; track progress in `cloud clickhouse schema-advisor finalization get`.
  Pass --expected-sql with exact `materializeSql` from `cloud clickhouse schema-advisor finalization get`.")]
    Materialize {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,

        /// Exact materializeSql from `cloud clickhouse schema-advisor finalization get`
        #[arg(long, value_name = "SQL", value_parser = NonEmptyStringValueParser::new())]
        expected_sql: String,
    },

    /// Drop sandbox tables for a finalized Schema Advisor plan (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Irreversible: drops the plan's sandbox tables once the change is live.
  Pass --expected-sql with exact `cleanupSql` from `cloud clickhouse schema-advisor finalization get`.")]
    Cleanup {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,

        /// Plan ID (from `cloud clickhouse schema-advisor plan list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        plan_id: String,

        /// Exact cleanupSql from `cloud clickhouse schema-advisor finalization get`
        #[arg(long, value_name = "SQL", value_parser = NonEmptyStringValueParser::new())]
        expected_sql: String,
    },
}

impl SchemaAdvisorFinalizationCommands {
    fn is_write(&self) -> bool {
        match self {
            SchemaAdvisorFinalizationCommands::Get { .. } => false,
            SchemaAdvisorFinalizationCommands::Apply { .. }
            | SchemaAdvisorFinalizationCommands::Materialize { .. }
            | SchemaAdvisorFinalizationCommands::Cleanup { .. } => true,
        }
    }
}

impl ReplicaAwareRoutingCommands {
    fn is_write(&self) -> bool {
        match self {
            ReplicaAwareRoutingCommands::Get { .. } => false,
            ReplicaAwareRoutingCommands::Update { .. } => true,
        }
    }
}

impl UpgradeWindowCommands {
    fn is_write(&self) -> bool {
        match self {
            UpgradeWindowCommands::Get { .. } => false,
            UpgradeWindowCommands::Set { .. } | UpgradeWindowCommands::Delete { .. } => true,
        }
    }
}

impl ServiceProfileCommands {
    fn is_write(&self) -> bool {
        match self {
            ServiceProfileCommands::List { .. } => false,
        }
    }
}

impl ServiceSettingsCommands {
    fn is_write(&self) -> bool {
        match self {
            ServiceSettingsCommands::List { .. }
            | ServiceSettingsCommands::Get { .. }
            | ServiceSettingsCommands::Schema { .. } => false,
            ServiceSettingsCommands::Set { .. } | ServiceSettingsCommands::Unset { .. } => true,
        }
    }
}

impl ScalingScheduleCommands {
    fn is_write(&self) -> bool {
        match self {
            ScalingScheduleCommands::Get { .. } => false,
            ScalingScheduleCommands::Set { .. } | ScalingScheduleCommands::Delete { .. } => true,
        }
    }
}

impl ServiceCommands {
    pub fn is_write(&self) -> bool {
        match self {
            ServiceCommands::List { .. } => false,
            ServiceCommands::Get { .. } => false,
            ServiceCommands::Dotenv { .. } => false,
            ServiceCommands::Profile { command } => command.is_write(),
            ServiceCommands::Settings { command } => command.is_write(),
            ServiceCommands::ScalingSchedule { command } => command.is_write(),
            ServiceCommands::Prometheus { .. } => false,
            ServiceCommands::Query { .. } => false,
            ServiceCommands::Client(_) => false,
            ServiceCommands::Create { .. } => true,
            ServiceCommands::Delete { .. } => true,
            ServiceCommands::Start { .. } => true,
            ServiceCommands::Wake { .. } => true,
            ServiceCommands::Stop { .. } => true,
            ServiceCommands::Update { .. } => true,
            ServiceCommands::Scale { .. } => true,
            ServiceCommands::ResetPassword { .. } => true,
            ServiceCommands::QueryEndpoint { command } => match command {
                QueryEndpointCommands::Get { .. } => false,
                QueryEndpointCommands::Create { .. } => true,
                QueryEndpointCommands::Delete { .. } => true,
            },
            ServiceCommands::PrivateEndpoint { command } => match command {
                PrivateEndpointCommands::Create { .. } => true,
                PrivateEndpointCommands::GetConfig { .. } => false,
            },
            ServiceCommands::BackupConfig { command } => command.is_write(),
            ServiceCommands::Snapshot { command } => command.is_write(),
            ServiceCommands::UpgradeWindow { command } => command.is_write(),
            ServiceCommands::ReplicaAwareRouting { command } => command.is_write(),
            ServiceCommands::JwtProvider { command } => command.is_write(),
            ServiceCommands::QueryAdvisor { command } => command.is_write(),
            ServiceCommands::SchemaAdvisor { command } => command.is_write(),
        }
    }

    /// Query Advisor and Schema Advisor routes take no OAuth token (HTTP 401).
    pub fn is_api_key_only(&self) -> bool {
        matches!(
            self,
            ServiceCommands::QueryAdvisor { .. } | ServiceCommands::SchemaAdvisor { .. }
        )
    }
}

const AWS_VPC_ENDPOINT_PREFIX: &str = "vpce-";

/// Clap `value_parser` for flags that add a private endpoint ID.
/// The API accepts arbitrary strings and registers them org-wide, so reject
/// clearly invalid IDs early; removal flags skip this so bogus IDs stay removable.
fn parse_private_endpoint_id_arg(value: &str) -> std::result::Result<String, String> {
    validate_private_endpoint_id(value).map(|()| value.to_string())
}

/// Validate provider-agnostic rules (non-empty, no whitespace) plus AWS `vpce-`
/// format when present. The cloud provider is unknown at parse time, and GCP/Azure
/// IDs have no distinctive prefix to validate further.
fn validate_private_endpoint_id(value: &str) -> std::result::Result<(), String> {
    if value.trim().is_empty() {
        return Err("private endpoint ID must not be empty".to_string());
    }
    if value.chars().any(char::is_whitespace) {
        return Err(format!(
            "invalid private endpoint ID '{value}': IDs cannot contain whitespace \
             (pass each endpoint ID as its own flag value)"
        ));
    }
    // Azure Resource IDs are `/`-rooted paths whose resource name can contain `vpce-`.
    if value.starts_with('/') {
        return Ok(());
    }
    if value.to_ascii_lowercase().contains(AWS_VPC_ENDPOINT_PREFIX)
        && !is_aws_vpc_endpoint_id(value)
    {
        return Err(format!(
            "invalid AWS VPC endpoint ID '{value}': expected exactly '{AWS_VPC_ENDPOINT_PREFIX}' \
             followed by 8 or 17 lowercase hex characters (for example vpce-0123456789abcdef0). GCP \
             uses the numeric Private Service Connect connection ID and Azure the private \
             endpoint Resource ID or resourceGuid"
        ));
    }
    Ok(())
}

/// AWS uses 8 (legacy) or 17 (current) lowercase hex chars after `vpce-`.
fn is_aws_vpc_endpoint_id(value: &str) -> bool {
    let Some(suffix) = value.strip_prefix(AWS_VPC_ENDPOINT_PREFIX) else {
        return false;
    };
    matches!(suffix.len(), 8 | 17)
        && suffix
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 'a'..='f'))
}

#[cfg(test)]
mod tests {
    #[test]
    fn primary_json_file_argument_contract() {
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "clickhouse",
                "settings",
                "set",
                "--clickhouse",
                "svc-1",
            ],
            "settings_file",
            &["settings-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "clickhouse",
                "scaling-schedule",
                "set",
                "--clickhouse",
                "svc-1",
            ],
            "file",
            &[],
        );
    }

    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::cli::CloudCommands;
    use clap::Parser;

    fn parse_service(args: &[&str]) -> crate::cloud::cli::ServiceCommands {
        let cli = Cli::try_parse_from(args).expect("parse");
        let Commands::Cloud(cloud_args) = cli.command else {
            panic!("expected cloud command");
        };
        crate::cloud::cli::tests::assert_org_selector(&cloud_args, args);
        let CloudCommands::Service { command } = cloud_args.command else {
            panic!("expected service command");
        };
        command
    }

    fn assert_write(args: &[&str], expected: bool) {
        let cli = Cli::try_parse_from(args).expect("parse");
        let Commands::Cloud(cloud_args) = cli.command else {
            panic!("expected cloud command");
        };
        assert!(matches!(&cloud_args.command, CloudCommands::Service { .. }));
        assert_eq!(
            cloud_args.command.is_write_command(),
            expected,
            "wrong classification for: {}",
            args.join(" ")
        );
    }

    #[test]
    fn parses_service_create_defaults() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "create",
            "--name",
            "default-service",
        ]);
        let crate::cloud::cli::ServiceCommands::Create {
            name,
            provider,
            region,
            min_replica_memory_gb,
            max_replica_memory_gb,
            num_replicas,
            min_replicas,
            max_replicas,
            autoscaling_mode,
            idle_scaling,
            idle_timeout_minutes,
            ip_allow,
            backup_id,
            backup_encryption_config,
            release_channel,
            data_warehouse_id,
            data_warehouse_name,
            readonly,
            enable_tde,
            compliance_type,
            profile,
            byoc_id,
            tag,
            enable_endpoint,
            disable_endpoint,
            private_preview_terms_checked,
            enable_core_dumps,
            deletion_protection,
            dotenv,
            wait,
        } = command
        else {
            panic!("expected service create");
        };

        assert!(dotenv.is_none());
        assert_eq!(wait, WaitArgs::default(), "create returns on acceptance");
        assert!(!deletion_protection);
        assert_eq!(name, "default-service");
        assert_eq!(provider, "aws");
        assert_eq!(region, "us-east-1");
        assert!(min_replica_memory_gb.is_none());
        assert!(max_replica_memory_gb.is_none());
        assert!(num_replicas.is_none());
        assert!(min_replicas.is_none());
        assert!(max_replicas.is_none());
        assert!(autoscaling_mode.is_none());
        assert!(idle_scaling.is_none());
        assert!(idle_timeout_minutes.is_none());
        assert!(ip_allow.is_empty());
        assert!(backup_id.is_none());
        assert!(backup_encryption_config.is_none());
        assert!(release_channel.is_none());
        assert!(data_warehouse_id.is_none());
        assert!(data_warehouse_name.is_none());
        assert!(!readonly);
        assert!(!enable_tde);
        assert!(compliance_type.is_none());
        assert!(profile.is_none());
        assert!(byoc_id.is_none());
        assert!(tag.is_empty());
        assert!(enable_endpoint.is_empty());
        assert!(disable_endpoint.is_empty());
        assert!(!private_preview_terms_checked);
        assert!(enable_core_dumps.is_none());
    }

    #[test]
    fn parses_service_create_maximal_vertical_flags() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "create",
            "--name",
            "maximal-service",
            "--provider",
            "azure",
            "--region",
            "eastus",
            "--min-replica-memory-gb",
            "16",
            "--max-replica-memory-gb",
            "32",
            "--num-replicas",
            "3",
            "--autoscaling-mode",
            "vertical",
            "--idle-scaling",
            "false",
            "--idle-timeout-minutes",
            "10",
            "--ip-allow",
            "10.0.0.0/8=office",
            "--ip-allow",
            "198.51.100.0/24=\u{6771}\u{4eac}",
            "--backup-id",
            "backup-1",
            "--backup-encryption-config",
            "-",
            "--release-channel",
            "fast",
            "--data-warehouse-id",
            "dw-1",
            "--readonly",
            "--enable-tde",
            "--compliance-type",
            "pci",
            "--profile",
            "v1-highmem-xs",
            "--byoc-id",
            "byoc-1",
            "--tag",
            "env=prod",
            "--tag",
            "team=analytics",
            "--enable-endpoint",
            "mysql",
            "--disable-endpoint",
            "mysql",
            "--private-preview-terms-checked",
            "--enable-core-dumps",
            "false",
            "--deletion-protection",
            "--org",
            "org-1",
        ]);
        let crate::cloud::cli::ServiceCommands::Create {
            name,
            provider,
            region,
            min_replica_memory_gb,
            max_replica_memory_gb,
            num_replicas,
            autoscaling_mode,
            idle_scaling,
            idle_timeout_minutes,
            ip_allow,
            backup_id,
            backup_encryption_config,
            release_channel,
            data_warehouse_id,
            readonly,
            enable_tde,
            compliance_type,
            profile,
            byoc_id,
            tag,
            enable_endpoint,
            disable_endpoint,
            private_preview_terms_checked,
            enable_core_dumps,
            deletion_protection,
            ..
        } = command
        else {
            panic!("expected service create");
        };

        assert_eq!(name, "maximal-service");
        assert_eq!(provider, "azure");
        assert_eq!(region, "eastus");
        assert_eq!(min_replica_memory_gb, Some(16));
        assert_eq!(max_replica_memory_gb, Some(32));
        assert_eq!(num_replicas, Some(3));
        assert_eq!(autoscaling_mode.as_deref(), Some("vertical"));
        assert_eq!(idle_scaling, Some(false));
        assert_eq!(idle_timeout_minutes, Some(10));
        assert_eq!(
            ip_allow,
            vec!["10.0.0.0/8=office", "198.51.100.0/24=\u{6771}\u{4eac}"]
        );
        assert_eq!(backup_id.as_deref(), Some("backup-1"));
        assert_eq!(backup_encryption_config.as_deref(), Some("-"));
        assert_eq!(release_channel.as_deref(), Some("fast"));
        assert_eq!(data_warehouse_id.as_deref(), Some("dw-1"));
        assert!(readonly);
        assert!(enable_tde);
        assert_eq!(compliance_type.as_deref(), Some("pci"));
        assert_eq!(profile.as_deref(), Some("v1-highmem-xs"));
        assert_eq!(byoc_id.as_deref(), Some("byoc-1"));
        assert_eq!(tag, vec!["env=prod", "team=analytics"]);
        assert_eq!(enable_endpoint, vec!["mysql"]);
        assert_eq!(disable_endpoint, vec!["mysql"]);
        assert!(private_preview_terms_checked);
        assert_eq!(enable_core_dumps, Some(false));
        assert!(deletion_protection);
    }

    #[test]
    fn parses_service_create_dynamic_byoc_profile_flags() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "create",
            "--name",
            "byoc-service",
            "--profile",
            "v1-standard-byoc-4",
            "--byoc-id",
            "byoc-1",
            "--min-replica-memory-gb",
            "48",
            "--max-replica-memory-gb",
            "48",
        ]);
        let ServiceCommands::Create {
            profile,
            byoc_id,
            min_replica_memory_gb,
            max_replica_memory_gb,
            ..
        } = command
        else {
            panic!("expected service create");
        };
        assert_eq!(profile.as_deref(), Some("v1-standard-byoc-4"));
        assert_eq!(byoc_id.as_deref(), Some("byoc-1"));
        assert_eq!(min_replica_memory_gb, Some(48));
        assert_eq!(max_replica_memory_gb, Some(48));
    }

    #[test]
    fn parses_service_list_filters_and_org_id() {
        let command = parse_service(&["clickhousectl", "cloud", "clickhouse", "list"]);
        let crate::cloud::cli::ServiceCommands::List { filter } = command else {
            panic!("expected service list");
        };

        assert!(filter.is_empty());

        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "list",
            "--filter",
            "tag:env=prod",
            "--filter",
            "tag:team=analytics",
            "--org",
            "org-1",
        ]);
        let crate::cloud::cli::ServiceCommands::List { filter } = command else {
            panic!("expected service list");
        };

        assert_eq!(filter, vec!["tag:env=prod", "tag:team=analytics"]);
    }

    #[test]
    fn service_list_tag_filters_preserve_api_grammar() {
        for value in ["tag:env=prod", "tag:active", "tag:empty=", "tag:expr=a=b"] {
            let command = parse_service(&[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "list",
                "--filter",
                value,
            ]);
            let ServiceCommands::List { filter, .. } = command else {
                panic!("expected service list");
            };
            assert_eq!(filter, [value]);
        }
        for value in [
            "garbage",
            "state=running",
            "env=prod",
            "tag:",
            "tag:=x",
            "tag: =x",
        ] {
            let error = Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickhouse",
                "list",
                "--filter",
                value,
            ])
            .err()
            .expect("malformed filter must fail");
            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        }
    }

    #[test]
    fn parses_service_dotenv_selector_and_local_flag() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "dotenv",
            "--clickhouse",
            "svc-1",
            "--org",
            "org-1",
        ]);
        assert!(!command.is_write());
        let ServiceCommands::Dotenv { service, local } = command else {
            panic!("expected service dotenv");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert!(!local);

        let command = parse_service(&["clickhousectl", "cloud", "clickhouse", "dotenv", "--local"]);
        let ServiceCommands::Dotenv { service, local } = command else {
            panic!("expected service dotenv");
        };
        assert!(service.clickhouse.is_none());
        assert!(local);
    }

    #[test]
    fn parses_service_create_data_warehouse_name_bounds_and_conflicts() {
        let create = [
            "clickhousectl",
            "cloud",
            "clickhouse",
            "create",
            "--name",
            "svc",
        ];
        let at_limit = "\u{00e9}".repeat(50);
        for name in ["w", "Analytics warehouse", at_limit.as_str()] {
            let mut args = create.to_vec();
            args.extend(["--data-warehouse-name", name]);
            let ServiceCommands::Create {
                data_warehouse_name,
                ..
            } = parse_service(&args)
            else {
                panic!("expected service create");
            };
            assert_eq!(data_warehouse_name.as_deref(), Some(name));
        }

        let over_limit = "w".repeat(51);
        for name in ["", over_limit.as_str()] {
            let mut args = create.to_vec();
            args.extend(["--data-warehouse-name", name]);
            let error = Cli::try_parse_from(args)
                .err()
                .expect("out-of-range warehouse name must fail");
            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        }

        for flags in [vec!["--data-warehouse-id", "dw-1"], vec!["--readonly"]] {
            let mut args = create.to_vec();
            args.extend(["--data-warehouse-name", "w"]);
            args.extend(flags.iter().copied());
            let error = Cli::try_parse_from(args)
                .err()
                .expect("a new warehouse name conflicts with joining one");
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
            assert!(error.to_string().contains(flags[0]));
        }
    }

    #[test]
    fn parses_service_create_dotenv_with_and_without_a_file() {
        for (flags, expected) in [
            (vec!["--dotenv"], ".env"),
            (vec!["--dotenv", ".env.local"], ".env.local"),
            (vec!["--dotenv=config/app.env"], "config/app.env"),
            (vec!["--dotenv", "--org", "org-1"], ".env"),
        ] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "clickhouse",
                "create",
                "--name",
                "svc",
            ];
            args.extend(flags);
            let ServiceCommands::Create { dotenv, .. } = parse_service(&args) else {
                panic!("expected service create");
            };
            assert_eq!(dotenv.as_deref(), Some(std::path::Path::new(expected)));
        }

        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "create",
            "--name",
            "svc",
            "--dotenv",
            "a.env",
            "--dotenv",
            "b.env",
        ])
        .err()
        .expect("--dotenv is not repeatable");
        assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn parses_service_profile_list_region_or_byoc_flags() {
        for (flags, expected_region, expected_byoc) in [
            (vec!["--region", "eu-west-1"], Some("eu-west-1"), None),
            (vec!["--byoc-id", "byoc-1"], None, Some("byoc-1")),
            (
                vec!["--region", "eu-west-1", "--byoc-id", "byoc-1"],
                Some("eu-west-1"),
                Some("byoc-1"),
            ),
        ] {
            let mut args = vec!["clickhousectl", "cloud", "clickhouse", "profile", "list"];
            args.extend(flags);
            let command = parse_service(&args);
            assert!(!command.is_write());
            let ServiceCommands::Profile {
                command: ServiceProfileCommands::List { region, byoc_id },
            } = command
            else {
                panic!("expected service profile list");
            };
            assert_eq!(region.as_deref(), expected_region);
            assert_eq!(byoc_id.as_deref(), expected_byoc);
        }

        let error =
            Cli::try_parse_from(["clickhousectl", "cloud", "clickhouse", "profile", "list"])
                .err()
                .expect("missing both region and BYOC should fail");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    fn jwt_provider_command(args: &[&str]) -> JwtProviderCommands {
        let mut full = vec!["clickhousectl", "cloud", "clickhouse", "jwt-provider"];
        full.extend(args);
        let ServiceCommands::JwtProvider { command } = parse_service(&full) else {
            panic!("expected service jwt-provider");
        };
        command
    }

    #[test]
    fn parses_jwt_provider_create_with_every_flag_and_classifies_writes() {
        let command = jwt_provider_command(&[
            "create",
            "--clickhouse",
            "svc-1",
            "--name",
            "okta",
            "--issuer",
            "https://auth.example.com",
            "--audience",
            "analytics",
            "--jwks-url",
            "https://auth.example.com/jwks.json",
            "--roles-claim",
            "clickhouse:roles",
            "--org",
            "org-1",
        ]);
        assert!(command.is_write());
        let JwtProviderCommands::Create {
            service,
            name,
            issuer,
            audience,
            jwks_url,
            roles_claim,
        } = command
        else {
            panic!("expected jwt-provider create");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(name, "okta");
        assert_eq!(issuer, "https://auth.example.com");
        assert_eq!(audience, "analytics");
        assert_eq!(jwks_url, "https://auth.example.com/jwks.json");
        assert_eq!(roles_claim.as_deref(), Some("clickhouse:roles"));

        for (args, write) in [
            (vec!["list", "--clickhouse", "svc-1"], false),
            (vec!["get", "--jwt-provider", "okta"], false),
            (vec!["delete", "--jwt-provider", "okta"], true),
            (
                vec![
                    "update",
                    "--jwt-provider",
                    "okta",
                    "--issuer",
                    "i",
                    "--audience",
                    "a",
                    "--jwks-url",
                    "u",
                ],
                true,
            ),
        ] {
            let mut full = vec!["clickhousectl", "cloud", "clickhouse", "jwt-provider"];
            full.extend(args);
            assert_write(&full, write);
        }
    }

    #[test]
    fn jwt_provider_update_roles_claim_is_optional() {
        let JwtProviderCommands::Update { roles_claim, .. } = jwt_provider_command(&[
            "update",
            "--jwt-provider",
            "okta",
            "--issuer",
            "i",
            "--audience",
            "a",
            "--jwks-url",
            "u",
        ]) else {
            panic!("expected jwt-provider update");
        };
        assert!(roles_claim.is_none());
    }

    #[test]
    fn jwt_provider_configuration_flags_reject_empty_values() {
        for flag in ["--issuer", "--audience", "--jwks-url", "--roles-claim"] {
            for (action, key) in [("create", "--name"), ("update", "--jwt-provider")] {
                let mut args = vec![
                    "clickhousectl",
                    "cloud",
                    "clickhouse",
                    "jwt-provider",
                    action,
                    key,
                    "okta",
                    "--issuer",
                    "i",
                    "--audience",
                    "a",
                    "--jwks-url",
                    "u",
                ];
                if let Some(position) = args.iter().position(|arg| *arg == flag) {
                    args[position + 1] = "";
                } else {
                    args.extend([flag, ""]);
                }
                let error = Cli::try_parse_from(&args)
                    .err()
                    .unwrap_or_else(|| panic!("empty {flag} on {action} should fail"));
                assert_eq!(error.kind(), clap::error::ErrorKind::InvalidValue);
            }
        }
    }

    #[test]
    fn jwt_provider_targets_take_the_service_from_the_pin_and_require_the_provider() {
        for action in ["get", "delete"] {
            let command = jwt_provider_command(&[action, "--jwt-provider", "okta"]);
            let (JwtProviderCommands::Get { target } | JwtProviderCommands::Delete { target }) =
                command
            else {
                panic!("expected jwt-provider {action}");
            };
            assert!(target.service.clickhouse.is_none());
            assert_eq!(target.jwt_provider, "okta");

            let error = Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickhouse",
                "jwt-provider",
                action,
                "--clickhouse",
                "svc-1",
            ])
            .err()
            .unwrap();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
        }
    }

    #[test]
    fn jwt_provider_names_outside_the_documented_alphabet_are_rejected() {
        let config = ["--issuer", "i", "--audience", "a", "--jwks-url", "u"];
        for (action, key, rest) in [
            ("get", "--jwt-provider", &[][..]),
            ("create", "--name", &config[..]),
        ] {
            for provider_name in ["..", "a/b", "Okta", "okta_1", "a?b"] {
                let error = Cli::try_parse_from(
                    ["clickhousectl", "cloud", "clickhouse", "jwt-provider"]
                        .into_iter()
                        .chain([action, key, provider_name])
                        .chain(rest.iter().copied()),
                )
                .err()
                .unwrap_or_else(|| panic!("{action} {provider_name}"));
                assert_eq!(
                    error.kind(),
                    clap::error::ErrorKind::ValueValidation,
                    "{action} {provider_name}"
                );
                assert!(error.to_string().contains(key), "{error}");
            }
        }
        let JwtProviderCommands::Get { target } =
            jwt_provider_command(&["get", "--jwt-provider", "okta-2"])
        else {
            panic!("expected jwt-provider get");
        };
        assert_eq!(target.jwt_provider, "okta-2");
    }

    #[test]
    fn parses_scaling_schedule_commands_and_classifies_writes() {
        let get = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "scaling-schedule",
            "get",
            "--clickhouse",
            "svc-1",
        ]);
        let ServiceCommands::ScalingSchedule {
            command: ScalingScheduleCommands::Get { service },
        } = get
        else {
            panic!("expected scaling schedule get");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));

        let set = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "scaling-schedule",
            "set",
            "--clickhouse",
            "svc-1",
            "--file",
            "-",
            "--org",
            "org-1",
        ]);
        let ServiceCommands::ScalingSchedule {
            command: ScalingScheduleCommands::Set { service, file },
        } = set
        else {
            panic!("expected scaling schedule set");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(file, "-");

        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "scaling-schedule",
                "get",
                "--clickhouse",
                "svc-1",
            ],
            false,
        );
        for leaf in ["set", "delete"] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "clickhouse",
                "scaling-schedule",
                leaf,
                "--clickhouse",
                "svc-1",
            ];
            if leaf == "set" {
                args.extend(["--file", "schedule.json"]);
            }
            assert_write(&args, true);
        }
    }

    #[test]
    fn scaling_schedule_set_requires_file() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "scaling-schedule",
            "set",
            "--clickhouse",
            "svc-1",
        ])
        .err()
        .expect("missing --file should fail");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn parses_upgrade_window_commands_and_classifies_writes() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "upgrade-window",
            "set",
            "--clickhouse",
            "svc-1",
            "--weekday",
            "3",
            "--start-hour",
            "12",
            "--org",
            "org-1",
        ]);
        let ServiceCommands::UpgradeWindow {
            command:
                UpgradeWindowCommands::Set {
                    service,
                    weekday,
                    start_hour,
                },
        } = command
        else {
            panic!("expected upgrade-window set");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(weekday, 3);
        assert_eq!(start_hour, "12");

        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "upgrade-window",
                "get",
                "--clickhouse",
                "svc-1",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "upgrade-window",
                "set",
                "--clickhouse",
                "svc-1",
                "--weekday",
                "0",
                "--start-hour",
                "0",
            ],
            true,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "upgrade-window",
                "delete",
                "--clickhouse",
                "svc-1",
            ],
            true,
        );
    }

    #[test]
    fn parses_replica_aware_routing_commands_and_classifies_writes() {
        let base = [
            "clickhousectl",
            "cloud",
            "clickhouse",
            "replica-aware-routing",
        ];
        let parse_update = |flags: &[&str]| {
            let mut args = base.to_vec();
            args.extend(["update", "--clickhouse", "svc-1"]);
            args.extend(flags);
            match parse_service(&args) {
                ServiceCommands::ReplicaAwareRouting {
                    command:
                        ReplicaAwareRoutingCommands::Update {
                            service,
                            http_enabled,
                            native_enabled,
                        },
                } => {
                    assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
                    (http_enabled, native_enabled)
                }
                _ => panic!("expected replica-aware-routing update"),
            }
        };
        assert_eq!(
            parse_update(&["--http-enabled", "true"]),
            (Some(true), None)
        );
        assert_eq!(
            parse_update(&["--native-enabled", "false"]),
            (None, Some(false))
        );
        assert_eq!(
            parse_update(&["--http-enabled", "false", "--native-enabled", "true"]),
            (Some(false), Some(true))
        );

        let ServiceCommands::ReplicaAwareRouting {
            command: ReplicaAwareRoutingCommands::Get { service },
        } = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "replica-aware-routing",
            "get",
            "--clickhouse",
            "analytics",
        ])
        else {
            panic!("expected replica-aware-routing get");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("analytics"));

        let mut get = base.to_vec();
        get.extend(["get", "--clickhouse", "svc-1"]);
        assert_write(&get, false);
        let mut update = base.to_vec();
        update.extend([
            "update",
            "--clickhouse",
            "svc-1",
            "--native-enabled",
            "true",
        ]);
        assert_write(&update, true);
    }

    #[test]
    fn replica_aware_routing_update_requires_a_change_and_boolean_values() {
        let base = [
            "clickhousectl",
            "cloud",
            "clickhouse",
            "replica-aware-routing",
            "update",
            "--clickhouse",
            "svc-1",
        ];
        let error = Cli::try_parse_from(base)
            .err()
            .expect("no change should fail");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
        for flag in ["--http-enabled", "--native-enabled"] {
            let mut args = base.to_vec();
            args.extend([flag, "yes"]);
            let error = Cli::try_parse_from(args)
                .err()
                .expect("non-bool should fail");
            assert_eq!(error.kind(), clap::error::ErrorKind::InvalidValue);
            let mut args = base.to_vec();
            args.push(flag);
            assert!(Cli::try_parse_from(args).is_err(), "{flag} needs a value");
        }
    }

    #[test]
    fn upgrade_window_set_rejects_missing_and_out_of_range_values() {
        for args in [
            vec![
                "clickhousectl",
                "cloud",
                "clickhouse",
                "upgrade-window",
                "set",
                "--clickhouse",
                "svc-1",
                "--start-hour",
                "6",
            ],
            vec![
                "clickhousectl",
                "cloud",
                "clickhouse",
                "upgrade-window",
                "set",
                "--clickhouse",
                "svc-1",
                "--weekday",
                "2",
            ],
        ] {
            let error = Cli::try_parse_from(args).err().expect("should fail");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
        }

        for (flag, value) in [
            ("--weekday", "7"),
            ("--weekday", "-1"),
            ("--start-hour", "3"),
        ] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "clickhouse",
                "upgrade-window",
                "set",
                "--clickhouse",
                "svc-1",
                "--weekday",
                "2",
                "--start-hour",
                "6",
            ];
            let index = args.iter().position(|arg| *arg == flag).unwrap() + 1;
            args[index] = value;
            let error = Cli::try_parse_from(args).err().expect("should fail");
            assert!(matches!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation | clap::error::ErrorKind::InvalidValue
            ));
        }
    }

    #[test]
    fn parses_service_body_command_defaults() {
        let update = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "update",
            "--clickhouse",
            "svc-1",
        ]);
        let crate::cloud::cli::ServiceCommands::Update {
            name,
            add_ip_allow,
            remove_ip_allow,
            add_private_endpoint_id,
            remove_private_endpoint_id,
            release_channel,
            enable_endpoint,
            disable_endpoint,
            transparent_data_encryption_key_id,
            add_tag,
            remove_tag,
            enable_core_dumps,
            ..
        } = update
        else {
            panic!("expected service update");
        };
        assert!(name.is_none());
        assert!(add_ip_allow.is_empty());
        assert!(remove_ip_allow.is_empty());
        assert!(add_private_endpoint_id.is_empty());
        assert!(remove_private_endpoint_id.is_empty());
        assert!(release_channel.is_none());
        assert!(enable_endpoint.is_empty());
        assert!(disable_endpoint.is_empty());
        assert!(transparent_data_encryption_key_id.is_none());
        assert!(add_tag.is_empty());
        assert!(remove_tag.is_empty());
        assert!(enable_core_dumps.is_none());

        let scale = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "scale",
            "--clickhouse",
            "svc-1",
        ]);
        let crate::cloud::cli::ServiceCommands::Scale {
            min_replica_memory_gb,
            max_replica_memory_gb,
            num_replicas,
            min_replicas,
            max_replicas,
            autoscaling_mode,
            idle_scaling,
            idle_timeout_minutes,
            profile,
            ..
        } = scale
        else {
            panic!("expected service scale");
        };
        assert!(min_replica_memory_gb.is_none());
        assert!(max_replica_memory_gb.is_none());
        assert!(num_replicas.is_none());
        assert!(min_replicas.is_none());
        assert!(max_replicas.is_none());
        assert!(autoscaling_mode.is_none());
        assert!(idle_scaling.is_none());
        assert!(idle_timeout_minutes.is_none());
        assert!(profile.is_none());

        let reset = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "reset-password",
            "--clickhouse",
            "svc-1",
        ]);
        let crate::cloud::cli::ServiceCommands::ResetPassword {
            new_password_hash,
            new_double_sha1_hash,
            ..
        } = reset
        else {
            panic!("expected service reset-password");
        };
        assert!(new_password_hash.is_none());
        assert!(new_double_sha1_hash.is_none());

        let query_endpoint = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query-endpoint",
            "create",
            "--clickhouse",
            "svc-1",
            "--role",
            "sql_console_read_only",
        ]);
        let crate::cloud::cli::ServiceCommands::QueryEndpoint { command } = query_endpoint else {
            panic!("expected query-endpoint command");
        };
        let crate::cloud::services::QueryEndpointCommands::Create {
            role,
            open_api_key,
            allowed_origins,
            replace_open_api_keys,
            ..
        } = command
        else {
            panic!("expected query-endpoint create");
        };
        assert_eq!(role, ["sql_console_read_only"]);
        assert!(!replace_open_api_keys);
        assert!(open_api_key.is_empty());
        assert!(allowed_origins.is_none());

        let private_endpoint = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "private-endpoint",
            "create",
            "--clickhouse",
            "svc-1",
            "--endpoint-id",
            "vpce-0123456789abcdef0",
        ]);
        let crate::cloud::cli::ServiceCommands::PrivateEndpoint { command } = private_endpoint
        else {
            panic!("expected private-endpoint command");
        };
        let crate::cloud::services::PrivateEndpointCommands::Create { description, .. } = command
        else {
            panic!("expected private-endpoint create");
        };
        assert!(description.is_none());
    }

    #[test]
    fn rejects_service_query_json_with_explicit_format() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query",
            "--clickhouse",
            "svc-1",
            "--query",
            "SELECT 1",
            "--json",
            "--format",
            "CSV",
        ])
        .err()
        .expect("--json and --format should conflict");
        assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        assert!(error.to_string().contains("--json"));
        assert!(error.to_string().contains("--format"));
    }

    #[test]
    fn parses_service_update_ga_patch_flags() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "update",
            "--clickhouse",
            "svc-1",
            "--add-ip-allow",
            "198.51.100.0/24=office",
            "--remove-ip-allow",
            "0.0.0.0/0",
            "--add-private-endpoint-id",
            "pe-1",
            "--remove-private-endpoint-id",
            "pe-2",
            "--release-channel",
            "fast",
            "--enable-endpoint",
            "mysql",
            "--add-tag",
            "env=prod",
            "--enable-core-dumps",
            "true",
        ]);
        let ServiceCommands::Update {
            service,
            add_ip_allow,
            remove_ip_allow,
            add_private_endpoint_id,
            remove_private_endpoint_id,
            release_channel,
            enable_endpoint,
            add_tag,
            enable_core_dumps,
            ..
        } = command
        else {
            panic!("expected service update");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(add_ip_allow, vec!["198.51.100.0/24=office"]);
        assert_eq!(remove_ip_allow, vec!["0.0.0.0/0"]);
        assert_eq!(add_private_endpoint_id, vec!["pe-1"]);
        assert_eq!(remove_private_endpoint_id, vec!["pe-2"]);
        assert_eq!(release_channel.as_deref(), Some("fast"));
        assert_eq!(enable_endpoint, vec!["mysql"]);
        assert_eq!(add_tag, vec!["env=prod"]);
        assert_eq!(enable_core_dumps, Some(true));
    }

    #[test]
    fn parses_service_update_maximal_and_repeatable_add_flags() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "update",
            "--clickhouse",
            "svc-1",
            "--new-name",
            "renamed",
            "--add-ip-allow",
            "10.0.0.0/8=office",
            "--add-ip-allow",
            "198.51.100.0/24=\u{6771}\u{4eac}",
            "--remove-ip-allow",
            "0.0.0.0/0",
            "--add-private-endpoint-id",
            "pe-1",
            "--add-private-endpoint-id",
            "pe-2",
            "--remove-private-endpoint-id",
            "pe-3",
            "--release-channel",
            "slow",
            "--enable-endpoint",
            "mysql",
            "--disable-endpoint",
            "mysql",
            "--transparent-data-encryption-key-id",
            "tde-1",
            "--add-tag",
            "env=prod",
            "--add-tag",
            "team=analytics",
            "--enable-core-dumps",
            "false",
            "--deletion-protection",
            "false",
            "--org",
            "org-1",
        ]);
        let crate::cloud::cli::ServiceCommands::Update {
            service,
            name,
            add_ip_allow,
            remove_ip_allow,
            add_private_endpoint_id,
            remove_private_endpoint_id,
            release_channel,
            enable_endpoint,
            disable_endpoint,
            transparent_data_encryption_key_id,
            add_tag,
            remove_tag,
            enable_core_dumps,
            deletion_protection,
        } = command
        else {
            panic!("expected service update");
        };

        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(deletion_protection, Some(false));
        assert_eq!(name.as_deref(), Some("renamed"));
        assert_eq!(
            add_ip_allow,
            vec!["10.0.0.0/8=office", "198.51.100.0/24=\u{6771}\u{4eac}"]
        );
        assert_eq!(remove_ip_allow, vec!["0.0.0.0/0"]);
        assert_eq!(add_private_endpoint_id, vec!["pe-1", "pe-2"]);
        assert_eq!(remove_private_endpoint_id, vec!["pe-3"]);
        assert_eq!(release_channel.as_deref(), Some("slow"));
        assert_eq!(enable_endpoint, vec!["mysql"]);
        assert_eq!(disable_endpoint, vec!["mysql"]);
        assert_eq!(transparent_data_encryption_key_id.as_deref(), Some("tde-1"));
        assert_eq!(add_tag, vec!["env=prod", "team=analytics"]);
        assert!(remove_tag.is_empty());
        assert_eq!(enable_core_dumps, Some(false));
    }

    #[test]
    fn parses_service_update_repeatable_tag_removals_with_other_removals() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "update",
            "--clickhouse",
            "svc-1",
            "--remove-tag",
            "legacy",
            "--remove-tag",
            "owner=former-team",
            "--remove-ip-allow",
            "10.0.0.0/8",
            "--remove-private-endpoint-id",
            "pe-1",
        ]);
        let ServiceCommands::Update {
            add_tag,
            remove_tag,
            remove_ip_allow,
            remove_private_endpoint_id,
            ..
        } = command
        else {
            panic!("expected service update");
        };

        assert!(add_tag.is_empty());
        assert_eq!(remove_tag, vec!["legacy", "owner=former-team"]);
        assert_eq!(remove_ip_allow, vec!["10.0.0.0/8"]);
        assert_eq!(remove_private_endpoint_id, vec!["pe-1"]);
    }

    #[test]
    fn rejects_combining_service_update_tag_additions_and_removals() {
        for (first_flag, first_value, second_flag, second_value) in [
            ("--add-tag", "env=prod", "--remove-tag", "env=prod"),
            ("--remove-tag", "env=prod", "--add-tag", "env=prod"),
            ("--add-tag", "env=prod", "--remove-tag", "env=staging"),
            ("--remove-tag", "env=staging", "--add-tag", "env=prod"),
            ("--add-tag", "env=prod", "--remove-tag", "team=analytics"),
            ("--remove-tag", "team=analytics", "--add-tag", "env=prod"),
            ("--add-tag", "env", "--remove-tag", "team"),
            ("--remove-tag", "team", "--add-tag", "env"),
        ] {
            let error = Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickhouse",
                "update",
                "--clickhouse",
                "svc-1",
                first_flag,
                first_value,
                second_flag,
                second_value,
            ])
            .err()
            .expect("mixed tag operations must conflict");

            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ArgumentConflict,
                "{first_flag} {first_value} followed by {second_flag} {second_value}"
            );
        }
    }

    #[test]
    fn rejects_service_create_horizontal_vertical_mix() {
        assert!(
            Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickhouse",
                "create",
                "--name",
                "s",
                "--min-replicas",
                "2",
                "--max-replicas",
                "8",
                "--num-replicas",
                "3",
            ])
            .is_err()
        );
    }

    #[test]
    fn rejects_service_create_invalid_autoscaling_mode() {
        assert!(
            Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickhouse",
                "create",
                "--name",
                "s",
                "--min-replicas",
                "2",
                "--max-replicas",
                "8",
                "--autoscaling-mode",
                "turbo",
            ])
            .is_err()
        );
    }

    #[test]
    fn parses_service_scale_switch_to_vertical_in_one_call() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "scale",
            "--clickhouse",
            "svc-1",
            "--autoscaling-mode",
            "vertical",
            "--num-replicas",
            "3",
            "--min-replica-memory-gb",
            "8",
            "--max-replica-memory-gb",
            "32",
            "--idle-scaling",
            "false",
            "--idle-timeout-minutes",
            "15",
            "--profile",
            "v1-highmem-s",
            "--org",
            "org-1",
        ]);
        let ServiceCommands::Scale {
            autoscaling_mode,
            num_replicas,
            min_replica_memory_gb,
            max_replica_memory_gb,
            min_replicas,
            max_replicas,
            idle_scaling,
            idle_timeout_minutes,
            profile,
            ..
        } = command
        else {
            panic!("expected service scale");
        };
        assert_eq!(autoscaling_mode.as_deref(), Some("vertical"));
        assert_eq!(num_replicas, Some(3));
        assert_eq!(min_replica_memory_gb, Some(8));
        assert_eq!(max_replica_memory_gb, Some(32));
        assert!(min_replicas.is_none());
        assert!(max_replicas.is_none());
        assert_eq!(idle_scaling, Some(false));
        assert_eq!(idle_timeout_minutes, Some(15));
        assert_eq!(profile.as_deref(), Some("v1-highmem-s"));
    }

    #[test]
    fn rejects_service_scale_num_replicas_with_replica_band() {
        assert!(
            Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickhouse",
                "scale",
                "--clickhouse",
                "svc-1",
                "--num-replicas",
                "3",
                "--min-replicas",
                "2",
                "--max-replicas",
                "8",
            ])
            .is_err()
        );
    }

    #[test]
    fn parses_service_client_options() {
        let base = ["clickhousectl", "cloud", "clickhouse", "client"];
        let parse_client = |extra: &[&str]| {
            let args: Vec<&str> = base.iter().chain(extra).copied().collect();
            let crate::cloud::cli::ServiceCommands::Client(client) = parse_service(&args) else {
                panic!("expected service client");
            };
            client
        };

        let client = parse_client(&["--clickhouse", "svc-1"]);
        assert_eq!(client.service.clickhouse.as_deref(), Some("svc-1"));
        assert!(client.version.is_none());
        assert!(client.query.is_empty());
        assert!(client.args.is_empty());
        assert_write(&[&base[..], &["--clickhouse", "svc-1"]].concat(), false);

        let client = parse_client(&[
            "-v",
            "25.12",
            "-q",
            "SELECT 1",
            "--query",
            "SELECT 2",
            "--org",
            "org-1",
            "--",
            "--format",
            "CSV",
            "--host",
            "elsewhere",
        ]);
        assert!(client.service.clickhouse.is_none());
        assert_eq!(
            client
                .version
                .map(|version| version.into_spec().to_string()),
            Some("25.12".to_string())
        );
        assert_eq!(client.query, ["SELECT 1", "SELECT 2"]);
        assert_eq!(client.args, ["--format", "CSV", "--host", "elsewhere"]);

        let args: Vec<&str> = base
            .iter()
            .chain(&["--clickhouse", "svc-1", "--version", "latest"])
            .copied()
            .collect();
        assert!(Cli::try_parse_from(&args).is_err(), "{args:?}");
    }

    #[test]
    fn parses_service_query_options() {
        let command = parse_service(&["clickhousectl", "cloud", "clickhouse", "query"]);
        let crate::cloud::cli::ServiceCommands::Query {
            service,
            query,
            queries_file,
            database,
            format,
            no_auto_enable,
        } = command
        else {
            panic!("expected service query");
        };
        assert!(service.clickhouse.is_none());
        assert!(query.is_none());
        assert!(queries_file.is_none());
        assert!(database.is_none());
        assert!(format.is_none());
        assert!(!no_auto_enable);

        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query",
            "--clickhouse",
            "analytics",
            "--query",
            "SELECT 1",
            "--database",
            "default",
            "--format",
            "CSV",
            "--org",
            "org-1",
            "--no-auto-enable",
        ]);
        let crate::cloud::cli::ServiceCommands::Query {
            service,
            query,
            queries_file,
            database,
            format,
            no_auto_enable,
        } = command
        else {
            panic!("expected service query");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("analytics"));
        assert_eq!(query.as_deref(), Some("SELECT 1"));
        assert!(queries_file.is_none());
        assert_eq!(database.as_deref(), Some("default"));
        assert_eq!(format.as_deref(), Some("CSV"));
        assert!(no_auto_enable);
    }

    #[test]
    fn rejects_service_query_with_inline_and_file_sources() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query",
            "--clickhouse",
            "svc-1",
            "--query",
            "SELECT 1",
            "--queries-file",
            "queries.sql",
        ])
        .err()
        .expect("service query with conflicting SQL sources should fail");

        assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        let message = error.to_string();
        assert!(message.contains("--query <QUERY>"), "{message}");
        assert!(
            message.contains("--queries-file <QUERIES_FILE>"),
            "{message}"
        );
    }

    #[test]
    fn parses_query_endpoint_arguments() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query-endpoint",
            "create",
            "--clickhouse",
            "svc-1",
            "--role",
            "sql_console_read_only",
            "--role",
            "sql_console_admin",
            "--open-api-key",
            "key-1",
            "--open-api-key",
            "key-2",
            "--replace-open-api-keys",
            "--allowed-origins",
            "https://example.com",
            "--org",
            "org-1",
        ]);
        let crate::cloud::cli::ServiceCommands::QueryEndpoint { command } = command else {
            panic!("expected query-endpoint command");
        };
        let crate::cloud::services::QueryEndpointCommands::Create {
            service,
            role,
            open_api_key,
            allowed_origins,
            replace_open_api_keys,
        } = command
        else {
            panic!("expected query-endpoint create");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert!(replace_open_api_keys);
        assert_eq!(role, vec!["sql_console_read_only", "sql_console_admin"]);
        assert_eq!(open_api_key, vec!["key-1", "key-2"]);
        assert_eq!(allowed_origins.as_deref(), Some("https://example.com"));

        for action in ["get", "delete"] {
            let command = parse_service(&[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "query-endpoint",
                action,
                "--clickhouse",
                "svc-1",
                "--org",
                "org-1",
            ]);
            let crate::cloud::cli::ServiceCommands::QueryEndpoint { command } = command else {
                panic!("expected query-endpoint command");
            };
            let selected = match command {
                crate::cloud::services::QueryEndpointCommands::Get { service } => {
                    service.clickhouse
                }
                crate::cloud::services::QueryEndpointCommands::Delete { service } => {
                    Some(service.clickhouse)
                }
                crate::cloud::services::QueryEndpointCommands::Create { .. } => {
                    panic!("expected query-endpoint {action}")
                }
            };
            assert_eq!(selected.as_deref(), Some("svc-1"));
        }
    }

    #[test]
    fn query_endpoint_create_requires_roles_and_nonempty_explicit_values() {
        let prefix = [
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query-endpoint",
            "create",
            "--clickhouse",
            "svc-1",
        ];
        let missing_role = Cli::try_parse_from(prefix).err().unwrap();
        assert_eq!(
            missing_role.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
        for (flags, expected) in [
            (
                vec!["--role", "sql_console_read_only", "--replace-open-api-keys"],
                clap::error::ErrorKind::MissingRequiredArgument,
            ),
            (
                vec!["--role", "sql_console_read_only", "--open-api-key", ""],
                clap::error::ErrorKind::InvalidValue,
            ),
            (
                vec!["--role", "sql_console_read_only", "--allowed-origins", ""],
                clap::error::ErrorKind::InvalidValue,
            ),
        ] {
            let error = Cli::try_parse_from(prefix.into_iter().chain(flags))
                .err()
                .unwrap();
            assert_eq!(error.kind(), expected);
        }
    }

    #[test]
    fn rejects_unknown_query_endpoint_role() {
        let result = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query-endpoint",
            "create",
            "--clickhouse",
            "svc-1",
            "--role",
            "admin",
        ]);

        assert!(result.is_err());
    }

    #[test]
    fn parses_private_endpoint_create_values() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "private-endpoint",
            "create",
            "--clickhouse",
            "svc-1",
            "--endpoint-id",
            "vpce-0123456789abcdef0",
            "--description",
            "production",
            "--org",
            "org-1",
        ]);
        let crate::cloud::cli::ServiceCommands::PrivateEndpoint { command } = command else {
            panic!("expected private-endpoint command");
        };
        let crate::cloud::services::PrivateEndpointCommands::Create {
            service,
            endpoint_id,
            description,
        } = command
        else {
            panic!("expected private-endpoint create");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(endpoint_id, "vpce-0123456789abcdef0");
        assert_eq!(description.as_deref(), Some("production"));
    }

    #[test]
    fn parses_non_aws_private_endpoint_ids_unchanged() {
        for id in [
            "102600141743718403",
            "/subscriptions/11111111-2222-3333-4444-555555555555/resourceGroups/rg/providers/\
             Microsoft.Network/privateEndpoints/pe-demo",
            "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "vpce-0123abcd",
        ] {
            let command = parse_service(&[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "private-endpoint",
                "create",
                "--clickhouse",
                "svc-1",
                "--endpoint-id",
                id,
            ]);
            let crate::cloud::cli::ServiceCommands::PrivateEndpoint { command } = command else {
                panic!("expected private-endpoint command");
            };
            let crate::cloud::services::PrivateEndpointCommands::Create { endpoint_id, .. } =
                command
            else {
                panic!("expected private-endpoint create");
            };
            assert_eq!(endpoint_id, id, "{id} must be accepted verbatim");
        }
    }

    #[test]
    fn rejects_malformed_private_endpoint_create_endpoint_id() {
        for id in ["vpce-1", "vpce-bogus", "VPCE-0123456789ABCDEF0", "", " "] {
            let error = Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickhouse",
                "private-endpoint",
                "create",
                "--clickhouse",
                "svc-1",
                "--endpoint-id",
                id,
            ])
            .err()
            .unwrap_or_else(|| panic!("--endpoint-id {id:?} must be rejected"));
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "--endpoint-id {id:?} must fail as a usage error"
            );
        }
    }

    #[test]
    fn rejects_malformed_added_private_endpoint_id_on_update() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "update",
            "--clickhouse",
            "svc-1",
            "--add-private-endpoint-id",
            "vpce-nope",
        ])
        .err()
        .expect("malformed --add-private-endpoint-id must be rejected");
        assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
    }

    #[test]
    fn accepts_malformed_removed_private_endpoint_id_on_update() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "update",
            "--clickhouse",
            "svc-1",
            "--remove-private-endpoint-id",
            "vpce-nope",
        ]);
        let crate::cloud::cli::ServiceCommands::Update {
            remove_private_endpoint_id,
            ..
        } = command
        else {
            panic!("expected service update");
        };
        assert_eq!(remove_private_endpoint_id, vec!["vpce-nope"]);
    }

    #[test]
    fn validate_private_endpoint_id_accepts_every_provider_format() {
        for id in [
            "vpce-0123456789abcdef0",
            "vpce-0123abcd",
            "102600141743718403",
            "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "/subscriptions/sub/resourceGroups/rg/providers/Microsoft.Network/privateEndpoints/pe",
            "/subscriptions/sub/resourceGroups/rg/providers/Microsoft.Network/privateEndpoints/\
             vpce-mine",
        ] {
            assert!(
                validate_private_endpoint_id(id).is_ok(),
                "{id} must be accepted"
            );
        }
    }

    #[test]
    fn validate_private_endpoint_id_rejects_empty_values() {
        // All blank variants should hit the empty-check branch with one uniform message.
        let errors: std::collections::HashSet<String> = ["", "   ", "\t"]
            .into_iter()
            .map(|id| validate_private_endpoint_id(id).expect_err("empty must be rejected"))
            .collect();
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    #[test]
    fn validate_private_endpoint_id_rejects_malformed_values() {
        for id in [
            "vpce-0123456789abcdef0 vpce-0123abcd",
            "vpce-",
            "vpce-1",
            "vpce-xyz",
            "vpce-0123456789abcdef",
            "vpce-0123456789abcdef01",
            "vpce-0123456789abcdefg",
            "VPCE-0123456789ABCDEF0",
            "com.amazonaws.vpce.us-east-1.vpce-svc-0123456789abcdef0",
            "arn:aws:ec2:us-east-1:123456789012:vpc-endpoint/vpce-0123456789abcdef0",
        ] {
            let error = validate_private_endpoint_id(id)
                .expect_err(&format!("{id} must be rejected, not accepted"));
            assert!(
                error.contains(id),
                "error for {id} should quote the value: {error}"
            );
        }
    }

    #[test]
    fn parses_service_identity_lifecycle_and_prometheus_options() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "get",
            "--clickhouse",
            "svc-1",
            "--org",
            "org-1",
        ]);
        let crate::cloud::cli::ServiceCommands::Get { service } = command else {
            panic!("expected service get");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));

        for action in ["start", "wake", "stop"] {
            let command = parse_service(&[
                "clickhousectl",
                "cloud",
                "clickhouse",
                action,
                "--clickhouse",
                "svc-1",
                "--org",
                "org-1",
            ]);
            let selected = match command {
                crate::cloud::cli::ServiceCommands::Start { service, .. }
                | crate::cloud::cli::ServiceCommands::Wake { service, .. } => service.clickhouse,
                crate::cloud::cli::ServiceCommands::Stop { service, .. } => {
                    Some(service.clickhouse)
                }
                _ => panic!("expected service {action}"),
            };
            assert_eq!(selected.as_deref(), Some("svc-1"));
        }

        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "prometheus",
            "--clickhouse",
            "svc-1",
        ]);
        let crate::cloud::cli::ServiceCommands::Prometheus {
            filtered_metrics, ..
        } = command
        else {
            panic!("expected service prometheus");
        };

        assert!(filtered_metrics.is_none());

        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "prometheus",
            "--clickhouse",
            "svc-1",
            "--filtered-metrics",
            "true",
            "--org",
            "org-1",
        ]);
        let crate::cloud::cli::ServiceCommands::Prometheus {
            service,
            filtered_metrics,
        } = command
        else {
            panic!("expected service prometheus");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));

        assert_eq!(filtered_metrics, Some(true));
    }

    #[test]
    fn top_level_write_classification_covers_every_service_command() {
        assert_write(&["clickhousectl", "cloud", "clickhouse", "list"], false);
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "get",
                "--clickhouse",
                "svc-1",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "profile",
                "list",
                "--region",
                "us-east-1",
            ],
            false,
        );
        for action in ["list", "schema"] {
            assert_write(
                &[
                    "clickhousectl",
                    "cloud",
                    "clickhouse",
                    "settings",
                    action,
                    "--clickhouse",
                    "svc-1",
                ],
                false,
            );
        }
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "settings",
                "get",
                "--setting",
                "compatibility",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "settings",
                "set",
                "--clickhouse",
                "svc-1",
                "--setting",
                "compatibility=\"24.8\"",
            ],
            true,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "settings",
                "unset",
                "--setting",
                "compatibility",
            ],
            true,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "prometheus",
                "--clickhouse",
                "svc-1",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "query",
                "--query",
                "SELECT 1",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "create",
                "--name",
                "s",
            ],
            true,
        );
        for action in [
            "delete",
            "start",
            "wake",
            "stop",
            "update",
            "scale",
            "reset-password",
        ] {
            assert_write(
                &[
                    "clickhousectl",
                    "cloud",
                    "clickhouse",
                    action,
                    "--clickhouse",
                    "svc-1",
                ],
                true,
            );
        }
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "query-endpoint",
                "get",
                "--clickhouse",
                "svc-1",
            ],
            false,
        );
        for action in ["create", "delete"] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "clickhouse",
                "query-endpoint",
                action,
                "--clickhouse",
                "svc-1",
            ];
            if action == "create" {
                args.extend(["--role", "sql_console_read_only"]);
            }
            assert_write(&args, true);
        }
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "private-endpoint",
                "get-config",
                "--clickhouse",
                "svc-1",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "private-endpoint",
                "create",
                "--clickhouse",
                "svc-1",
                "--endpoint-id",
                "ep-1",
            ],
            true,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "backup-config",
                "get",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "backup-config",
                "update",
                "--backup-period-hours",
                "24",
            ],
            true,
        );
    }

    #[test]
    fn backup_encryption_config_requires_backup_id() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "create",
            "--name",
            "svc",
            "--backup-encryption-config",
            "config.json",
        ])
        .err()
        .expect("--backup-encryption-config without --backup-id should fail");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn parses_service_settings_set_inputs() {
        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "svc-1",
            "--setting",
            "compatibility=\"24.8\"",
            "--setting",
            "enable_analyzer=1",
            "--org",
            "org-1",
        ]);
        let ServiceCommands::Settings {
            command:
                ServiceSettingsCommands::Set {
                    service,
                    setting,
                    settings_file,
                    reset,
                },
        } = command
        else {
            panic!("expected settings set");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(setting, ["compatibility=\"24.8\"", "enable_analyzer=1"]);
        assert!(settings_file.is_none());
        assert!(reset.is_empty());

        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "svc-1",
            "--reset",
            "compatibility",
            "--reset",
            "keep_alive_timeout",
        ]);
        let ServiceCommands::Settings {
            command:
                ServiceSettingsCommands::Set {
                    setting,
                    settings_file,
                    reset,
                    ..
                },
        } = command
        else {
            panic!("expected settings set");
        };
        assert!(setting.is_empty());
        assert!(settings_file.is_none());
        assert_eq!(reset, ["compatibility", "keep_alive_timeout"]);

        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "svc-1",
            "--setting",
            "enable_analyzer=1",
            "--reset",
            "compatibility",
        ]);
        let ServiceCommands::Settings {
            command: ServiceSettingsCommands::Set { setting, reset, .. },
        } = command
        else {
            panic!("expected settings set");
        };
        assert_eq!(setting, ["enable_analyzer=1"]);
        assert_eq!(reset, ["compatibility"]);

        let command = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "svc-1",
            "--file",
            "-",
        ]);
        let ServiceCommands::Settings {
            command: ServiceSettingsCommands::Set { settings_file, .. },
        } = command
        else {
            panic!("expected settings set");
        };
        assert_eq!(settings_file.as_deref(), Some("-"));
    }

    #[test]
    fn service_settings_set_requires_exactly_one_input_kind() {
        let missing = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "svc-1",
        ])
        .err()
        .expect("missing settings input should fail");
        assert_eq!(
            missing.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );

        let conflict = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "svc-1",
            "--setting",
            "compatibility=\"24.8\"",
            "--file",
            "settings.json",
        ])
        .err()
        .expect("conflicting settings inputs should fail");
        assert_eq!(conflict.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn settings_get_and_unset_take_the_setting_by_flag_and_the_service_from_the_pin() {
        for operation in ["get", "unset"] {
            let prefix = [
                "clickhousectl",
                "cloud",
                "clickhouse",
                "settings",
                operation,
            ];
            let parse = |args: &[&str]| {
                let mut full = prefix.to_vec();
                full.extend(args);
                let ServiceCommands::Settings { command } = parse_service(&full) else {
                    panic!("expected settings {operation}");
                };
                match command {
                    ServiceSettingsCommands::Get { service, setting }
                    | ServiceSettingsCommands::Unset { service, setting } => {
                        (service.clickhouse, setting)
                    }
                    _ => panic!("expected settings {operation}"),
                }
            };
            assert_eq!(
                parse(&["--setting", "max_threads"]),
                (None, "max_threads".to_string())
            );
            assert_eq!(
                parse(&["--setting", "max_threads", "--clickhouse", "analytics"]),
                (Some("analytics".to_string()), "max_threads".to_string())
            );
            let error = Cli::try_parse_from(prefix.into_iter().chain(["--clickhouse", "svc-1"]))
                .err()
                .unwrap();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
        }
    }

    #[test]
    fn disruptive_commands_require_an_explicit_service_and_the_rest_use_the_pin() {
        let parse = |path: &[&str], selector: &[&str], rest: &[&str]| {
            Cli::try_parse_from(
                ["clickhousectl", "cloud", "clickhouse"]
                    .into_iter()
                    .chain(path.iter().copied())
                    .chain(selector.iter().copied())
                    .chain(rest.iter().copied()),
            )
        };
        let explicit: &[(&[&str], &[&str])] = &[
            (&["delete"], &[]),
            (&["stop"], &[]),
            (&["reset-password"], &[]),
            (&["query-endpoint", "delete"], &[]),
            (&["scaling-schedule", "delete"], &[]),
            (&["upgrade-window", "delete"], &[]),
            (
                &["schema-advisor", "finalization", "apply"],
                &[
                    "--plan-id",
                    "plan-1",
                    "--expected-sql",
                    "EXCHANGE TABLES a AND b",
                ],
            ),
            (
                &["schema-advisor", "finalization", "cleanup"],
                &[
                    "--plan-id",
                    "plan-1",
                    "--expected-sql",
                    "DROP TABLE a_sandbox",
                ],
            ),
        ];
        for (path, rest) in explicit {
            assert_eq!(
                parse(path, &[], rest).err().unwrap().kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "{path:?}"
            );
            assert!(parse(path, &["--clickhouse", "analytics"], rest).is_ok());
        }
        let pinnable: &[(&[&str], &[&str])] = &[
            (&["get"], &[]),
            (&["dotenv"], &[]),
            (&["start"], &[]),
            (&["wake"], &[]),
            (&["update"], &["--new-name", "renamed"]),
            (&["scale"], &[]),
            (&["prometheus"], &[]),
            (&["query"], &["--query", "SELECT 1"]),
            (&["client"], &[]),
            (&["settings", "list"], &[]),
            (&["settings", "schema"], &[]),
            (&["settings", "set"], &["--setting", "max_threads=4"]),
            (&["scaling-schedule", "get"], &[]),
            (&["scaling-schedule", "set"], &["--file", "schedule.json"]),
            (&["query-endpoint", "get"], &[]),
            (
                &["query-endpoint", "create"],
                &["--role", "sql_console_read_only"],
            ),
            (&["private-endpoint", "get-config"], &[]),
            (
                &["private-endpoint", "create"],
                &["--endpoint-id", "endpoint"],
            ),
            (&["upgrade-window", "get"], &[]),
            (
                &["upgrade-window", "set"],
                &["--weekday", "1", "--start-hour", "0"],
            ),
            (&["replica-aware-routing", "get"], &[]),
            (
                &["replica-aware-routing", "update"],
                &["--http-enabled", "true"],
            ),
            (&["jwt-provider", "list"], &[]),
            (&["query-advisor", "list"], &[]),
            (&["query-advisor", "get"], &["--recommendation-id", "rec-1"]),
            (
                &["query-advisor", "dismiss"],
                &["--recommendation-id", "rec-1"],
            ),
            (&["schema-advisor", "recommendation", "list"], &[]),
            (
                &["schema-advisor", "recommendation", "get"],
                &["--recommendation-id", "rec-1"],
            ),
            (
                &["schema-advisor", "recommendation", "dismiss"],
                &["--recommendation-id", "rec-1"],
            ),
            (
                &["schema-advisor", "recommendation", "generate-plan"],
                &["--recommendation-id", "rec-1"],
            ),
            (&["schema-advisor", "plan", "list"], &[]),
            (&["schema-advisor", "plan", "get"], &["--plan-id", "plan-1"]),
            (
                &["schema-advisor", "plan", "generate"],
                &["--table", "events", "--prompt", "optimize PK"],
            ),
            (
                &["schema-advisor", "plan", "approve"],
                &["--plan-id", "plan-1"],
            ),
            (
                &["schema-advisor", "plan", "dismiss"],
                &["--plan-id", "plan-1"],
            ),
            (
                &["schema-advisor", "benchmark", "list"],
                &["--plan-id", "plan-1"],
            ),
            (
                &["schema-advisor", "benchmark", "get"],
                &["--plan-id", "plan-1", "--benchmark-id", "bench-1"],
            ),
            (
                &["schema-advisor", "benchmark", "start"],
                &["--plan-id", "plan-1", "--target", "source"],
            ),
            (
                &["schema-advisor", "benchmark", "cancel"],
                &["--plan-id", "plan-1", "--benchmark-id", "bench-1"],
            ),
            (
                &["schema-advisor", "promotion", "get"],
                &["--plan-id", "plan-1"],
            ),
            (
                &["schema-advisor", "promotion", "start"],
                &["--plan-id", "plan-1"],
            ),
            (
                &["schema-advisor", "promotion", "cancel"],
                &["--plan-id", "plan-1"],
            ),
            (
                &["schema-advisor", "finalization", "get"],
                &["--plan-id", "plan-1"],
            ),
            (
                &["schema-advisor", "finalization", "materialize"],
                &[
                    "--plan-id",
                    "plan-1",
                    "--expected-sql",
                    "ALTER TABLE t MATERIALIZE INDEX idx",
                ],
            ),
        ];
        for (path, rest) in pinnable {
            for selector in [&[][..], &["--clickhouse", "analytics"]] {
                assert!(
                    parse(path, selector, rest).is_ok(),
                    "{path:?} {selector:?}: {:?}",
                    parse(path, selector, rest).err()
                );
            }
        }
    }

    fn parse_wait(args: &[&str]) -> Result<crate::cloud::cli::ServiceCommands, clap::Error> {
        let mut argv = vec!["clickhousectl", "cloud", "clickhouse"];
        argv.extend_from_slice(args);
        match Cli::try_parse_from(argv)?.command {
            Commands::Cloud(cloud) => match cloud.command {
                CloudCommands::Service { command } => Ok(command),
                _ => panic!("expected a clickhouse command"),
            },
            _ => panic!("expected a cloud command"),
        }
    }

    fn wait_of(command: crate::cloud::cli::ServiceCommands) -> WaitArgs {
        use crate::cloud::cli::ServiceCommands::*;
        match command {
            Create { wait, .. }
            | Delete { wait, .. }
            | Start { wait, .. }
            | Wake { wait, .. }
            | Stop { wait, .. } => wait,
            _ => panic!("not a lifecycle command"),
        }
    }

    const LIFECYCLE: [&[&str]; 5] = [
        &["create", "--name", "svc"],
        &["start", "--clickhouse", "svc"],
        &["wake", "--clickhouse", "svc"],
        &["stop", "--clickhouse", "svc"],
        &["delete", "--clickhouse", "svc"],
    ];

    #[test]
    fn lifecycle_commands_take_wait_and_a_wait_timeout_in_seconds() {
        use clap::error::ErrorKind;
        for command in LIFECYCLE {
            let parse = |extra: &[&str]| parse_wait(&[command, extra].concat()).map(wait_of);
            assert_eq!(parse(&[]).unwrap(), WaitArgs::default(), "{command:?}");
            assert_eq!(
                parse(&["--wait"]).unwrap(),
                WaitArgs {
                    wait: true,
                    wait_timeout: None
                },
                "{command:?}"
            );
            assert_eq!(
                parse(&["--wait", "--wait-timeout", "30"]).unwrap(),
                WaitArgs {
                    wait: true,
                    wait_timeout: Some(30)
                },
                "{command:?}"
            );
            // A bound on a wait that would not run is refused, not ignored.
            let error = parse(&["--wait-timeout", "30"]).unwrap_err();
            assert_eq!(
                error.kind(),
                ErrorKind::MissingRequiredArgument,
                "{command:?}"
            );
            assert!(error.to_string().contains("--wait"), "{error}");
            for bad in ["0", "-1", "1.5", "soon"] {
                let error = parse(&["--wait", "--wait-timeout", bad]).unwrap_err();
                assert!(
                    matches!(
                        error.kind(),
                        ErrorKind::ValueValidation
                            | ErrorKind::InvalidValue
                            | ErrorKind::UnknownArgument
                    ),
                    "{command:?} {bad}: {:?}",
                    error.kind()
                );
            }
        }
    }

    #[test]
    fn delete_force_bounds_its_stop_wait_with_or_without_wait() {
        let delete =
            |extra: &[&str]| parse_wait(&[&["delete", "--clickhouse", "svc"], extra].concat());
        let crate::cloud::cli::ServiceCommands::Delete { force, wait, .. } =
            delete(&["--force", "--wait-timeout", "120"]).unwrap()
        else {
            panic!("expected delete");
        };
        assert!(force);
        assert_eq!(
            wait,
            WaitArgs {
                wait: false,
                wait_timeout: Some(120)
            }
        );
        let crate::cloud::cli::ServiceCommands::Delete { force, wait, .. } =
            delete(&["--force", "--wait", "--wait-timeout", "120"]).unwrap()
        else {
            panic!("expected delete");
        };
        assert!(force && wait.wait);
        assert_eq!(wait.wait_timeout, Some(120));
    }

    #[test]
    fn parses_query_advisor_commands_and_classifies_writes() {
        let ServiceCommands::QueryAdvisor {
            command:
                QueryAdvisorCommands::List {
                    service,
                    normalized_query_hash,
                },
        } = parse_service(&[
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query-advisor",
            "list",
            "--clickhouse",
            "svc-1",
            "--normalized-query-hash",
            "abc123",
            "--org",
            "org-1",
        ])
        else {
            panic!("expected query-advisor list");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(normalized_query_hash.as_deref(), Some("abc123"));

        let empty_hash = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "query-advisor",
            "list",
            "--normalized-query-hash",
            "",
        ])
        .err()
        .expect("empty normalized-query-hash must fail");
        assert_eq!(empty_hash.kind(), clap::error::ErrorKind::InvalidValue);

        for (args, write) in [
            (vec!["list"], false),
            (vec!["get", "--recommendation-id", "rec-1"], false),
            (vec!["dismiss", "--recommendation-id", "rec-1"], true),
        ] {
            let mut full = vec!["clickhousectl", "cloud", "clickhouse", "query-advisor"];
            full.extend(args);
            assert_write(&full, write);
        }
    }

    #[test]
    fn parses_schema_advisor_commands_enums_wait_and_classifies_writes() {
        // Every read/write classification across all 5 Schema Advisor sub-groups.
        for (args, write) in [
            (vec!["recommendation", "list"], false),
            (
                vec!["recommendation", "list", "--table-name", "default.events"],
                false,
            ),
            (
                vec!["recommendation", "get", "--recommendation-id", "rec-1"],
                false,
            ),
            (
                vec!["recommendation", "dismiss", "--recommendation-id", "rec-1"],
                true,
            ),
            (
                vec![
                    "recommendation",
                    "generate-plan",
                    "--recommendation-id",
                    "rec-1",
                ],
                true,
            ),
            (vec!["plan", "list"], false),
            (vec!["plan", "get", "--plan-id", "plan-1"], false),
            (
                vec![
                    "plan",
                    "generate",
                    "--table",
                    "events",
                    "--prompt",
                    "optimize PK",
                    "--database",
                    "analytics",
                ],
                true,
            ),
            (vec!["plan", "approve", "--plan-id", "plan-1"], true),
            (vec!["plan", "dismiss", "--plan-id", "plan-1"], true),
            (vec!["benchmark", "list", "--plan-id", "plan-1"], false),
            (
                vec![
                    "benchmark",
                    "get",
                    "--plan-id",
                    "plan-1",
                    "--benchmark-id",
                    "bench-1",
                ],
                false,
            ),
            (
                vec![
                    "benchmark",
                    "start",
                    "--plan-id",
                    "plan-1",
                    "--target",
                    "ephemeral",
                ],
                true,
            ),
            (
                vec![
                    "benchmark",
                    "cancel",
                    "--plan-id",
                    "plan-1",
                    "--benchmark-id",
                    "bench-1",
                ],
                true,
            ),
            (vec!["promotion", "get", "--plan-id", "plan-1"], false),
            (vec!["promotion", "start", "--plan-id", "plan-1"], true),
            (vec!["promotion", "cancel", "--plan-id", "plan-1"], true),
            (vec!["finalization", "get", "--plan-id", "plan-1"], false),
            (
                vec![
                    "finalization",
                    "apply",
                    "--clickhouse",
                    "svc-1",
                    "--plan-id",
                    "plan-1",
                    "--expected-sql",
                    "EXCHANGE TABLES a AND b",
                ],
                true,
            ),
            (
                vec![
                    "finalization",
                    "materialize",
                    "--plan-id",
                    "plan-1",
                    "--expected-sql",
                    "ALTER TABLE t MATERIALIZE INDEX idx",
                ],
                true,
            ),
            (
                vec![
                    "finalization",
                    "cleanup",
                    "--clickhouse",
                    "svc-1",
                    "--plan-id",
                    "plan-1",
                    "--expected-sql",
                    "DROP TABLE a_sandbox",
                ],
                true,
            ),
        ] {
            let mut full = vec!["clickhousectl", "cloud", "clickhouse", "schema-advisor"];
            full.extend(args);
            assert_write(&full, write);
        }

        // ValueEnum variants on `benchmark start` and `promotion start`.
        for (raw, expected) in [
            ("source", SchemaAdvisorBenchmarkTarget::Source),
            ("ephemeral", SchemaAdvisorBenchmarkTarget::Ephemeral),
        ] {
            let ServiceCommands::SchemaAdvisor {
                command:
                    SchemaAdvisorCommands::Benchmark {
                        command: SchemaAdvisorBenchmarkCommands::Start { target, .. },
                    },
            } = parse_service(&[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "schema-advisor",
                "benchmark",
                "start",
                "--plan-id",
                "plan-1",
                "--target",
                raw,
            ])
            else {
                panic!("expected benchmark start");
            };
            assert_eq!(target, expected);
        }
        assert_eq!(
            Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickhouse",
                "schema-advisor",
                "benchmark",
                "start",
                "--plan-id",
                "plan-1",
                "--target",
                "invalid",
            ])
            .err()
            .unwrap()
            .kind(),
            clap::error::ErrorKind::InvalidValue
        );

        for (candidate_raw, candidate_expected, verification_raw, verification_expected) in [
            (
                "auto",
                SchemaAdvisorPromotionCandidate::Auto,
                "rowCount",
                SchemaAdvisorPromotionVerification::RowCount,
            ),
            (
                "reuseBenchmark",
                SchemaAdvisorPromotionCandidate::ReuseBenchmark,
                "checksum",
                SchemaAdvisorPromotionVerification::Checksum,
            ),
            (
                "create",
                SchemaAdvisorPromotionCandidate::Create,
                "rowCount",
                SchemaAdvisorPromotionVerification::RowCount,
            ),
        ] {
            let ServiceCommands::SchemaAdvisor {
                command:
                    SchemaAdvisorCommands::Promotion {
                        command:
                            SchemaAdvisorPromotionCommands::Start {
                                candidate,
                                verification,
                                ..
                            },
                    },
            } = parse_service(&[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "schema-advisor",
                "promotion",
                "start",
                "--plan-id",
                "plan-1",
                "--candidate",
                candidate_raw,
                "--verification",
                verification_raw,
            ])
            else {
                panic!("expected promotion start");
            };
            assert_eq!(candidate, Some(candidate_expected));
            assert_eq!(verification, Some(verification_expected));
        }

        // Empty non-empty string flags rejected.
        for bad_args in [
            vec!["recommendation", "list", "--table-name", ""],
            vec!["plan", "generate", "--table", "", "--prompt", "optimize"],
            vec!["plan", "generate", "--table", "events", "--prompt", ""],
            vec![
                "plan",
                "generate",
                "--table",
                "events",
                "--prompt",
                "optimize",
                "--database",
                "",
            ],
            vec![
                "finalization",
                "apply",
                "--clickhouse",
                "svc-1",
                "--plan-id",
                "plan-1",
                "--expected-sql",
                "",
            ],
        ] {
            let mut full = vec!["clickhousectl", "cloud", "clickhouse", "schema-advisor"];
            full.extend(bad_args);
            let error = Cli::try_parse_from(&full).err().unwrap();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::InvalidValue,
                "{full:?}"
            );
        }
    }

    #[test]
    fn schema_advisor_async_commands_support_wait_and_reject_orphan_wait_timeout() {
        use clap::error::ErrorKind;

        let async_commands: [&[&str]; 4] = [
            &[
                "schema-advisor",
                "recommendation",
                "generate-plan",
                "--recommendation-id",
                "rec-1",
            ],
            &[
                "schema-advisor",
                "plan",
                "generate",
                "--table",
                "events",
                "--prompt",
                "optimize PK",
            ],
            &[
                "schema-advisor",
                "benchmark",
                "start",
                "--plan-id",
                "plan-1",
                "--target",
                "source",
            ],
            &[
                "schema-advisor",
                "promotion",
                "start",
                "--plan-id",
                "plan-1",
            ],
        ];

        let advisor_wait = |command: ServiceCommands| match command {
            ServiceCommands::SchemaAdvisor {
                command:
                    SchemaAdvisorCommands::Recommendation {
                        command: SchemaAdvisorRecommendationCommands::GeneratePlan { wait, .. },
                    },
            }
            | ServiceCommands::SchemaAdvisor {
                command:
                    SchemaAdvisorCommands::Plan {
                        command: SchemaAdvisorPlanCommands::Generate { wait, .. },
                    },
            }
            | ServiceCommands::SchemaAdvisor {
                command:
                    SchemaAdvisorCommands::Benchmark {
                        command: SchemaAdvisorBenchmarkCommands::Start { wait, .. },
                    },
            }
            | ServiceCommands::SchemaAdvisor {
                command:
                    SchemaAdvisorCommands::Promotion {
                        command: SchemaAdvisorPromotionCommands::Start { wait, .. },
                    },
            } => wait,
            _ => panic!("expected an async schema-advisor command"),
        };

        for command in async_commands {
            let parse = |extra: &[&str]| parse_wait(&[command, extra].concat()).map(advisor_wait);
            assert_eq!(parse(&[]).unwrap(), WaitArgs::default(), "{command:?}");
            assert_eq!(
                parse(&["--wait"]).unwrap(),
                WaitArgs {
                    wait: true,
                    wait_timeout: None
                },
                "{command:?}"
            );
            assert_eq!(
                parse(&["--wait", "--wait-timeout", "45"]).unwrap(),
                WaitArgs {
                    wait: true,
                    wait_timeout: Some(45)
                },
                "{command:?}"
            );
            let error = parse(&["--wait-timeout", "45"]).unwrap_err();
            assert_eq!(
                error.kind(),
                ErrorKind::MissingRequiredArgument,
                "{command:?}"
            );
            assert!(error.to_string().contains("--wait"), "{error}");
        }
    }
}
