use super::org::parse_org_private_endpoint_remove_arg;
use crate::cloud::pagination::PageArgs;
use crate::cloud::shared::{parse_date_only, parse_datetime, parse_tag_filter};
use clap::builder::NonEmptyStringValueParser;
use clap::{ArgAction, ArgGroup, Args, Subcommand, ValueEnum};

#[derive(Subcommand)]
pub enum OrgCommands {
    /// List organizations
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Returns one page by default; use --all to fetch every page.
  JSON pages expose result, nextCursor and limit when provided; --all gives {result}.")]
    List(PageArgs),

    /// Get organization details
    Get,

    /// View organization quotas (Beta)
    Quota {
        #[command(subcommand)]
        command: QuotaCommands,
    },

    /// View active credit balances (Beta)
    Balance,

    /// List organization notifications (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Returns one page; JSON exposes result, limit, and nextCursor when provided.
  Pass nextCursor unchanged as --cursor until it is absent.
  Use `cloud org notification-types` to discover notification type names.
  Needs API key auth: this API refuses the OAuth login.")]
    Notifications(NotificationListArgs),

    /// List notification types (Beta)
    NotificationTypes,

    /// Manage BYOC infrastructure
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Every command needs API key auth, reads included: the BYOC API refuses the OAuth login.")]
    Byoc {
        #[command(subcommand)]
        command: ByocCommands,
    },

    /// Manage organization roles
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Role IDs from `list` can be used with member, invitation, and API key commands.
  Create/update read JSON request bodies from --file; `-` reads stdin.
  Only custom roles can be updated or deleted.")]
    Role {
        #[command(subcommand)]
        command: RoleCommands,
    },

    /// Manage organization preview features (Beta)
    Preview {
        #[command(subcommand)]
        command: PreviewCommands,
    },

    /// Manage organization warehouses (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Beta commands; only warehouses with at least one viewable service appear (archived excluded).
  For full service configuration and lifecycle commands, use `cloud clickhouse get --clickhouse <ID_OR_NAME>`.")]
    Warehouse {
        #[command(subcommand)]
        command: WarehouseCommands,
    },

    /// Update organization settings
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Only the flags you pass change; everything else is left as-is.
  This can only remove private endpoints; add them with `cloud clickhouse update --add-private-endpoint-id`.")]
    Update {
        /// New organization name
        #[arg(long = "new-name", id = "new_name")]
        name: Option<String>,

        /// Remove a private endpoint from the org allow list (repeatable)
        ///
        /// Format: id[,description=TEXT],cloud-provider=aws|gcp|azure,region=REGION
        #[arg(
            long = "remove-private-endpoint",
            value_parser = parse_org_private_endpoint_remove_arg
        )]
        remove_private_endpoint: Vec<String>,

        /// Enable or disable core dump collection at the organization level
        #[arg(long)]
        enable_core_dumps: Option<bool>,

        /// Enable or disable PCI compliance for the organization
        #[arg(long)]
        is_pci_enabled: Option<bool>,
    },

    /// Get organization Prometheus configuration
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  With no subcommand, prints raw metrics text from the legacy endpoint; --json is ignored.
  Use `discovery` for Prometheus HTTP service-discovery target groups.")]
    Prometheus {
        #[command(subcommand)]
        command: Option<PrometheusCommands>,

        /// Return the reduced (filtered) metric set
        #[arg(long, global = true)]
        filtered_metrics: Option<bool>,
    },

    /// Get organization usage/billing information
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  The date range is inclusive and may span at most 31 days; longer ranges are rejected.
  Costs are in CHC (ClickHouse Credits), one row per entity per day plus a grand total.")]
    Usage {
        /// Report start date in UTC (YYYY-MM-DD)
        #[arg(long, value_parser = parse_date_only)]
        from_date: String,

        /// Report end date in UTC, inclusive (YYYY-MM-DD)
        #[arg(long, value_parser = parse_date_only)]
        to_date: String,

        /// Filter by resource tag: `tag:KEY=VALUE` or `tag:KEY` (repeatable)
        #[arg(long, value_parser = parse_tag_filter)]
        filter: Vec<String>,
    },

    /// Get organization AI inference usage costs (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  The date range is inclusive and may span at most 31 days; longer ranges are rejected.
  Costs are in CHC at list price, one row per day, provider and model plus a grand total.
  Unlocked rows may still change; --json adds the per-metric token breakdown.")]
    InferenceUsage {
        /// Report start date in UTC (YYYY-MM-DD)
        #[arg(long, value_parser = parse_date_only)]
        from_date: String,

        /// Report end date in UTC, inclusive (YYYY-MM-DD)
        #[arg(long, value_parser = parse_date_only)]
        to_date: String,
    },

    /// Get organization observability (ClickStack) usage costs (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  The date range is inclusive and may span at most 31 days; longer ranges are rejected.
  Costs are in CHC, one row per UTC day and ClickStack service plus a grand total.
  Unlocked rows may still change; --json adds the per-signal breakdown.")]
    ObservabilityUsage {
        /// Report start date in UTC (YYYY-MM-DD)
        #[arg(long, value_parser = parse_date_only)]
        from_date: String,

        /// Report end date in UTC, inclusive (YYYY-MM-DD)
        #[arg(long, value_parser = parse_date_only)]
        to_date: String,
    },
}

impl OrgCommands {
    pub fn is_write(&self) -> bool {
        match self {
            OrgCommands::List(_) => false,
            OrgCommands::Get => false,
            OrgCommands::Quota { command } => command.is_write(),
            OrgCommands::Balance => false,
            OrgCommands::Notifications(_) => false,
            OrgCommands::NotificationTypes => false,
            OrgCommands::Byoc { command } => command.is_write(),
            OrgCommands::Role { command } => command.is_write(),
            OrgCommands::Preview { command } => command.is_write(),
            OrgCommands::Warehouse { command } => command.is_write(),
            OrgCommands::Prometheus { command, .. } => {
                command.as_ref().is_some_and(PrometheusCommands::is_write)
            }
            OrgCommands::Usage { .. } => false,
            OrgCommands::InferenceUsage { .. } => false,
            OrgCommands::ObservabilityUsage { .. } => false,
            OrgCommands::Update { .. } => true,
        }
    }

    /// The notifications and BYOC infrastructure routes take no OAuth token (HTTP 403).
    pub fn is_api_key_only(&self) -> bool {
        matches!(
            self,
            OrgCommands::Notifications(_) | OrgCommands::Byoc { .. }
        )
    }
}

#[derive(Args, Debug, Default)]
pub struct NotificationListArgs {
    /// Maximum notifications per page, 1-250; omit for 100
    #[arg(long, value_parser = clap::value_parser!(i64).range(1..=250))]
    pub(super) limit: Option<i64>,

    /// Opaque nextCursor from the previous page
    #[arg(long, allow_hyphen_values = true)]
    pub(super) cursor: Option<String>,

    /// Notification severity
    #[arg(long)]
    pub(super) severity: Option<String>,

    /// Notification type from `cloud org notification-types`
    #[arg(long = "type")]
    pub(super) notification_type: Option<String>,

    /// Resource ID; service IDs also match their ClickPipes
    #[arg(long)]
    pub(super) resource_id: Option<String>,

    /// Resource kind, such as service, organization, clickpipe or postgres
    #[arg(long)]
    pub(super) resource_type: Option<String>,

    /// Earliest creation time, inclusive (RFC 3339)
    #[arg(long, value_parser = parse_datetime)]
    pub(super) from_date: Option<String>,

    /// Latest creation time, inclusive (RFC 3339)
    #[arg(long, value_parser = parse_datetime)]
    pub(super) to_date: Option<String>,
}

#[derive(Subcommand)]
pub enum RoleCommands {
    /// List organization roles
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Returns one page by default; use --all to fetch every page.
  JSON pages expose result, nextCursor and limit when provided; --all gives {result}.
  Role name lookup for get, update and delete always searches every page.")]
    List(PageArgs),

    /// Get organization role details
    Get {
        #[command(flatten)]
        role: RoleTarget,
    },

    /// Create a custom organization role
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires name, actors (IDs such as user/<uuid> or apiKey/<uuid>) and policies.
  Each policy needs allowDeny (ALLOW or DENY), permissions and resources (such as instance/<uuid>
  or instance/*); tags is optional.")]
    Create {
        /// JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },

    /// Update a custom organization role
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Only fields present in the JSON body change; actors and policies replace their whole lists.")]
    Update {
        #[command(flatten)]
        role: RoleTarget,

        /// JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },

    /// Delete a custom organization role
    Delete {
        #[command(flatten)]
        role: RoleTarget,
    },
}

impl RoleCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::List(_) | Self::Get { .. } => false,
            Self::Create { .. } | Self::Update { .. } | Self::Delete { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum PreviewCommands {
    /// List organization preview features (Beta)
    List,

    /// Turn an organization preview feature on or off (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  `list` shows canToggle: whether you may switch a preview. Only previews offered to the
  organization can be turned on (else 403); turning one off is always allowed.")]
    Update {
        /// Preview feature ID (from `cloud org preview list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        preview_id: String,

        /// Turn the preview feature on (true) or off (false)
        #[arg(long, value_name = "BOOL", action = ArgAction::Set, required = true)]
        enabled: bool,
    },
}

impl PreviewCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::List => false,
            Self::Update { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum WarehouseCommands {
    /// List warehouses (Beta)
    List,

    /// Get warehouse details (Beta)
    Get {
        #[command(flatten)]
        target: WarehouseTarget,
    },

    /// Rename a warehouse (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Names are 1 to 50 letters, digits or spaces, unique in the organization ignoring case (a clash fails).")]
    Update {
        #[command(flatten)]
        target: WarehouseTarget,

        /// New warehouse name
        #[arg(
            long = "new-name",
            value_name = "NAME",
            value_parser = NonEmptyStringValueParser::new()
        )]
        new_name: String,
    },
}

impl WarehouseCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::List | Self::Get { .. } => false,
            Self::Update { .. } => true,
        }
    }
}

/// `--warehouse <ID_OR_NAME>`: the warehouse a command acts on.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct WarehouseTarget {
    /// Warehouse ID or exact name (from `cloud org warehouse list`)
    #[arg(
        long,
        value_name = "ID_OR_NAME",
        value_parser = NonEmptyStringValueParser::new()
    )]
    pub warehouse: String,
}

#[derive(Subcommand)]
pub enum ByocCommands {
    /// Get BYOC infrastructure details
    Get {
        #[command(flatten)]
        byoc: ByocTarget,
    },

    /// Get BYOC infrastructure provisioning progress (Beta)
    Progress {
        #[command(flatten)]
        byoc: ByocTarget,
    },

    /// Get BYOC private endpoint configuration (Beta)
    PrivateEndpointConfig {
        #[command(flatten)]
        byoc: ByocTarget,
    },

    /// Get BYOC infrastructure tags (Beta)
    Tags {
        #[command(flatten)]
        byoc: ByocTarget,
    },

    /// Validate cloud account readiness for BYOC (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Preflight only: simulates the cloud permissions ClickHouse needs and creates nothing.
  Requires API key auth, like `create`; OAuth is read-only.
  Takes the same flags as `cloud org byoc create`; a passing payload is accepted by create.
  Exits 1 after printing the result when any check is denied.
  `supported: false` means nothing was verified, not that everything passed.")]
    Validate {
        #[command(flatten)]
        infrastructure: Box<ByocInfrastructureArgs>,
    },

    /// Create BYOC infrastructure
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Preflight the same flags with `cloud org byoc validate` before creating.
  Watch provisioning with `cloud org byoc progress --byoc <ID_OR_NAME>`.
  Wait for `cloud org byoc get --byoc <ID_OR_NAME>` to show state `infra-ready` before creating a service.
  `--access-model restricted` registers an EKS cluster you own; once its roles are admitted,
  enroll its connector with `cloud org byoc enrollment-token --byoc <ID_OR_NAME>`.
  Discover profiles with `cloud clickhouse profile list --region <REGION> --byoc-id <BYOC_ID>`.")]
    Create {
        #[command(flatten)]
        infrastructure: Box<ByocInfrastructureArgs>,

        /// Human-readable infrastructure name
        #[arg(long)]
        display_name: Option<String>,
    },

    /// Update BYOC infrastructure
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Only the flags you pass change; `--tag` replaces the whole tag set (see `cloud org byoc tags`).
  `--enable-private-link false` is rejected while any service has active private endpoints.
  The update is validated as a whole; rerunning a partly applied update is safe and converges.")]
    Update {
        #[command(flatten)]
        byoc: ByocTarget,

        #[command(flatten)]
        changes: ByocUpdateArgs,
    },

    /// Delete BYOC infrastructure
    Delete {
        #[command(flatten)]
        byoc: ByocTarget,
    },

    /// Create a connector enrollment token for BYOC infrastructure (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  For restricted-access infrastructure: the connector in your cluster enrolls with the token.
  The token is a secret printed once; capture stdout or create another.
  Fails with 409 until the infrastructure's roles are admitted; retry later and check
  `cloud org byoc get --byoc <ID_OR_NAME>`.")]
    EnrollmentToken {
        #[command(flatten)]
        byoc: ByocTarget,

        /// Token lifetime in seconds: 3600-86400, whole minutes; omit for 4 hours
        #[arg(long, value_name = "SECONDS", value_parser = parse_enrollment_token_ttl)]
        ttl_seconds: Option<i64>,
    },

    /// Manage when ClickHouse personnel may access BYOC infrastructure (Beta)
    Access {
        #[command(subcommand)]
        command: ByocAccessCommands,
    },
}

#[derive(Subcommand)]
pub enum ByocAccessCommands {
    /// Get BYOC customer-authorized access (Beta)
    Get {
        #[command(flatten)]
        byoc: ByocTarget,
    },

    /// Update BYOC customer-authorized access (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Replaces the whole setting: `always` allows ClickHouse personnel access, `never` denies it,
  `window` allows it for --duration seconds from --start. The response's `allowed` is the
  data plane verdict at request time.")]
    Update {
        #[command(flatten)]
        byoc: ByocTarget,

        #[command(flatten)]
        access: ByocAccessArgs,
    },
}

impl ByocAccessCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::Get { .. } => false,
            Self::Update { .. } => true,
        }
    }
}

/// When ClickHouse personnel may access BYOC infrastructure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ByocAccessMode {
    Always,
    Never,
    Window,
}

impl ByocAccessMode {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Never => "never",
            Self::Window => "window",
        }
    }
}

/// The setting `cloud org byoc access update` sends.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ByocAccessArgs {
    /// When ClickHouse personnel may access the infrastructure
    #[arg(long, value_enum)]
    pub(super) mode: ByocAccessMode,

    /// Window start (RFC 3339); only with `--mode window`, where it is required
    #[arg(
        long,
        value_name = "DATETIME",
        value_parser = parse_datetime,
        required_if_eq("mode", "window")
    )]
    pub(super) start: Option<String>,

    /// Window length in seconds; only with `--mode window`, where it is required
    #[arg(long, value_name = "SECONDS", required_if_eq("mode", "window"))]
    pub(super) duration: Option<i64>,
}

/// The changes `cloud org byoc update` can send; at least one is required.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
#[group(id = "byoc_change", required = true, multiple = true)]
pub struct ByocUpdateArgs {
    /// New human-readable infrastructure name
    #[arg(long = "new-name", alias = "display-name")]
    pub(super) display_name: Option<String>,

    /// Turn private link connectivity on or off
    #[arg(long, value_name = "BOOL")]
    pub(super) enable_private_link: Option<bool>,

    /// Turn the private (internal) load balancer on or off
    #[arg(long, value_name = "BOOL")]
    pub(super) enable_private_load_balancer: Option<bool>,

    /// Turn the public (internet-facing) load balancer on or off
    #[arg(long, value_name = "BOOL")]
    pub(super) enable_public_load_balancer: Option<bool>,

    /// GCP BYO-VPC only: PSC NAT subnet name; only with `--enable-private-link true`
    #[arg(long, value_name = "NAME", requires = "enable_private_link")]
    pub(super) gcp_psc_subnet_id: Option<String>,

    /// Replacement tag for the infrastructure's cloud resources (repeatable)
    #[arg(long = "tag", value_name = "KEY=VALUE")]
    pub(super) tags: Vec<String>,
}

/// Infrastructure flags shared by `cloud org byoc create` and `validate`.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ByocInfrastructureArgs {
    /// Cloud region ID
    #[arg(long)]
    pub(super) region: String,

    /// Cloud account ID: AWS account, GCP project, or Azure subscription
    #[arg(long)]
    pub(super) account_id: String,

    /// Availability-zone suffix (repeatable)
    #[arg(long)]
    pub(super) availability_zone_suffix: Vec<String>,

    /// CIDR range for a ClickHouse-managed VPC; not with BYO-VPC flags
    #[arg(
        long,
        conflicts_with_all = ["vpc_id", "private_subnet_id", "public_subnet_id"]
    )]
    pub(super) vpc_cidr_range: Option<String>,

    /// BYO-VPC ID or network name (AWS, GCP); requires --private-subnet-id
    #[arg(long, requires = "private_subnet_id")]
    pub(super) vpc_id: Option<String>,

    /// BYO-VPC private subnet ID or name (repeatable; AWS 1-6, GCP 1)
    #[arg(long)]
    pub(super) private_subnet_id: Vec<String>,

    /// AWS BYO-VPC public subnet ID (repeatable; at most 6)
    #[arg(long)]
    pub(super) public_subnet_id: Vec<String>,

    /// AWS ExternalID in the ClickHouse management role trust policy
    #[arg(long)]
    pub(super) external_id: Option<String>,

    /// GCP BYO-VPC secondary range name for pod IPs (repeatable)
    #[arg(long)]
    pub(super) gcp_pod_cidr_range_name: Vec<String>,

    /// GCP Shared VPC host project, when it differs from --account-id
    #[arg(long)]
    pub(super) gcp_shared_vpc_host_project_id: Option<String>,

    /// Azure Entra tenant ID; required for Azure regions
    #[arg(long)]
    pub(super) tenant_id: Option<String>,

    /// Azure service principal client ID; required for Azure regions
    #[arg(long)]
    pub(super) service_principal_client_id: Option<String>,

    /// Tag for the infrastructure's cloud resources (repeatable)
    #[arg(long = "tag", value_name = "KEY=VALUE")]
    pub(super) tags: Vec<String>,

    /// How ClickHouse reaches the infrastructure; omit for the server default
    #[arg(long, value_enum)]
    pub(super) access_model: Option<ByocAccessModel>,

    /// EKS cluster facts JSON path, or `-` for stdin; needs `--access-model restricted`
    #[arg(
        long,
        value_name = "PATH",
        requires = "access_model",
        required_if_eq("access_model", "restricted")
    )]
    pub(super) restricted_facts: Option<String>,
}

/// How ClickHouse reaches BYOC infrastructure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ByocAccessModel {
    Standard,
    Restricted,
}

impl ByocAccessModel {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Restricted => "restricted",
        }
    }
}

fn parse_enrollment_token_ttl(value: &str) -> Result<i64, String> {
    let seconds: i64 = value
        .parse()
        .map_err(|_| format!("invalid TTL '{value}': expected a whole number of seconds"))?;
    if !(3600..=86400).contains(&seconds) {
        return Err(format!(
            "invalid TTL '{value}': must be from 3600 to 86400 seconds"
        ));
    }
    if seconds % 60 != 0 {
        return Err(format!(
            "invalid TTL '{value}': must be a whole number of minutes (a multiple of 60)"
        ));
    }
    Ok(seconds)
}

impl ByocCommands {
    fn is_write(&self) -> bool {
        match self {
            ByocCommands::Get { .. } => false,
            ByocCommands::Progress { .. } => false,
            ByocCommands::PrivateEndpointConfig { .. } => false,
            ByocCommands::Tags { .. } => false,
            // A preflight that creates nothing, but the endpoint requires the
            // organization manage scope, which OAuth (read-only) never has.
            ByocCommands::Validate { .. } => true,
            ByocCommands::Create { .. } => true,
            ByocCommands::Update { .. } => true,
            ByocCommands::Delete { .. } => true,
            ByocCommands::EnrollmentToken { .. } => true,
            ByocCommands::Access { command } => command.is_write(),
        }
    }
}

#[derive(Subcommand)]
pub enum PrometheusCommands {
    /// List Prometheus scrape targets
    Discovery {
        /// Services to list targets for; the API defaults to `clickhouse`
        #[arg(long, value_enum)]
        service_type: Option<PrometheusServiceType>,
    },
}

/// Which services `cloud org prometheus discovery` lists scrape targets for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum PrometheusServiceType {
    Clickhouse,
    Postgres,
    All,
}

impl PrometheusServiceType {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Clickhouse => "clickhouse",
            Self::Postgres => "postgres",
            Self::All => "all",
        }
    }
}

#[derive(Subcommand)]
pub enum QuotaCommands {
    /// List organization quotas
    List,

    /// Get organization quota details
    Get {
        /// Quota code (from `cloud org quota list`)
        #[arg(
            long = "quota",
            value_name = "CODE",
            value_parser = NonEmptyStringValueParser::new()
        )]
        quota: String,
    },
}

impl PrometheusCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::Discovery { .. } => false,
        }
    }
}

impl QuotaCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::List | Self::Get { .. } => false,
        }
    }
}

#[derive(Subcommand)]
pub enum MemberCommands {
    /// List organization members
    List,

    /// Get member details
    Get {
        #[command(flatten)]
        member: MemberSelector,
    },

    /// Update member roles
    Update {
        #[command(flatten)]
        member: MemberSelector,

        /// Role ID to assign (repeatable; conflicts with --clear-roles)
        #[arg(long, conflicts_with = "clear_roles")]
        role_id: Vec<String>,

        /// Remove all assigned roles; conflicts with --role-id
        #[arg(long, conflicts_with = "role_id")]
        clear_roles: bool,
    },

    /// Remove a member from the organization
    Remove {
        #[command(flatten)]
        member: MemberSelector,
    },

    /// Manage a member's notification settings (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Settings are the member's own overrides; an empty list means role defaults apply,
  not that notifications are off. Slack is organization-wide and never appears here.
  Notification type names come from `cloud org notification-types`.
  Every command needs API key auth, `list` included: this API refuses the OAuth login.")]
    NotificationSettings {
        #[command(subcommand)]
        command: NotificationSettingsCommands,
    },
}

#[derive(Subcommand)]
pub enum NotificationSettingsCommands {
    /// List a member's notification settings (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Returns one page; JSON exposes result, limit, and nextCursor when provided.
  Pass nextCursor unchanged as --cursor until it is absent.")]
    List {
        #[command(flatten)]
        member: MemberSelector,

        #[command(flatten)]
        page: NotificationSettingsListArgs,
    },

    /// Update a member's notification settings (Beta)
    #[command(
        group(ArgGroup::new("settings_source").required(true).args(["effect", "file"])),
        after_help = "\
CONTEXT FOR AGENTS:
  Flags send one rule: its effect applies to every --notification x --resource x --channel
  combination. --file sends a whole request ({\"rules\": [...]}, up to 100 rules, in order).
  `inherit` removes the override so the role default applies again. Unnamed types keep their setting.
  All or nothing: an unknown type, inaccessible resource or duplicate is rejected whole;
  repeating a request is safe."
    )]
    Update {
        #[command(flatten)]
        member: MemberSelector,

        #[command(flatten)]
        changes: NotificationSettingsUpdateArgs,
    },
}

impl NotificationSettingsCommands {
    fn is_write(&self) -> bool {
        match self {
            Self::List { .. } => false,
            Self::Update { .. } => true,
        }
    }
}

#[derive(Args, Debug, Default, Clone, PartialEq, Eq)]
pub struct NotificationSettingsListArgs {
    /// Maximum settings per page; omit for 100
    #[arg(long)]
    pub(super) limit: Option<i64>,

    /// Opaque nextCursor from the previous page
    #[arg(long, allow_hyphen_values = true)]
    pub(super) cursor: Option<String>,

    /// Notification type from `cloud org notification-types`
    #[arg(long = "type")]
    pub(super) notification_type: Option<String>,

    /// Resource ID the setting applies to
    #[arg(long)]
    pub(super) resource_id: Option<String>,

    /// Resource kind, such as service, organization, clickpipe or postgres
    #[arg(long)]
    pub(super) resource_type: Option<String>,
}

/// What a notification setting rule does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum NotificationSettingEffect {
    Enabled,
    Disabled,
    Inherit,
}

impl NotificationSettingEffect {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::Disabled => "disabled",
            Self::Inherit => "inherit",
        }
    }
}

/// A notification delivery channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum NotificationChannel {
    Ui,
    Email,
}

impl NotificationChannel {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Ui => "ui",
            Self::Email => "email",
        }
    }
}

/// One rule from flags, or a whole request body from `--file`.
#[derive(Args, Debug, Default, Clone, PartialEq, Eq)]
pub struct NotificationSettingsUpdateArgs {
    /// Rule effect; needs --notification and --resource
    #[arg(long, value_enum, requires_all = ["notifications", "resources"])]
    pub(super) effect: Option<NotificationSettingEffect>,

    /// Notification type from `cloud org notification-types` (repeatable)
    #[arg(long = "notification", value_name = "TYPE", requires = "effect")]
    pub(super) notifications: Vec<String>,

    /// Resource ID the rule applies to (repeatable)
    ///
    /// An ID of the notification type's resource type; use the organization ID
    /// for organization-level types such as billing. No wildcards.
    #[arg(long = "resource", value_name = "ID", requires = "effect")]
    pub(super) resources: Vec<String>,

    /// Delivery channel (repeatable); omit for every channel
    #[arg(
        long = "channel",
        value_name = "CHANNEL",
        value_enum,
        requires = "effect"
    )]
    pub(super) channels: Vec<NotificationChannel>,

    /// JSON request body path, or `-` for stdin; not with rule flags
    #[arg(
        long,
        value_name = "PATH",
        conflicts_with_all = ["effect", "notifications", "resources", "channels"]
    )]
    pub(super) file: Option<String>,
}

impl MemberCommands {
    pub fn is_write(&self) -> bool {
        match self {
            MemberCommands::List => false,
            MemberCommands::Get { .. } => false,
            MemberCommands::Update { .. } => true,
            MemberCommands::Remove { .. } => true,
            MemberCommands::NotificationSettings { command } => command.is_write(),
        }
    }

    /// The notification settings routes take no OAuth token (HTTP 403).
    pub fn is_api_key_only(&self) -> bool {
        matches!(self, MemberCommands::NotificationSettings { .. })
    }
}

#[derive(Subcommand)]
pub enum InvitationCommands {
    /// List pending invitations
    List,

    /// Create an invitation
    Create {
        /// Email address to invite (stored lowercased)
        #[arg(long)]
        email: String,

        /// Role ID to assign (repeatable)
        #[arg(long)]
        role_id: Vec<String>,
    },

    /// Get invitation details
    Get {
        #[command(flatten)]
        invitation: InvitationSelector,
    },

    /// Delete an invitation
    Delete {
        #[command(flatten)]
        invitation: InvitationSelector,
    },
}

impl InvitationCommands {
    pub fn is_write(&self) -> bool {
        match self {
            InvitationCommands::List => false,
            InvitationCommands::Get { .. } => false,
            InvitationCommands::Create { .. } => true,
            InvitationCommands::Delete { .. } => true,
        }
    }
}

/// `--role <ID_OR_NAME>`: the organization role a command acts on.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct RoleTarget {
    /// Organization role ID or exact name (from `cloud org role list`)
    #[arg(
        long = "role",
        value_name = "ID_OR_NAME",
        value_parser = NonEmptyStringValueParser::new()
    )]
    pub(super) role: String,
}

/// `--byoc <ID_OR_NAME>`: the BYOC infrastructure a command acts on.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct ByocTarget {
    /// BYOC infrastructure ID or exact display name (from `cloud org get`)
    #[arg(
        long = "byoc",
        value_name = "ID_OR_NAME",
        value_parser = NonEmptyStringValueParser::new()
    )]
    pub(super) byoc: String,
}

/// Exactly one of `--user-id` or `--email`: display names are not unique.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
#[group(id = "member_selector", required = true, multiple = false)]
pub struct MemberSelector {
    /// Member user ID (from `cloud member list`)
    #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
    pub(super) user_id: Option<String>,

    /// Member's exact stored email address (case-sensitive)
    #[arg(long, value_name = "EMAIL", value_parser = NonEmptyStringValueParser::new())]
    pub(super) email: Option<String>,
}

/// Exactly one of `--invitation-id` or `--email`.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
#[group(id = "invitation_selector", required = true, multiple = false)]
pub struct InvitationSelector {
    /// Invitation ID (from `cloud invitation list`)
    #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
    pub(super) invitation_id: Option<String>,

    /// Invitee's exact stored email address (case-sensitive)
    #[arg(long, value_name = "EMAIL", value_parser = NonEmptyStringValueParser::new())]
    pub(super) email: Option<String>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn primary_json_file_argument_contract() {
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "org", "role", "create"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "org", "role", "update", "--role", "role-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "member",
                "notification-settings",
                "update",
                "--user-id",
                "user-1",
            ],
            "file",
            &[],
        );
    }

    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::cli::CloudCommands;
    use crate::cloud::organizations::byoc::tests::{
        maximal_infrastructure_args, minimal_infrastructure_args,
    };
    use clap::Parser;

    fn parse_cloud_command(args: &[&str]) -> CloudCommands {
        let cli = Cli::try_parse_from(args).expect("parse");
        let Commands::Cloud(cloud_args) = cli.command else {
            panic!("expected cloud command");
        };
        crate::cloud::cli::tests::assert_org_selector(&cloud_args, args);
        cloud_args.command
    }

    fn assert_write(args: &[&str], expected: bool) {
        let command = parse_cloud_command(args);
        assert!(matches!(
            &command,
            CloudCommands::Org { .. }
                | CloudCommands::Member { .. }
                | CloudCommands::Invitation { .. }
        ));
        assert_eq!(
            command.is_write_command(),
            expected,
            "wrong classification for: {}",
            args.join(" ")
        );
    }

    #[test]
    fn parses_organization_body_command_defaults() {
        let CloudCommands::Org { command } =
            parse_cloud_command(&["clickhousectl", "cloud", "org", "update", "--org", "org-1"])
        else {
            panic!("expected org command");
        };
        let OrgCommands::Update {
            name,
            remove_private_endpoint,
            enable_core_dumps,
            is_pci_enabled: _,
        } = command
        else {
            panic!("expected org update");
        };

        assert!(name.is_none());
        assert!(remove_private_endpoint.is_empty());
        assert!(enable_core_dumps.is_none());

        let CloudCommands::Member { command } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "member",
            "update",
            "--user-id",
            "user-1",
        ]) else {
            panic!("expected member command");
        };
        let MemberCommands::Update {
            member,
            role_id,
            clear_roles,
        } = command
        else {
            panic!("expected member update");
        };
        assert_eq!(member.user_id.as_deref(), Some("user-1"));
        assert!(role_id.is_empty());
        assert!(!clear_roles);

        let CloudCommands::Invitation { command } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "invitation",
            "create",
            "--email",
            "user@example.com",
        ]) else {
            panic!("expected invitation command");
        };
        let InvitationCommands::Create { email, role_id } = command else {
            panic!("expected invitation create");
        };
        assert_eq!(email, "user@example.com");
        assert!(role_id.is_empty());
    }

    #[test]
    fn parses_organization_body_command_maximal_and_repeatable_flags() {
        let CloudCommands::Org { command } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "update",
            "--org",
            "org-1",
            "--new-name",
            "Updated Org",
            "--remove-private-endpoint",
            "pe-1,description=old,cloud-provider=aws,region=us-east-1",
            "--remove-private-endpoint",
            "pe-2,description=legacy,cloud-provider=azure,region=eastus",
            "--enable-core-dumps",
            "false",
        ]) else {
            panic!("expected org command");
        };
        let OrgCommands::Update {
            name,
            remove_private_endpoint,
            enable_core_dumps,
            is_pci_enabled: _,
        } = command
        else {
            panic!("expected org update");
        };

        assert_eq!(name.as_deref(), Some("Updated Org"));
        assert_eq!(
            remove_private_endpoint,
            vec![
                "pe-1,description=old,cloud-provider=aws,region=us-east-1",
                "pe-2,description=legacy,cloud-provider=azure,region=eastus",
            ]
        );
        assert_eq!(enable_core_dumps, Some(false));

        let CloudCommands::Member { command } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "member",
            "update",
            "--user-id",
            "user-1",
            "--role-id",
            "role-1",
            "--role-id",
            "role-2",
            "--org",
            "org-1",
        ]) else {
            panic!("expected member command");
        };
        let MemberCommands::Update {
            member,
            role_id,
            clear_roles,
        } = command
        else {
            panic!("expected member update");
        };
        assert_eq!(member.user_id.as_deref(), Some("user-1"));
        assert_eq!(role_id, vec!["role-1", "role-2"]);
        assert!(!clear_roles);

        let CloudCommands::Invitation { command } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "invitation",
            "create",
            "--email",
            "user@example.com",
            "--role-id",
            "role-1",
            "--role-id",
            "role-2",
            "--org",
            "org-1",
        ]) else {
            panic!("expected invitation command");
        };
        let InvitationCommands::Create { email, role_id } = command else {
            panic!("expected invitation create");
        };
        assert_eq!(email, "user@example.com");
        assert_eq!(role_id, vec!["role-1", "role-2"]);
    }

    #[test]
    fn parses_minimal_private_endpoint_removal() {
        let CloudCommands::Org { command } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "update",
            "--org",
            "org-1",
            "--remove-private-endpoint",
            "pe-1,cloud-provider=aws,region=us-east-1",
        ]) else {
            panic!("expected org command");
        };
        let OrgCommands::Update {
            remove_private_endpoint,
            ..
        } = command
        else {
            panic!("expected org update");
        };

        assert_eq!(
            remove_private_endpoint,
            ["pe-1,cloud-provider=aws,region=us-east-1"]
        );
    }

    #[test]
    fn rejects_incomplete_private_endpoint_removals_during_clap_parsing() {
        for (value, missing) in [
            ("pe-1,region=us-east-1", &["cloud-provider"][..]),
            ("pe-1,cloud-provider=aws", &["region"][..]),
            ("pe-1,description=old", &["cloud-provider", "region"][..]),
            (
                "pe-1,cloud-provider=,region=us-east-1",
                &["cloud-provider"][..],
            ),
            ("pe-1,cloud-provider=aws,region= ", &["region"][..]),
        ] {
            let error = Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "org",
                "update",
                "--org",
                "org-1",
                "--remove-private-endpoint",
                value,
            ])
            .err()
            .expect("incomplete endpoint removal should fail");

            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
            let message = error.to_string();
            assert_eq!(
                super::super::org::tests::missing_endpoint_keys(
                    message.lines().next().unwrap(),
                    value
                ),
                missing,
                "{error}"
            );
        }
    }

    #[test]
    fn rejects_conflicting_member_role_changes() {
        for flags in [
            ["--role-id", "role-1", "--clear-roles"],
            ["--clear-roles", "--role-id", "role-1"],
        ] {
            let result = Cli::try_parse_from(
                [
                    "clickhousectl",
                    "cloud",
                    "member",
                    "update",
                    "--user-id",
                    "user-1",
                ]
                .into_iter()
                .chain(flags),
            );
            let Err(error) = result else {
                panic!("set and clear flags must conflict");
            };
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        }
    }

    #[test]
    fn org_usage_tag_filters_preserve_api_grammar() {
        let base_args = [
            "clickhousectl",
            "cloud",
            "org",
            "usage",
            "--from-date",
            "2025-01-01",
            "--to-date",
            "2025-01-31",
        ];
        let filters = ["tag:env=prod", "tag:active", "tag:empty=", "tag:expr=a=b"];
        let cli = Cli::try_parse_from(
            base_args
                .into_iter()
                .chain(filters.iter().flat_map(|value| ["--filter", *value])),
        )
        .unwrap();
        let Commands::Cloud(args) = cli.command else {
            panic!("expected cloud command");
        };
        let crate::cloud::cli::CloudCommands::Org {
            command: OrgCommands::Usage { filter, .. },
        } = args.command
        else {
            panic!("expected org usage");
        };
        assert_eq!(filter, filters);
        for value in [
            "garbage",
            "state=running",
            "env=prod",
            "tag:",
            "tag:=x",
            "tag: =x",
        ] {
            let error = Cli::try_parse_from(base_args.into_iter().chain(["--filter", value]))
                .err()
                .expect("malformed filter must fail");
            assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        }
    }

    #[test]
    fn parses_org_prometheus_discovery_flags() {
        let cli = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "org",
            "prometheus",
            "discovery",
            "--org",
            "org-1",
            "--filtered-metrics",
            "false",
            "--service-type",
            "postgres",
        ])
        .unwrap();

        let Commands::Cloud(args) = cli.command else {
            panic!("expected cloud command");
        };
        let crate::cloud::cli::CloudCommands::Org { command } = args.command else {
            panic!("expected org command");
        };
        let OrgCommands::Prometheus {
            command: Some(PrometheusCommands::Discovery { service_type }),
            filtered_metrics,
            ..
        } = command
        else {
            panic!("expected prometheus discovery");
        };

        assert_eq!(filtered_metrics, Some(false));
        assert_eq!(service_type, Some(PrometheusServiceType::Postgres));

        let CloudCommands::Org {
            command:
                OrgCommands::Prometheus {
                    command: Some(PrometheusCommands::Discovery { service_type }),
                    ..
                },
        } = parse_cloud_command(&["clickhousectl", "cloud", "org", "prometheus", "discovery"])
        else {
            panic!("expected prometheus discovery");
        };
        assert_eq!(service_type, None);

        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "org",
            "prometheus",
            "discovery",
            "--service-type",
            "mysql",
        ])
        .err()
        .expect("unknown service type must fail");
        assert_eq!(error.kind(), clap::error::ErrorKind::InvalidValue);
    }

    #[test]
    fn parses_org_notifications_filters_and_defaults() {
        let CloudCommands::Org {
            command: OrgCommands::Notifications(defaults),
        } = parse_cloud_command(&["clickhousectl", "cloud", "org", "notifications"])
        else {
            panic!("expected org notifications")
        };
        assert_eq!(defaults.limit, None);
        assert_eq!(defaults.cursor, None);
        assert_eq!(defaults.severity, None);
        assert_eq!(defaults.notification_type, None);
        assert_eq!(defaults.resource_id, None);
        assert_eq!(defaults.resource_type, None);
        assert_eq!(defaults.from_date, None);
        assert_eq!(defaults.to_date, None);
        let CloudCommands::Org {
            command: OrgCommands::Notifications(args),
        } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "notifications",
            "--limit",
            "250",
            "--cursor",
            "-opaque +/=&?",
            "--severity",
            "warning",
            "--type",
            "future.type",
            "--resource-id",
            "service-1",
            "--resource-type",
            "service",
            "--from-date",
            "2026-10-01T00:00:00+02:00",
            "--to-date",
            "2026-10-08T00:00:00Z",
        ])
        else {
            panic!("expected org notifications")
        };
        assert_eq!(args.limit, Some(250));
        assert_eq!(args.cursor.as_deref(), Some("-opaque +/=&?"));
        assert_eq!(args.severity.as_deref(), Some("warning"));
        assert_eq!(args.notification_type.as_deref(), Some("future.type"));
        assert_eq!(args.resource_id.as_deref(), Some("service-1"));
        assert_eq!(args.resource_type.as_deref(), Some("service"));
        assert_eq!(args.from_date.as_deref(), Some("2026-10-01T00:00:00+02:00"));
        assert_eq!(args.to_date.as_deref(), Some("2026-10-08T00:00:00Z"));
        assert_write(&["clickhousectl", "cloud", "org", "notifications"], false);
    }

    #[test]
    fn rejects_invalid_or_repeated_notification_flags() {
        for extra in [
            vec!["--limit", "0"],
            vec!["--limit", "251"],
            vec!["--from-date", "2026-10-01"],
            vec!["--to-date", "yesterday"],
            vec!["--limit", "1", "--limit", "2"],
        ] {
            assert!(
                Cli::try_parse_from(
                    ["clickhousectl", "cloud", "org", "notifications"]
                        .into_iter()
                        .chain(extra)
                )
                .is_err()
            );
        }
    }

    #[test]
    fn rejects_org_usage_timestamps_and_invalid_calendar_dates_on_either_flag() {
        for bad in ["2025-01-01T00:00:00Z", "2025-02-31"] {
            for (from, to) in [(bad, "2025-01-31"), ("2025-01-01", bad)] {
                let error = Cli::try_parse_from([
                    "clickhousectl",
                    "cloud",
                    "org",
                    "usage",
                    "--from-date",
                    from,
                    "--to-date",
                    to,
                ])
                .err()
                .unwrap_or_else(|| panic!("accepted {from} .. {to}"));
                assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
                assert!(error.to_string().contains("YYYY-MM-DD"), "{error}");
            }
        }
    }

    #[test]
    fn org_inference_usage_is_a_read_and_checks_calendar_dates_on_either_flag() {
        let args = [
            "clickhousectl",
            "cloud",
            "org",
            "inference-usage",
            "--from-date",
            "2026-01-01",
            "--to-date",
            "2026-01-31",
        ];
        assert_write(&args, false);
        let CloudCommands::Org {
            command: OrgCommands::InferenceUsage { from_date, to_date },
        } = parse_cloud_command(&args)
        else {
            panic!("expected org inference-usage");
        };
        assert_eq!(
            (from_date.as_str(), to_date.as_str()),
            ("2026-01-01", "2026-01-31")
        );

        for bad in ["2026-01-01T00:00:00Z", "2026-02-30"] {
            for (from, to) in [(bad, "2026-01-31"), ("2026-01-01", bad)] {
                let error = Cli::try_parse_from([
                    "clickhousectl",
                    "cloud",
                    "org",
                    "inference-usage",
                    "--from-date",
                    from,
                    "--to-date",
                    to,
                ])
                .err()
                .unwrap_or_else(|| panic!("accepted {from} .. {to}"));
                assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
            }
        }
        for missing in ["--from-date", "--to-date"] {
            let mut argv = args.to_vec();
            let index = argv.iter().position(|arg| *arg == missing).unwrap();
            argv.drain(index..index + 2);
            let error = Cli::try_parse_from(argv)
                .err()
                .expect("both dates are required");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "{missing}"
            );
        }
    }

    fn parse_enrollment_token(extra: &[&str]) -> Result<Option<i64>, clap::Error> {
        let mut argv = vec![
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "enrollment-token",
            "--byoc",
            "byoc-1",
        ];
        argv.extend(extra);
        let cli = Cli::try_parse_from(argv)?;
        let Commands::Cloud(cloud_args) = cli.command else {
            panic!("expected cloud command");
        };
        let CloudCommands::Org {
            command:
                OrgCommands::Byoc {
                    command: ByocCommands::EnrollmentToken { ttl_seconds, .. },
                },
        } = cloud_args.command
        else {
            panic!("expected BYOC enrollment-token");
        };
        Ok(ttl_seconds)
    }

    #[test]
    fn byoc_enrollment_token_is_a_write_selected_by_id_or_name() {
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "org",
                "byoc",
                "enrollment-token",
                "--byoc",
                "byoc-1",
            ],
            true,
        );
        let ByocCommands::EnrollmentToken { byoc, ttl_seconds } = parse_byoc_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "enrollment-token",
            "--byoc",
            "production",
        ]) else {
            panic!("expected BYOC enrollment-token");
        };
        assert_eq!(byoc.byoc, "production");
        assert_eq!(ttl_seconds, None);
    }

    #[test]
    fn byoc_enrollment_token_ttl_is_whole_minutes_from_one_hour_to_one_day() {
        assert_eq!(parse_enrollment_token(&[]).unwrap(), None);
        for ttl in ["3600", "3660", "14400", "86400"] {
            assert_eq!(
                parse_enrollment_token(&["--ttl-seconds", ttl]).unwrap(),
                Some(ttl.parse().unwrap()),
                "{ttl}"
            );
        }
        for ttl in ["3599", "3540", "86401", "86460", "3601", "7230", "0", "1h"] {
            let error = parse_enrollment_token(&["--ttl-seconds", ttl])
                .err()
                .unwrap_or_else(|| panic!("accepted --ttl-seconds {ttl}"));
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "{ttl}"
            );
            assert!(error.to_string().contains(&format!("'{ttl}'")), "{error}");
        }
    }

    #[test]
    fn byoc_restricted_facts_require_the_restricted_access_model() {
        for subcommand in ["create", "validate"] {
            let parse = |extra: &[&str]| {
                let mut argv = vec![
                    "clickhousectl",
                    "cloud",
                    "org",
                    "byoc",
                    subcommand,
                    "--region",
                    "us-east-1",
                    "--account-id",
                    "123456789012",
                ];
                argv.extend(extra);
                Cli::try_parse_from(argv).map(|cli| {
                    let Commands::Cloud(cloud_args) = cli.command else {
                        panic!("expected cloud command");
                    };
                    let CloudCommands::Org {
                        command: OrgCommands::Byoc { command },
                    } = cloud_args.command
                    else {
                        panic!("expected BYOC command");
                    };
                    match command {
                        ByocCommands::Create { infrastructure, .. }
                        | ByocCommands::Validate { infrastructure } => *infrastructure,
                        _ => panic!("expected BYOC {subcommand}"),
                    }
                })
            };

            let restricted = parse(&[
                "--access-model",
                "restricted",
                "--restricted-facts",
                "facts.json",
            ])
            .unwrap();
            assert_eq!(restricted.access_model, Some(ByocAccessModel::Restricted));
            assert_eq!(restricted.restricted_facts.as_deref(), Some("facts.json"));
            let stdin =
                parse(&["--access-model", "restricted", "--restricted-facts", "-"]).unwrap();
            assert_eq!(stdin.restricted_facts.as_deref(), Some("-"));

            let standard = parse(&["--access-model", "standard"]).unwrap();
            assert_eq!(standard.access_model, Some(ByocAccessModel::Standard));
            assert_eq!(standard.restricted_facts, None);

            assert_eq!(parse(&[]).unwrap(), minimal_infrastructure_args());

            for extra in [
                &["--access-model", "restricted"][..],
                &["--restricted-facts", "facts.json"][..],
            ] {
                let error = parse(extra).expect_err("must fail");
                assert_eq!(
                    error.kind(),
                    clap::error::ErrorKind::MissingRequiredArgument,
                    "{subcommand} {extra:?}"
                );
            }
            let error = parse(&["--access-model", "open"]).expect_err("must fail");
            assert_eq!(error.kind(), clap::error::ErrorKind::InvalidValue);
        }
    }

    #[test]
    fn top_level_write_classification_covers_every_organization_access_command() {
        assert_write(&["clickhousectl", "cloud", "org", "list"], false);
        assert_write(
            &["clickhousectl", "cloud", "org", "get", "--org", "org-1"],
            false,
        );
        assert_write(&["clickhousectl", "cloud", "org", "quota", "list"], false);
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "org",
                "quota",
                "get",
                "--quota",
                "services-per-organization",
            ],
            false,
        );
        assert_write(&["clickhousectl", "cloud", "org", "balance"], false);
        assert_write(
            &["clickhousectl", "cloud", "org", "notification-types"],
            false,
        );
        assert_write(&["clickhousectl", "cloud", "org", "prometheus"], false);
        assert_write(
            &["clickhousectl", "cloud", "org", "prometheus", "discovery"],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "org",
                "usage",
                "--from-date",
                "2025-01-01",
                "--to-date",
                "2025-01-31",
            ],
            false,
        );
        assert_write(
            &["clickhousectl", "cloud", "org", "update", "--org", "org-1"],
            true,
        );

        assert_write(&["clickhousectl", "cloud", "member", "list"], false);
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "member",
                "get",
                "--user-id",
                "user-1",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "member",
                "update",
                "--user-id",
                "user-1",
            ],
            true,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "member",
                "remove",
                "--user-id",
                "user-1",
            ],
            true,
        );

        assert_write(&["clickhousectl", "cloud", "invitation", "list"], false);
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "invitation",
                "get",
                "--invitation-id",
                "invitation-1",
            ],
            false,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "invitation",
                "create",
                "--email",
                "user@example.com",
            ],
            true,
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "invitation",
                "delete",
                "--invitation-id",
                "invitation-1",
            ],
            true,
        );
    }

    fn parse_byoc_command(args: &[&str]) -> ByocCommands {
        let CloudCommands::Org { command } = parse_cloud_command(args) else {
            panic!("expected org command");
        };
        let OrgCommands::Byoc { command } = command else {
            panic!("expected BYOC command");
        };
        command
    }

    fn byoc_args(extra: &[&str]) -> Vec<String> {
        let mut args: Vec<String> = [
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "create",
            "--region",
            "us-east-1",
            "--account-id",
            "123456789012",
        ]
        .iter()
        .map(|arg| arg.to_string())
        .collect();
        args.extend(extra.iter().map(|arg| arg.to_string()));
        args
    }

    #[test]
    fn parses_byoc_create_update_and_delete_commands() {
        let ByocCommands::Create {
            infrastructure,
            display_name,
        } = parse_byoc_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "create",
            "--region",
            "us-east-1",
            "--account-id",
            "123456789012",
            "--availability-zone-suffix",
            "a",
            "--availability-zone-suffix",
            "b",
            "--vpc-cidr-range",
            "10.0.0.0/16",
            "--display-name",
            "production",
            "--org",
            "org-1",
        ])
        else {
            panic!("expected BYOC create");
        };
        assert_eq!(infrastructure.region, "us-east-1");
        assert_eq!(infrastructure.account_id, "123456789012");
        assert_eq!(infrastructure.availability_zone_suffix, vec!["a", "b"]);
        assert_eq!(
            infrastructure.vpc_cidr_range.as_deref(),
            Some("10.0.0.0/16")
        );
        assert_eq!(display_name.as_deref(), Some("production"));

        let ByocCommands::Update { byoc, changes } = parse_byoc_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "update",
            "--byoc",
            "byoc-1",
            "--display-name",
            "renamed",
        ]) else {
            panic!("expected BYOC update");
        };
        assert_eq!(byoc.byoc, "byoc-1");
        assert_eq!(changes.display_name.as_deref(), Some("renamed"));
        assert_eq!(changes.enable_private_link, None);
        assert!(changes.tags.is_empty());

        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "org",
                "byoc",
                "delete",
                "--byoc",
                "byoc-1",
                "--org",
                "org-1",
            ],
            true,
        );
    }

    #[test]
    fn byoc_get_and_progress_are_reads_selected_by_id_or_name() {
        for subcommand in ["get", "progress", "private-endpoint-config", "tags"] {
            let command = parse_byoc_command(&[
                "clickhousectl",
                "cloud",
                "org",
                "byoc",
                subcommand,
                "--byoc",
                "byoc-1",
            ]);
            let byoc = match command {
                ByocCommands::Get { byoc }
                | ByocCommands::Progress { byoc }
                | ByocCommands::PrivateEndpointConfig { byoc }
                | ByocCommands::Tags { byoc } => byoc,
                _ => panic!("expected BYOC {subcommand}"),
            };
            assert_eq!(byoc.byoc, "byoc-1");
            assert_write(
                &[
                    "clickhousectl",
                    "cloud",
                    "org",
                    "byoc",
                    subcommand,
                    "--byoc",
                    "byoc-1",
                ],
                false,
            );

            let command = parse_byoc_command(&[
                "clickhousectl",
                "cloud",
                "org",
                "byoc",
                subcommand,
                "--byoc",
                "production",
            ]);
            let (ByocCommands::Get { byoc }
            | ByocCommands::Progress { byoc }
            | ByocCommands::PrivateEndpointConfig { byoc }
            | ByocCommands::Tags { byoc }) = command
            else {
                panic!("expected BYOC {subcommand}");
            };
            assert_eq!(byoc.byoc, "production");

            let error = Cli::try_parse_from(["clickhousectl", "cloud", "org", "byoc", subcommand])
                .err()
                .expect("--byoc is required");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
        }
    }

    #[test]
    fn byoc_validate_and_create_are_writes() {
        for subcommand in ["validate", "create"] {
            assert_write(
                &[
                    "clickhousectl",
                    "cloud",
                    "org",
                    "byoc",
                    subcommand,
                    "--region",
                    "us-east-1",
                    "--account-id",
                    "123456789012",
                ],
                true,
            );
        }
    }

    #[test]
    fn byoc_create_needs_only_region_and_account() {
        let ByocCommands::Create {
            infrastructure,
            display_name,
        } = parse_byoc_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "create",
            "--region",
            "us-east-1",
            "--account-id",
            "123456789012",
        ])
        else {
            panic!("expected BYOC create");
        };
        assert_eq!(*infrastructure, minimal_infrastructure_args());
        assert_eq!(display_name, None);

        for missing in ["--region", "--account-id"] {
            let args: Vec<String> = byoc_args(&[]);
            let index = args.iter().position(|arg| arg == missing).unwrap();
            let mut args = args;
            args.drain(index..index + 2);
            let error = Cli::try_parse_from(&args).err().expect("must fail");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "{missing}"
            );
        }
    }

    #[test]
    fn byoc_validate_shares_create_flags_and_rejects_display_name() {
        let flags = [
            "--region",
            "eastus",
            "--account-id",
            "subscription-1",
            "--availability-zone-suffix",
            "a",
            "--availability-zone-suffix",
            "b",
            "--availability-zone-suffix",
            "c",
            "--availability-zone-suffix",
            "d",
            "--availability-zone-suffix",
            "e",
            "--availability-zone-suffix",
            "f",
            "--vpc-id",
            "vpc-1",
            "--private-subnet-id",
            "subnet-a",
            "--private-subnet-id",
            "subnet-b",
            "--public-subnet-id",
            "subnet-pub",
            "--external-id",
            "external-1",
            "--gcp-pod-cidr-range-name",
            "pods-1",
            "--gcp-pod-cidr-range-name",
            "pods-2",
            "--gcp-shared-vpc-host-project-id",
            "host-project",
            "--tenant-id",
            "tenant-1",
            "--service-principal-client-id",
            "client-1",
            "--tag",
            "team=data",
            "--tag",
            "note=a=b",
            "--tag",
            "empty=",
        ];
        let mut validate = vec!["clickhousectl", "cloud", "org", "byoc", "validate"];
        validate.extend(flags);
        let ByocCommands::Validate { infrastructure } = parse_byoc_command(&validate) else {
            panic!("expected BYOC validate");
        };
        assert_eq!(*infrastructure, maximal_infrastructure_args());

        let mut create = vec!["clickhousectl", "cloud", "org", "byoc", "create"];
        create.extend(flags);
        create.extend(["--display-name", "production"]);
        let ByocCommands::Create {
            infrastructure,
            display_name,
        } = parse_byoc_command(&create)
        else {
            panic!("expected BYOC create");
        };
        assert_eq!(*infrastructure, maximal_infrastructure_args());
        assert_eq!(display_name.as_deref(), Some("production"));

        let mut validate_with_name = validate.clone();
        validate_with_name.extend(["--display-name", "production"]);
        let error = Cli::try_parse_from(&validate_with_name)
            .err()
            .expect("validate has no --display-name");
        assert_eq!(error.kind(), clap::error::ErrorKind::UnknownArgument);
    }

    #[test]
    fn byoc_vpc_cidr_range_conflicts_with_byo_vpc_flags() {
        for byo_vpc in [
            ["--vpc-id", "vpc-1"],
            ["--private-subnet-id", "subnet-a"],
            ["--public-subnet-id", "subnet-pub"],
        ] {
            let mut extra = vec!["--vpc-cidr-range", "10.0.0.0/16"];
            extra.extend(byo_vpc);
            if byo_vpc[0] == "--vpc-id" {
                extra.extend(["--private-subnet-id", "subnet-a"]);
            }
            let error = Cli::try_parse_from(byoc_args(&extra))
                .err()
                .expect("managed and BYO VPC flags conflict");
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ArgumentConflict,
                "{byo_vpc:?}"
            );
        }
    }

    #[test]
    fn byoc_vpc_id_requires_a_private_subnet() {
        let error = Cli::try_parse_from(byoc_args(&["--vpc-id", "vpc-1"]))
            .err()
            .expect("--vpc-id needs --private-subnet-id");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
        assert!(
            Cli::try_parse_from(byoc_args(&[
                "--vpc-id",
                "vpc-1",
                "--private-subnet-id",
                "subnet-a"
            ]))
            .is_ok()
        );
    }

    #[test]
    fn parses_byoc_update_change_flags() {
        let ByocCommands::Update { byoc, changes } = parse_byoc_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "update",
            "--byoc",
            "production",
            "--enable-private-link",
            "true",
            "--gcp-psc-subnet-id",
            "psc-nat",
            "--enable-private-load-balancer",
            "false",
            "--enable-public-load-balancer",
            "true",
            "--tag",
            "team=data",
            "--tag",
            "env=prod",
        ]) else {
            panic!("expected BYOC update");
        };
        assert_eq!(byoc.byoc, "production");
        assert_eq!(
            changes,
            ByocUpdateArgs {
                display_name: None,
                enable_private_link: Some(true),
                enable_private_load_balancer: Some(false),
                enable_public_load_balancer: Some(true),
                gcp_psc_subnet_id: Some("psc-nat".into()),
                tags: vec!["team=data".into(), "env=prod".into()],
            }
        );
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "org",
                "byoc",
                "update",
                "--byoc",
                "byoc-1",
                "--enable-private-link",
                "false",
            ],
            true,
        );
    }

    #[test]
    fn byoc_update_requires_a_change_and_psc_subnet_requires_private_link() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "update",
            "--byoc",
            "byoc-1",
        ])
        .err()
        .expect("a change is required");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );

        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "update",
            "--byoc",
            "byoc-1",
            "--gcp-psc-subnet-id",
            "psc-nat",
        ])
        .err()
        .expect("--gcp-psc-subnet-id requires --enable-private-link");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );

        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "org",
            "byoc",
            "update",
            "--byoc",
            "byoc-1",
            "--enable-private-link",
            "yes",
        ])
        .err()
        .expect("booleans are true or false");
        assert_eq!(error.kind(), clap::error::ErrorKind::InvalidValue);
    }

    #[test]
    fn parses_role_body_commands_and_classifies_access() {
        let CloudCommands::Org { command } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "role",
            "create",
            "--file",
            "role.json",
            "--org",
            "org-1",
        ]) else {
            panic!("expected org command");
        };
        let OrgCommands::Role {
            command: RoleCommands::Create { config_file },
        } = command
        else {
            panic!("expected role create");
        };
        assert_eq!(config_file, "role.json");

        assert_write(&["clickhousectl", "cloud", "org", "role", "list"], false);
        assert_write(
            &[
                "clickhousectl",
                "cloud",
                "org",
                "role",
                "get",
                "--role",
                "role-1",
            ],
            false,
        );
        for verb in ["create", "update", "delete"] {
            let mut args = vec!["clickhousectl", "cloud", "org", "role", verb];
            if verb != "create" {
                args.extend(["--role", "role-1"]);
            }
            if verb != "delete" {
                args.extend(["--file", "role.json"]);
            }
            assert_write(&args, true);
        }
    }

    #[test]
    fn new_beta_commands_classify_reads_and_writes() {
        for (args, expected) in [
            (
                &["org", "byoc", "access", "get", "--byoc", "byoc-1"][..],
                false,
            ),
            (
                &[
                    "org", "byoc", "access", "update", "--byoc", "byoc-1", "--mode", "never",
                ][..],
                true,
            ),
            (&["org", "preview", "list"][..], false),
            (
                &[
                    "org",
                    "preview",
                    "update",
                    "--preview-id",
                    "p-1",
                    "--enabled",
                    "true",
                ][..],
                true,
            ),
            (
                &[
                    "member",
                    "notification-settings",
                    "list",
                    "--user-id",
                    "user-1",
                ][..],
                false,
            ),
            (
                &[
                    "member",
                    "notification-settings",
                    "update",
                    "--user-id",
                    "user-1",
                    "--file",
                    "-",
                ][..],
                true,
            ),
        ] {
            let mut argv = vec!["clickhousectl", "cloud"];
            argv.extend(args);
            assert_write(&argv, expected);
        }
    }

    fn parse_byoc_access(extra: &[&str]) -> Result<ByocAccessArgs, clap::Error> {
        let mut argv = vec!["clickhousectl", "cloud", "org", "byoc", "access", "update"];
        argv.extend(extra);
        let cli = Cli::try_parse_from(argv)?;
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud command");
        };
        let CloudCommands::Org {
            command:
                OrgCommands::Byoc {
                    command:
                        ByocCommands::Access {
                            command: ByocAccessCommands::Update { access, .. },
                        },
                },
        } = cloud.command
        else {
            panic!("expected BYOC access update");
        };
        Ok(access)
    }

    #[test]
    fn byoc_access_update_requires_window_start_and_duration() {
        assert_eq!(
            parse_byoc_access(&["--byoc", "byoc-1", "--mode", "always"]).unwrap(),
            ByocAccessArgs {
                mode: ByocAccessMode::Always,
                start: None,
                duration: None,
            }
        );
        assert_eq!(
            parse_byoc_access(&[
                "--byoc",
                "production",
                "--mode",
                "window",
                "--start",
                "2026-11-10T09:00:00Z",
                "--duration",
                "14400",
            ])
            .unwrap(),
            ByocAccessArgs {
                mode: ByocAccessMode::Window,
                start: Some("2026-11-10T09:00:00Z".into()),
                duration: Some(14400),
            }
        );
        for extra in [
            &["--byoc", "byoc-1", "--mode", "window"][..],
            &[
                "--byoc",
                "byoc-1",
                "--mode",
                "window",
                "--start",
                "2026-11-10T09:00:00Z",
            ][..],
            &["--byoc", "byoc-1", "--mode", "window", "--duration", "60"][..],
            &["--byoc", "byoc-1"][..],
        ] {
            let error = parse_byoc_access(extra).unwrap_err();
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "{extra:?}"
            );
        }
        let error = parse_byoc_access(&[
            "--byoc",
            "byoc-1",
            "--mode",
            "window",
            "--start",
            "2026-11-10",
            "--duration",
            "60",
        ])
        .unwrap_err();
        assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
    }

    #[test]
    fn org_preview_update_requires_an_explicit_enabled_value() {
        for (value, expected) in [("true", true), ("false", false)] {
            let CloudCommands::Org {
                command:
                    OrgCommands::Preview {
                        command:
                            PreviewCommands::Update {
                                preview_id,
                                enabled,
                            },
                    },
            } = parse_cloud_command(&[
                "clickhousectl",
                "cloud",
                "org",
                "preview",
                "update",
                "--preview-id",
                "preview-1",
                "--enabled",
                value,
            ])
            else {
                panic!("expected preview update");
            };
            assert_eq!(preview_id, "preview-1");
            assert_eq!(enabled, expected);
        }
        for extra in [
            &["--preview-id", "preview-1"][..],
            &["--preview-id", "preview-1", "--enabled"][..],
        ] {
            let error = Cli::try_parse_from(
                ["clickhousectl", "cloud", "org", "preview", "update"]
                    .into_iter()
                    .chain(extra.iter().copied()),
            )
            .err()
            .expect("--enabled needs a value");
            assert!(
                matches!(
                    error.kind(),
                    clap::error::ErrorKind::MissingRequiredArgument
                        | clap::error::ErrorKind::InvalidValue
                ),
                "{extra:?}: {error}"
            );
        }
    }

    #[test]
    fn parses_member_notification_settings_list_filters_and_defaults() {
        let CloudCommands::Member {
            command:
                MemberCommands::NotificationSettings {
                    command: NotificationSettingsCommands::List { member, page },
                },
        } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "member",
            "notification-settings",
            "list",
            "--email",
            "dev@example.com",
        ])
        else {
            panic!("expected notification-settings list");
        };
        assert_eq!(member.email.as_deref(), Some("dev@example.com"));
        assert_eq!(page, NotificationSettingsListArgs::default());

        let CloudCommands::Member {
            command:
                MemberCommands::NotificationSettings {
                    command: NotificationSettingsCommands::List { member, page },
                },
        } = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "member",
            "notification-settings",
            "list",
            "--user-id",
            "user-1",
            "--limit",
            "250",
            "--cursor",
            "-opaque +/=&?",
            "--type",
            "service_backup_failed",
            "--resource-id",
            "service-1",
            "--resource-type",
            "service",
        ])
        else {
            panic!("expected notification-settings list");
        };
        assert_eq!(member.user_id.as_deref(), Some("user-1"));
        assert_eq!(
            page,
            NotificationSettingsListArgs {
                limit: Some(250),
                cursor: Some("-opaque +/=&?".into()),
                notification_type: Some("service_backup_failed".into()),
                resource_id: Some("service-1".into()),
                resource_type: Some("service".into()),
            }
        );
    }

    fn parse_notification_settings_update(
        extra: &[&str],
    ) -> Result<NotificationSettingsUpdateArgs, clap::Error> {
        let cli = Cli::try_parse_from(
            [
                "clickhousectl",
                "cloud",
                "member",
                "notification-settings",
                "update",
                "--user-id",
                "user-1",
            ]
            .into_iter()
            .chain(extra.iter().copied()),
        )?;
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud command");
        };
        let CloudCommands::Member {
            command:
                MemberCommands::NotificationSettings {
                    command: NotificationSettingsCommands::Update { changes, .. },
                },
        } = cloud.command
        else {
            panic!("expected notification-settings update");
        };
        Ok(changes)
    }

    #[test]
    fn member_notification_settings_update_takes_one_rule_from_repeatable_flags() {
        assert_eq!(
            parse_notification_settings_update(&[
                "--effect",
                "disabled",
                "--notification",
                "service_backup_failed",
                "--notification",
                "billing.credit_low",
                "--resource",
                "service-1",
                "--resource",
                "org-1",
                "--channel",
                "ui",
                "--channel",
                "email",
            ])
            .unwrap(),
            NotificationSettingsUpdateArgs {
                effect: Some(NotificationSettingEffect::Disabled),
                notifications: vec!["service_backup_failed".into(), "billing.credit_low".into()],
                resources: vec!["service-1".into(), "org-1".into()],
                channels: vec![NotificationChannel::Ui, NotificationChannel::Email],
                file: None,
            }
        );
        assert_eq!(
            parse_notification_settings_update(&[
                "--effect",
                "inherit",
                "--notification",
                "a",
                "--resource",
                "r"
            ])
            .unwrap()
            .channels,
            []
        );
    }

    #[test]
    fn member_notification_settings_update_rule_flags_and_file_are_exclusive() {
        use clap::error::ErrorKind;
        for (extra, kind) in [
            (
                &["--effect", "enabled"][..],
                ErrorKind::MissingRequiredArgument,
            ),
            (
                &["--effect", "enabled", "--notification", "a"][..],
                ErrorKind::MissingRequiredArgument,
            ),
            (
                &["--effect", "enabled", "--resource", "r"][..],
                ErrorKind::MissingRequiredArgument,
            ),
            (
                &["--notification", "a", "--resource", "r"][..],
                ErrorKind::MissingRequiredArgument,
            ),
            (
                &["--file", "body.json", "--effect", "enabled"][..],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["--file", "body.json", "--notification", "a"][..],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["--file", "body.json", "--resource", "r"][..],
                ErrorKind::ArgumentConflict,
            ),
            (
                &["--file", "body.json", "--channel", "ui"][..],
                ErrorKind::ArgumentConflict,
            ),
        ] {
            let error = parse_notification_settings_update(extra).unwrap_err();
            assert_eq!(error.kind(), kind, "{extra:?}: {error}");
        }
    }

    #[test]
    fn org_observability_usage_is_a_read_and_checks_calendar_dates() {
        let cli = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "org",
            "observability-usage",
            "--from-date",
            "2026-11-01",
            "--to-date",
            "2026-11-30",
        ])
        .unwrap();
        let Commands::Cloud(command) = cli.command else {
            panic!("expected cloud command");
        };
        assert!(!command.command.is_write_command());
        let CloudCommands::Org {
            command: OrgCommands::ObservabilityUsage { from_date, to_date },
        } = command.command
        else {
            panic!("expected org observability-usage");
        };
        assert_eq!(from_date, "2026-11-01");
        assert_eq!(to_date, "2026-11-30");

        for bad in [
            ["--from-date", "2026-02-30", "--to-date", "2026-03-01"],
            ["--from-date", "2026-11-01", "--to-date", "not-a-date"],
        ] {
            assert!(
                Cli::try_parse_from([
                    "clickhousectl",
                    "cloud",
                    "org",
                    "observability-usage",
                    bad[0],
                    bad[1],
                    bad[2],
                    bad[3],
                ])
                .is_err()
            );
        }
    }

    #[test]
    fn named_org_resources_require_one_id_or_name_flag() {
        use clap::error::ErrorKind;
        let cases: &[(&[&str], &str, &[&str])] = &[
            (&["org", "role", "get"], "--role", &[]),
            (
                &["org", "role", "update"],
                "--role",
                &["--file", "role.json"],
            ),
            (&["org", "role", "delete"], "--role", &[]),
            (&["org", "byoc", "get"], "--byoc", &[]),
            (&["org", "byoc", "progress"], "--byoc", &[]),
            (&["org", "byoc", "private-endpoint-config"], "--byoc", &[]),
            (&["org", "byoc", "tags"], "--byoc", &[]),
            (
                &["org", "byoc", "update"],
                "--byoc",
                &["--new-name", "renamed"],
            ),
            (&["org", "byoc", "delete"], "--byoc", &[]),
            (&["org", "byoc", "enrollment-token"], "--byoc", &[]),
            (&["org", "byoc", "access", "get"], "--byoc", &[]),
            (
                &["org", "byoc", "access", "update"],
                "--byoc",
                &["--mode", "never"],
            ),
            (&["org", "warehouse", "get"], "--warehouse", &[]),
            (
                &["org", "warehouse", "update"],
                "--warehouse",
                &["--new-name", "renamed"],
            ),
        ];
        for (prefix, flag, suffix) in cases {
            let parse = |selector: &[&str]| {
                Cli::try_parse_from(
                    ["chctl", "cloud"]
                        .into_iter()
                        .chain(prefix.iter().copied())
                        .chain(selector.iter().copied())
                        .chain(suffix.iter().copied()),
                )
            };
            for value in ["00000000-0000-4000-8000-000000000001", "Exact Name"] {
                assert!(parse(&[flag, value]).is_ok(), "{prefix:?} {value}");
            }
            assert_eq!(
                parse(&[]).err().unwrap().kind(),
                ErrorKind::MissingRequiredArgument,
                "{prefix:?}"
            );
        }
    }

    #[test]
    fn member_and_invitation_selectors_take_exactly_one_of_id_or_email() {
        use clap::error::ErrorKind;
        let cases: &[(&[&str], &str, &[&str])] = &[
            (&["member", "get"], "--user-id", &[]),
            (&["member", "update"], "--user-id", &[]),
            (&["member", "remove"], "--user-id", &[]),
            (
                &["member", "notification-settings", "list"],
                "--user-id",
                &[],
            ),
            (
                &["member", "notification-settings", "update"],
                "--user-id",
                &["--file", "-"],
            ),
            (&["invitation", "get"], "--invitation-id", &[]),
            (&["invitation", "delete"], "--invitation-id", &[]),
        ];
        for (prefix, id_flag, suffix) in cases {
            let parse = |selector: &[&str]| {
                Cli::try_parse_from(
                    ["chctl", "cloud"]
                        .into_iter()
                        .chain(prefix.iter().copied())
                        .chain(selector.iter().copied())
                        .chain(suffix.iter().copied()),
                )
            };
            assert!(parse(&[id_flag, "opaque-id"]).is_ok(), "{prefix:?}");
            assert!(
                parse(&["--email", "Person@example.com"]).is_ok(),
                "{prefix:?}"
            );
            assert_eq!(
                parse(&[]).err().unwrap().kind(),
                ErrorKind::MissingRequiredArgument,
                "{prefix:?}"
            );
            assert_eq!(
                parse(&[id_flag, "opaque-id", "--email", "Person@example.com"])
                    .err()
                    .unwrap()
                    .kind(),
                ErrorKind::ArgumentConflict,
                "{prefix:?}"
            );
        }
    }

    #[test]
    fn org_warehouse_commands_parse_classify_as_reads_and_reject_empty_selector() {
        let list = parse_cloud_command(&["clickhousectl", "cloud", "org", "warehouse", "list"]);
        assert!(!list.is_write_command());
        assert!(!list.is_api_key_only());
        assert!(matches!(
            list,
            CloudCommands::Org {
                command: OrgCommands::Warehouse {
                    command: WarehouseCommands::List
                }
            }
        ));

        let get = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "warehouse",
            "get",
            "--warehouse",
            "analytics-wh",
            "--org",
            "org-1",
        ]);
        assert!(!get.is_write_command());
        assert!(!get.is_api_key_only());
        let CloudCommands::Org {
            command:
                OrgCommands::Warehouse {
                    command: WarehouseCommands::Get { target },
                },
        } = get
        else {
            panic!("expected org warehouse get");
        };
        assert_eq!(target.warehouse, "analytics-wh");

        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "org",
            "warehouse",
            "get",
            "--warehouse",
            "",
        ])
        .err()
        .expect("empty --warehouse must fail");
        assert!(matches!(
            error.kind(),
            clap::error::ErrorKind::InvalidValue | clap::error::ErrorKind::ValueValidation
        ));
    }

    #[test]
    fn org_warehouse_update_is_a_write_and_requires_a_non_empty_new_name() {
        let update = parse_cloud_command(&[
            "clickhousectl",
            "cloud",
            "org",
            "warehouse",
            "update",
            "--warehouse",
            "analytics-wh",
            "--new-name",
            "Analytics Warehouse",
        ]);
        assert!(update.is_write_command());
        assert!(!update.is_api_key_only());
        let CloudCommands::Org {
            command:
                OrgCommands::Warehouse {
                    command: WarehouseCommands::Update { target, new_name },
                },
        } = update
        else {
            panic!("expected org warehouse update");
        };
        assert_eq!(target.warehouse, "analytics-wh");
        assert_eq!(new_name, "Analytics Warehouse");

        let parse = |extra: &[&str]| {
            Cli::try_parse_from(
                [
                    "clickhousectl",
                    "cloud",
                    "org",
                    "warehouse",
                    "update",
                    "--warehouse",
                    "analytics-wh",
                ]
                .into_iter()
                .chain(extra.iter().copied()),
            )
            .err()
            .expect("update without a usable --new-name must fail")
            .kind()
        };
        assert_eq!(parse(&[]), clap::error::ErrorKind::MissingRequiredArgument);
        assert!(matches!(
            parse(&["--new-name", ""]),
            clap::error::ErrorKind::InvalidValue | clap::error::ErrorKind::ValueValidation
        ));
    }
}
