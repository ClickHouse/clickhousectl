use super::jwt_provider::parse_jwt_subject;
use super::lifecycle::{
    PostgresListFilter, parse_postgres_ip_access_entry, parse_postgres_list_filter,
};
use super::observability::{
    parse_known_postgres_logs_sort_order, parse_postgres_log_severity,
    parse_postgres_window_datetime,
};
use super::private_endpoint::parse_vpc_endpoint;
use crate::cloud::selectors::{ExplicitPostgresSelector, PostgresSelector};
use crate::cloud::shared::parse_datetime;
use crate::cloud::wait::WaitArgs;
use clap::builder::NonEmptyStringValueParser;
use clap::builder::TypedValueParser;
use clap::{ArgGroup, Subcommand};
use clickhouse_cloud_api::models::{
    PgHaType, PgProvider, PgVersion, PostgresIpAccessListEntry, PostgresLogsGetListSeverity,
    PostgresLogsGetListSortorder, PostgresPrivateEndpointVpcEndpoint,
    SlowQueryPatternsGetListSortby, SlowQueryPatternsGetListSortorder,
};
use std::path::PathBuf;

const POSTGRES_LOG_SORT_ORDERS: &[&str] = &["asc", "desc"];

#[derive(Subcommand)]
pub enum PostgresCommands {
    /// List Postgres services in the organization
    List {
        /// Filter results client-side, repeatable (KEY=VALUE)
        ///
        /// Keys: state, region, name, provider, isPrimary. Every filter must
        /// match, and a field the API omitted matches nothing.
        #[arg(long, value_parser = parse_postgres_list_filter)]
        filter: Vec<PostgresListFilter>,
    },

    /// Get Postgres service details
    Get {
        #[command(flatten)]
        postgres: PostgresSelector,
    },

    /// Run a read-only SQL query on a Postgres service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires OAuth login and Postgres query access; API keys are unsupported.
  Remove higher-priority API key credentials before using OAuth.
  With no SQL flag, reads stdin; --query never reads stdin.
  --json streams arrays: column names, column types, then result rows.
  Queries are read-only; use psql for writes or interactive sessions.")]
    Query {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// SQL to run; conflicts with --queries-file
        #[arg(long, short = 'q', conflicts_with = "queries_file")]
        query: Option<String>,
        /// SQL file, or - for stdin; conflicts with --query
        #[arg(long, conflicts_with = "query")]
        queries_file: Option<PathBuf>,
        /// Database name (server default: postgres)
        #[arg(long)]
        database: Option<String>,
    },

    /// List Postgres server logs
    Logs {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Inclusive start of the time window (RFC 3339)
        #[arg(long, value_parser = parse_datetime)]
        from_date: String,
        /// Inclusive end of the time window (RFC 3339)
        #[arg(long, value_parser = parse_datetime)]
        to_date: String,
        /// Case-sensitive substring the log body must contain
        #[arg(long)]
        body_contains: Option<String>,
        /// Log severity to match exactly; case-insensitive
        #[arg(
            long,
            ignore_case = true,
            value_parser = clap::builder::PossibleValuesParser::new(
                PostgresLogsGetListSeverity::VALUES
            ).try_map(parse_postgres_log_severity)
        )]
        severity: Option<PostgresLogsGetListSeverity>,
        /// Sort order
        #[arg(
            long,
            value_parser = clap::builder::PossibleValuesParser::new(
                POSTGRES_LOG_SORT_ORDERS
            ).try_map(parse_known_postgres_logs_sort_order)
        )]
        sort_order: Option<PostgresLogsGetListSortorder>,
        /// Maximum number of log entries
        #[arg(long, allow_hyphen_values = true, value_parser = clap::value_parser!(i64).range(1..=2000))]
        limit: Option<i64>,
        /// Number of log entries to skip
        #[arg(
            long,
            allow_hyphen_values = true,
            value_parser = clap::value_parser!(i64).range(0..)
        )]
        offset: Option<i64>,
    },

    /// Create a Postgres service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  The password and connection string are returned once, before any --wait — save them.
  Treat `get` as never returning credentials; `reset-password` is the only way back.
  Returns before the service is usable: pass --wait, or poll `next` until `running`.
  Omitting --ip-allow allows all addresses on 5432 (Postgres) and 6432 (PgBouncer); with --ip-allow
    only the listed rules apply, so add one for each port you need.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the service is running (progress on stderr)")))]
    Create {
        /// Service name
        #[arg(long)]
        name: String,
        /// Cloud region (e.g. us-east-1)
        #[arg(long)]
        region: String,
        /// Instance size, e.g. r6gd.medium (AWS) or c4-standard-lssd-4 (GCP)
        ///
        /// Both are small sizes. The server validates the value and lists the
        /// valid sizes when it rejects one.
        #[arg(long)]
        size: String,
        /// Cloud provider
        #[arg(
            long,
            default_value = "aws",
            value_parser = clap::builder::PossibleValuesParser::new(PgProvider::VALUES)
        )]
        provider: String,
        /// Postgres major version
        #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(PgVersion::VALUES))]
        pg_version: Option<String>,
        /// High-availability type
        #[arg(long, value_parser = clap::builder::PossibleValuesParser::new(PgHaType::VALUES))]
        ha_type: Option<String>,
        /// Number of hot standbys; the default depends on --ha-type
        ///
        /// HA type none takes 0, async takes 1, and sync takes 1 or 2; the
        /// default is the highest count the HA type takes.
        #[arg(long, value_parser = clap::value_parser!(i64).range(0..=2))]
        standby_count: Option<i64>,
        /// Resource tag (repeatable), e.g. --tag env=prod
        #[arg(long)]
        tag: Vec<String>,
        /// Path to a JSON file with a PgConfig object
        #[arg(long)]
        pg_config_file: Option<PathBuf>,
        /// JSON file of PgBouncer parameters with string values
        #[arg(long)]
        pg_bouncer_config_file: Option<PathBuf>,
        /// Allowed IPv4 address or CIDR and ports (repeatable)
        ///
        /// PORTS is a port or inclusive range, e.g. 5432 (Postgres), 6432
        /// (PgBouncer) or 5432..6432.
        #[arg(
            long = "ip-allow",
            value_name = "IP_OR_CIDR:PORTS[=DESCRIPTION]",
            value_parser = parse_postgres_ip_access_entry
        )]
        ip_allow: Vec<PostgresIpAccessListEntry>,
        /// Create with no access rules, blocking public access
        #[arg(long, conflicts_with = "ip_allow")]
        block_public_access: bool,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Update a Postgres service's settings, tags or access rules
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  --size/--ha-type/--standby-count: exit 0 means accepted; each takes minutes. For --size, pass --wait or poll
    `next` until `size` is the new one. HA fields flip at once (so no --wait): check `pg_stat_replication`.
  --new-name changes the service hostname; re-read `cloud postgres get` and update connection strings.
  --remove-ip-allow takes rule IDs from `cloud postgres get`; removals apply before additions.
  Access rule changes can partially succeed: after a failure, read the rules with
    `cloud postgres get` before retrying.")]
    #[command(mut_arg("wait", |arg| {
        arg.help("Wait until the service shows the new --size (progress on stderr)")
    }))]
    Update {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// New service name
        #[arg(long = "new-name", id = "new_name")]
        name: Option<String>,
        /// New instance size, e.g. r6gd.medium (AWS) or c4-standard-lssd-4 (GCP)
        ///
        /// Both are small sizes. The server validates the value and lists the
        /// valid sizes when it rejects one.
        #[arg(long)]
        size: Option<String>,
        /// New high-availability type; not with --wait
        #[arg(
            long,
            conflicts_with = "wait",
            value_parser = clap::builder::PossibleValuesParser::new(PgHaType::VALUES)
        )]
        ha_type: Option<String>,
        /// New number of hot standbys; not with --wait
        ///
        /// HA type none takes 0, async takes 1, and sync takes 1 or 2. A new
        /// --ha-type without this flag gets that type's default count.
        #[arg(long, conflicts_with = "wait", value_parser = clap::value_parser!(i64).range(0..=2))]
        standby_count: Option<i64>,
        /// Turn deletion protection on or off
        ///
        /// Only for organizations with deletion protection enabled.
        #[arg(long)]
        deletion_protection: Option<bool>,
        /// Let remote MCP clients reach the service, or refuse them
        ///
        /// Not for read replicas: they follow their primary.
        #[arg(long, value_name = "BOOL")]
        mcp_enabled: Option<bool>,
        /// Add a tag (repeatable; conflicts with --clear-tags)
        #[arg(long, conflicts_with = "clear_tags")]
        add_tag: Vec<String>,
        /// Remove a tag by key (repeatable; conflicts with --clear-tags)
        #[arg(long, conflicts_with = "clear_tags")]
        remove_tag: Vec<String>,
        /// Remove all tags; conflicts with --add-tag and --remove-tag
        #[arg(long, conflicts_with_all = ["add_tag", "remove_tag"])]
        clear_tags: bool,
        /// IPv4 access rule to create, as in `create --ip-allow` (repeatable)
        #[arg(
            long = "add-ip-allow",
            value_name = "IP_OR_CIDR:PORTS[=DESCRIPTION]",
            value_parser = parse_postgres_ip_access_entry
        )]
        add_ip_allow: Vec<PostgresIpAccessListEntry>,
        /// Access rule ID to remove (repeatable)
        #[arg(
            long = "remove-ip-allow",
            value_name = "RULE_ID",
            value_parser = clap::builder::NonEmptyStringValueParser::new()
        )]
        remove_ip_allow: Vec<String>,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Delete a Postgres service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Irreversible: the service and its data cannot be recovered.
  Deletes from any state, including running — no stop first, unlike `cloud clickhouse delete`.
  Rejected while deletion protection is on: `cloud postgres update --postgres <ID_OR_NAME> --deletion-protection false`.
  Returns once the deletion is accepted: pass --wait, or poll `next` until `resource_not_found`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the service is deleted (progress on stderr)")))]
    Delete {
        #[command(flatten)]
        postgres: ExplicitPostgresSelector,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Manage Postgres CA certificates
    #[command(subcommand)]
    Certs(CertsCommands),

    /// Manage Postgres runtime configuration
    #[command(
        subcommand,
        after_help = "\
CONTEXT FOR AGENTS:
  `replace` sends the whole object — start from `config get --json` output, not a fragment.
  `patch --set` only touches pgConfig; use --file to patch pgBouncerConfig.
  Exit 0 from `patch` or `replace` means accepted; confirm stored values with `config get`.
  If the response requires a restart, run `cloud postgres restart --postgres <ID_OR_NAME>`,
  then reconnect and use `SHOW <setting>` to confirm a Postgres setting is active."
    )]
    Config(ConfigCommands),

    /// Reset the Postgres service password
    #[command(
        group(ArgGroup::new("password_source").required(true).args(["password", "generate"])),
        after_help = "\
CONTEXT FOR AGENTS:
  The response contains no endpoint; use `cloud postgres get --postgres <ID_OR_NAME>` for host and username.
  Prefer a psql password prompt; if a URI embeds the password, percent-encode it first.
  Run it on the primary: read replicas reject it (400) and receive the primary's new password."
    )]
    ResetPassword {
        #[command(flatten)]
        postgres: ExplicitPostgresSelector,
        /// New password (min 12, must include upper, lower, digit)
        #[arg(long, conflicts_with = "generate")]
        password: Option<String>,
        /// Generate a random compliant password and print it once
        #[arg(long, conflicts_with = "password")]
        generate: bool,
    },

    /// Manage Postgres read replicas
    #[command(name = "read-replica", subcommand)]
    ReadReplica(ReadReplicaCommands),

    /// Get Postgres service metrics
    Metrics {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Start time (RFC 3339, at most millisecond precision)
        #[arg(long, value_parser = parse_postgres_window_datetime)]
        from_date: String,
        /// End time (RFC 3339, at most millisecond precision)
        #[arg(long, value_parser = parse_postgres_window_datetime)]
        to_date: String,
        /// Time bucket size in seconds; omit to let the API choose
        #[arg(long, value_parser = clap::value_parser!(i64).range(1..))]
        bucket_size_seconds: Option<i64>,
    },

    /// Inspect Postgres slow query patterns
    #[command(name = "slow-queries", subcommand)]
    SlowQueries(SlowQueryCommands),

    /// Inspect Postgres queries that waited on locks (Beta)
    #[command(name = "blocking-queries", subcommand)]
    BlockingQueries(BlockingQueryCommands),

    /// Get raw Postgres Prometheus metrics
    #[command(
        subcommand,
        after_help = "\
CONTEXT FOR AGENTS:
  Human output is raw Prometheus exposition text.
  --json, including automatic coding-agent mode, returns that text as a JSON string."
    )]
    Prometheus(PrometheusCommands),

    /// Inspect Postgres service backups
    #[command(subcommand)]
    Backup(PostgresBackupCommands),

    /// Manage the Postgres AWS private endpoint (Beta)
    #[command(
        name = "private-endpoint",
        subcommand,
        after_help = "\
CONTEXT FOR AGENTS:
  AWS Postgres services only, in organizations with private endpoints enabled.
  Typical flow: `create --wait` (state=available takes 5 to 10 minutes), create an AWS
    VPC endpoint for endpointServiceName, then `update --add-vpc-endpoint <VPCE_ID>`.
  Connect through privateHostname from an approved VPC endpoint."
    )]
    PrivateEndpoint(PrivateEndpointCommands),

    /// Manage the PostgreSQL Data API (Beta)
    #[command(
        name = "data-api",
        subcommand,
        after_help = "\
CONTEXT FOR AGENTS:
  Beta feature; requires the Data API to be enabled for the organization.
  Serves one database on a primary Postgres service over HTTPS with JWT auth (refused on read replicas).
  `create` returns with state=provisioning: pass --wait, or poll `get` until `ready`.
  `update` changes the JWT provider (pass --audience \"\" to clear audience); `delete` turns it off."
    )]
    DataApi(DataApiCommands),

    /// Manage Postgres JWT authentication providers (Beta)
    #[command(
        name = "jwt-provider",
        subcommand,
        after_help = "\
CONTEXT FOR AGENTS:
  Beta; requires JWT providers to be enabled for the organization (403 otherwise).
  Members of the `chpg_jwt` database role log in with a provider's JWT instead of a password.
  A service has at most 5 providers; read replicas use their primary's and refuse writes.
  Create and update fetch the JWKS URL first; changes can take a moment to take effect."
    )]
    JwtProvider(JwtProviderCommands),

    /// Restore a Postgres service to a point in time
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Creates a NEW service (--name) from the --postgres source's backups; the source is untouched.
  --restore-target must fall inside the source's backup retention window.
  Copies the source's current IPv4 access rules unless --ip-allow or --block-public-access is given.
  No password in the response: the restored service has the source's password as of the request.
  Returns before the new service is usable: pass --wait, or poll `next` until `running`.")]
    #[command(mut_arg("wait", |arg| {
        arg.help("Wait until the restored service is running (progress on stderr)")
    }))]
    Restore {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Name for the restored service
        #[arg(long)]
        name: String,
        /// Point-in-time target (ISO 8601 / RFC 3339, e.g. 2026-04-16T12:00:00Z)
        #[arg(long, value_parser = parse_datetime)]
        restore_target: String,
        /// Resource tag (repeatable), e.g. --tag env=prod
        #[arg(long)]
        tag: Vec<String>,
        /// Path to a JSON file with a PgConfig object
        #[arg(long)]
        pg_config_file: Option<PathBuf>,
        /// JSON file of PgBouncer parameters with string values
        #[arg(long)]
        pg_bouncer_config_file: Option<PathBuf>,
        /// Allowed IPv4 address or CIDR and ports, replacing the source's rules (repeatable)
        ///
        /// PORTS is a port or inclusive range, e.g. 5432 (Postgres), 6432
        /// (PgBouncer) or 5432..6432.
        #[arg(
            long = "ip-allow",
            value_name = "IP_OR_CIDR:PORTS[=DESCRIPTION]",
            value_parser = parse_postgres_ip_access_entry
        )]
        ip_allow: Vec<PostgresIpAccessListEntry>,
        /// Restore with no access rules, blocking public access
        #[arg(long, conflicts_with = "ip_allow")]
        block_public_access: bool,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Restart a Postgres service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Before restarting, record `SELECT pg_postmaster_start_time()` through psql.
  Exit 0 means accepted, not completed; state=running or readiness alone does not prove a restart.
  After connections recover, run it again; a later timestamp confirms a restart after the baseline.")]
    Restart {
        #[command(flatten)]
        postgres: ExplicitPostgresSelector,
    },

    /// Promote a read replica to primary
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Exit 0 means accepted, not completed; promotion is asynchronous.
  The replica becomes an independent primary service; its source remains primary.
  Pass --wait, or poll `next` (`cloud postgres get --postgres <ID_OR_NAME> --json`) until isPrimary=true.")]
    #[command(mut_arg("wait", |arg| {
        arg.help("Wait until the service is a primary (progress on stderr)")
    }))]
    Promote {
        #[command(flatten)]
        postgres: ExplicitPostgresSelector,

        #[command(flatten)]
        wait: WaitArgs,
    },

    /// Switch a primary over to a standby or a new server
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Exit 0 means accepted, not completed; asynchronous, and may wait for the maintenance window.
  Moves the primary onto its standby, or without HA onto a newly provisioned server; never a no-op.
  The target catches up, a planned failover switches to it, then the old server is removed.
  Clients reconnect at failover. Service state, isPrimary and readiness do not confirm completion.")]
    Switchover {
        #[command(flatten)]
        postgres: ExplicitPostgresSelector,
    },
}

#[derive(Subcommand)]
pub enum CertsCommands {
    /// Get the CA certificate bundle (PEM) for a Postgres service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Prints raw PEM to stdout; --json wraps it as {\"certificate\": ...}, and coding agents
  get --json automatically — use --output to write a usable file.")]
    Get {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Write PEM to the given file (mode 0600 on unix) instead of stdout
        #[arg(long)]
        output: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub enum ConfigCommands {
    /// Get the runtime configuration (pgConfig + pgBouncerConfig)
    Get {
        #[command(flatten)]
        postgres: PostgresSelector,
    },
    /// Replace the whole runtime configuration from a file
    Replace {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Complete PostgresInstanceConfig JSON file, or - for stdin
        ///
        /// Not a fragment: use a document obtained from `config get --json`.
        #[arg(long, value_name = "PATH")]
        file: PathBuf,
    },
    /// Change selected runtime configuration fields
    #[command(
        group(ArgGroup::new("patch_source").required(true).args(["sets", "file"]))
    )]
    Patch {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Set a pgConfig field (repeatable), e.g. --set max_connections=500
        ///
        /// Values parse as JSON first, falling back to a string
        /// (statement_timeout=5s). Last value wins on a duplicate key.
        #[arg(long = "set", conflicts_with = "file")]
        sets: Vec<String>,
        /// JSON file with both pgConfig and pgBouncerConfig, or - for stdin
        #[arg(long, value_name = "PATH", conflicts_with = "sets")]
        file: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
pub enum ReadReplicaCommands {
    /// Create a read replica of an existing Postgres service
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  The replica inherits the --postgres source's provider, region, size and version.
  The response has no password; use its ID with `get` for the replica endpoint.
  The replica uses the source's password and follows later resets made on the source.
  Returns before the replica is usable: pass --wait, or poll `next` until `running`.
  Next: `cloud postgres promote --postgres <ID_OR_NAME>` to make it primary.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the replica is running (progress on stderr)")))]
    Create {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Name for the new replica
        #[arg(long)]
        name: String,
        /// Resource tag (repeatable), e.g. --tag env=prod
        #[arg(long)]
        tag: Vec<String>,
        /// Path to a JSON file with a PgConfig object
        #[arg(long)]
        pg_config_file: Option<PathBuf>,
        /// JSON file of PgBouncer parameters with string values
        #[arg(long)]
        pg_bouncer_config_file: Option<PathBuf>,

        #[command(flatten)]
        wait: WaitArgs,
    },
}

#[derive(Subcommand)]
pub enum PostgresBackupCommands {
    /// List Postgres service backups
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Restore targets a point in time, not a backup key: `cloud postgres restore --restore-target`.")]
    List {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Cursor from nextCursor
        #[arg(long, allow_hyphen_values = true)]
        cursor: Option<String>,
        /// Maximum records per page (1–100)
        #[arg(long, allow_negative_numbers = true, value_parser = clap::value_parser!(i64).range(1..=100))]
        limit: Option<i64>,
    },
}

#[derive(Subcommand)]
pub enum PrivateEndpointCommands {
    /// Get the private endpoint of a Postgres service (Beta)
    Get {
        #[command(flatten)]
        postgres: PostgresSelector,
    },
    /// Create the private endpoint of a Postgres service (Beta)
    #[command(mut_arg("wait", |arg| {
        arg.help("Wait until the endpoint is available (progress on stderr)")
    }))]
    Create {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// AWS region, other than the service's, that may connect (repeatable)
        ///
        /// Requires cross-region private endpoints for the organization.
        #[arg(
            long = "supported-region",
            value_name = "REGION",
            value_parser = NonEmptyStringValueParser::new()
        )]
        supported_region: Vec<String>,

        #[command(flatten)]
        wait: WaitArgs,
    },
    /// Approve VPC endpoints or change supported regions (Beta)
    #[command(
        group(ArgGroup::new("private_endpoint_change").required(true).multiple(true).args([
            "add_vpc_endpoint", "remove_vpc_endpoint", "add_region", "remove_region"
        ])),
        after_help = "\
CONTEXT FOR AGENTS:
  Other approvals and regions are kept. Removing one that is not listed exits 0 with a
    warning on stderr. Removed VPC endpoints can no longer connect."
    )]
    Update {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// VPC endpoint to approve (repeatable)
        #[arg(
            long = "add-vpc-endpoint",
            value_name = "VPCE_ID[=DESCRIPTION]",
            value_parser = parse_vpc_endpoint
        )]
        add_vpc_endpoint: Vec<PostgresPrivateEndpointVpcEndpoint>,
        /// Approved VPC endpoint to remove (repeatable)
        #[arg(
            long = "remove-vpc-endpoint",
            value_name = "VPCE_ID",
            value_parser = NonEmptyStringValueParser::new()
        )]
        remove_vpc_endpoint: Vec<String>,
        /// AWS region to allow connections from (repeatable)
        #[arg(
            long = "add-region",
            value_name = "REGION",
            value_parser = NonEmptyStringValueParser::new()
        )]
        add_region: Vec<String>,
        /// Supported region to remove (repeatable)
        #[arg(
            long = "remove-region",
            value_name = "REGION",
            value_parser = NonEmptyStringValueParser::new()
        )]
        remove_region: Vec<String>,
    },
    /// Delete the private endpoint of a Postgres service (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Connections through approved VPC endpoints stop working; `create` makes a new endpoint
    service with a new endpointServiceName, so VPC endpoints must be recreated.")]
    Delete {
        #[command(flatten)]
        postgres: ExplicitPostgresSelector,
    },
}

impl PrivateEndpointCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::Get { .. } => false,
            Self::Create { .. } | Self::Update { .. } | Self::Delete { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum DataApiCommands {
    /// Get Data API details (Beta)
    Get {
        #[command(flatten)]
        postgres: PostgresSelector,
    },
    /// Turn on the PostgreSQL Data API (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Creates authenticator/authenticated/anonymous/anon roles and auth schema helpers (kept after delete).
  Returns with state=provisioning: pass --wait, or poll `next` until `ready`.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the Data API is ready")))]
    Create {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Database to serve (cannot be ubi_admin or a template)
        #[arg(
            long,
            value_name = "DATABASE",
            value_parser = NonEmptyStringValueParser::new()
        )]
        database: String,
        /// HTTPS JWKS URL for the login provider's public keys
        #[arg(
            long,
            value_name = "URL",
            value_parser = NonEmptyStringValueParser::new()
        )]
        keys_url: String,
        /// JWT issuer (iss) required on tokens
        #[arg(
            long,
            value_name = "ISSUER",
            value_parser = NonEmptyStringValueParser::new()
        )]
        issuer: String,
        /// JWT audience (aud) required on tokens
        #[arg(
            long,
            value_name = "AUDIENCE",
            value_parser = NonEmptyStringValueParser::new()
        )]
        audience: Option<String>,
        /// JWT claim path naming the Postgres role (default: .role)
        #[arg(
            long,
            value_name = "CLAIM",
            value_parser = NonEmptyStringValueParser::new()
        )]
        role_claim: Option<String>,

        #[command(flatten)]
        wait: WaitArgs,
    },
    /// Update the PostgreSQL Data API (Beta)
    #[command(
        group(ArgGroup::new("data_api_update_fields").required(true).multiple(true)),
        after_help = "\
CONTEXT FOR AGENTS:
  Unset flags keep their current value; state becomes provisioning until the new provider takes effect."
    )]
    Update {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// HTTPS JWKS URL for the login provider's public keys
        #[arg(
            long,
            value_name = "URL",
            group = "data_api_update_fields",
            value_parser = NonEmptyStringValueParser::new()
        )]
        keys_url: Option<String>,
        /// JWT issuer (iss) required on tokens
        #[arg(
            long,
            value_name = "ISSUER",
            group = "data_api_update_fields",
            value_parser = NonEmptyStringValueParser::new()
        )]
        issuer: Option<String>,
        /// JWT audience (aud) required on tokens (pass "" to clear)
        #[arg(long, value_name = "AUDIENCE", group = "data_api_update_fields")]
        audience: Option<String>,
        /// JWT claim path naming the Postgres role (e.g. .role)
        #[arg(
            long,
            value_name = "CLAIM",
            group = "data_api_update_fields",
            value_parser = NonEmptyStringValueParser::new()
        )]
        role_claim: Option<String>,
    },
    /// Turn off the PostgreSQL Data API (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Apps calling the Data API URL stop working. Roles, auth schema helpers and grants remain in the database.")]
    Delete {
        #[command(flatten)]
        postgres: ExplicitPostgresSelector,
    },
}

impl DataApiCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::Get { .. } => false,
            Self::Create { .. } | Self::Update { .. } | Self::Delete { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum JwtProviderCommands {
    /// List JWT providers (Beta)
    List {
        #[command(flatten)]
        postgres: PostgresSelector,
    },
    /// Get JWT provider details (Beta)
    Get {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// JWT provider ID (from `cloud postgres jwt-provider list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        jwt_provider_id: String,
    },
    /// Create a JWT provider (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Without --subject, the token subject (sub) must be the name of the role it logs in as.
  The same issuer and audience twice is refused with 409; the issuer cannot be changed later.")]
    Create {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Expected `iss` claim of the tokens, matched exactly
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        issuer: String,
        /// Expected `aud` claim of the tokens, e.g. the Postgres service ID
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        audience: String,
        /// Public https:// URL of the JSON Web Key Set
        #[arg(long, value_name = "URL", value_parser = NonEmptyStringValueParser::new())]
        jwks_url: String,
        /// Token subject and the role it logs in as (repeatable)
        #[arg(long = "subject", value_name = "SUBJECT=ROLE", value_parser = parse_jwt_subject)]
        subjects: Vec<(String, String)>,
    },
    /// Update a JWT provider (Beta)
    #[command(
        group(ArgGroup::new("jwt_provider_update_fields").required(true).multiple(true).args([
            "audience", "jwks_url", "subjects", "clear_subjects"
        ])),
        after_help = "\
CONTEXT FOR AGENTS:
  Omitted flags keep their value. --subject replaces the whole subject map: pass every entry to keep."
    )]
    Update {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// JWT provider ID (from `cloud postgres jwt-provider list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        jwt_provider_id: String,
        /// Expected `aud` claim of the tokens
        #[arg(long, value_parser = NonEmptyStringValueParser::new())]
        audience: Option<String>,
        /// Public https:// URL of the JSON Web Key Set
        #[arg(long, value_name = "URL", value_parser = NonEmptyStringValueParser::new())]
        jwks_url: Option<String>,
        /// Entry of the new subject map (repeatable; not with --clear-subjects)
        #[arg(
            long = "subject",
            value_name = "SUBJECT=ROLE",
            value_parser = parse_jwt_subject,
            conflicts_with = "clear_subjects"
        )]
        subjects: Vec<(String, String)>,
        /// Remove the subject map (the subject must then be the role name)
        #[arg(long)]
        clear_subjects: bool,
    },
    /// Delete a JWT provider (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Tokens from the provider are no longer accepted.")]
    Delete {
        #[command(flatten)]
        postgres: ExplicitPostgresSelector,
        /// JWT provider ID (from `cloud postgres jwt-provider list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        jwt_provider_id: String,
    },
}

impl JwtProviderCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
            Self::Create { .. } | Self::Update { .. } | Self::Delete { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum PrometheusCommands {
    /// Get metrics for one Postgres service
    Service {
        #[command(flatten)]
        postgres: PostgresSelector,
    },
    /// Get metrics for all Postgres services in an organization
    Org,
}

#[derive(Subcommand)]
pub enum SlowQueryCommands {
    /// List slow query patterns
    List {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Inclusive start time (RFC 3339, at most millisecond precision)
        #[arg(long, value_parser = parse_postgres_window_datetime)]
        from_date: String,
        /// Inclusive end time (RFC 3339, at most millisecond precision; minute granularity)
        #[arg(long, value_parser = parse_postgres_window_datetime)]
        to_date: String,
        /// Filter by database name
        #[arg(long)]
        db_name: Option<String>,
        /// Filter by database user
        #[arg(long)]
        db_user: Option<String>,
        /// Filter by database operation
        #[arg(long)]
        db_operation: Option<String>,
        /// Filter by application name
        #[arg(long)]
        app: Option<String>,
        /// Field used to sort results
        #[arg(
            long,
            value_parser = clap::builder::PossibleValuesParser::new(
                SlowQueryPatternsGetListSortby::VALUES
            )
        )]
        sort_by: Option<String>,
        /// Sort order
        #[arg(
            long,
            value_parser = clap::builder::PossibleValuesParser::new(
                SlowQueryPatternsGetListSortorder::VALUES
            )
        )]
        sort_order: Option<String>,
        /// Maximum number of patterns to return
        #[arg(long, allow_hyphen_values = true, value_parser = clap::value_parser!(i64).range(1..=500))]
        limit: Option<i64>,
        /// Number of patterns to skip
        #[arg(
            long,
            allow_hyphen_values = true,
            value_parser = clap::value_parser!(i64).range(0..)
        )]
        offset: Option<i64>,
    },
    /// Get a slow query pattern with recent executions
    Get {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Stable query pattern ID (from `slow-queries list`)
        #[arg(
            long = "query-id",
            value_name = "ID",
            value_parser = NonEmptyStringValueParser::new()
        )]
        query_id: String,
        /// Database name from the list result
        #[arg(long)]
        db_name: String,
        /// Database user from the list result
        #[arg(long)]
        db_user: String,
        /// Database operation from the list result
        #[arg(long)]
        db_operation: String,
        /// Application name from the list result
        #[arg(long)]
        app: Option<String>,
        /// Execution timestamp (RFC 3339, at most millisecond precision)
        ///
        /// Converted to UTC. Recent executions currently cover the last
        /// 24 hours whatever the value.
        #[arg(long, value_parser = parse_postgres_window_datetime)]
        timestamp: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum BlockingQueryCommands {
    /// List queries blocked by other queries (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Each row is one waiting query and one direct blocker, most-sampled first.
  --to-date must be after --from-date and at most 31 days later.
  Empty unless blocking query collection is on for the service (Cloud console).")]
    List {
        #[command(flatten)]
        postgres: PostgresSelector,
        /// Inclusive start time (RFC 3339, at most millisecond precision)
        #[arg(long, value_parser = parse_postgres_window_datetime)]
        from_date: String,
        /// Inclusive end time (RFC 3339, at most millisecond precision)
        #[arg(long, value_parser = parse_postgres_window_datetime)]
        to_date: String,
        /// Filter by the waiting sessions' database name
        #[arg(long)]
        db_name: Option<String>,
        /// Filter by the waiting sessions' database user
        #[arg(long)]
        db_user: Option<String>,
        /// Filter by the waiting sessions' application name ("" for none)
        #[arg(long)]
        app: Option<String>,
        /// Maximum number of groups to return
        #[arg(long, allow_hyphen_values = true, value_parser = clap::value_parser!(i64).range(1..=2000))]
        limit: Option<i64>,
        /// Number of groups to skip
        #[arg(
            long,
            allow_hyphen_values = true,
            value_parser = clap::value_parser!(i64).range(0..)
        )]
        offset: Option<i64>,
    },
}

impl PrometheusCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::Service { .. } | Self::Org => false,
        }
    }
}

impl SlowQueryCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
        }
    }
}

impl BlockingQueryCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::List { .. } => false,
        }
    }
}

impl PostgresCommands {
    pub fn is_write(&self) -> bool {
        match self {
            PostgresCommands::List { .. }
            | PostgresCommands::Get { .. }
            | PostgresCommands::Query { .. }
            | PostgresCommands::Metrics { .. }
            | PostgresCommands::Logs { .. } => false,
            PostgresCommands::SlowQueries(command) => command.is_write(),
            PostgresCommands::BlockingQueries(command) => command.is_write(),
            PostgresCommands::Prometheus(command) => command.is_write(),
            PostgresCommands::Backup(PostgresBackupCommands::List { .. }) => false,
            PostgresCommands::PrivateEndpoint(command) => command.is_write(),
            PostgresCommands::DataApi(command) => command.is_write(),
            PostgresCommands::JwtProvider(command) => command.is_write(),
            PostgresCommands::Certs(CertsCommands::Get { .. }) => false,
            PostgresCommands::Config(ConfigCommands::Get { .. }) => false,

            PostgresCommands::Create { .. }
            | PostgresCommands::Update { .. }
            | PostgresCommands::Delete { .. }
            | PostgresCommands::ResetPassword { .. }
            | PostgresCommands::Restore { .. }
            | PostgresCommands::Restart { .. }
            | PostgresCommands::Promote { .. }
            | PostgresCommands::Switchover { .. } => true,
            PostgresCommands::Config(ConfigCommands::Replace { .. })
            | PostgresCommands::Config(ConfigCommands::Patch { .. }) => true,
            PostgresCommands::ReadReplica(ReadReplicaCommands::Create { .. }) => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::Cli;
    use crate::cloud::postgres::lifecycle::tests::access_rule;
    use clap::Parser;
    use std::path::Path;

    #[test]
    fn primary_json_file_argument_contract() {
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "postgres",
                "config",
                "replace",
                "--postgres",
                "pg-1",
            ],
            "file",
            &[],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "postgres", "config", "patch", "--postgres", "pg-1"],
            "file",
            &[],
        );
    }

    #[derive(Parser)]
    struct PostgresCli {
        #[command(subcommand)]
        command: PostgresCommands,
    }

    fn parse_postgres(args: &[&str]) -> PostgresCommands {
        let cli = Cli::try_parse_from(args).expect("parse");
        let crate::cli::Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud command");
        };
        crate::cloud::cli::tests::assert_org_selector(&cloud, args);
        let crate::cloud::cli::CloudCommands::Postgres { command } = cloud.command else {
            panic!("expected postgres command");
        };
        command
    }

    /// Every command that selects an existing service, with its other required
    /// arguments, and whether `--postgres` is required (the pin is ignored).
    fn service_commands() -> Vec<(Vec<&'static str>, bool)> {
        let slow_query = [
            "--query-id",
            "q-1",
            "--db-name",
            "app",
            "--db-user",
            "reader",
            "--db-operation",
            "SELECT",
        ];
        let restore = [
            "--name",
            "restored",
            "--restore-target",
            "2026-04-16T12:00:00Z",
        ];
        let command = |path: &[&'static str], rest: &[&'static str], explicit: bool| {
            ([path, rest].concat(), explicit)
        };
        vec![
            command(&["get"], &[], false),
            command(&["query"], &["--query", "SELECT 1"], false),
            command(&["logs"], &WINDOW, false),
            command(&["update"], &["--size", "c6gd.large"], false),
            command(&["certs", "get"], &[], false),
            command(&["config", "get"], &[], false),
            command(&["config", "replace"], &["--file", "c.json"], false),
            command(
                &["config", "patch"],
                &["--set", "max_connections=500"],
                false,
            ),
            command(&["metrics"], &WINDOW, false),
            command(&["slow-queries", "list"], &WINDOW, false),
            command(&["slow-queries", "get"], &slow_query, false),
            command(&["blocking-queries", "list"], &WINDOW, false),
            command(&["prometheus", "service"], &[], false),
            command(&["backup", "list"], &[], false),
            command(&["private-endpoint", "get"], &[], false),
            command(&["private-endpoint", "create"], &[], false),
            command(
                &["private-endpoint", "update"],
                &["--add-region", "us-west-2"],
                false,
            ),
            command(&["data-api", "get"], &[], false),
            command(
                &["data-api", "create"],
                &[
                    "--database",
                    "app",
                    "--keys-url",
                    "https://auth.example.com/.well-known/jwks.json",
                    "--issuer",
                    "https://auth.example.com/",
                ],
                false,
            ),
            command(
                &["data-api", "update"],
                &["--issuer", "https://auth.example.com/"],
                false,
            ),
            command(&["restore"], &restore, false),
            command(&["read-replica", "create"], &["--name", "replica"], false),
            command(&["delete"], &[], true),
            command(&["reset-password"], &["--generate"], true),
            command(&["restart"], &[], true),
            command(&["switchover"], &[], true),
            command(&["promote"], &[], true),
            command(&["private-endpoint", "delete"], &[], true),
            command(&["data-api", "delete"], &[], true),
            command(&["jwt-provider", "list"], &[], false),
            command(&["jwt-provider", "get"], &JWT_PROVIDER_ID, false),
            command(
                &["jwt-provider", "create"],
                &[
                    "--issuer",
                    "https://auth.example.com/",
                    "--audience",
                    "pg-1",
                    "--jwks-url",
                    "https://auth.example.com/jwks.json",
                ],
                false,
            ),
            command(
                &["jwt-provider", "update"],
                &[&JWT_PROVIDER_ID[..], &["--clear-subjects"]].concat(),
                false,
            ),
            command(&["jwt-provider", "delete"], &JWT_PROVIDER_ID, true),
        ]
    }

    #[test]
    fn existing_services_are_selected_by_flag_and_only_destructive_commands_require_it() {
        for (command, explicit) in service_commands() {
            let args = |selector: &[&'static str]| {
                [
                    &["clickhousectl", "cloud", "postgres"][..],
                    &command,
                    selector,
                ]
                .concat()
            };
            for selector in [&["--postgres", "pg-1"][..], &["--postgres", "analytics"]] {
                parse_postgres(&args(selector));
            }
            let unflagged = Cli::try_parse_from(args(&[]));
            if explicit {
                assert_eq!(
                    unflagged.err().unwrap().kind(),
                    clap::error::ErrorKind::MissingRequiredArgument,
                    "{command:?}"
                );
            } else {
                assert!(unflagged.is_ok(), "{command:?}: {:?}", unflagged.err());
            }
        }
    }

    #[test]
    fn restore_and_read_replica_take_the_source_by_flag_and_the_new_name_by_name() {
        for (command, rest) in [
            (
                &["restore"][..],
                &["--restore-target", "2026-04-16T12:00:00Z"][..],
            ),
            (&["read-replica", "create"], &[]),
        ] {
            let args = |extra: &[&'static str]| {
                [
                    &["clickhousectl", "cloud", "postgres"][..],
                    command,
                    extra,
                    rest,
                ]
                .concat()
            };
            let (source, name) =
                match parse_postgres(&args(&["--postgres", "src", "--name", "new"])) {
                    PostgresCommands::Restore { postgres, name, .. }
                    | PostgresCommands::ReadReplica(ReadReplicaCommands::Create {
                        postgres,
                        name,
                        ..
                    }) => (postgres.postgres, name),
                    _ => panic!("expected restore or read-replica create"),
                };
            assert_eq!(source.as_deref(), Some("src"), "{command:?}");
            assert_eq!(name, "new", "{command:?}");
            assert_eq!(
                Cli::try_parse_from(args(&["--postgres", "src"]))
                    .err()
                    .unwrap()
                    .kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "{command:?}"
            );
        }
    }

    #[test]
    fn parses_backup_list_pagination_as_read() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "backup",
            "list",
            "--postgres",
            "pg-1",
        ]);
        assert!(!cmd.is_write());
        let PostgresCommands::Backup(PostgresBackupCommands::List {
            postgres,
            cursor,
            limit,
        }) = cmd
        else {
            panic!("expected backup list");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert!(cursor.is_none());
        assert!(limit.is_none());

        for limit_value in ["1", "100"] {
            let cmd = parse_postgres(&[
                "clickhousectl",
                "cloud",
                "postgres",
                "backup",
                "list",
                "--postgres",
                "pg-1",
                "--cursor",
                "-next+/=",
                "--limit",
                limit_value,
                "--org",
                "org-1",
            ]);
            assert!(!cmd.is_write());
            let PostgresCommands::Backup(PostgresBackupCommands::List { cursor, limit, .. }) = cmd
            else {
                panic!("expected backup list");
            };
            assert_eq!(cursor.as_deref(), Some("-next+/="));
            assert_eq!(limit, Some(limit_value.parse().unwrap()));
        }
    }

    #[test]
    fn backup_list_bounds_limit() {
        let base = ["clickhousectl", "cloud", "postgres", "backup", "list"];
        for value in ["-1", "0", "101", "many"] {
            let mut args = base.to_vec();
            args.extend(["--postgres", "pg-1", "--limit", value]);
            assert_eq!(
                Cli::try_parse_from(args).err().unwrap().kind(),
                clap::error::ErrorKind::ValueValidation,
                "{value}"
            );
        }
        assert!(Cli::try_parse_from(["clickhousectl", "cloud", "postgres", "backup"]).is_err());
    }

    #[test]
    fn parses_postgres_list_with_filters() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "list",
            "--filter",
            "state=running",
            "--filter",
            "region=us-east-1",
            "--filter",
            "isPrimary=false",
        ]);
        let PostgresCommands::List { filter, .. } = cmd else {
            panic!("expected list");
        };
        assert_eq!(
            filter,
            vec![
                PostgresListFilter::State("running".to_string()),
                PostgresListFilter::Region("us-east-1".to_string()),
                PostgresListFilter::IsPrimary(false),
            ]
        );
    }

    fn list_filter_error(filter: &str) -> String {
        let err = PostgresCli::try_parse_from(["clickhousectl", "list", "--filter", filter])
            .err()
            .expect("expected parse error");
        assert_eq!(err.kind(), clap::error::ErrorKind::ValueValidation);
        assert_eq!(err.exit_code(), 2, "filter errors must be usage errors");
        let message = err.to_string();
        let diagnostic = parse_postgres_list_filter(filter).unwrap_err();
        assert!(message.contains(&diagnostic), "{message}");
        message
    }

    #[test]
    fn rejects_an_unknown_postgres_list_filter_key() {
        let message = list_filter_error("bogus=1");
        for key in ["state", "region", "name", "provider", "isPrimary"] {
            assert!(message.contains(key), "{key} missing from: {message}");
        }
    }

    #[test]
    fn rejects_a_postgres_list_filter_without_a_value() {
        list_filter_error("state=");
        list_filter_error("name=   ");
    }

    #[test]
    fn rejects_a_postgres_list_filter_without_an_equals_sign() {
        list_filter_error("state");
    }

    #[test]
    fn rejects_a_non_boolean_is_primary_postgres_list_filter() {
        list_filter_error("isPrimary=maybe");
    }

    #[test]
    fn parses_postgres_query_sources_database_and_selectors() {
        let minimal = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "query",
            "--postgres",
            "pg-1",
        ]);
        assert!(!minimal.is_write());
        let PostgresCommands::Query {
            postgres,
            query,
            queries_file,
            database,
        } = minimal
        else {
            panic!("expected query");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert!(query.is_none() && queries_file.is_none() && database.is_none());

        for flag in ["--query", "-q"] {
            let command = parse_postgres(&[
                "clickhousectl",
                "cloud",
                "postgres",
                "query",
                "--postgres",
                "analytics",
                flag,
                "SELECT 1",
                "--database",
                "reporting",
            ]);
            assert!(!command.is_write());
            let PostgresCommands::Query {
                postgres,
                query,
                queries_file,
                database,
            } = command
            else {
                panic!("expected query");
            };
            assert_eq!(postgres.postgres.as_deref(), Some("analytics"));
            assert_eq!(query.as_deref(), Some("SELECT 1"));
            assert_eq!(database.as_deref(), Some("reporting"));
            assert!(queries_file.is_none());
        }
        for path in ["queries.sql", "-"] {
            let command = parse_postgres(&[
                "clickhousectl",
                "cloud",
                "postgres",
                "query",
                "--postgres",
                "pg-1",
                "--queries-file",
                path,
            ]);
            let PostgresCommands::Query { queries_file, .. } = command else {
                panic!("expected query")
            };
            assert_eq!(queries_file.as_deref(), Some(Path::new(path)));
        }
    }

    #[test]
    fn postgres_query_rejects_conflicting_sources() {
        for arguments in [
            vec![
                "--postgres",
                "pg-1",
                "--query",
                "SELECT 1",
                "--queries-file",
                "-",
            ],
            vec![
                "--postgres",
                "pg-1",
                "--query",
                "SELECT 1",
                "--query",
                "SELECT 2",
            ],
        ] {
            let error = Cli::try_parse_from(
                ["clickhousectl", "cloud", "postgres", "query"]
                    .into_iter()
                    .chain(arguments),
            )
            .err()
            .expect("conflicting arguments must fail");
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
    }

    #[test]
    fn parses_postgres_logs_minimal() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "logs",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-08-01T00:00:00Z",
            "--to-date",
            "2026-08-02T00:00:00Z",
        ]);
        let PostgresCommands::Logs {
            postgres,
            from_date,
            to_date,
            body_contains,
            severity,
            sort_order,
            limit,
            offset,
            ..
        } = &cmd
        else {
            panic!("expected logs");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert_eq!(from_date, "2026-08-01T00:00:00Z");
        assert_eq!(to_date, "2026-08-02T00:00:00Z");
        assert_eq!(body_contains, &None);
        assert_eq!(severity, &None);
        assert_eq!(sort_order, &None);
        assert_eq!(limit, &None);
        assert_eq!(offset, &None);
        assert!(!cmd.is_write());
    }

    #[test]
    fn parses_postgres_logs_maximal() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "logs",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-08-01T00:00:00+01:00",
            "--to-date",
            "2026-08-02T00:00:00+01:00",
            "--body-contains",
            "checkpoint complete",
            "--severity",
            "LOG",
            "--sort-order",
            "asc",
            "--limit",
            "2000",
            "--offset",
            "0",
            "--org",
            "org-1",
        ]);
        let PostgresCommands::Logs {
            body_contains,
            severity,
            sort_order,
            limit,
            offset,
            ..
        } = cmd
        else {
            panic!("expected logs");
        };
        assert_eq!(body_contains.as_deref(), Some("checkpoint complete"));
        assert_eq!(severity, Some(PostgresLogsGetListSeverity::Log));
        assert_eq!(sort_order, Some(PostgresLogsGetListSortorder::Asc));
        assert_eq!(limit, Some(2000));
        assert_eq!(offset, Some(0));
    }

    #[test]
    fn postgres_logs_sort_order_exposes_every_supported_value() {
        use clap::CommandFactory;

        let command = PostgresCli::command();
        let sort_order = command
            .get_subcommands()
            .find(|subcommand| subcommand.get_name() == "logs")
            .and_then(|logs| {
                logs.get_arguments()
                    .find(|arg| arg.get_id() == "sort_order")
            })
            .expect("logs --sort-order argument");
        let possible_values: Vec<_> = sort_order
            .get_possible_values()
            .into_iter()
            .map(|value| value.get_name().to_string())
            .collect();
        assert_eq!(possible_values, POSTGRES_LOG_SORT_ORDERS);

        for &value in POSTGRES_LOG_SORT_ORDERS {
            let cmd = parse_postgres(&[
                "clickhousectl",
                "cloud",
                "postgres",
                "logs",
                "--postgres",
                "pg-1",
                "--from-date",
                "2026-08-01T00:00:00Z",
                "--to-date",
                "2026-08-02T00:00:00Z",
                "--sort-order",
                value,
            ]);
            let PostgresCommands::Logs { sort_order, .. } = cmd else {
                panic!("expected logs");
            };
            assert_eq!(
                sort_order.as_ref().map(ToString::to_string).as_deref(),
                Some(value)
            );
        }
    }

    #[test]
    fn postgres_logs_severity_accepts_the_supported_levels_in_any_case() {
        use clap::CommandFactory;

        let command = PostgresCli::command();
        let severity = command
            .get_subcommands()
            .find(|subcommand| subcommand.get_name() == "logs")
            .and_then(|logs| logs.get_arguments().find(|arg| arg.get_id() == "severity"))
            .expect("logs --severity argument");
        let possible_values: Vec<_> = severity
            .get_possible_values()
            .into_iter()
            .map(|value| value.get_name().to_string())
            .collect();
        assert_eq!(possible_values, PostgresLogsGetListSeverity::VALUES);

        for level in PostgresLogsGetListSeverity::VALUES {
            for input in [level.to_string(), level.to_lowercase()] {
                let cmd = parse_postgres(&[
                    "clickhousectl",
                    "cloud",
                    "postgres",
                    "logs",
                    "--postgres",
                    "pg-1",
                    "--from-date",
                    "2026-08-01T00:00:00Z",
                    "--to-date",
                    "2026-08-02T00:00:00Z",
                    "--severity",
                    &input,
                ]);
                let PostgresCommands::Logs { severity, .. } = cmd else {
                    panic!("expected logs");
                };
                let severity = severity.expect("severity");
                assert!(
                    !matches!(severity, PostgresLogsGetListSeverity::Unknown(_)),
                    "{input} must map to a known severity"
                );
                assert_eq!(severity.to_string(), *level);
            }
        }
    }

    #[test]
    fn rejects_invalid_postgres_logs_flag_values() {
        let invalid_datetime = PostgresCli::try_parse_from([
            "clickhousectl",
            "logs",
            "--postgres",
            "pg-1",
            "--from-date",
            "yesterday",
            "--to-date",
            "2026-08-02T00:00:00Z",
        ])
        .err()
        .expect("expected invalid datetime");
        assert_eq!(
            invalid_datetime.kind(),
            clap::error::ErrorKind::ValueValidation
        );

        for (flag, value, expected_kind) in [
            (
                "--sort-order",
                "newest",
                clap::error::ErrorKind::InvalidValue,
            ),
            ("--limit", "-1", clap::error::ErrorKind::ValueValidation),
            ("--limit", "0", clap::error::ErrorKind::ValueValidation),
            ("--limit", "2001", clap::error::ErrorKind::ValueValidation),
            ("--offset", "-1", clap::error::ErrorKind::ValueValidation),
            ("--severity", "WARN", clap::error::ErrorKind::InvalidValue),
            ("--severity", "DEBUG1", clap::error::ErrorKind::InvalidValue),
        ] {
            let mut args = vec![
                "clickhousectl",
                "logs",
                "--postgres",
                "pg-1",
                "--from-date",
                "2026-08-01T00:00:00Z",
                "--to-date",
                "2026-08-02T00:00:00Z",
            ];
            args.extend([flag, value]);
            let error = PostgresCli::try_parse_from(args)
                .err()
                .expect("expected invalid logs option");
            assert_eq!(error.kind(), expected_kind);
        }
    }

    #[test]
    fn parses_postgres_create_minimal() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "create",
            "--name",
            "pg1",
            "--region",
            "us-east-1",
            "--size",
            "m7i.2xlarge",
        ]);
        let PostgresCommands::Create {
            name,
            region,
            size,
            provider,
            pg_version,
            ha_type,
            ..
        } = cmd
        else {
            panic!("expected create");
        };
        assert_eq!(name, "pg1");
        assert_eq!(region, "us-east-1");
        assert_eq!(size, "m7i.2xlarge");
        assert_eq!(provider, "aws");
        assert!(pg_version.is_none());
        assert!(ha_type.is_none());
    }

    #[test]
    fn postgres_create_provider_uses_the_api_value_set() {
        for provider in PgProvider::VALUES {
            let cmd = parse_postgres(&[
                "clickhousectl",
                "cloud",
                "postgres",
                "create",
                "--name",
                "pg1",
                "--region",
                "us-east-1",
                "--size",
                "m7i.2xlarge",
                "--provider",
                provider,
            ]);
            let PostgresCommands::Create {
                provider: parsed, ..
            } = cmd
            else {
                panic!("expected create");
            };
            assert_eq!(parsed, *provider);
        }

        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "create",
            "--name",
            "pg1",
            "--region",
            "us-east-1",
            "--size",
            "m7i.2xlarge",
            "--provider",
            "azure",
        ])
        .err()
        .expect("invalid provider must be rejected by clap");
        assert_eq!(error.kind(), clap::error::ErrorKind::InvalidValue);
        assert_eq!(error.exit_code(), 2);
        let message = error.to_string();
        for provider in PgProvider::VALUES {
            assert!(
                message.contains(provider),
                "missing `{provider}`: {message}"
            );
        }
    }

    #[test]
    fn parses_postgres_create_with_all_flags() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "create",
            "--name",
            "pg1",
            "--region",
            "us-east-1",
            "--size",
            "m7i.2xlarge",
            "--pg-version",
            "17",
            "--ha-type",
            "sync",
            "--tag",
            "env=prod",
            "--tag",
            "owner=data",
        ]);
        let PostgresCommands::Create {
            pg_version,
            ha_type,
            tag,
            ..
        } = cmd
        else {
            panic!("expected create");
        };
        assert_eq!(pg_version.as_deref(), Some("17"));
        assert_eq!(ha_type.as_deref(), Some("sync"));
        assert_eq!(tag, vec!["env=prod", "owner=data"]);
    }

    #[test]
    fn rejects_postgres_create_missing_required() {
        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "create",
            "--name",
            "pg1",
            "--region",
            "us-east-1",
        ])
        .err()
        .expect("expected parse error");
        assert!(err.to_string().contains("--size"));
    }

    #[test]
    fn rejects_postgres_create_invalid_pg_version() {
        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "create",
            "--name",
            "pg1",
            "--region",
            "us-east-1",
            "--size",
            "m7i.2xlarge",
            "--pg-version",
            "15",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(err.kind(), clap::error::ErrorKind::InvalidValue);
        assert!(err.to_string().contains("'15'"), "{err}");
    }

    #[test]
    fn rejects_postgres_create_pg_version_16() {
        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "create",
            "--name",
            "pg1",
            "--region",
            "us-east-1",
            "--size",
            "m7i.2xlarge",
            "--pg-version",
            "16",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(err.kind(), clap::error::ErrorKind::InvalidValue);
        assert!(err.to_string().contains("'16'"), "{err}");
    }

    #[test]
    fn parses_postgres_update_tag_diff_flags() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "update",
            "--postgres",
            "pg-1",
            "--size",
            "c6gd.large",
            "--deletion-protection",
            "true",
            "--add-tag",
            "env=prod",
            "--add-tag",
            "team=data",
            "--remove-tag",
            "old",
        ]);
        let PostgresCommands::Update {
            postgres,
            size,
            deletion_protection,
            add_tag,
            remove_tag,
            clear_tags,
            ..
        } = cmd
        else {
            panic!("expected update");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert_eq!(size.as_deref(), Some("c6gd.large"));
        assert_eq!(deletion_protection, Some(true));
        assert_eq!(add_tag, vec!["env=prod", "team=data"]);
        assert_eq!(remove_tag, vec!["old"]);
        assert!(!clear_tags);
    }

    #[test]
    fn rejects_conflicting_postgres_tag_changes() {
        for flags in [
            ["--add-tag", "env=prod", "--clear-tags"],
            ["--clear-tags", "--add-tag", "env=prod"],
            ["--remove-tag", "env", "--clear-tags"],
            ["--clear-tags", "--remove-tag", "env"],
        ] {
            let result = Cli::try_parse_from(
                [
                    "clickhousectl",
                    "cloud",
                    "postgres",
                    "update",
                    "--postgres",
                    "pg-1",
                ]
                .into_iter()
                .chain(flags),
            );
            let Err(error) = result else {
                panic!("tag diff and clear flags must conflict");
            };
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
    }

    const CREATE_ARGS: [&str; 10] = [
        "clickhousectl",
        "cloud",
        "postgres",
        "create",
        "--name",
        "pg1",
        "--region",
        "us-east-1",
        "--size",
        "m7i.2xlarge",
    ];

    #[test]
    fn parses_postgres_standby_count_from_zero_to_two() {
        const UPDATE_ARGS: [&str; 6] = [
            "clickhousectl",
            "cloud",
            "postgres",
            "update",
            "--postgres",
            "pg-1",
        ];
        let PostgresCommands::Create { standby_count, .. } = parse_postgres(&CREATE_ARGS) else {
            panic!("expected create");
        };
        assert_eq!(standby_count, None);
        let PostgresCommands::Update { standby_count, .. } = parse_postgres(&UPDATE_ARGS) else {
            panic!("expected update");
        };
        assert_eq!(standby_count, None);

        for count in ["0", "1", "2"] {
            let create: Vec<&str> = CREATE_ARGS
                .into_iter()
                .chain(["--standby-count", count])
                .collect();
            let PostgresCommands::Create { standby_count, .. } = parse_postgres(&create) else {
                panic!("expected create");
            };
            assert_eq!(standby_count, Some(count.parse().unwrap()));

            let update: Vec<&str> = UPDATE_ARGS
                .into_iter()
                .chain(["--standby-count", count])
                .collect();
            let PostgresCommands::Update { standby_count, .. } = parse_postgres(&update) else {
                panic!("expected update");
            };
            assert_eq!(standby_count, Some(count.parse().unwrap()));
        }

        for base in [&CREATE_ARGS[..], &UPDATE_ARGS[..]] {
            for count in ["-1", "3", "one"] {
                let args: Vec<&str> = base
                    .iter()
                    .copied()
                    .chain(["--standby-count", count])
                    .collect();
                let error = Cli::try_parse_from(args)
                    .err()
                    .expect("out-of-range standby count must be rejected by clap");
                assert_eq!(error.exit_code(), 2, "{count}");
            }
        }
    }

    #[test]
    fn parses_postgres_create_access_rule_flags() {
        let PostgresCommands::Create {
            ip_allow,
            block_public_access,
            ..
        } = parse_postgres(&CREATE_ARGS)
        else {
            panic!("expected create");
        };
        assert!(ip_allow.is_empty());
        assert!(!block_public_access);

        let args: Vec<&str> = CREATE_ARGS
            .into_iter()
            .chain([
                "--ip-allow",
                "203.0.113.0/24:5432=office",
                "--ip-allow",
                "198.51.100.7:5432..6432",
            ])
            .collect();
        let PostgresCommands::Create {
            ip_allow,
            block_public_access,
            ..
        } = parse_postgres(&args)
        else {
            panic!("expected create");
        };
        assert_eq!(
            ip_allow,
            vec![
                access_rule("203.0.113.0/24", "5432", Some("office")),
                access_rule("198.51.100.7", "5432..6432", None),
            ]
        );
        assert!(!block_public_access);

        let args: Vec<&str> = CREATE_ARGS
            .into_iter()
            .chain(["--block-public-access"])
            .collect();
        let PostgresCommands::Create {
            ip_allow,
            block_public_access,
            ..
        } = parse_postgres(&args)
        else {
            panic!("expected create");
        };
        assert!(ip_allow.is_empty());
        assert!(block_public_access);
    }

    #[test]
    fn rejects_postgres_create_access_rule_conflicts_and_bad_rules() {
        for flags in [
            &["--ip-allow", "203.0.113.7:5432", "--block-public-access"][..],
            &["--block-public-access", "--ip-allow", "203.0.113.7:5432"][..],
        ] {
            let error = Cli::try_parse_from(CREATE_ARGS.into_iter().chain(flags.iter().copied()))
                .err()
                .expect("--ip-allow and --block-public-access must conflict");
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
        for rule in ["203.0.113.7", "2001:db8::/32:5432", "203.0.113.7:70000"] {
            let error = Cli::try_parse_from(CREATE_ARGS.into_iter().chain(["--ip-allow", rule]))
                .err()
                .expect("malformed rule must be rejected by clap");
            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
            assert_eq!(error.exit_code(), 2);
        }
    }

    #[test]
    fn parses_postgres_update_access_rule_flags() {
        let PostgresCommands::Update {
            add_ip_allow,
            remove_ip_allow,
            ..
        } = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "update",
            "--postgres",
            "pg-1",
        ])
        else {
            panic!("expected update");
        };
        assert!(add_ip_allow.is_empty());
        assert!(remove_ip_allow.is_empty());

        let PostgresCommands::Update {
            add_ip_allow,
            remove_ip_allow,
            clear_tags,
            ..
        } = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "update",
            "--postgres",
            "pg-1",
            "--add-ip-allow",
            "203.0.113.0/24:5432",
            "--remove-ip-allow",
            "rule-1",
            "--add-ip-allow",
            "203.0.113.0/24:6432=pooler",
            "--remove-ip-allow",
            "rule-2",
            "--clear-tags",
        ])
        else {
            panic!("expected update");
        };
        assert_eq!(
            add_ip_allow,
            vec![
                access_rule("203.0.113.0/24", "5432", None),
                access_rule("203.0.113.0/24", "6432", Some("pooler")),
            ]
        );
        assert_eq!(remove_ip_allow, vec!["rule-1", "rule-2"]);
        assert!(clear_tags);

        for flags in [["--add-ip-allow", "203.0.113.7"], ["--remove-ip-allow", ""]] {
            let error = Cli::try_parse_from(
                [
                    "clickhousectl",
                    "cloud",
                    "postgres",
                    "update",
                    "--postgres",
                    "pg-1",
                ]
                .into_iter()
                .chain(flags),
            )
            .err()
            .expect("malformed access rule flag must be rejected by clap");
            assert_eq!(error.exit_code(), 2, "{flags:?}");
        }
    }

    #[test]
    fn parses_postgres_config_replace_requires_file() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "config",
            "replace",
            "--postgres",
            "pg-1",
            "--file",
            "/tmp/cfg.json",
        ]);
        let PostgresCommands::Config(ConfigCommands::Replace { file, .. }) = cmd else {
            panic!("expected replace");
        };
        assert_eq!(file, PathBuf::from("/tmp/cfg.json"));

        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "config",
            "replace",
            "--postgres",
            "pg-1",
        ])
        .err()
        .expect("expected parse error");
        assert!(err.to_string().contains("--file"));
    }

    #[test]
    fn parses_postgres_config_patch_with_set_entries() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "config",
            "patch",
            "--postgres",
            "pg-1",
            "--set",
            "max_connections=500",
            "--set",
            "random_page_cost=1.1",
        ]);
        let PostgresCommands::Config(ConfigCommands::Patch { sets, file, .. }) = cmd else {
            panic!("expected patch");
        };
        assert_eq!(sets, vec!["max_connections=500", "random_page_cost=1.1"]);
        assert!(file.is_none());
    }

    #[test]
    fn rejects_postgres_config_patch_set_and_file_together() {
        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "config",
            "patch",
            "--postgres",
            "pg-1",
            "--set",
            "max_connections=500",
            "--file",
            "/tmp/p.json",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
        let message = err.to_string();
        assert!(
            message.contains("--set") && message.contains("--file"),
            "{message}"
        );
    }

    #[test]
    fn rejects_postgres_config_patch_without_set_or_file() {
        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "config",
            "patch",
            "--postgres",
            "pg-1",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn rejects_postgres_reset_password_without_password_or_generate() {
        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "reset-password",
            "--postgres",
            "pg-1",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
        let message = err.to_string();
        assert!(message.contains("--password <PASSWORD>"), "{message}");
        assert!(message.contains("--generate"), "{message}");
    }

    #[test]
    fn rejects_postgres_reset_password_both() {
        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "reset-password",
            "--postgres",
            "pg-1",
            "--password",
            "abc",
            "--generate",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
        let message = err.to_string();
        assert!(
            message.contains("--password") && message.contains("--generate"),
            "{message}"
        );
    }

    #[test]
    fn parses_postgres_restore_access_rule_flags() {
        let base = [
            "clickhousectl",
            "cloud",
            "postgres",
            "restore",
            "--postgres",
            "pg-1",
            "--name",
            "restored",
            "--restore-target",
            "2026-04-16T12:00:00Z",
        ];
        let restore = |extra: &[&str]| {
            let args: Vec<&str> = base.iter().chain(extra).copied().collect();
            let PostgresCommands::Restore {
                ip_allow,
                block_public_access,
                ..
            } = parse_postgres(&args)
            else {
                panic!("expected restore");
            };
            (ip_allow, block_public_access)
        };

        assert_eq!(restore(&[]), (Vec::new(), false));
        assert_eq!(restore(&["--block-public-access"]), (Vec::new(), true));
        assert_eq!(
            restore(&[
                "--ip-allow",
                "203.0.113.0/24:5432",
                "--ip-allow",
                "198.51.100.7:6432=pooler",
            ]),
            (
                vec![
                    access_rule("203.0.113.0/24", "5432", None),
                    access_rule("198.51.100.7", "6432", Some("pooler")),
                ],
                false
            )
        );

        let args: Vec<&str> = base
            .iter()
            .copied()
            .chain(["--ip-allow", "203.0.113.0/24:5432", "--block-public-access"])
            .collect();
        let err = Cli::try_parse_from(args).err().expect("flags conflict");
        assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn rejects_postgres_restore_invalid_datetime() {
        let err = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "restore",
            "--postgres",
            "pg-1",
            "--name",
            "restored",
            "--restore-target",
            "yesterday",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(err.kind(), clap::error::ErrorKind::ValueValidation);
        assert!(err.to_string().contains("'yesterday'"), "{err}");
    }

    #[test]
    fn parses_postgres_metrics_with_all_query_inputs() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "metrics",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-04-16T12:00:00+01:00",
            "--to-date",
            "2026-04-16T13:00:00+01:00",
            "--bucket-size-seconds",
            "60",
            "--org",
            "org-1",
        ]);
        assert!(!cmd.is_write());
        let PostgresCommands::Metrics {
            postgres,
            from_date,
            to_date,
            bucket_size_seconds,
        } = cmd
        else {
            panic!("expected metrics");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert_eq!(from_date, "2026-04-16T11:00:00.000Z");
        assert_eq!(to_date, "2026-04-16T12:00:00.000Z");
        assert_eq!(bucket_size_seconds, Some(60));
    }

    #[test]
    fn postgres_metrics_requires_dates_without_defaulting_bucket_size() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "metrics",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-04-16T12:00:00Z",
            "--to-date",
            "2026-04-16T13:00:00Z",
        ]);
        let PostgresCommands::Metrics {
            bucket_size_seconds,
            ..
        } = cmd
        else {
            panic!("expected metrics");
        };
        assert_eq!(bucket_size_seconds, None);

        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "metrics",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-04-16T12:00:00Z",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn postgres_metrics_rejects_invalid_dates_and_bucket_sizes() {
        for (flag, value) in [
            ("--from-date", "yesterday"),
            ("--to-date", "tomorrow"),
            ("--from-date", "2026-04-16T12:00:00.123456Z"),
            ("--to-date", "2026-04-16T13:00:00.123456789Z"),
            ("--from-date", "2026-04-16T12:00:00.0000000001Z"),
            ("--bucket-size-seconds", "0"),
        ] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "postgres",
                "metrics",
                "--postgres",
                "pg-1",
                "--from-date",
                "2026-04-16T12:00:00Z",
                "--to-date",
                "2026-04-16T13:00:00Z",
            ];
            let position = args.iter().position(|arg| *arg == flag);
            if let Some(position) = position {
                args[position + 1] = value;
            } else {
                args.extend([flag, value]);
            }
            let error = Cli::try_parse_from(args)
                .err()
                .expect("expected parse error");
            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        }
    }

    #[test]
    fn parses_slow_query_list_with_all_query_inputs_as_read() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "slow-queries",
            "list",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-04-16T12:00:00+01:00",
            "--to-date",
            "2026-04-16T13:00:00+01:00",
            "--db-name",
            "app db",
            "--db-user",
            "reader+worker",
            "--db-operation",
            "SELECT",
            "--app",
            "reporting/api",
            "--sort-by",
            "p95_duration",
            "--sort-order",
            "asc",
            "--limit",
            "500",
            "--offset",
            "0",
            "--org",
            "org-1",
        ]);
        assert!(!cmd.is_write());
        let PostgresCommands::SlowQueries(SlowQueryCommands::List {
            postgres,
            from_date,
            to_date,
            db_name,
            db_user,
            db_operation,
            app,
            sort_by,
            sort_order,
            limit,
            offset,
        }) = cmd
        else {
            panic!("expected slow-query list");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert_eq!(from_date, "2026-04-16T11:00:00.000Z");
        assert_eq!(to_date, "2026-04-16T12:00:00.000Z");
        assert_eq!(db_name.as_deref(), Some("app db"));
        assert_eq!(db_user.as_deref(), Some("reader+worker"));
        assert_eq!(db_operation.as_deref(), Some("SELECT"));
        assert_eq!(app.as_deref(), Some("reporting/api"));
        assert_eq!(sort_by.as_deref(), Some("p95_duration"));
        assert_eq!(sort_order.as_deref(), Some("asc"));
        assert_eq!(limit, Some(500));
        assert_eq!(offset, Some(0));
    }

    #[test]
    fn slow_query_list_accepts_zero_and_positive_offsets() {
        for (value, expected) in [("0", 0), ("37", 37)] {
            let cmd = parse_postgres(&[
                "clickhousectl",
                "cloud",
                "postgres",
                "slow-queries",
                "list",
                "--postgres",
                "pg-1",
                "--from-date",
                "2026-04-16T12:00:00Z",
                "--to-date",
                "2026-04-16T13:00:00Z",
                "--offset",
                value,
            ]);
            let PostgresCommands::SlowQueries(SlowQueryCommands::List { offset, .. }) = cmd else {
                panic!("expected slow-query list");
            };
            assert_eq!(offset, Some(expected));
        }
    }

    #[test]
    fn slow_query_list_requires_dates_and_validates_schema_bounds() {
        let missing_date = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "slow-queries",
            "list",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-04-16T12:00:00Z",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(
            missing_date.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );

        for (flag, value, expected_kind) in [
            (
                "--from-date",
                "yesterday",
                clap::error::ErrorKind::ValueValidation,
            ),
            (
                "--to-date",
                "tomorrow",
                clap::error::ErrorKind::ValueValidation,
            ),
            (
                "--from-date",
                "2026-04-16T12:00:00.1234Z",
                clap::error::ErrorKind::ValueValidation,
            ),
            (
                "--to-date",
                "2026-04-16T13:00:00",
                clap::error::ErrorKind::ValueValidation,
            ),
            (
                "--sort-by",
                "duration",
                clap::error::ErrorKind::InvalidValue,
            ),
            (
                "--sort-order",
                "sideways",
                clap::error::ErrorKind::InvalidValue,
            ),
            ("--limit", "-1", clap::error::ErrorKind::ValueValidation),
            ("--limit", "0", clap::error::ErrorKind::ValueValidation),
            ("--limit", "501", clap::error::ErrorKind::ValueValidation),
            ("--offset", "-1", clap::error::ErrorKind::ValueValidation),
        ] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "postgres",
                "slow-queries",
                "list",
                "--postgres",
                "pg-1",
                "--from-date",
                "2026-04-16T12:00:00Z",
                "--to-date",
                "2026-04-16T13:00:00Z",
            ];
            let position = args.iter().position(|arg| *arg == flag);
            if let Some(position) = position {
                args[position + 1] = value;
            } else {
                args.extend([flag, value]);
            }
            let error = Cli::try_parse_from(args)
                .err()
                .expect("expected parse error");
            assert_eq!(error.kind(), expected_kind);
        }

        let negative_offset_equals = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "slow-queries",
            "list",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-04-16T12:00:00Z",
            "--to-date",
            "2026-04-16T13:00:00Z",
            "--offset=-1",
        ])
        .err()
        .expect("negative offset should fail during clap parsing");
        assert_eq!(
            negative_offset_equals.kind(),
            clap::error::ErrorKind::ValueValidation
        );
        assert_eq!(negative_offset_equals.exit_code(), 2);
    }

    #[test]
    fn negative_limits_use_range_validation_with_both_flag_forms() {
        for command in [vec!["logs"], vec!["slow-queries", "list"]] {
            for limit_args in [vec!["--limit", "-1"], vec!["--limit=-1"]] {
                let mut args = vec!["clickhousectl", "cloud", "postgres"];
                args.extend(command.iter().copied());
                args.extend([
                    "--postgres",
                    "pg-1",
                    "--from-date",
                    "2026-04-16T12:00:00Z",
                    "--to-date",
                    "2026-04-16T13:00:00Z",
                ]);
                args.extend(limit_args);
                let error = Cli::try_parse_from(args).err().expect("negative limit");
                assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
                assert_eq!(error.exit_code(), 2);
            }
        }
    }

    const BLOCKING_LIST: [&str; 5] = [
        "clickhousectl",
        "cloud",
        "postgres",
        "blocking-queries",
        "list",
    ];
    const WINDOW: [&str; 4] = [
        "--from-date",
        "2026-04-16T12:00:00Z",
        "--to-date",
        "2026-04-16T13:00:00Z",
    ];

    fn parse_blocking_list(
        args: &[&str],
    ) -> (PostgresSelector, [Option<String>; 3], [Option<i64>; 2]) {
        let args = [&BLOCKING_LIST[..], args].concat();
        let cmd = parse_postgres(&args);
        assert!(!cmd.is_write());
        let PostgresCommands::BlockingQueries(BlockingQueryCommands::List {
            postgres,
            db_name,
            db_user,
            app,
            limit,
            offset,
            ..
        }) = cmd
        else {
            panic!("expected blocking-query list");
        };
        (postgres, [db_name, db_user, app], [limit, offset])
    }

    #[test]
    fn parses_blocking_query_list_with_all_inputs_as_read() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "blocking-queries",
            "list",
            "--postgres",
            "pg-1",
            "--from-date",
            "2026-04-16T12:00:00+01:00",
            "--to-date",
            "2026-04-16T13:00:00+01:00",
            "--db-name",
            "app db",
            "--db-user",
            "reader+worker",
            "--app",
            "reporting/api",
            "--limit",
            "2000",
            "--offset",
            "0",
            "--org",
            "org-1",
        ]);
        assert!(!cmd.is_write());
        let PostgresCommands::BlockingQueries(BlockingQueryCommands::List {
            postgres,
            from_date,
            to_date,
            db_name,
            db_user,
            app,
            limit,
            offset,
        }) = cmd
        else {
            panic!("expected blocking-query list");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert_eq!(from_date, "2026-04-16T11:00:00.000Z");
        assert_eq!(to_date, "2026-04-16T12:00:00.000Z");
        assert_eq!(db_name.as_deref(), Some("app db"));
        assert_eq!(db_user.as_deref(), Some("reader+worker"));
        assert_eq!(app.as_deref(), Some("reporting/api"));
        assert_eq!(limit, Some(2000));
        assert_eq!(offset, Some(0));

        let (_, filters, page) =
            parse_blocking_list(&[&["--postgres", "pg-1"][..], &WINDOW].concat());
        assert_eq!(filters, [None, None, None]);
        assert_eq!(page, [None, None]);
    }

    #[test]
    fn blocking_query_list_accepts_an_empty_app_filter() {
        for app_args in [&["--app", ""][..], &["--app="][..]] {
            let (_, [_, _, app], _) =
                parse_blocking_list(&[&["--postgres", "pg-1"][..], &WINDOW, app_args].concat());
            assert_eq!(app.as_deref(), Some(""), "{app_args:?}");
        }
    }

    #[test]
    fn blocking_query_list_requires_dates_and_validates_schema_bounds() {
        for missing in [&WINDOW[..2], &WINDOW[2..]] {
            let args = [&BLOCKING_LIST[..], &["--postgres", "pg-1"], missing].concat();
            let error = Cli::try_parse_from(args).err().expect("missing date");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
        }

        for (flag, value) in [
            ("--from-date", "yesterday"),
            ("--to-date", "2026-04-16T13:00:00"),
            ("--from-date", "2026-04-16T12:00:00.1234Z"),
            ("--limit", "0"),
            ("--limit", "2001"),
            ("--limit", "-1"),
            ("--offset", "-1"),
        ] {
            let mut args = [&BLOCKING_LIST[..], &["--postgres", "pg-1"], &WINDOW].concat();
            match args.iter().position(|arg| *arg == flag) {
                Some(position) => args[position + 1] = value,
                None => args.extend([flag, value]),
            }
            let error = Cli::try_parse_from(args)
                .err()
                .expect("expected parse error");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "{flag} {value}"
            );
            assert_eq!(error.exit_code(), 2);
        }

        for (limit, expected) in [("1", 1), ("2000", 2000)] {
            let (_, _, [parsed, _]) = parse_blocking_list(
                &[&["--postgres", "pg-1"][..], &WINDOW, &["--limit", limit]].concat(),
            );
            assert_eq!(parsed, Some(expected));
        }
    }

    #[test]
    fn parses_slow_query_detail_with_its_distinct_inputs_as_read() {
        let cmd = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "slow-queries",
            "get",
            "--postgres",
            "pg-1",
            "--query-id",
            "query-1",
            "--db-name",
            "app",
            "--db-user",
            "reader",
            "--db-operation",
            "SELECT",
            "--app",
            "reporter",
            "--timestamp",
            "2026-04-16T12:30:00Z",
            "--org",
            "org-1",
        ]);
        assert!(!cmd.is_write());
        let PostgresCommands::SlowQueries(SlowQueryCommands::Get {
            postgres,
            query_id,
            db_name,
            db_user,
            db_operation,
            app,
            timestamp,
        }) = cmd
        else {
            panic!("expected slow-query detail");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert_eq!(query_id, "query-1");
        assert_eq!(db_name, "app");
        assert_eq!(db_user, "reader");
        assert_eq!(db_operation, "SELECT");
        assert_eq!(app.as_deref(), Some("reporter"));
        assert_eq!(timestamp.as_deref(), Some("2026-04-16T12:30:00.000Z"));
    }

    fn slow_query_get_args<'a>(selector: &[&'a str], extra: &[&'a str]) -> Vec<&'a str> {
        [
            &["clickhousectl", "cloud", "postgres", "slow-queries", "get"][..],
            selector,
            &[
                "--db-name",
                "app",
                "--db-user",
                "reader",
                "--db-operation",
                "SELECT",
            ][..],
            extra,
        ]
        .concat()
    }

    fn parse_slow_query_get(
        selector: &[&str],
        extra: &[&str],
    ) -> (Option<String>, String, Option<String>) {
        match parse_postgres(&slow_query_get_args(selector, extra)) {
            PostgresCommands::SlowQueries(SlowQueryCommands::Get {
                postgres,
                query_id,
                timestamp,
                ..
            }) => (postgres.postgres, query_id, timestamp),
            _ => panic!("expected slow-query detail"),
        }
    }

    #[test]
    fn slow_query_detail_takes_the_query_id_by_flag_in_any_order() {
        for selector in [
            &["--postgres", "pg-1", "--query-id", "query-1"][..],
            &["--query-id", "query-1", "--postgres", "pg-1"][..],
        ] {
            let (service, query_id, _) = parse_slow_query_get(selector, &[]);
            assert_eq!(service.as_deref(), Some("pg-1"), "{selector:?}");
            assert_eq!(query_id, "query-1", "{selector:?}");
        }
        let (service, query_id, _) = parse_slow_query_get(&["--query-id", "query-1"], &[]);
        assert!(service.is_none());
        assert_eq!(query_id, "query-1");

        let error = Cli::try_parse_from(slow_query_get_args(&["--postgres", "pg-1"], &[]))
            .err()
            .expect("--query-id is required");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn slow_query_detail_timestamp_is_normalised_to_utc_milliseconds() {
        for (input, expected) in [
            ("2026-11-13T18:42:00Z", "2026-11-13T18:42:00.000Z"),
            ("2026-11-13T18:42:00+00:00", "2026-11-13T18:42:00.000Z"),
            ("2026-11-13T19:42:00.5+01:00", "2026-11-13T18:42:00.500Z"),
        ] {
            let (_, _, timestamp) =
                parse_slow_query_get(&["--query-id", "query-1"], &["--timestamp", input]);
            assert_eq!(timestamp.as_deref(), Some(expected), "{input}");
        }
        let error = Cli::try_parse_from(slow_query_get_args(
            &["--query-id", "query-1"],
            &["--timestamp", "2026-11-13T18:42:00.1234Z"],
        ))
        .err()
        .expect("sub-millisecond timestamp");
        assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        assert_eq!(error.exit_code(), 2);
    }

    #[test]
    fn slow_query_detail_requires_identity_filters_and_validates_timestamp() {
        let missing_operation = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "slow-queries",
            "get",
            "--query-id",
            "query-1",
            "--db-name",
            "app",
            "--db-user",
            "reader",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(
            missing_operation.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
        let invalid_timestamp = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "postgres",
            "slow-queries",
            "get",
            "--query-id",
            "query-1",
            "--db-name",
            "app",
            "--db-user",
            "reader",
            "--db-operation",
            "SELECT",
            "--timestamp",
            "now",
        ])
        .err()
        .expect("expected parse error");
        assert_eq!(
            invalid_timestamp.kind(),
            clap::error::ErrorKind::ValueValidation
        );
    }

    #[test]
    fn parses_postgres_prometheus_service_and_org_scopes_as_reads() {
        let service = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "prometheus",
            "service",
            "--postgres",
            "pg-1",
            "--org",
            "org-1",
        ]);
        assert!(!service.is_write());
        let PostgresCommands::Prometheus(PrometheusCommands::Service { postgres }) = service else {
            panic!("expected service prometheus");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));

        let org = parse_postgres(&[
            "clickhousectl",
            "cloud",
            "postgres",
            "prometheus",
            "org",
            "--org",
            "org-2",
        ]);
        assert!(!org.is_write());
        let PostgresCommands::Prometheus(PrometheusCommands::Org) = org else {
            panic!("expected organization prometheus");
        };
    }

    const PRIVATE_ENDPOINT: [&str; 4] = ["clickhousectl", "cloud", "postgres", "private-endpoint"];

    fn private_endpoint_args<'a>(rest: &[&'a str]) -> Vec<&'a str> {
        PRIVATE_ENDPOINT
            .iter()
            .copied()
            .chain(rest.iter().copied())
            .collect()
    }

    #[test]
    fn private_endpoint_reads_and_writes_are_classified() {
        for (rest, write) in [
            (&["get", "--postgres", "pg-1"][..], false),
            (&["create", "--postgres", "pg-1"][..], true),
            (
                &["update", "--postgres", "pg-1", "--add-region", "us-west-2"][..],
                true,
            ),
            (&["delete", "--postgres", "db"][..], true),
        ] {
            let command = parse_postgres(&private_endpoint_args(rest));
            assert_eq!(command.is_write(), write, "{rest:?}");
        }
    }

    #[test]
    fn private_endpoint_create_repeats_supported_regions() {
        let command = parse_postgres(&private_endpoint_args(&[
            "create",
            "--postgres",
            "pg-1",
            "--supported-region",
            "us-west-2",
            "--supported-region",
            "eu-west-1",
        ]));
        let PostgresCommands::PrivateEndpoint(PrivateEndpointCommands::Create {
            supported_region,
            ..
        }) = command
        else {
            panic!("expected private-endpoint create");
        };
        assert_eq!(supported_region, ["us-west-2", "eu-west-1"]);
    }

    #[test]
    fn private_endpoint_update_needs_a_change_and_parses_every_list_flag() {
        let error = Cli::try_parse_from(private_endpoint_args(&["update", "--postgres", "pg-1"]))
            .err()
            .unwrap();
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );

        let command = parse_postgres(&private_endpoint_args(&[
            "update",
            "--postgres",
            "pg-1",
            "--add-vpc-endpoint",
            "vpce-0123456789abcdef0=Production VPC",
            "--add-vpc-endpoint",
            "vpce-0123456789abcdef1",
            "--remove-vpc-endpoint",
            "vpce-0123456789abcdef2",
            "--add-region",
            "us-west-2",
            "--remove-region",
            "eu-west-1",
        ]));
        let PostgresCommands::PrivateEndpoint(PrivateEndpointCommands::Update {
            add_vpc_endpoint,
            remove_vpc_endpoint,
            add_region,
            remove_region,
            ..
        }) = command
        else {
            panic!("expected private-endpoint update");
        };
        assert_eq!(
            add_vpc_endpoint,
            [
                PostgresPrivateEndpointVpcEndpoint {
                    vpc_endpoint_id: "vpce-0123456789abcdef0".into(),
                    description: Some("Production VPC".into()),
                },
                PostgresPrivateEndpointVpcEndpoint {
                    vpc_endpoint_id: "vpce-0123456789abcdef1".into(),
                    description: None,
                },
            ]
        );
        assert_eq!(remove_vpc_endpoint, ["vpce-0123456789abcdef2"]);
        assert_eq!(add_region, ["us-west-2"]);
        assert_eq!(remove_region, ["eu-west-1"]);
    }

    #[test]
    fn private_endpoint_update_checks_added_but_not_removed_vpc_endpoint_ids() {
        let error = Cli::try_parse_from(private_endpoint_args(&[
            "update",
            "--postgres",
            "pg-1",
            "--add-vpc-endpoint",
            "vpce-NOTHEX",
        ]))
        .err()
        .unwrap();
        assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        assert!(error.to_string().contains("vpce-NOTHEX"));

        // Stored IDs must remain removable regardless of format.
        let command = parse_postgres(&private_endpoint_args(&[
            "update",
            "--postgres",
            "pg-1",
            "--remove-vpc-endpoint",
            "vpce-NOTHEX",
        ]));
        let PostgresCommands::PrivateEndpoint(PrivateEndpointCommands::Update {
            remove_vpc_endpoint,
            ..
        }) = command
        else {
            panic!("expected private-endpoint update");
        };
        assert_eq!(remove_vpc_endpoint, ["vpce-NOTHEX"]);
    }

    /// Each command that takes `--wait`, with its other required arguments.
    const WAIT_COMMANDS: [&[&str]; 8] = [
        &[
            "create",
            "--name",
            "pg",
            "--region",
            "us-east-1",
            "--size",
            "c6gd.large",
        ],
        &["update", "--postgres", "pg-1", "--size", "c6gd.xlarge"],
        &["delete", "--postgres", "pg-1"],
        &["promote", "--postgres", "pg-1"],
        &[
            "restore",
            "--postgres",
            "pg-1",
            "--name",
            "restored",
            "--restore-target",
            "2026-04-16T12:00:00Z",
        ],
        &[
            "read-replica",
            "create",
            "--postgres",
            "pg-1",
            "--name",
            "r1",
        ],
        &["private-endpoint", "create", "--postgres", "pg-1"],
        &[
            "data-api",
            "create",
            "--postgres",
            "pg-1",
            "--database",
            "app",
            "--keys-url",
            "https://auth.example.com/.well-known/jwks.json",
            "--issuer",
            "https://auth.example.com/",
        ],
    ];

    fn try_parse_wait(command: &[&str], extra: &[&str]) -> Result<WaitArgs, clap::Error> {
        let argv = [&["clickhousectl", "cloud", "postgres"], command, extra].concat();
        let crate::cli::Commands::Cloud(cloud) = Cli::try_parse_from(argv)?.command else {
            panic!("expected cloud command");
        };
        let crate::cloud::cli::CloudCommands::Postgres { command } = cloud.command else {
            panic!("expected postgres command");
        };
        Ok(match command {
            PostgresCommands::Create { wait, .. }
            | PostgresCommands::Update { wait, .. }
            | PostgresCommands::Delete { wait, .. }
            | PostgresCommands::Promote { wait, .. }
            | PostgresCommands::Restore { wait, .. }
            | PostgresCommands::ReadReplica(ReadReplicaCommands::Create { wait, .. })
            | PostgresCommands::PrivateEndpoint(PrivateEndpointCommands::Create { wait, .. })
            | PostgresCommands::DataApi(DataApiCommands::Create { wait, .. }) => wait,
            _ => panic!("not a command with --wait"),
        })
    }

    const DATA_API: [&str; 4] = ["clickhousectl", "cloud", "postgres", "data-api"];

    fn data_api_args<'a>(rest: &[&'a str]) -> Vec<&'a str> {
        DATA_API
            .iter()
            .copied()
            .chain(rest.iter().copied())
            .collect()
    }

    #[test]
    fn data_api_reads_and_writes_are_classified() {
        for (rest, write) in [
            (&["get", "--postgres", "pg-1"][..], false),
            (
                &[
                    "create",
                    "--postgres",
                    "pg-1",
                    "--database",
                    "app",
                    "--keys-url",
                    "https://auth.example.com/.well-known/jwks.json",
                    "--issuer",
                    "https://auth.example.com/",
                ][..],
                true,
            ),
            (
                &[
                    "update",
                    "--postgres",
                    "pg-1",
                    "--issuer",
                    "https://auth.example.com/",
                ][..],
                true,
            ),
            (&["delete", "--postgres", "pg-1"][..], true),
        ] {
            let command = parse_postgres(&data_api_args(rest));
            assert_eq!(command.is_write(), write, "{rest:?}");
        }
    }

    #[test]
    fn data_api_create_parses_minimal_and_maximal_flags_and_validates_required_values() {
        let minimal = parse_postgres(&data_api_args(&[
            "create",
            "--postgres",
            "pg-1",
            "--database",
            "app",
            "--keys-url",
            "https://auth.example.com/.well-known/jwks.json",
            "--issuer",
            "https://auth.example.com/",
        ]));
        let PostgresCommands::DataApi(DataApiCommands::Create {
            postgres,
            database,
            keys_url,
            issuer,
            audience,
            role_claim,
            wait,
        }) = minimal
        else {
            panic!("expected data-api create");
        };
        assert_eq!(postgres.postgres.as_deref(), Some("pg-1"));
        assert_eq!(database, "app");
        assert_eq!(keys_url, "https://auth.example.com/.well-known/jwks.json");
        assert_eq!(issuer, "https://auth.example.com/");
        assert!(audience.is_none());
        assert!(role_claim.is_none());
        assert_eq!(wait, WaitArgs::default());

        let maximal = parse_postgres(&data_api_args(&[
            "create",
            "--postgres",
            "pg-1",
            "--database",
            "app",
            "--keys-url",
            "https://auth.example.com/.well-known/jwks.json",
            "--issuer",
            "https://auth.example.com/",
            "--audience",
            "my-app",
            "--role-claim",
            ".app.\"role\"",
            "--wait",
        ]));
        let PostgresCommands::DataApi(DataApiCommands::Create {
            audience,
            role_claim,
            wait,
            ..
        }) = maximal
        else {
            panic!("expected data-api create");
        };
        assert_eq!(audience.as_deref(), Some("my-app"));
        assert_eq!(role_claim.as_deref(), Some(".app.\"role\""));
        assert!(wait.wait);

        // Missing any required flag fails with MissingRequiredArgument.
        for incomplete in [
            &[
                "create",
                "--postgres",
                "pg-1",
                "--keys-url",
                "https://auth.example.com/.well-known/jwks.json",
                "--issuer",
                "https://auth.example.com/",
            ][..],
            &[
                "create",
                "--postgres",
                "pg-1",
                "--database",
                "app",
                "--issuer",
                "https://auth.example.com/",
            ],
            &[
                "create",
                "--postgres",
                "pg-1",
                "--database",
                "app",
                "--keys-url",
                "https://auth.example.com/.well-known/jwks.json",
            ],
        ] {
            let error = Cli::try_parse_from(data_api_args(incomplete))
                .err()
                .unwrap();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "{incomplete:?}"
            );
        }

        // Empty values are rejected on every create value flag.
        for empty_case in [
            &[
                "create",
                "--database",
                "",
                "--keys-url",
                "https://auth.example.com/.well-known/jwks.json",
                "--issuer",
                "https://auth.example.com/",
            ][..],
            &[
                "create",
                "--database",
                "app",
                "--keys-url",
                "",
                "--issuer",
                "https://auth.example.com/",
            ],
            &[
                "create",
                "--database",
                "app",
                "--keys-url",
                "https://auth.example.com/.well-known/jwks.json",
                "--issuer",
                "",
            ],
            &[
                "create",
                "--database",
                "app",
                "--keys-url",
                "https://auth.example.com/.well-known/jwks.json",
                "--issuer",
                "https://auth.example.com/",
                "--audience",
                "",
            ],
            &[
                "create",
                "--database",
                "app",
                "--keys-url",
                "https://auth.example.com/.well-known/jwks.json",
                "--issuer",
                "https://auth.example.com/",
                "--role-claim",
                "",
            ],
        ] {
            let error = Cli::try_parse_from(data_api_args(empty_case))
                .err()
                .unwrap();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::InvalidValue,
                "{empty_case:?}"
            );
        }
    }

    #[test]
    fn data_api_update_requires_a_field_and_accepts_empty_audience_to_clear() {
        let missing = Cli::try_parse_from(data_api_args(&["update", "--postgres", "pg-1"]))
            .err()
            .unwrap();
        assert_eq!(
            missing.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );

        for clear_args in [
            &["update", "--postgres", "pg-1", "--audience", ""][..],
            &["update", "--postgres", "pg-1", "--audience="][..],
        ] {
            let command = parse_postgres(&data_api_args(clear_args));
            let PostgresCommands::DataApi(DataApiCommands::Update {
                keys_url,
                issuer,
                audience,
                role_claim,
                ..
            }) = command
            else {
                panic!("expected data-api update");
            };
            assert!(keys_url.is_none());
            assert!(issuer.is_none());
            assert_eq!(audience.as_deref(), Some(""));
            assert!(role_claim.is_none());
        }

        let all = parse_postgres(&data_api_args(&[
            "update",
            "--postgres",
            "pg-1",
            "--keys-url",
            "https://new.example.com/.well-known/jwks.json",
            "--issuer",
            "https://new.example.com/",
            "--audience",
            "new-aud",
            "--role-claim",
            ".custom",
        ]));
        let PostgresCommands::DataApi(DataApiCommands::Update {
            keys_url,
            issuer,
            audience,
            role_claim,
            ..
        }) = all
        else {
            panic!("expected data-api update");
        };
        assert_eq!(
            keys_url.as_deref(),
            Some("https://new.example.com/.well-known/jwks.json")
        );
        assert_eq!(issuer.as_deref(), Some("https://new.example.com/"));
        assert_eq!(audience.as_deref(), Some("new-aud"));
        assert_eq!(role_claim.as_deref(), Some(".custom"));

        for flag in ["--keys-url", "--issuer", "--role-claim"] {
            let error =
                Cli::try_parse_from(data_api_args(&["update", "--postgres", "pg-1", flag, ""]))
                    .err()
                    .unwrap();
            assert_eq!(error.kind(), clap::error::ErrorKind::InvalidValue, "{flag}");
        }
    }

    #[test]
    fn async_commands_take_wait_and_a_wait_timeout_only_with_it() {
        use clap::error::ErrorKind;
        for command in WAIT_COMMANDS {
            let parse = |extra: &[&str]| try_parse_wait(command, extra);
            assert_eq!(parse(&[]).unwrap(), WaitArgs::default(), "{command:?}");
            assert_eq!(
                parse(&["--wait", "--wait-timeout", "30"]).unwrap(),
                WaitArgs {
                    wait: true,
                    wait_timeout: Some(30)
                },
                "{command:?}"
            );
            let error = parse(&["--wait-timeout", "30"]).unwrap_err();
            assert_eq!(
                error.kind(),
                ErrorKind::MissingRequiredArgument,
                "{command:?}"
            );
            assert!(error.to_string().contains("--wait"), "{error}");
        }
    }

    #[test]
    fn update_refuses_wait_with_ha_changes_before_any_request() {
        let update = ["update", "--postgres", "pg-1", "--size", "c6gd.xlarge"];
        for (flag, value) in [("--ha-type", "sync"), ("--standby-count", "1")] {
            let error = try_parse_wait(&update, &["--wait", flag, value]).unwrap_err();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ArgumentConflict,
                "{flag}"
            );
            assert!(error.to_string().contains(flag), "{error}");
            // Without --wait the HA change is accepted as before.
            assert_eq!(
                try_parse_wait(&update, &[flag, value]).unwrap(),
                WaitArgs::default()
            );
        }
    }

    const JWT_PROVIDER_ID: [&str; 2] =
        ["--jwt-provider-id", "c0000000-0000-4000-8000-000000000001"];

    fn jwt_provider_args<'a>(rest: &[&'a str]) -> Vec<&'a str> {
        ["clickhousectl", "cloud", "postgres", "jwt-provider"]
            .into_iter()
            .chain(rest.iter().copied())
            .collect()
    }

    #[test]
    fn jwt_provider_reads_and_writes_are_classified() {
        let id = JWT_PROVIDER_ID;
        for (rest, write) in [
            (vec!["list"], false),
            ([&["get"][..], &id].concat(), false),
            (
                vec![
                    "create",
                    "--issuer",
                    "https://auth.example.com/",
                    "--audience",
                    "pg-1",
                    "--jwks-url",
                    "https://auth.example.com/jwks.json",
                ],
                true,
            ),
            (
                [&["update"][..], &id, &["--audience", "pg-2"]].concat(),
                true,
            ),
            ([&["delete", "--postgres", "pg-1"][..], &id].concat(), true),
        ] {
            let command = parse_postgres(&jwt_provider_args(&rest));
            assert_eq!(command.is_write(), write, "{rest:?}");
        }
    }

    #[test]
    fn jwt_provider_create_collects_repeated_subjects() {
        let command = parse_postgres(&jwt_provider_args(&[
            "create",
            "--issuer",
            "https://auth.example.com/",
            "--audience",
            "pg-1",
            "--jwks-url",
            "https://auth.example.com/jwks.json",
            "--subject",
            "user-1=app_reader",
            "--subject",
            "svc=a=b=app_writer",
        ]));
        let PostgresCommands::JwtProvider(JwtProviderCommands::Create { subjects, .. }) = command
        else {
            panic!("expected jwt-provider create");
        };
        assert_eq!(
            subjects,
            [
                ("user-1".to_string(), "app_reader".to_string()),
                ("svc=a=b".to_string(), "app_writer".to_string()),
            ]
        );
    }

    #[test]
    fn jwt_provider_subject_rejects_entries_without_both_parts() {
        for subject in ["user-1", "=app_reader", "user-1=", "="] {
            let error = Cli::try_parse_from(jwt_provider_args(&[
                "create",
                "--issuer",
                "https://auth.example.com/",
                "--audience",
                "pg-1",
                "--jwks-url",
                "https://auth.example.com/jwks.json",
                "--subject",
                subject,
            ]))
            .err()
            .unwrap_or_else(|| panic!("{subject:?} must be rejected"));
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "{subject:?}"
            );
        }
    }

    #[test]
    fn jwt_provider_update_requires_a_change_and_refuses_subjects_with_clear_subjects() {
        let update = [&["update"][..], &JWT_PROVIDER_ID].concat();
        let missing = Cli::try_parse_from(jwt_provider_args(&update))
            .err()
            .expect("update without a change must be rejected");
        assert_eq!(
            missing.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );

        for flags in [
            ["--subject", "user-1=app_reader", "--clear-subjects"],
            ["--clear-subjects", "--subject", "user-1=app_reader"],
        ] {
            let error = Cli::try_parse_from(jwt_provider_args(&[&update[..], &flags].concat()))
                .err()
                .unwrap_or_else(|| panic!("{flags:?} must conflict"));
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ArgumentConflict,
                "{flags:?}"
            );
        }

        let PostgresCommands::JwtProvider(JwtProviderCommands::Update {
            jwt_provider_id,
            clear_subjects,
            subjects,
            ..
        }) = parse_postgres(&jwt_provider_args(
            &[&update[..], &["--clear-subjects"]].concat(),
        ))
        else {
            panic!("expected jwt-provider update");
        };
        assert_eq!(jwt_provider_id, JWT_PROVIDER_ID[1]);
        assert!(clear_subjects);
        assert!(subjects.is_empty());
    }
}
