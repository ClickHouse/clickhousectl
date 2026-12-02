use super::permissions::{Conditional, Declaration as Permission};
use clickhouse_cloud_api::meta::operations as op;

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("clickstack source list", &[&op::CLICK_STACK_LIST_SOURCES]),
    Permission::api("clickstack source get", &[&op::CLICK_STACK_GET_SOURCE])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_SOURCES])]),
    Permission::api(
        "clickstack source create",
        &[&op::CLICK_STACK_CREATE_SOURCE],
    ),
    Permission::api(
        "clickstack source update",
        &[&op::CLICK_STACK_UPDATE_SOURCE],
    )
    .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_SOURCES])]),
    Permission::api(
        "clickstack source delete",
        &[&op::CLICK_STACK_DELETE_SOURCE],
    )
    .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_SOURCES])]),
    Permission::api("clickstack role list", &[&op::CLICK_STACK_LIST_ROLES]),
    Permission::api("clickstack role get", &[&op::CLICK_STACK_GET_ROLE])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_ROLES])]),
    Permission::api("clickstack role create", &[&op::CLICK_STACK_CREATE_ROLE]),
    Permission::api("clickstack role update", &[&op::CLICK_STACK_UPDATE_ROLE])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_ROLES])]),
    Permission::api("clickstack role delete", &[&op::CLICK_STACK_DELETE_ROLE])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_ROLES])]),
    Permission::api(
        "clickstack dashboard list",
        &[&op::CLICK_STACK_LIST_DASHBOARDS],
    ),
    Permission::api(
        "clickstack dashboard get",
        &[&op::CLICK_STACK_GET_DASHBOARD],
    )
    .when(&[Conditional::flag(
        "name",
        &[&op::CLICK_STACK_LIST_DASHBOARDS],
    )]),
    Permission::api(
        "clickstack dashboard create",
        &[&op::CLICK_STACK_CREATE_DASHBOARD],
    ),
    Permission::api(
        "clickstack dashboard update",
        &[&op::CLICK_STACK_UPDATE_DASHBOARD],
    )
    .when(&[Conditional::flag(
        "name",
        &[&op::CLICK_STACK_LIST_DASHBOARDS],
    )]),
    Permission::api(
        "clickstack dashboard delete",
        &[&op::CLICK_STACK_DELETE_DASHBOARD],
    )
    .when(&[Conditional::flag(
        "name",
        &[&op::CLICK_STACK_LIST_DASHBOARDS],
    )]),
    Permission::api("clickstack alert list", &[&op::CLICK_STACK_LIST_ALERTS]),
    Permission::api("clickstack alert get", &[&op::CLICK_STACK_GET_ALERT])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_ALERTS])]),
    Permission::api("clickstack alert create", &[&op::CLICK_STACK_CREATE_ALERT]),
    Permission::api("clickstack alert update", &[&op::CLICK_STACK_UPDATE_ALERT])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_ALERTS])]),
    Permission::api("clickstack alert delete", &[&op::CLICK_STACK_DELETE_ALERT])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_ALERTS])]),
    Permission::api(
        "clickstack alert silence",
        &[&op::CLICK_STACK_SILENCE_ALERT],
    )
    .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_ALERTS])]),
    Permission::api(
        "clickstack alert unsilence",
        &[&op::CLICK_STACK_UNSILENCE_ALERT],
    )
    .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_ALERTS])]),
    Permission::api("clickstack webhook list", &[&op::CLICK_STACK_LIST_WEBHOOKS]),
    Permission::api(
        "clickstack webhook create",
        &[&op::CLICK_STACK_CREATE_WEBHOOK],
    ),
    Permission::api(
        "clickstack webhook update",
        &[&op::CLICK_STACK_UPDATE_WEBHOOK],
    )
    .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_WEBHOOKS])]),
    Permission::api(
        "clickstack webhook delete",
        &[&op::CLICK_STACK_DELETE_WEBHOOK],
    )
    .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_WEBHOOKS])]),
    Permission::api(
        "clickstack webhook validate",
        &[&op::CLICK_STACK_VALIDATE_WEBHOOK],
    ),
    Permission::api(
        "clickstack saved-search list",
        &[&op::CLICK_STACK_LIST_SAVED_SEARCHES],
    ),
    Permission::api(
        "clickstack saved-search get",
        &[&op::CLICK_STACK_GET_SAVED_SEARCH],
    )
    .when(&[Conditional::flag(
        "name",
        &[&op::CLICK_STACK_LIST_SAVED_SEARCHES],
    )]),
    Permission::api(
        "clickstack saved-search create",
        &[&op::CLICK_STACK_CREATE_SAVED_SEARCH],
    ),
    Permission::api(
        "clickstack saved-search update",
        &[&op::CLICK_STACK_UPDATE_SAVED_SEARCH],
    )
    .when(&[Conditional::flag(
        "name",
        &[&op::CLICK_STACK_LIST_SAVED_SEARCHES],
    )]),
    Permission::api(
        "clickstack saved-search delete",
        &[&op::CLICK_STACK_DELETE_SAVED_SEARCH],
    )
    .when(&[Conditional::flag(
        "name",
        &[&op::CLICK_STACK_LIST_SAVED_SEARCHES],
    )]),
    Permission::api(
        "clickstack dashboard validate",
        &[&op::CLICK_STACK_VALIDATE_DASHBOARD],
    ),
    Permission::api("clickstack app list", &[&op::CLICK_STACK_LIST_APPS]),
    Permission::api("clickstack app get", &[&op::CLICK_STACK_GET_APP])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_APPS])]),
    Permission::api("clickstack app create", &[&op::CLICK_STACK_CREATE_APP]),
    Permission::api("clickstack app update", &[&op::CLICK_STACK_UPDATE_APP])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_APPS])]),
    Permission::api("clickstack app delete", &[&op::CLICK_STACK_DELETE_APP])
        .when(&[Conditional::flag("name", &[&op::CLICK_STACK_LIST_APPS])]),
    Permission::api("clickstack app validate", &[&op::CLICK_STACK_VALIDATE_APP]),
];

use crate::cloud::client::{CloudClient, CloudError, ResourceKind, Result as CloudResult, Scope};
use crate::cloud::config::read_lossless_config;
use crate::cloud::output::{or_absent, print_human};
use crate::cloud::shared::{NameSelector, parse_rfc3339, resolve_org_id, select_named_id};
use clap::Subcommand;
use clap::builder::{NonEmptyStringValueParser, PossibleValuesParser, TypedValueParser};
use clickhouse_cloud_api::models::{
    ClickStackAlertResponse, ClickStackApp, ClickStackAppInput, ClickStackAppListItem,
    ClickStackAppUpdateInput, ClickStackAppValidateResponse, ClickStackCreateAlertRequest,
    ClickStackCreateDashboardRequest, ClickStackCreateRoleRequest, ClickStackDashboardResponse,
    ClickStackListAlertsSource, ClickStackListAlertsState, ClickStackRole, ClickStackSavedSearch,
    ClickStackSavedSearchInput, ClickStackSilenceAlertRequest, ClickStackSource,
    ClickStackSourceResponse, ClickStackUpdateAlertRequest, ClickStackUpdateDashboardRequest,
    ClickStackUpdateRoleRequest, ClickStackValidateDashboardResponse,
    ClickStackValidateWebhookResponse, ClickStackWebhook, ClickStackWebhookInput,
};
use serde_json::Value;
use std::collections::HashSet;
use std::future::Future;
use tabled::{Table, Tabled, settings::Style};

const SOURCE_BODY_CONTEXT: &str = "\
CONTEXT FOR AGENTS:
  `kind` (log, trace, metric, session or promql) selects the body; all need name, connection
  and from {databaseName, tableName}. log and trace also need timestampValueExpression and
  defaultTableSelectExpression; trace adds traceIdExpression, spanIdExpression, parentSpanIdExpression,
  spanNameExpression, spanKindExpression, durationExpression and durationPrecision.
  metric needs timestampValueExpression, resourceAttributesExpression and metricTables;
  session needs traceSourceId; promql needs timestampValueExpression.";

const SAVED_SEARCH_BODY_CONTEXT: &str = "\
CONTEXT FOR AGENTS:
  Requires name and sourceId (from `clickstack source list`); select, where, whereLanguage,
  orderBy, tags and filters are optional.";

const WEBHOOK_BODY_CONTEXT: &str = "\
CONTEXT FOR AGENTS:
  Requires name, service (slack, incidentio or generic) and url; slack webhooks reject the `body` field.";

#[derive(Subcommand)]
pub enum ClickStackCommands {
    /// Manage ClickStack data sources
    Source {
        #[command(subcommand)]
        command: SourceCommands,
    },

    /// Manage ClickStack roles
    Role {
        #[command(subcommand)]
        command: RoleCommands,
    },

    /// Manage ClickStack dashboards
    Dashboard {
        #[command(subcommand)]
        command: DashboardCommands,
    },
    /// Manage ClickStack alerts
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  `list` shows each alert's displayName; `name` is the notification title template.
  `--name` selects the one alert whose displayName or name template equals the value.")]
    Alert {
        #[command(subcommand)]
        command: AlertCommands,
    },

    /// Manage ClickStack webhooks
    Webhook {
        #[command(subcommand)]
        command: WebhookCommands,
    },
    /// Manage ClickStack saved searches
    SavedSearch {
        #[command(subcommand)]
        command: SavedSearchCommands,
    },
    /// Manage ClickStack apps (Beta)
    App {
        #[command(subcommand)]
        command: AppCommands,
    },
}

impl ClickStackCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::Source { command } => command.is_write(),
            Self::Role { command } => command.is_write(),
            Self::Dashboard { command } => command.is_write(),
            Self::Alert { command } => command.is_write(),
            Self::Webhook { command } => command.is_write(),
            Self::SavedSearch { command } => command.is_write(),
            Self::App { command } => command.is_write(),
        }
    }
}

/// An existing alert is selected by its positional ID or exact name.
#[derive(clap::Args, Debug, Clone)]
#[group(skip)]
pub struct AlertSelector {
    /// Existing alert ID
    #[arg(
        id = "resource_id",
        value_name = "ID",
        required_unless_present = "name",
        conflicts_with = "name",
        value_parser = NonEmptyStringValueParser::new(),
    )]
    pub id: Option<String>,
    /// Exact alert displayName or name template
    #[arg(long)]
    pub name: Option<String>,
}

impl From<AlertSelector> for NameSelector {
    fn from(selector: AlertSelector) -> Self {
        Self {
            id: selector.id,
            name: selector.name,
        }
    }
}

#[derive(Subcommand)]
pub enum AlertCommands {
    /// List ClickStack alerts
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Repeated values of one filter match any of them; different filters must all match.
  --tag and --search match only the tags and displayName stored on the alert, not those
  inherited from its saved search or dashboard.")]
    List {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        filters: AlertListFilters,
    },
    /// Get ClickStack alert details
    Get {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: AlertSelector,
    },
    /// Create a ClickStack alert
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires threshold, interval and thresholdType; channel and channels (1-10 distinct) are optional.
  Source tile needs dashboardId and tileId, saved_search needs savedSearchId, and inline
  needs chartConfig (a line, stacked_bar, stacked_line or number chart).
  displayName defaults to the saved search, tile or chart name; tags to the saved search's
  or dashboard's (inline alerts default to none).
  The 30s interval requires that feature to be enabled for your ClickStack team.")]
    Create {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Replace a ClickStack alert
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires threshold, interval and thresholdType; channel and channels (1-10 distinct) are optional.
  Source tile needs dashboardId and tileId, saved_search needs savedSearchId, and inline
  needs chartConfig (a line, stacked_bar, stacked_line or number chart).
  displayName defaults to the saved search, tile or chart name; tags to the saved search's
  or dashboard's (inline alerts default to none).
  The 30s interval requires that feature to be enabled for your ClickStack team.")]
    Update {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: AlertSelector,
        /// Complete JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Delete a ClickStack alert
    Delete {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: AlertSelector,
    },
    /// Silence a ClickStack alert (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Notifications stop until the end time passes or `clickstack alert unsilence` clears it.")]
    Silence {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: AlertSelector,
        #[command(flatten)]
        end: SilenceEnd,
    },
    /// Unsilence a ClickStack alert (Beta)
    Unsilence {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: AlertSelector,
    },
}

/// When an alert silence ends: a time, or a length of time from now.
#[derive(clap::Args, Debug, Clone)]
#[group(id = "silence_end", required = true, multiple = false)]
pub struct SilenceEnd {
    /// End of the silence, an RFC 3339 timestamp in the future
    #[arg(long, value_name = "TIMESTAMP", value_parser = parse_silence_until)]
    pub until: Option<jiff::Timestamp>,
    /// Length of the silence from now in m, h or d, such as 30m, 2h or 1d
    #[arg(long = "for", value_name = "DURATION", value_parser = parse_silence_duration)]
    pub duration: Option<jiff::SignedDuration>,
}

fn parse_silence_until(value: &str) -> Result<jiff::Timestamp, String> {
    let until =
        parse_rfc3339(value).map_err(|error| format!("invalid timestamp '{value}': {error}"))?;
    if until <= jiff::Timestamp::now() {
        return Err(format!("'{value}' is not in the future"));
    }
    Ok(until)
}

fn parse_silence_duration(value: &str) -> Result<jiff::SignedDuration, String> {
    let invalid = || {
        format!(
            "invalid duration '{value}': expected a whole number of minutes, hours or days, \
             such as 30m, 2h or 1d"
        )
    };
    if !value.is_ascii() || value.len() < 2 {
        return Err(invalid());
    }
    let (count, unit) = value.split_at(value.len() - 1);
    let unit_seconds: i64 = match unit {
        "m" => 60,
        "h" => 60 * 60,
        "d" => 24 * 60 * 60,
        _ => return Err(invalid()),
    };
    if !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid());
    }
    let too_long = || format!("duration '{value}' is too long");
    let count: i64 = count.parse().map_err(|_| too_long())?;
    if count == 0 {
        return Err(format!("duration '{value}' must be longer than zero"));
    }
    let duration = count
        .checked_mul(unit_seconds)
        .map(jiff::SignedDuration::from_secs)
        .ok_or_else(too_long)?;
    jiff::Timestamp::now()
        .checked_add(duration)
        .map_err(|_| too_long())?;
    Ok(duration)
}

fn build_silence_alert_request(
    end: &SilenceEnd,
    now: jiff::Timestamp,
) -> CloudResult<ClickStackSilenceAlertRequest> {
    let muted_until = match (end.until, end.duration) {
        (Some(until), _) => until,
        (None, Some(duration)) => jiff::Timestamp::from_second(now.as_second())
            .and_then(|now| now.checked_add(duration))
            .map_err(|_| CloudError::usage("the --for duration is too long"))?,
        (None, None) => return Err(CloudError::usage("pass --until or --for")),
    };
    Ok(ClickStackSilenceAlertRequest { muted_until })
}

/// API alert-list filter limits, enforced client-side as usage errors before auth.
const ALERT_LIST_MAX_TAGS: usize = 50;
const ALERT_LIST_TAG_MAX_CHARS: usize = 32;
const ALERT_LIST_SEARCH_MAX_CHARS: usize = 512;

/// Server-side filters for `alert list`.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct AlertListFilters {
    /// Only alerts with this tag; repeat to match any of several
    #[arg(long = "tag", value_name = "TAG", value_parser = parse_alert_tag)]
    pub tags: Vec<String>,
    /// Only alerts whose displayName contains this text (case-insensitive)
    #[arg(long, value_name = "TEXT", value_parser = parse_alert_search)]
    pub search: Option<String>,
    /// Only alerts from this source; repeat to match any of several
    #[arg(
        long = "source",
        value_name = "SOURCE",
        value_parser = PossibleValuesParser::new(ClickStackListAlertsSource::VALUES)
            .map(|value| alert_filter_enum::<ClickStackListAlertsSource>(&value)),
    )]
    pub sources: Vec<ClickStackListAlertsSource>,
    /// Only alerts in this state; repeat to match any of several
    #[arg(
        long = "state",
        value_name = "STATE",
        value_parser = PossibleValuesParser::new(ClickStackListAlertsState::VALUES)
            .map(|value| alert_filter_enum::<ClickStackListAlertsState>(&value)),
    )]
    pub states: Vec<ClickStackListAlertsState>,
}

impl AlertListFilters {
    /// The tag-count limit, which clap cannot express for a repeated flag.
    pub(crate) fn validation_error(&self) -> Option<String> {
        let count = self.tags.len();
        (count > ALERT_LIST_MAX_TAGS).then(|| {
            format!("--tag was given {count} times; at most {ALERT_LIST_MAX_TAGS} tags are allowed")
        })
    }
}

/// Convert a clap-validated string into a library filter enum (infallible because enums have an `Unknown` variant).
fn alert_filter_enum<T: serde::de::DeserializeOwned>(value: &str) -> T {
    serde_json::from_value(Value::String(value.to_owned()))
        .expect("library filter enums accept every string")
}

fn parse_alert_tag(value: &str) -> Result<String, String> {
    let length = value.chars().count();
    if length > ALERT_LIST_TAG_MAX_CHARS {
        return Err(format!(
            "tag is {length} characters; the limit is {ALERT_LIST_TAG_MAX_CHARS}"
        ));
    }
    Ok(value.to_owned())
}

fn parse_alert_search(value: &str) -> Result<String, String> {
    let length = value.chars().count();
    if length > ALERT_LIST_SEARCH_MAX_CHARS {
        return Err(format!(
            "search is {length} characters; the limit is {ALERT_LIST_SEARCH_MAX_CHARS}"
        ));
    }
    Ok(value.to_owned())
}

impl ClickStackCommands {
    pub fn validation_error(&self) -> Option<(&'static [&'static str], String)> {
        match self {
            Self::Alert {
                command: AlertCommands::List { filters, .. },
            } => filters
                .validation_error()
                .map(|message| (&["alert", "list"][..], message)),
            _ => None,
        }
    }
}

impl AlertCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
            Self::Create { .. }
            | Self::Update { .. }
            | Self::Delete { .. }
            | Self::Silence { .. }
            | Self::Unsilence { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum WebhookCommands {
    /// List ClickStack webhooks
    List {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
    },
    /// Create a ClickStack webhook
    #[command(after_help = WEBHOOK_BODY_CONTEXT)]
    Create {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Replace a ClickStack webhook
    #[command(after_help = WEBHOOK_BODY_CONTEXT)]
    Update {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
        /// Complete JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Delete a ClickStack webhook
    Delete {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
    /// Validate a webhook body without saving it
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Validation never persists the webhook and does not check name uniqueness.
  Uses API key authentication under the CLI's write-command policy.")]
    Validate {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// Webhook JSON body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
}

impl WebhookCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::List { .. } => false,
            // Validation is side-effect-free, but the Cloud API exposes it as POST;
            // classify it consistently with API-key-only mutation-style endpoints.
            Self::Create { .. }
            | Self::Update { .. }
            | Self::Delete { .. }
            | Self::Validate { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum DashboardCommands {
    /// List ClickStack dashboards
    List {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
    },
    /// Get ClickStack dashboard details
    Get {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
    /// Create a ClickStack dashboard
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires name and tiles; each tile needs name, x, y, w and h, and its config holds the chart.
  Check a body first with `clickstack dashboard validate`.")]
    Create {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Replace a ClickStack dashboard
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires name and tiles, as for `dashboard create`.
  Every existing filter must retain its `id` in the request body.
  Serialize edits to one dashboard; concurrent updates can overwrite each other.")]
    Update {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
        /// Complete update JSON body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Delete a ClickStack dashboard
    Delete {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
    /// Validate a dashboard create body without saving it
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Accepts the create schema only; it does not validate update bodies.
  Validation never persists the dashboard.
  Uses API key authentication under the CLI's write-command policy.")]
    Validate {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// Dashboard create JSON body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
}

impl DashboardCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
            // Validation is side-effect-free, but the Cloud API exposes it as POST;
            // classify it consistently with API-key-only mutation-style endpoints.
            Self::Create { .. }
            | Self::Update { .. }
            | Self::Delete { .. }
            | Self::Validate { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum SavedSearchCommands {
    /// List ClickStack saved searches
    List {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
    },
    /// Get ClickStack saved search details
    Get {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
    /// Create a ClickStack saved search
    #[command(after_help = SAVED_SEARCH_BODY_CONTEXT)]
    Create {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Replace a ClickStack saved search
    #[command(after_help = SAVED_SEARCH_BODY_CONTEXT)]
    Update {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
        /// Complete JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Delete a ClickStack saved search
    Delete {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
}

impl SavedSearchCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
            Self::Create { .. } | Self::Update { .. } | Self::Delete { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum SourceCommands {
    /// List ClickStack sources
    List {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
    },
    /// Get ClickStack source details
    Get {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
    /// Create a ClickStack source
    #[command(after_help = SOURCE_BODY_CONTEXT)]
    Create {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Replace a ClickStack source
    #[command(after_help = SOURCE_BODY_CONTEXT)]
    Update {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
        /// Complete JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Delete a ClickStack source
    Delete {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
}

impl SourceCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
            Self::Create { .. } | Self::Update { .. } | Self::Delete { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum RoleCommands {
    /// List ClickStack roles
    List {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
    },
    /// Get ClickStack role details
    Get {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
    /// Create a ClickStack role
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires name and permissions (description optional). Each permission needs action, subject
  and integration (clickhouse or mongodb); conditions, fields and inverted are optional.")]
    Create {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Replace a ClickStack role
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires permissions, shaped as for `role create`; name and description are optional.
  `permissions` is the complete role permission set.")]
    Update {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
        /// Complete JSON request body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Delete a ClickStack role
    Delete {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
}

impl RoleCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
            Self::Create { .. } | Self::Update { .. } | Self::Delete { .. } => true,
        }
    }
}

fn field<'a>(value: &'a Value, name: &str) -> Option<&'a Value> {
    value.as_object()?.get(name)
}

#[derive(Subcommand)]
pub enum AppCommands {
    /// List ClickStack apps (Beta)
    List {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
    },
    /// Get ClickStack app details (Beta)
    Get {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
    /// Create a ClickStack app (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires name and code (TSX source); optional isShared (default true) and purpose.
  Check a body first with `clickstack app validate`.")]
    Create {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// App JSON body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Replace a ClickStack app (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Requires name, isShared, and code (TSX source); omitting purpose resets it to empty.
  Only the creator can change isShared; concurrent app-builder builds can overwrite.")]
    Update {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
        /// Complete app update JSON body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
    /// Delete a ClickStack app (Beta)
    Delete {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        #[command(flatten)]
        target: NameSelector,
    },
    /// Validate an app create body without saving it (Beta)
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Accepts the create schema only; validates fields and compiles TSX code without saving.
  Uses API key authentication under the CLI's write-command policy.")]
    Validate {
        /// Service ID (from `cloud clickhouse list`)
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        service_id: String,
        /// App create JSON body path, or `-` for stdin
        #[arg(
            long = "file",
            alias = "config-file",
            value_name = "PATH",
            required = true
        )]
        config_file: String,
    },
}

impl AppCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
            Self::Create { .. }
            | Self::Update { .. }
            | Self::Delete { .. }
            | Self::Validate { .. } => true,
        }
    }
}

#[derive(Clone, Copy)]
enum ClickStackResource {
    Source,
    Role,
    Dashboard,
    Alert,
    Webhook,
    SavedSearch,
    App,
}

impl ClickStackResource {
    fn resource_kind(self) -> ResourceKind {
        match self {
            Self::Source => ResourceKind::ClickStackSource,
            Self::Role => ResourceKind::ClickStackRole,
            Self::Dashboard => ResourceKind::ClickStackDashboard,
            Self::Alert => ResourceKind::ClickStackAlert,
            Self::Webhook => ResourceKind::ClickStackWebhook,
            Self::SavedSearch => ResourceKind::ClickStackSavedSearch,
            Self::App => ResourceKind::ClickStackApp,
        }
    }

    fn kind(self) -> &'static str {
        self.resource_kind().noun()
    }
}

type NamedRecord = (Option<String>, Option<String>);
const NAME_LOOKUP_PAGE_SIZE: i64 = 1_000;

fn source_name_record(source: ClickStackSourceResponse) -> CloudResult<NamedRecord> {
    Ok(match source {
        ClickStackSourceResponse::ClickStackLogSource(source) => (source.name, source.id),
        ClickStackSourceResponse::ClickStackTraceSource(source) => (source.name, source.id),
        ClickStackSourceResponse::ClickStackMetricSource(source) => (source.name, source.id),
        ClickStackSourceResponse::ClickStackSessionSource(source) => (source.name, source.id),
        ClickStackSourceResponse::ClickStackPromqlSource(source) => (source.name, source.id),
        ClickStackSourceResponse::Unknown(_) => {
            return Err(CloudError::new(
                "Cannot resolve a ClickStack source name from an unknown source variant; use its positional ID",
            ));
        }
    })
}

/// Match an alert by `displayName` or `name` template; normalize a match to `wanted`
/// so matching both fields counts once, while preserving nameless alerts to fail uniqueness checks.
fn alert_name_record(alert: ClickStackAlertResponse, wanted: &str) -> NamedRecord {
    let matched = [alert.display_name.as_deref(), alert.name.as_deref()].contains(&Some(wanted));
    let candidate = if matched {
        Some(wanted.to_owned())
    } else {
        alert.display_name.or(alert.name)
    };
    (candidate, alert.id)
}

fn webhook_name_record(webhook: ClickStackWebhook) -> CloudResult<NamedRecord> {
    Ok(match webhook {
        ClickStackWebhook::ClickStackSlackWebhook(webhook) => (webhook.name, webhook.id),
        ClickStackWebhook::ClickStackIncidentIOWebhook(webhook) => (webhook.name, webhook.id),
        ClickStackWebhook::ClickStackGenericWebhook(webhook) => (webhook.name, webhook.id),
        ClickStackWebhook::ClickStackSlackAPIWebhook(webhook) => (webhook.name, webhook.id),
        ClickStackWebhook::ClickStackPagerDutyAPIWebhook(webhook) => (webhook.name, webhook.id),
        ClickStackWebhook::Unknown(_) => {
            return Err(CloudError::new(
                "Cannot resolve a ClickStack webhook name from an unknown webhook variant; use its positional ID",
            ));
        }
    })
}

async fn collect_name_pages<F, Fut>(
    kind: &'static str,
    mut fetch_page: F,
) -> CloudResult<Vec<NamedRecord>>
where
    F: FnMut(i64) -> Fut,
    Fut: Future<Output = CloudResult<Vec<NamedRecord>>>,
{
    let mut records = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut offset = 0_i64;
    loop {
        let page = fetch_page(offset).await?;
        if page.len() > NAME_LOOKUP_PAGE_SIZE as usize {
            return Err(CloudError::new(format!(
                "Cannot resolve a {kind} name: the list exceeded its requested page size; use its positional ID"
            )));
        }
        // Repeated IDs can signal an ignored offset or a changing list. Neither
        // permits a reliable uniqueness claim, even when the final page is short.
        for (_, id) in &page {
            let id = id.as_deref().filter(|id| !id.trim().is_empty()).ok_or_else(|| {
                CloudError::new(format!(
                    "Cannot resolve a {kind} name: the paginated list contains a missing ID; use its positional ID"
                ))
            })?;
            if !seen_ids.insert(id.to_owned()) {
                return Err(CloudError::new(format!(
                    "Cannot resolve a {kind} name: pagination repeated a resource ID; use its positional ID"
                )));
            }
        }
        let complete = page.len() < NAME_LOOKUP_PAGE_SIZE as usize;
        records.extend(page);
        if complete {
            return Ok(records);
        }
        offset = offset.checked_add(NAME_LOOKUP_PAGE_SIZE).ok_or_else(|| {
            CloudError::new(format!(
                "Cannot resolve a {kind} name: pagination offset overflow; use its positional ID"
            ))
        })?;
    }
}

async fn resolve_clickstack_target(
    client: &CloudClient,
    org_id: &str,
    service_id: &str,
    target: NameSelector,
    resource: ClickStackResource,
) -> CloudResult<String> {
    let name = match (target.id, target.name) {
        (Some(id), None) => return Ok(id),
        (None, Some(name)) => name,
        _ => {
            return Err(CloudError::usage(
                "Specify exactly one positional ID or --name",
            ));
        }
    };
    let kind = resource.kind();
    let wanted = name.as_str();
    let records = match resource {
        ClickStackResource::Source => client
            .click_stack_list_sources(org_id, service_id)
            .await?
            .into_iter()
            .map(source_name_record)
            .collect::<CloudResult<Vec<_>>>()?,
        ClickStackResource::Role => client
            .click_stack_list_roles(org_id, service_id)
            .await?
            .into_iter()
            .map(|role| (role.name, role.id))
            .collect(),
        ClickStackResource::Dashboard => client
            .click_stack_list_dashboards(org_id, service_id)
            .await?
            .into_iter()
            .map(|dashboard| (dashboard.name, dashboard.id))
            .collect(),
        ClickStackResource::Alert => {
            collect_name_pages(kind, |offset| async move {
                Ok(client
                    .click_stack_list_alerts_page(
                        org_id,
                        service_id,
                        Some(NAME_LOOKUP_PAGE_SIZE),
                        Some(offset),
                        &AlertListFilters::default(),
                    )
                    .await?
                    .into_iter()
                    .map(|alert| alert_name_record(alert, wanted))
                    .collect())
            })
            .await?
        }
        ClickStackResource::Webhook => {
            collect_name_pages(kind, |offset| async move {
                client
                    .click_stack_list_webhooks_page(
                        org_id,
                        service_id,
                        Some(NAME_LOOKUP_PAGE_SIZE),
                        Some(offset),
                    )
                    .await?
                    .into_iter()
                    .map(webhook_name_record)
                    .collect()
            })
            .await?
        }
        ClickStackResource::SavedSearch => {
            collect_name_pages(kind, |offset| async move {
                Ok(client
                    .click_stack_list_saved_searches_page(
                        org_id,
                        service_id,
                        Some(NAME_LOOKUP_PAGE_SIZE),
                        Some(offset),
                    )
                    .await?
                    .into_iter()
                    .map(|search| (search.name, search.id))
                    .collect())
            })
            .await?
        }
        ClickStackResource::App => {
            collect_name_pages(kind, |offset| async move {
                Ok(client
                    .click_stack_list_apps_page(
                        org_id,
                        service_id,
                        Some(NAME_LOOKUP_PAGE_SIZE),
                        Some(offset),
                    )
                    .await?
                    .into_iter()
                    .map(|app| (app.name, app.id))
                    .collect())
            })
            .await?
        }
    };
    select_named_id(
        resource.resource_kind(),
        Scope::Service { org_id, service_id },
        &name,
        records
            .iter()
            .map(|(name, id)| (name.as_deref(), id.as_deref())),
    )
}

pub async fn run(client: &CloudClient, command: ClickStackCommands, json: bool) -> CloudResult<()> {
    match command {
        ClickStackCommands::Source { command } => run_source(client, command, json).await,
        ClickStackCommands::Role { command } => run_role(client, command, json).await,
        ClickStackCommands::Dashboard { command } => run_dashboard(client, command, json).await,
        ClickStackCommands::Alert { command } => run_alert(client, command, json).await,
        ClickStackCommands::Webhook { command } => run_webhook(client, command, json).await,
        ClickStackCommands::SavedSearch { command } => {
            run_saved_search(client, command, json).await
        }
        ClickStackCommands::App { command } => run_app(client, command, json).await,
    }
}

async fn run_app(client: &CloudClient, command: AppCommands, json: bool) -> CloudResult<()> {
    match command {
        AppCommands::List { service_id } => {
            let org_id = resolve_org_id(client).await?;
            let apps = client.click_stack_list_apps(&org_id, &service_id).await?;
            print_app_list(&apps, json)
        }
        AppCommands::Get { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let app_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::App,
            )
            .await?;
            let app = client
                .click_stack_get_app(&org_id, &service_id, &app_id)
                .await?;
            print_detail(&app, json)
        }
        AppCommands::Create {
            service_id,
            config_file,
        } => {
            let request: ClickStackAppInput = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let app = client
                .click_stack_create_app(&org_id, &service_id, &request)
                .await?;
            print_detail(&app, json)
        }
        AppCommands::Update {
            service_id,
            target,
            config_file,
        } => {
            let request: ClickStackAppUpdateInput = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let app_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::App,
            )
            .await?;
            let app = client
                .click_stack_update_app(&org_id, &service_id, &app_id, &request)
                .await?;
            print_detail(&app, json)
        }
        AppCommands::Delete { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let app_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::App,
            )
            .await?;
            client
                .click_stack_delete_app(&org_id, &service_id, &app_id)
                .await?;
            print_deleted("ClickStack app", &app_id, json);
            Ok(())
        }
        AppCommands::Validate {
            service_id,
            config_file,
        } => {
            let request: ClickStackAppInput = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let validation = client
                .click_stack_validate_app(&org_id, &service_id, &request)
                .await?;
            print_detail(&validation, json)
        }
    }
}

async fn run_alert(client: &CloudClient, command: AlertCommands, json: bool) -> CloudResult<()> {
    match command {
        AlertCommands::List {
            service_id,
            filters,
        } => {
            let org_id = resolve_org_id(client).await?;
            let alerts = client
                .click_stack_list_alerts(&org_id, &service_id, &filters)
                .await?;
            print_alert_list(&alerts, json)
        }
        AlertCommands::Get { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let alert_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target.into(),
                ClickStackResource::Alert,
            )
            .await?;
            let alert = client
                .click_stack_get_alert(&org_id, &service_id, &alert_id)
                .await?;
            print_detail(&alert, json)
        }
        AlertCommands::Create {
            service_id,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let alert = client
                .click_stack_create_alert(&org_id, &service_id, &request)
                .await?;
            print_detail(&alert, json)
        }
        AlertCommands::Update {
            service_id,
            target,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let alert_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target.into(),
                ClickStackResource::Alert,
            )
            .await?;
            let alert = client
                .click_stack_update_alert(&org_id, &service_id, &alert_id, &request)
                .await?;
            print_detail(&alert, json)
        }
        AlertCommands::Delete { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let alert_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target.into(),
                ClickStackResource::Alert,
            )
            .await?;
            client
                .click_stack_delete_alert(&org_id, &service_id, &alert_id)
                .await?;
            print_deleted("ClickStack alert", &alert_id, json);
            Ok(())
        }
        AlertCommands::Silence {
            service_id,
            target,
            end,
        } => {
            let request = build_silence_alert_request(&end, jiff::Timestamp::now())?;
            let org_id = resolve_org_id(client).await?;
            let alert_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target.into(),
                ClickStackResource::Alert,
            )
            .await?;
            let alert = client
                .click_stack_silence_alert(&org_id, &service_id, &alert_id, &request)
                .await?;
            print_silenced(&alert_id, &alert, json)
        }
        AlertCommands::Unsilence { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let alert_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target.into(),
                ClickStackResource::Alert,
            )
            .await?;
            client
                .click_stack_unsilence_alert(&org_id, &service_id, &alert_id)
                .await?;
            if json {
                println!("{}", serde_json::json!({ "unsilenced": alert_id }));
            } else {
                println!("ClickStack alert {alert_id} unsilenced");
            }
            Ok(())
        }
    }
}

fn print_silenced(alert_id: &str, alert: &ClickStackAlertResponse, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(alert)?);
        return Ok(());
    }
    match alert_display_name(alert) {
        Some(name) => println!("ClickStack alert {alert_id} ({name}) silenced"),
        None => println!("ClickStack alert {alert_id} silenced"),
    }
    let silenced = alert.silenced.as_ref();
    println!("  Until: {}", or_absent(silenced.and_then(|s| s.until)));
    println!(
        "  By:    {}",
        or_absent(silenced.and_then(|s| s.by.as_deref()))
    );
    println!("  At:    {}", or_absent(silenced.and_then(|s| s.at)));
    Ok(())
}

async fn run_webhook(
    client: &CloudClient,
    command: WebhookCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        WebhookCommands::List { service_id } => {
            let org_id = resolve_org_id(client).await?;
            let webhooks = client
                .click_stack_list_webhooks(&org_id, &service_id)
                .await?;
            print_webhook_list(&webhooks, json)
        }
        WebhookCommands::Create {
            service_id,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let webhook = client
                .click_stack_create_webhook(&org_id, &service_id, &request)
                .await?;
            print_detail(&webhook, json)
        }
        WebhookCommands::Update {
            service_id,
            target,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let webhook_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Webhook,
            )
            .await?;
            let webhook = client
                .click_stack_update_webhook(&org_id, &service_id, &webhook_id, &request)
                .await?;
            print_detail(&webhook, json)
        }
        WebhookCommands::Delete { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let webhook_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Webhook,
            )
            .await?;
            client
                .click_stack_delete_webhook(&org_id, &service_id, &webhook_id)
                .await?;
            print_deleted("ClickStack webhook", &webhook_id, json);
            Ok(())
        }
        WebhookCommands::Validate {
            service_id,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let validation = client
                .click_stack_validate_webhook(&org_id, &service_id, &request)
                .await?;
            print_detail(&validation, json)
        }
    }
}

async fn run_dashboard(
    client: &CloudClient,
    command: DashboardCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        DashboardCommands::List { service_id } => {
            let org_id = resolve_org_id(client).await?;
            let dashboards = client
                .click_stack_list_dashboards(&org_id, &service_id)
                .await?;
            print_dashboard_list(&dashboards, json)
        }
        DashboardCommands::Get { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let dashboard_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Dashboard,
            )
            .await?;
            let dashboard = client
                .click_stack_get_dashboard(&org_id, &service_id, &dashboard_id)
                .await?;
            print_detail(&dashboard, json)
        }
        DashboardCommands::Create {
            service_id,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let dashboard = client
                .click_stack_create_dashboard(&org_id, &service_id, &request)
                .await?;
            print_detail(&dashboard, json)
        }
        DashboardCommands::Update {
            service_id,
            target,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let dashboard_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Dashboard,
            )
            .await?;
            let dashboard = client
                .click_stack_update_dashboard(&org_id, &service_id, &dashboard_id, &request)
                .await?;
            print_detail(&dashboard, json)
        }
        DashboardCommands::Delete { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let dashboard_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Dashboard,
            )
            .await?;
            client
                .click_stack_delete_dashboard(&org_id, &service_id, &dashboard_id)
                .await?;
            print_deleted("ClickStack dashboard", &dashboard_id, json);
            Ok(())
        }
        DashboardCommands::Validate {
            service_id,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let validation = client
                .click_stack_validate_dashboard(&org_id, &service_id, &request)
                .await?;
            print_detail(&validation, json)
        }
    }
}

async fn run_saved_search(
    client: &CloudClient,
    command: SavedSearchCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        SavedSearchCommands::List { service_id } => {
            let org_id = resolve_org_id(client).await?;
            let searches = client
                .click_stack_list_saved_searches(&org_id, &service_id)
                .await?;
            print_saved_search_list(&searches, json)
        }
        SavedSearchCommands::Get { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let saved_search_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::SavedSearch,
            )
            .await?;
            let search = client
                .click_stack_get_saved_search(&org_id, &service_id, &saved_search_id)
                .await?;
            print_detail(&search, json)
        }
        SavedSearchCommands::Create {
            service_id,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let search = client
                .click_stack_create_saved_search(&org_id, &service_id, &request)
                .await?;
            print_detail(&search, json)
        }
        SavedSearchCommands::Update {
            service_id,
            target,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let saved_search_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::SavedSearch,
            )
            .await?;
            let search = client
                .click_stack_update_saved_search(&org_id, &service_id, &saved_search_id, &request)
                .await?;
            print_detail(&search, json)
        }
        SavedSearchCommands::Delete { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let saved_search_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::SavedSearch,
            )
            .await?;
            client
                .click_stack_delete_saved_search(&org_id, &service_id, &saved_search_id)
                .await?;
            print_deleted("ClickStack saved search", &saved_search_id, json);
            Ok(())
        }
    }
}

async fn run_source(client: &CloudClient, command: SourceCommands, json: bool) -> CloudResult<()> {
    match command {
        SourceCommands::List { service_id } => {
            let org_id = resolve_org_id(client).await?;
            let sources = client
                .click_stack_list_sources(&org_id, &service_id)
                .await?;
            print_source_list(&sources, json)
        }
        SourceCommands::Get { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let source_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Source,
            )
            .await?;
            let source = client
                .click_stack_get_source(&org_id, &service_id, &source_id)
                .await?;
            print_detail(&source, json)
        }
        SourceCommands::Create {
            service_id,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let source = client
                .click_stack_create_source(&org_id, &service_id, &request)
                .await?;
            print_detail(&source, json)
        }
        SourceCommands::Update {
            service_id,
            target,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let source_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Source,
            )
            .await?;
            let source = client
                .click_stack_update_source(&org_id, &service_id, &source_id, &request)
                .await?;
            print_detail(&source, json)
        }
        SourceCommands::Delete { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let source_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Source,
            )
            .await?;
            client
                .click_stack_delete_source(&org_id, &service_id, &source_id)
                .await?;
            print_deleted("ClickStack source", &source_id, json);
            Ok(())
        }
    }
}

async fn run_role(client: &CloudClient, command: RoleCommands, json: bool) -> CloudResult<()> {
    match command {
        RoleCommands::List { service_id } => {
            let org_id = resolve_org_id(client).await?;
            let roles = client.click_stack_list_roles(&org_id, &service_id).await?;
            print_role_list(&roles, json)
        }
        RoleCommands::Get { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let role_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Role,
            )
            .await?;
            let role = client
                .click_stack_get_role(&org_id, &service_id, &role_id)
                .await?;
            print_detail(&role, json)
        }
        RoleCommands::Create {
            service_id,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let role = client
                .click_stack_create_role(&org_id, &service_id, &request)
                .await?;
            print_detail(&role, json)
        }
        RoleCommands::Update {
            service_id,
            target,
            config_file,
        } => {
            let request = read_lossless_config(&config_file)?;
            let org_id = resolve_org_id(client).await?;
            let role_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Role,
            )
            .await?;
            let role = client
                .click_stack_update_role(&org_id, &service_id, &role_id, &request)
                .await?;
            print_detail(&role, json)
        }
        RoleCommands::Delete { service_id, target } => {
            let org_id = resolve_org_id(client).await?;
            let role_id = resolve_clickstack_target(
                client,
                &org_id,
                &service_id,
                target,
                ClickStackResource::Role,
            )
            .await?;
            client
                .click_stack_delete_role(&org_id, &service_id, &role_id)
                .await?;
            print_deleted("ClickStack role", &role_id, json);
            Ok(())
        }
    }
}

fn print_detail<T: serde::Serialize>(value: &T, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        print_human(value)?;
    }
    Ok(())
}

fn print_deleted(noun: &str, id: &str, json: bool) {
    if json {
        println!("{}", serde_json::json!({ "deleted": id }));
    } else {
        println!("{noun} {id} deleted");
    }
}

fn source_summary(source: &ClickStackSourceResponse) -> (Option<&str>, Option<&str>, String) {
    macro_rules! known {
        ($source:expr) => {{
            (
                $source.id.as_deref(),
                $source.name.as_deref(),
                or_absent($source.kind.as_ref()),
            )
        }};
    }
    match source {
        ClickStackSourceResponse::ClickStackLogSource(source) => known!(source),
        ClickStackSourceResponse::ClickStackTraceSource(source) => known!(source),
        ClickStackSourceResponse::ClickStackMetricSource(source) => known!(source),
        ClickStackSourceResponse::ClickStackSessionSource(source) => known!(source),
        ClickStackSourceResponse::ClickStackPromqlSource(source) => known!(source),
        ClickStackSourceResponse::Unknown(value) => (
            field(value, "id").and_then(Value::as_str),
            field(value, "name").and_then(Value::as_str),
            or_absent(field(value, "kind").and_then(Value::as_str)),
        ),
    }
}

fn print_source_list(sources: &[ClickStackSourceResponse], json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(sources)?);
        return Ok(());
    }
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Kind")]
        kind: String,
    }
    let rows = sources
        .iter()
        .map(|source| {
            let (id, name, kind) = source_summary(source);
            Row {
                name: or_absent(name),
                id: or_absent(id),
                kind,
            }
        })
        .collect::<Vec<_>>();
    println!("{}", Table::new(rows).with(Style::rounded()));
    Ok(())
}

fn print_role_list(roles: &[ClickStackRole], json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(roles)?);
        return Ok(());
    }
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Predefined")]
        predefined: String,
        #[tabled(rename = "Description")]
        description: String,
    }
    let rows = roles
        .iter()
        .map(|role| Row {
            name: or_absent(role.name.as_deref()),
            id: or_absent(role.id.as_deref()),
            predefined: or_absent(role.is_predefined),
            description: or_absent(role.description.as_deref()),
        })
        .collect::<Vec<_>>();
    println!("{}", Table::new(rows).with(Style::rounded()));
    Ok(())
}

fn print_app_list(apps: &[ClickStackAppListItem], json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(apps)?);
        return Ok(());
    }
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Shared")]
        shared: String,
        #[tabled(rename = "Version ID")]
        version_id: String,
    }
    let rows = apps
        .iter()
        .map(|app| Row {
            name: or_absent(app.name.as_deref()),
            id: or_absent(app.id.as_deref()),
            shared: app
                .is_shared
                .map(|shared| if shared { "yes" } else { "no" }.to_string())
                .unwrap_or_else(|| "-".into()),
            version_id: or_absent(app.version_id.as_deref()),
        })
        .collect::<Vec<_>>();
    println!("{}", Table::new(rows).with(Style::rounded()));
    Ok(())
}

fn print_dashboard_list(dashboards: &[ClickStackDashboardResponse], json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(dashboards)?);
        return Ok(());
    }
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Tiles")]
        tiles: String,
        #[tabled(rename = "Tags")]
        tags: String,
    }
    let rows = dashboards
        .iter()
        .map(|dashboard| Row {
            name: or_absent(dashboard.name.as_deref()),
            id: or_absent(dashboard.id.as_deref()),
            tiles: dashboard
                .tiles
                .as_ref()
                .map(|tiles| tiles.len().to_string())
                .unwrap_or_else(|| "-".into()),
            tags: dashboard
                .tags
                .as_ref()
                .map(|tags| tags.join(", "))
                .filter(|tags| !tags.is_empty())
                .unwrap_or_else(|| "-".into()),
        })
        .collect::<Vec<_>>();
    println!("{}", Table::new(rows).with(Style::rounded()));
    Ok(())
}

fn alert_display_name(alert: &ClickStackAlertResponse) -> Option<&str> {
    alert.display_name.as_deref().or(alert.name.as_deref())
}

fn print_alert_list(alerts: &[ClickStackAlertResponse], json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(alerts)?);
        return Ok(());
    }
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Source")]
        source: String,
        #[tabled(rename = "State")]
        state: String,
        #[tabled(rename = "Interval")]
        interval: String,
    }
    let rows = alerts
        .iter()
        .map(|alert| Row {
            name: or_absent(alert_display_name(alert)),
            id: or_absent(alert.id.as_deref()),
            source: or_absent(alert.source.as_ref()),
            state: or_absent(alert.state.as_ref()),
            interval: or_absent(alert.interval.as_ref()),
        })
        .collect::<Vec<_>>();
    println!("{}", Table::new(rows).with(Style::rounded()));
    Ok(())
}

fn webhook_summary(
    webhook: &ClickStackWebhook,
) -> (Option<&str>, Option<&str>, String, Option<&str>) {
    macro_rules! known {
        ($webhook:expr) => {{
            (
                $webhook.name.as_deref(),
                $webhook.id.as_deref(),
                or_absent($webhook.service.as_ref()),
                $webhook.url.as_deref(),
            )
        }};
    }
    match webhook {
        ClickStackWebhook::ClickStackSlackWebhook(webhook) => known!(webhook),
        ClickStackWebhook::ClickStackIncidentIOWebhook(webhook) => known!(webhook),
        ClickStackWebhook::ClickStackGenericWebhook(webhook) => known!(webhook),
        ClickStackWebhook::ClickStackSlackAPIWebhook(webhook) => known!(webhook),
        ClickStackWebhook::ClickStackPagerDutyAPIWebhook(webhook) => known!(webhook),
        ClickStackWebhook::Unknown(value) => (
            field(value, "name").and_then(Value::as_str),
            field(value, "id").and_then(Value::as_str),
            or_absent(field(value, "service").and_then(Value::as_str)),
            field(value, "url").and_then(Value::as_str),
        ),
    }
}

fn print_webhook_list(webhooks: &[ClickStackWebhook], json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(webhooks)?);
        return Ok(());
    }
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Service")]
        service: String,
        #[tabled(rename = "URL")]
        url: String,
    }
    let rows = webhooks
        .iter()
        .map(|webhook| {
            let (name, id, service, url) = webhook_summary(webhook);
            Row {
                name: or_absent(name),
                id: or_absent(id),
                service,
                url: or_absent(url),
            }
        })
        .collect::<Vec<_>>();
    println!("{}", Table::new(rows).with(Style::rounded()));
    Ok(())
}

fn print_saved_search_list(searches: &[ClickStackSavedSearch], json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(searches)?);
        return Ok(());
    }
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "Name")]
        name: String,
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Source ID")]
        source_id: String,
        #[tabled(rename = "Language")]
        language: String,
    }
    let rows = searches
        .iter()
        .map(|search| Row {
            name: or_absent(search.name.as_deref()),
            id: or_absent(search.id.as_deref()),
            source_id: or_absent(search.source_id.as_deref()),
            language: or_absent(search.where_language.as_ref()),
        })
        .collect::<Vec<_>>();
    println!("{}", Table::new(rows).with(Style::rounded()));
    Ok(())
}

impl CloudClient {
    async fn click_stack_list_alerts(
        &self,
        org_id: &str,
        service_id: &str,
        filters: &AlertListFilters,
    ) -> CloudResult<Vec<ClickStackAlertResponse>> {
        self.click_stack_list_alerts_page(org_id, service_id, None, None, filters)
            .await
    }

    async fn click_stack_list_alerts_page(
        &self,
        org_id: &str,
        service_id: &str,
        limit: Option<i64>,
        offset: Option<i64>,
        filters: &AlertListFilters,
    ) -> CloudResult<Vec<ClickStackAlertResponse>> {
        let tags: Vec<&str> = filters.tags.iter().map(String::as_str).collect();
        let response = self
            .api()
            .click_stack_list_alerts(
                org_id,
                service_id,
                limit,
                offset,
                &tags,
                filters.search.as_deref(),
                &filters.sources,
                &filters.states,
            )
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_create_alert(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackCreateAlertRequest,
    ) -> CloudResult<ClickStackAlertResponse> {
        let response = self
            .api()
            .click_stack_create_alert(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_get_alert(
        &self,
        org_id: &str,
        service_id: &str,
        alert_id: &str,
    ) -> CloudResult<ClickStackAlertResponse> {
        let response = self
            .api()
            .click_stack_get_alert(org_id, service_id, alert_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_update_alert(
        &self,
        org_id: &str,
        service_id: &str,
        alert_id: &str,
        request: &ClickStackUpdateAlertRequest,
    ) -> CloudResult<ClickStackAlertResponse> {
        let response = self
            .api()
            .click_stack_update_alert(org_id, service_id, alert_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_delete_alert(
        &self,
        org_id: &str,
        service_id: &str,
        alert_id: &str,
    ) -> CloudResult<crate::cloud::types::DeleteResponse> {
        let response = self
            .api()
            .click_stack_delete_alert(org_id, service_id, alert_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Ok(crate::cloud::types::DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }

    async fn click_stack_silence_alert(
        &self,
        org_id: &str,
        service_id: &str,
        alert_id: &str,
        request: &ClickStackSilenceAlertRequest,
    ) -> CloudResult<ClickStackAlertResponse> {
        let response = self
            .api()
            .click_stack_silence_alert(org_id, service_id, alert_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_unsilence_alert(
        &self,
        org_id: &str,
        service_id: &str,
        alert_id: &str,
    ) -> CloudResult<()> {
        self.api()
            .click_stack_unsilence_alert(org_id, service_id, alert_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Ok(())
    }

    async fn click_stack_list_webhooks(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> CloudResult<Vec<ClickStackWebhook>> {
        self.click_stack_list_webhooks_page(org_id, service_id, None, None)
            .await
    }

    async fn click_stack_list_webhooks_page(
        &self,
        org_id: &str,
        service_id: &str,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> CloudResult<Vec<ClickStackWebhook>> {
        let response = self
            .api()
            .click_stack_list_webhooks(org_id, service_id, limit, offset)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_create_webhook(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackWebhookInput,
    ) -> CloudResult<ClickStackWebhook> {
        let response = self
            .api()
            .click_stack_create_webhook(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_update_webhook(
        &self,
        org_id: &str,
        service_id: &str,
        webhook_id: &str,
        request: &ClickStackWebhookInput,
    ) -> CloudResult<ClickStackWebhook> {
        let response = self
            .api()
            .click_stack_update_webhook(org_id, service_id, webhook_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_delete_webhook(
        &self,
        org_id: &str,
        service_id: &str,
        webhook_id: &str,
    ) -> CloudResult<crate::cloud::types::DeleteResponse> {
        let response = self
            .api()
            .click_stack_delete_webhook(org_id, service_id, webhook_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Ok(crate::cloud::types::DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }

    async fn click_stack_validate_webhook(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackWebhookInput,
    ) -> CloudResult<ClickStackValidateWebhookResponse> {
        let response = self
            .api()
            .click_stack_validate_webhook(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_list_dashboards(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> CloudResult<Vec<ClickStackDashboardResponse>> {
        let response = self
            .api()
            .click_stack_list_dashboards(org_id, service_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_create_dashboard(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackCreateDashboardRequest,
    ) -> CloudResult<ClickStackDashboardResponse> {
        let response = self
            .api()
            .click_stack_create_dashboard(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_get_dashboard(
        &self,
        org_id: &str,
        service_id: &str,
        dashboard_id: &str,
    ) -> CloudResult<ClickStackDashboardResponse> {
        let response = self
            .api()
            .click_stack_get_dashboard(org_id, service_id, dashboard_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_update_dashboard(
        &self,
        org_id: &str,
        service_id: &str,
        dashboard_id: &str,
        request: &ClickStackUpdateDashboardRequest,
    ) -> CloudResult<ClickStackDashboardResponse> {
        let response = self
            .api()
            .click_stack_update_dashboard(org_id, service_id, dashboard_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_delete_dashboard(
        &self,
        org_id: &str,
        service_id: &str,
        dashboard_id: &str,
    ) -> CloudResult<crate::cloud::types::DeleteResponse> {
        let response = self
            .api()
            .click_stack_delete_dashboard(org_id, service_id, dashboard_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Ok(crate::cloud::types::DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }

    async fn click_stack_validate_dashboard(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackCreateDashboardRequest,
    ) -> CloudResult<ClickStackValidateDashboardResponse> {
        let response = self
            .api()
            .click_stack_validate_dashboard(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_list_apps(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> CloudResult<Vec<ClickStackAppListItem>> {
        self.click_stack_list_apps_page(org_id, service_id, None, None)
            .await
    }

    async fn click_stack_list_apps_page(
        &self,
        org_id: &str,
        service_id: &str,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> CloudResult<Vec<ClickStackAppListItem>> {
        let response = self
            .api()
            .click_stack_list_apps(org_id, service_id, limit, offset)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_create_app(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackAppInput,
    ) -> CloudResult<ClickStackApp> {
        let response = self
            .api()
            .click_stack_create_app(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_get_app(
        &self,
        org_id: &str,
        service_id: &str,
        app_id: &str,
    ) -> CloudResult<ClickStackApp> {
        let response = self
            .api()
            .click_stack_get_app(org_id, service_id, app_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_update_app(
        &self,
        org_id: &str,
        service_id: &str,
        app_id: &str,
        request: &ClickStackAppUpdateInput,
    ) -> CloudResult<ClickStackApp> {
        let response = self
            .api()
            .click_stack_update_app(org_id, service_id, app_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_delete_app(
        &self,
        org_id: &str,
        service_id: &str,
        app_id: &str,
    ) -> CloudResult<()> {
        let _ = self
            .api()
            .click_stack_delete_app(org_id, service_id, app_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Ok(())
    }

    async fn click_stack_validate_app(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackAppInput,
    ) -> CloudResult<ClickStackAppValidateResponse> {
        let response = self
            .api()
            .click_stack_validate_app(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_list_saved_searches(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> CloudResult<Vec<ClickStackSavedSearch>> {
        self.click_stack_list_saved_searches_page(org_id, service_id, None, None)
            .await
    }

    async fn click_stack_list_saved_searches_page(
        &self,
        org_id: &str,
        service_id: &str,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> CloudResult<Vec<ClickStackSavedSearch>> {
        let response = self
            .api()
            .click_stack_list_saved_searches(org_id, service_id, limit, offset)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_create_saved_search(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackSavedSearchInput,
    ) -> CloudResult<ClickStackSavedSearch> {
        let response = self
            .api()
            .click_stack_create_saved_search(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_get_saved_search(
        &self,
        org_id: &str,
        service_id: &str,
        saved_search_id: &str,
    ) -> CloudResult<ClickStackSavedSearch> {
        let response = self
            .api()
            .click_stack_get_saved_search(org_id, service_id, saved_search_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_update_saved_search(
        &self,
        org_id: &str,
        service_id: &str,
        saved_search_id: &str,
        request: &ClickStackSavedSearchInput,
    ) -> CloudResult<ClickStackSavedSearch> {
        let response = self
            .api()
            .click_stack_update_saved_search(org_id, service_id, saved_search_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_delete_saved_search(
        &self,
        org_id: &str,
        service_id: &str,
        saved_search_id: &str,
    ) -> CloudResult<crate::cloud::types::DeleteResponse> {
        let response = self
            .api()
            .click_stack_delete_saved_search(org_id, service_id, saved_search_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Ok(crate::cloud::types::DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }

    async fn click_stack_list_sources(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> CloudResult<Vec<ClickStackSourceResponse>> {
        let response = self
            .api()
            .click_stack_list_sources(org_id, service_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_create_source(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackSource,
    ) -> CloudResult<ClickStackSourceResponse> {
        let response = self
            .api()
            .click_stack_create_source(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_get_source(
        &self,
        org_id: &str,
        service_id: &str,
        source_id: &str,
    ) -> CloudResult<ClickStackSourceResponse> {
        let response = self
            .api()
            .click_stack_get_source(org_id, service_id, source_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_update_source(
        &self,
        org_id: &str,
        service_id: &str,
        source_id: &str,
        request: &ClickStackSource,
    ) -> CloudResult<ClickStackSourceResponse> {
        let response = self
            .api()
            .click_stack_update_source(org_id, service_id, source_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_delete_source(
        &self,
        org_id: &str,
        service_id: &str,
        source_id: &str,
    ) -> CloudResult<crate::cloud::types::DeleteResponse> {
        let response = self
            .api()
            .click_stack_delete_source(org_id, service_id, source_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Ok(crate::cloud::types::DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }

    async fn click_stack_list_roles(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> CloudResult<Vec<ClickStackRole>> {
        let response = self
            .api()
            .click_stack_list_roles(org_id, service_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_create_role(
        &self,
        org_id: &str,
        service_id: &str,
        request: &ClickStackCreateRoleRequest,
    ) -> CloudResult<ClickStackRole> {
        let response = self
            .api()
            .click_stack_create_role(org_id, service_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_get_role(
        &self,
        org_id: &str,
        service_id: &str,
        role_id: &str,
    ) -> CloudResult<ClickStackRole> {
        let response = self
            .api()
            .click_stack_get_role(org_id, service_id, role_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_update_role(
        &self,
        org_id: &str,
        service_id: &str,
        role_id: &str,
        request: &ClickStackUpdateRoleRequest,
    ) -> CloudResult<ClickStackRole> {
        let response = self
            .api()
            .click_stack_update_role(org_id, service_id, role_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    async fn click_stack_delete_role(
        &self,
        org_id: &str,
        service_id: &str,
        role_id: &str,
    ) -> CloudResult<crate::cloud::types::DeleteResponse> {
        let response = self
            .api()
            .click_stack_delete_role(org_id, service_id, role_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Ok(crate::cloud::types::DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn primary_json_file_argument_contract() {
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "source", "create", "svc-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "clickstack",
                "source",
                "update",
                "svc-1",
                "source-1",
            ],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "role", "create", "svc-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "role", "update", "svc-1", "role-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "dashboard", "create", "svc-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "clickstack",
                "dashboard",
                "update",
                "svc-1",
                "dashboard-1",
            ],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "alert", "create", "svc-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "alert", "update", "svc-1", "alert-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "webhook", "create", "svc-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "clickstack",
                "webhook",
                "update",
                "svc-1",
                "webhook-1",
            ],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "saved-search", "create", "svc-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "clickstack",
                "saved-search",
                "update",
                "svc-1",
                "saved-search-1",
            ],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "dashboard", "validate", "svc-1"],
            "config_file",
            &["config-file"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "clickstack", "webhook", "validate", "svc-1"],
            "config_file",
            &["config-file"],
        );
    }

    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::config::deserialize_lossless_config;
    use clap::Parser;

    fn parse_clickstack(args: &[&str]) -> ClickStackCommands {
        let cli = Cli::try_parse_from(args).unwrap();
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud command")
        };
        crate::cloud::cli::tests::assert_org_selector(&cloud, args);
        let crate::cloud::cli::CloudCommands::ClickStack { command } = cloud.command else {
            panic!("expected clickstack command")
        };
        command
    }

    #[test]
    fn target_commands_require_service_and_one_child_selector() {
        use clap::{CommandFactory, error::ErrorKind};
        for family in [
            "source",
            "role",
            "dashboard",
            "alert",
            "webhook",
            "saved-search",
        ] {
            for operation in ["get", "update", "delete"] {
                if family == "webhook" && operation == "get" {
                    continue;
                }
                let mut base = vec!["clickhousectl", "cloud", "clickstack", family, operation];
                if operation == "update" {
                    base.extend(["--file", "-"]);
                }
                for selector in [vec!["opaque-child-id"], vec!["--name", "exact child name"]] {
                    let mut args = base.clone();
                    args.push("parent-service-id");
                    args.extend(selector);
                    let matches = Cli::command().try_get_matches_from(&args).unwrap();
                    let (_, cloud) = matches.subcommand().unwrap();
                    let (_, clickstack) = cloud.subcommand().unwrap();
                    let (_, resource) = clickstack.subcommand().unwrap();
                    let (_, target) = resource.subcommand().unwrap();
                    assert_eq!(
                        target.get_one::<String>("service_id").map(String::as_str),
                        Some("parent-service-id")
                    );
                    let by_name = args.contains(&"--name");
                    assert_eq!(
                        target.get_one::<String>("resource_id").map(String::as_str),
                        (!by_name).then_some("opaque-child-id")
                    );
                    assert_eq!(
                        target.get_one::<String>("name").map(String::as_str),
                        by_name.then_some("exact child name")
                    );
                    let parsed = parse_clickstack(&args);
                    assert_eq!(parsed.is_write(), operation != "get");
                }
                for (suffix, expected) in [
                    (
                        vec!["parent-service-id"],
                        ErrorKind::MissingRequiredArgument,
                    ),
                    (vec!["--name", "child"], ErrorKind::MissingRequiredArgument),
                    (
                        vec!["parent-service-id", "child-id", "--name", "child"],
                        ErrorKind::ArgumentConflict,
                    ),
                ] {
                    let mut args = base.clone();
                    args.extend(suffix);
                    assert_eq!(
                        Cli::try_parse_from(args).err().unwrap().kind(),
                        expected,
                        "{family} {operation}"
                    );
                }
            }
        }
    }

    fn named_record(name: &str, id: &str) -> NamedRecord {
        (Some(name.to_owned()), Some(id.to_owned()))
    }

    fn full_name_page() -> Vec<NamedRecord> {
        (0..NAME_LOOKUP_PAGE_SIZE)
            .map(|index| named_record(&format!("name-{index}"), &format!("id-{index}")))
            .collect()
    }

    #[tokio::test]
    async fn name_pagination_reads_every_page_before_selecting() {
        let mut offsets = Vec::new();
        let records = collect_name_pages("ClickStack alert", |offset| {
            offsets.push(offset);
            std::future::ready(Ok(if offset == 0 {
                full_name_page()
            } else {
                vec![named_record("last-page-target", "last-id")]
            }))
        })
        .await
        .unwrap();
        assert_eq!(offsets, [0, NAME_LOOKUP_PAGE_SIZE]);
        assert_eq!(
            select_named_id(
                ResourceKind::ClickStackAlert,
                Scope::Service {
                    org_id: "org-1",
                    service_id: "service-1",
                },
                "last-page-target",
                records
                    .iter()
                    .map(|(name, id)| (name.as_deref(), id.as_deref()))
            )
            .unwrap(),
            "last-id"
        );
    }

    #[tokio::test]
    async fn name_pagination_rejects_duplicates_on_later_pages() {
        let records = collect_name_pages("ClickStack alert", |offset| {
            std::future::ready(Ok(if offset == 0 {
                full_name_page()
            } else {
                vec![named_record("name-0", "another-id")]
            }))
        })
        .await
        .unwrap();
        assert!(
            select_named_id(
                ResourceKind::ClickStackAlert,
                Scope::Service {
                    org_id: "org-1",
                    service_id: "service-1",
                },
                "name-0",
                records
                    .iter()
                    .map(|(name, id)| (name.as_deref(), id.as_deref()))
            )
            .is_err()
        );
    }

    #[tokio::test]
    async fn name_pagination_checks_for_completion_after_full_page() {
        let mut offsets = Vec::new();
        let records = collect_name_pages("ClickStack alert", |offset| {
            offsets.push(offset);
            std::future::ready(Ok(if offset == 0 {
                full_name_page()
            } else {
                Vec::new()
            }))
        })
        .await
        .unwrap();
        assert_eq!(offsets, [0, NAME_LOOKUP_PAGE_SIZE]);
        assert_eq!(records.len(), NAME_LOOKUP_PAGE_SIZE as usize);
    }

    fn digits(message: &str) -> String {
        message.chars().filter(char::is_ascii_digit).collect()
    }

    #[tokio::test]
    async fn name_pagination_rejects_repeated_missing_and_oversized_pages() {
        let mut offsets = Vec::new();
        let error = collect_name_pages("ClickStack alert", |offset| {
            offsets.push(offset);
            // Guard against infinite pagination on regression.
            assert!(offsets.len() <= 2, "paged past a repeat: {offsets:?}");
            std::future::ready(Ok(full_name_page()))
        })
        .await
        .unwrap_err();
        assert_eq!(offsets, [0, NAME_LOOKUP_PAGE_SIZE]);
        assert!(error.message.contains("ClickStack alert"), "{error}");
        let mut messages = vec![error.message];

        for id in [None, Some(String::new()), Some(" ".to_owned())] {
            let error = collect_name_pages("ClickStack alert", |_| {
                std::future::ready(Ok(vec![(Some("target".to_owned()), id.clone())]))
            })
            .await
            .unwrap_err();
            assert!(error.message.contains("ClickStack alert"), "{error}");
            if id.is_none() {
                messages.push(error.message);
            }
        }
        let mut fetches = 0;
        let error = collect_name_pages("ClickStack alert", |_| {
            fetches += 1;
            let mut page = full_name_page();
            page.push(named_record("extra", "extra-id"));
            std::future::ready(Ok(page))
        })
        .await
        .unwrap_err();
        assert_eq!(fetches, 1);
        assert!(error.message.contains("ClickStack alert"), "{error}");
        messages.push(error.message);
        for (index, message) in messages.iter().enumerate() {
            assert!(!messages[index + 1..].contains(message), "{messages:?}");
        }
    }

    #[tokio::test]
    async fn name_pagination_preserves_list_failures() {
        let failure = crate::failure::ApiFailure::new(crate::failure::FailureKind::Http4xx);
        let error = collect_name_pages("ClickStack alert", |offset| {
            std::future::ready(if offset == 0 {
                Ok(full_name_page())
            } else {
                Err(CloudError::auth("list denied").with_failure(failure))
            })
        })
        .await
        .unwrap_err();
        assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Auth);
        assert_eq!(error.failure, Some(failure));
        assert_eq!(error.message, "list denied");
    }

    #[test]
    fn source_names_use_every_typed_variant_and_reject_unknown_variants() {
        for kind in ["log", "trace", "metric", "session", "promql"] {
            let source = serde_json::from_value(
                serde_json::json!({"kind":kind,"name":"target","id":"source-id"}),
            )
            .unwrap();
            assert_eq!(
                source_name_record(source).unwrap(),
                named_record("target", "source-id")
            );
        }
        let unknown = serde_json::from_value(
            serde_json::json!({"kind":"future-kind","name":"target","id":"source-id"}),
        )
        .unwrap();
        assert!(source_name_record(unknown).is_err());
    }

    #[test]
    fn webhook_names_use_every_typed_variant_and_reject_unknown_variants() {
        for service in [
            "slack",
            "incidentio",
            "generic",
            "slack_api",
            "pagerduty_api",
        ] {
            let webhook = serde_json::from_value(
                serde_json::json!({"service":service,"name":"target","id":"webhook-id"}),
            )
            .unwrap();
            assert_eq!(
                webhook_name_record(webhook).unwrap(),
                named_record("target", "webhook-id")
            );
        }
        let unknown = serde_json::from_value(
            serde_json::json!({"service":"future-service","name":"target","id":"webhook-id"}),
        )
        .unwrap();
        assert!(webhook_name_record(unknown).is_err());
    }

    fn resolve_alert_name(alerts: Value, wanted: &str) -> CloudResult<String> {
        let alerts: Vec<ClickStackAlertResponse> = serde_json::from_value(alerts).unwrap();
        let records = alerts
            .into_iter()
            .map(|alert| alert_name_record(alert, wanted))
            .collect::<Vec<_>>();
        select_named_id(
            ResourceKind::ClickStackAlert,
            Scope::Service {
                org_id: "org-1",
                service_id: "service-1",
            },
            wanted,
            records
                .iter()
                .map(|(name, id)| (name.as_deref(), id.as_deref())),
        )
    }

    #[test]
    fn alert_names_match_display_name_or_name_template() {
        let alerts = serde_json::json!([
            {"id":"by-display","displayName":"Checkout errors","name":"Errors hit {{value}}"},
            {"id":"by-template","displayName":"Latency","name":"Slow {{group}}"},
            {"id":"both","displayName":"Same","name":"Same"},
            {"id":"untemplated","displayName":"Disk"}
        ]);
        for (wanted, expected) in [
            ("Checkout errors", "by-display"),
            ("Slow {{group}}", "by-template"),
            ("Same", "both"),
            ("Disk", "untemplated"),
        ] {
            assert_eq!(
                resolve_alert_name(alerts.clone(), wanted).unwrap(),
                expected
            );
        }
        let error = resolve_alert_name(alerts.clone(), "Errors").unwrap_err();
        assert!(error.message.contains("ClickStack alert"), "{error}");
        assert!(error.message.contains("'Errors'"), "{error}");
        assert_eq!(digits(&error.message), "", "{error}");

        let error = resolve_alert_name(
            serde_json::json!([
                {"id":"first","displayName":"Shared"},
                {"id":"second","displayName":"Other","name":"Shared"}
            ]),
            "Shared",
        )
        .unwrap_err();
        assert_eq!(digits(&error.message), "2", "{error}");
        assert!(error.message.contains("'Shared'"), "{error}");

        let error =
            resolve_alert_name(serde_json::json!([{"id":"nameless"}]), "Shared").unwrap_err();
        assert!(error.message.contains("ClickStack alert"), "{error}");
        assert!(!error.message.contains("Shared"), "{error}");
        assert_eq!(digits(&error.message), "", "{error}");
    }

    fn parse_alert_list_filters(extra: &[&str]) -> AlertListFilters {
        let mut args = vec![
            "clickhousectl",
            "cloud",
            "clickstack",
            "alert",
            "list",
            "svc-1",
        ];
        args.extend(extra);
        let ClickStackCommands::Alert {
            command: AlertCommands::List { filters, .. },
        } = parse_clickstack(&args)
        else {
            panic!("expected alert list")
        };
        filters
    }

    #[test]
    fn alert_list_filters_default_to_none_and_repeat() {
        let filters = parse_alert_list_filters(&[]);
        assert!(filters.tags.is_empty());
        assert_eq!(filters.search, None);
        assert!(filters.sources.is_empty() && filters.states.is_empty());

        let filters = parse_alert_list_filters(&[
            "--tag",
            "prod",
            "--tag",
            "checkout",
            "--search",
            "Errors",
            "--source",
            "tile",
            "--source",
            "saved_search",
            "--state",
            "ALERT",
            "--state",
            "PENDING",
        ]);
        assert_eq!(filters.tags, ["prod", "checkout"]);
        assert_eq!(filters.search.as_deref(), Some("Errors"));
        assert_eq!(
            filters.sources,
            [
                ClickStackListAlertsSource::Tile,
                ClickStackListAlertsSource::Saved_search
            ]
        );
        assert_eq!(
            filters.states,
            [
                ClickStackListAlertsState::Alert,
                ClickStackListAlertsState::Pending
            ]
        );
    }

    #[test]
    fn alert_list_filter_enums_accept_every_wire_value_and_reject_others() {
        use clap::error::ErrorKind;
        for value in ClickStackListAlertsSource::VALUES {
            let filters = parse_alert_list_filters(&["--source", value]);
            assert_eq!(filters.sources[0].to_string(), *value);
        }
        for value in ClickStackListAlertsState::VALUES {
            let filters = parse_alert_list_filters(&["--state", value]);
            assert_eq!(filters.states[0].to_string(), *value);
        }
        for (flag, value) in [("--source", "dashboard"), ("--state", "alert")] {
            let error = Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickstack",
                "alert",
                "list",
                "svc-1",
                flag,
                value,
            ])
            .err()
            .expect("unknown filter value must be rejected");
            assert_eq!(error.kind(), ErrorKind::InvalidValue, "{flag} {value}");
        }
    }

    #[test]
    fn alert_list_filters_enforce_the_api_length_limits() {
        use clap::error::ErrorKind;
        let tag_at_limit = "t".repeat(ALERT_LIST_TAG_MAX_CHARS);
        let search_at_limit = "é".repeat(ALERT_LIST_SEARCH_MAX_CHARS);
        let filters =
            parse_alert_list_filters(&["--tag", &tag_at_limit, "--search", &search_at_limit]);
        assert_eq!(filters.tags, [tag_at_limit]);
        assert_eq!(filters.search.as_deref(), Some(search_at_limit.as_str()));

        for (flag, value) in [
            ("--tag", "t".repeat(ALERT_LIST_TAG_MAX_CHARS + 1)),
            ("--search", "s".repeat(ALERT_LIST_SEARCH_MAX_CHARS + 1)),
        ] {
            let error = Cli::try_parse_from([
                "clickhousectl",
                "cloud",
                "clickstack",
                "alert",
                "list",
                "svc-1",
                flag,
                &value,
            ])
            .err()
            .expect("an over-long filter must be rejected");
            assert_eq!(error.kind(), ErrorKind::ValueValidation, "{flag}");
            assert!(error.to_string().contains(flag), "{error}");
        }
    }

    #[test]
    fn alert_list_tag_count_limit_is_a_clickstack_validation_error() {
        let tags = |count: usize| -> Vec<String> {
            (0..count)
                .flat_map(|index| ["--tag".to_owned(), format!("t{index}")])
                .collect()
        };
        let at_limit = tags(ALERT_LIST_MAX_TAGS);
        let at_limit: Vec<&str> = at_limit.iter().map(String::as_str).collect();
        let mut args = vec![
            "clickhousectl",
            "cloud",
            "clickstack",
            "alert",
            "list",
            "svc-1",
        ];
        args.extend(&at_limit);
        assert_eq!(parse_clickstack(&args).validation_error(), None);

        let over = tags(ALERT_LIST_MAX_TAGS + 1);
        let over: Vec<&str> = over.iter().map(String::as_str).collect();
        let mut args = vec![
            "clickhousectl",
            "cloud",
            "clickstack",
            "alert",
            "list",
            "svc-1",
        ];
        args.extend(&over);
        let (path, message) = parse_clickstack(&args).validation_error().unwrap();
        assert_eq!(path, ["alert", "list"]);
        assert!(message.contains("--tag"), "{message}");
        assert!(
            message.contains(&(ALERT_LIST_MAX_TAGS + 1).to_string()),
            "{message}"
        );
    }

    #[test]
    fn alert_list_name_prefers_display_name_over_name_template() {
        let alerts: Vec<ClickStackAlertResponse> = serde_json::from_value(serde_json::json!([
            {"displayName":"Checkout errors","name":"Errors hit {{value}}"},
            {"name":"Slow {{group}}"},
            {}
        ]))
        .unwrap();
        assert_eq!(
            alerts.iter().map(alert_display_name).collect::<Vec<_>>(),
            [Some("Checkout errors"), Some("Slow {{group}}"), None]
        );
    }

    #[tokio::test]
    async fn positional_clickstack_ids_skip_name_lookups() {
        let client = CloudClient::for_tests("http://127.0.0.1:1", None);
        for resource in [
            ClickStackResource::Source,
            ClickStackResource::Role,
            ClickStackResource::Dashboard,
            ClickStackResource::Alert,
            ClickStackResource::Webhook,
            ClickStackResource::SavedSearch,
        ] {
            let id = resolve_clickstack_target(
                &client,
                "org-id",
                "service-id",
                NameSelector {
                    id: Some("opaque-id".to_owned()),
                    name: None,
                },
                resource,
            )
            .await
            .unwrap();
            assert_eq!(id, "opaque-id");
        }
    }

    #[test]
    fn classifies_every_alert_and_webhook_operation() {
        for (resource, operation, expected) in [
            ("alert", "list", false),
            ("alert", "get", false),
            ("alert", "create", true),
            ("alert", "update", true),
            ("alert", "delete", true),
            ("alert", "silence", true),
            ("alert", "unsilence", true),
            ("webhook", "list", false),
            ("webhook", "create", true),
            ("webhook", "update", true),
            ("webhook", "delete", true),
            ("webhook", "validate", true),
        ] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "clickstack",
                resource,
                operation,
                "svc-1",
            ];
            if matches!(
                (resource, operation),
                (
                    "alert",
                    "get" | "update" | "delete" | "silence" | "unsilence"
                ) | ("webhook", "update" | "delete")
            ) {
                args.push("resource-1");
            }
            if operation == "silence" {
                args.extend(["--for", "1h"]);
            }
            if matches!(operation, "create" | "update" | "validate") {
                args.extend(["--file", "body.json"]);
            }
            assert_eq!(
                parse_clickstack(&args).is_write(),
                expected,
                "{resource} {operation}"
            );
        }
    }

    #[test]
    fn alert_builders_cover_minimal_maximal_and_both_channel_variants() {
        let directory = tempfile::tempdir().unwrap();
        let config_file = directory.path().join("alert.json");
        let minimal = serde_json::json!({
            "source":"saved_search", "savedSearchId":"search-1", "threshold":10.0,
            "interval":"1m", "thresholdType":"above",
            "channel":{"type":"email","emailRecipients":["ops@example.com"]},
            "channels":[{"type":"email","emailRecipients":["ops@example.com"]}]
        });
        std::fs::write(&config_file, minimal.to_string()).unwrap();
        let create =
            read_lossless_config::<ClickStackCreateAlertRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(create.saved_search_id.as_deref(), Some("search-1"));
        assert_eq!(serde_json::to_value(&create).unwrap(), minimal);
        let update =
            read_lossless_config::<ClickStackUpdateAlertRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(update.saved_search_id.as_deref(), Some("search-1"));
        assert_eq!(serde_json::to_value(&update).unwrap(), minimal);

        let maximal = serde_json::json!({
            "source":"tile", "dashboardId":"dash-1", "tileId":"tile-1", "groupBy":"service",
            "threshold":10.0, "thresholdMax":20.0, "interval":"30s", "thresholdType":"between",
            "scheduleOffsetMinutes":0, "scheduleStartAt":"2026-09-05T10:00:00Z",
            "channel":{"type":"webhook","webhookId":"hook-1","webhookService":"pagerduty_api",
                "slackChannelId":"C123","severity":"critical"},
            "channels":[
                {"type":"webhook","webhookId":"hook-1","webhookService":"pagerduty_api","severity":"warning"},
                {"type":"email","emailRecipients":["ops@example.com","dev@example.com"]}
            ],
            "name":"Latency", "displayName":"Checkout latency", "tags":["checkout","p1"],
            "message":"Too slow", "note":"See runbook", "numConsecutiveWindows":3
        });
        std::fs::write(&config_file, maximal.to_string()).unwrap();
        let create =
            read_lossless_config::<ClickStackCreateAlertRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(create.channels.as_ref().map(Vec::len), Some(2));
        assert_eq!(serde_json::to_value(&create).unwrap(), maximal);
        let update =
            read_lossless_config::<ClickStackUpdateAlertRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(update.dashboard_id.as_deref(), Some("dash-1"));
        assert_eq!(update.channels.as_ref().map(Vec::len), Some(2));
        assert_eq!(serde_json::to_value(&update).unwrap(), maximal);
    }

    #[test]
    fn alert_builders_accept_optional_source_and_channels_and_every_inline_chart() {
        let directory = tempfile::tempdir().unwrap();
        let config_file = directory.path().join("alert.json");
        let path = config_file.to_str().unwrap();
        let bare = serde_json::json!({"threshold":1.0,"interval":"5m","thresholdType":"above"});
        let builder = |display: &str| serde_json::json!({"displayType":display,"sourceId":"source-1","select":[{"aggFn":"count"}]});
        let raw_sql = |display: &str| serde_json::json!({"configType":"sql","displayType":display,"connectionId":"conn-1","sqlTemplate":"SELECT 1"});
        let promql = |display: &str| {
            let mut config = serde_json::json!({
                "configType":"promql", "displayType":display, "sourceId":"prom-1",
                "expressions":[{"expression":"sum(rate(http_requests_total[5m]))","alias":"rps"}],
                "granularity":"1m", "numberFormat":number_format(),
                "name":"Request rate", "where":"ServiceName:api", "whereLanguage":"lucene"
            });
            if display == "number" {
                config["expressions"][0]["queryType"] = "instant".into();
                config["expressions"][0]["reducer"] = "max".into();
                config["color"] = "chart-blue".into();
            } else {
                config["legendTemplate"] = "{{service}}".into();
                config["seriesLimit"] = 5.into();
            }
            if display.ends_with("line") {
                config["lineInterpolation"] = "step".into();
            }
            config
        };
        let mut bodies = vec![bare.clone()];
        for display in ["line", "stacked_bar", "stacked_line", "number"] {
            for config in [builder(display), raw_sql(display), promql(display)] {
                let mut body = bare.clone();
                body["source"] = Value::String("inline".into());
                body["chartConfig"] = config;
                bodies.push(body);
            }
        }
        let mut overlay = bare.clone();
        overlay["source"] = Value::String("inline".into());
        overlay["chartConfig"] = serde_json::json!({
            "displayType":"line", "sourceId":"source-1", "select":[{"aggFn":"count"}],
            "name":"Errors", "where":"ServiceName:api", "whereLanguage":"lucene",
            "lineInterpolation":"step"
        });
        overlay["displayName"] = Value::String("API errors".into());
        overlay["tags"] = serde_json::json!(["api"]);
        bodies.push(overlay);
        let mut promql_charts = 0;
        for body in bodies {
            std::fs::write(&config_file, body.to_string()).unwrap();
            let create = read_lossless_config::<ClickStackCreateAlertRequest>(path).unwrap();
            assert_eq!(serde_json::to_value(&create).unwrap(), body);
            // An `Unknown` chart also round-trips, so pin the typed variant.
            if body["chartConfig"]["configType"] == "promql" {
                assert!(
                    create
                        .chart_config
                        .as_ref()
                        .is_some_and(is_promql_alert_chart),
                    "{body}"
                );
                promql_charts += 1;
            }
            let update = read_lossless_config::<ClickStackUpdateAlertRequest>(path).unwrap();
            assert_eq!(serde_json::to_value(&update).unwrap(), body);
        }
        assert_eq!(promql_charts, 4);
    }

    fn is_promql_alert_chart(
        config: &clickhouse_cloud_api::models::ClickStackAlertChartConfig,
    ) -> bool {
        use clickhouse_cloud_api::models::{
            ClickStackAlertBarChartConfig as Bar, ClickStackAlertChartConfig as Chart,
            ClickStackAlertLineChartConfig as Line, ClickStackAlertNumberChartConfig as Number,
            ClickStackAlertStackedLineChartConfig as StackedLine,
        };
        matches!(
            config,
            Chart::ClickStackAlertLineChartConfig(Line::ClickStackAlertLinePromqlChartConfig(_))
                | Chart::ClickStackAlertBarChartConfig(Bar::ClickStackAlertBarPromqlChartConfig(_))
                | Chart::ClickStackAlertStackedLineChartConfig(
                    StackedLine::ClickStackAlertStackedLinePromqlChartConfig(_)
                )
                | Chart::ClickStackAlertNumberChartConfig(
                    Number::ClickStackAlertNumberPromqlChartConfig(_)
                )
        )
    }

    #[test]
    fn webhook_builder_covers_every_input_service_and_all_fields() {
        let directory = tempfile::tempdir().unwrap();
        let config_file = directory.path().join("webhook.json");
        for service in ["slack", "incidentio", "generic"] {
            let mut body = serde_json::json!({
                "name":format!("{service} hook"), "service":service,
                "url":"https://example.com/hook", "description":"Alerts",
                "headers":{"Authorization":"Bearer secret"}, "queryParams":{"team":"ops"}
            });
            if service != "slack" {
                body["body"] = Value::String("{\"alert\":\"{{title}}\"}".into());
            }
            std::fs::write(&config_file, body.to_string()).unwrap();
            let request =
                read_lossless_config::<ClickStackWebhookInput>(config_file.to_str().unwrap())
                    .unwrap();
            assert_eq!(
                request.headers.as_ref().unwrap()["Authorization"],
                "Bearer secret"
            );
            assert_eq!(serde_json::to_value(request).unwrap(), body);
        }
    }

    #[test]
    fn classifies_every_clickstack_operation() {
        for (resource, operation, expected) in [
            ("source", "list", false),
            ("source", "get", false),
            ("source", "create", true),
            ("source", "update", true),
            ("source", "delete", true),
            ("role", "list", false),
            ("role", "get", false),
            ("role", "create", true),
            ("role", "update", true),
            ("role", "delete", true),
            ("saved-search", "list", false),
            ("saved-search", "get", false),
            ("saved-search", "create", true),
            ("saved-search", "update", true),
            ("saved-search", "delete", true),
        ] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "clickstack",
                resource,
                operation,
                "svc-1",
            ];
            if matches!(operation, "get" | "update" | "delete") {
                args.push("resource-1");
            }
            if matches!(operation, "create" | "update") {
                args.extend(["--file", "body.json"]);
            }
            let command = parse_clickstack(&args);
            assert_eq!(command.is_write(), expected, "{resource} {operation}");
        }
    }

    #[test]
    fn classifies_every_dashboard_operation() {
        for (operation, expected) in [
            ("list", false),
            ("get", false),
            ("create", true),
            ("update", true),
            ("delete", true),
            ("validate", true),
        ] {
            let mut args = vec![
                "clickhousectl",
                "cloud",
                "clickstack",
                "dashboard",
                operation,
                "svc-1",
            ];
            if matches!(operation, "get" | "update" | "delete") {
                args.push("dash-1");
            }
            if matches!(operation, "create" | "update" | "validate") {
                args.extend(["--file", "dashboard.json"]);
            }
            let command = parse_clickstack(&args);
            assert_eq!(command.is_write(), expected, "dashboard {operation}");
        }
    }

    fn number_format() -> Value {
        serde_json::json!({
            "output":"number", "mantissa":2, "thousandSeparated":true,
            "average":false, "decimalBytes":false, "factor":1.0,
            "currencySymbol":"$", "numericUnit":"bytes_iec", "unit":"requests"
        })
    }

    fn dashboard_tile(name: &str, x: i64, config: Value) -> Value {
        serde_json::json!({"name":name,"x":x,"y":0,"w":4,"h":3,"config":config})
    }

    fn complete_dashboard(update: bool) -> Value {
        let select = serde_json::json!([{
            "aggFn":"quantile", "valueExpression":"Duration", "alias":"duration", "level":"0.95",
            "where":"service = 'api'", "whereLanguage":"sql", "metricName":"latency",
            "metricType":"gauge", "periodAggFn":"delta", "numberFormat":number_format()
        }]);
        let raw = |display: &str| {
            serde_json::json!({
                "configType":"sql", "displayType":display, "connectionId":"conn-1",
                "sourceId":"src-1", "sqlTemplate":"SELECT 1", "numberFormat":number_format()
            })
        };
        let mut tiles = vec![
            dashboard_tile(
                "line-builder",
                0,
                serde_json::json!({
                    "displayType":"line", "sourceId":"src-1", "select":select,
                    "groupBy":"service", "asRatio":false, "alignDateRangeToGranularity":true,
                    "fillNulls":true, "fitYAxisToData":true, "compareToPreviousPeriod":true,
                    "seriesLimit":5, "showOperandSeries":false, "lineInterpolation":"step",
                    "formulas":[{"expression":"A * 100", "alias":"percent", "numberFormat":number_format()}]
                }),
            ),
            dashboard_tile("line-sql", 1, raw("line")),
            dashboard_tile(
                "stacked-builder",
                2,
                serde_json::json!({
                    "displayType":"stacked_bar", "sourceId":"src-1", "select":select,
                    "seriesLimit":0, "showOperandSeries":true,
                    "formulas":[{"expression":"A", "numberFormat":number_format()}]
                }),
            ),
            dashboard_tile("stacked-sql", 3, raw("stacked_bar")),
            dashboard_tile(
                "bar-builder",
                4,
                serde_json::json!({
                    "displayType":"bar", "sourceId":"src-1", "select":select,
                    "groupBy":"service", "limit":10, "orderBy":"duration", "numberFormat":number_format()
                }),
            ),
            dashboard_tile("bar-sql", 5, raw("bar")),
            dashboard_tile(
                "table-builder",
                6,
                serde_json::json!({
                    "displayType":"table", "sourceId":"src-1", "select":select,
                    "showOperandSeries":false, "formulas":[{"expression":"A"}],
                    "onClick":{"type":"search","target":{"mode":"id","id":"src-2"},
                        "whereTemplate":"service = '{{service}}'","whereLanguage":"sql",
                        "filters":[{"kind":"expressionTemplate","expression":"service","template":"{{service}}"}]}
                }),
            ),
            dashboard_tile("table-sql", 7, {
                let mut config = raw("table");
                config["onClick"] = serde_json::json!({"type":"dashboard","target":{"mode":"template","template":"{{dashboard}}"},"whereLanguage":"lucene"});
                config
            }),
            dashboard_tile("table-external", 8, {
                let mut config = raw("table");
                config["onClick"] = serde_json::json!({"type":"external","urlTemplate":"https://example.com/{{id}}"});
                config
            }),
            dashboard_tile(
                "number-builder",
                9,
                serde_json::json!({
                    "displayType":"number", "sourceId":"src-1", "select":select,
                    "formulas":[{"expression":"A","alias":"total"}], "color":"chart-blue",
                    "backgroundChart":{"type":"area","color":"chart-green"},
                    "colorRules":[
                    {"operator":"gt","value":100.0,"color":"chart-error","label":"high"},
                    {"operator":"between","value":[50.0,100.0],"color":"chart-warning"},
                        {"operator":"eq","value":"ok","color":"chart-success"}
                    ], "numberFormat":number_format()
                }),
            ),
            dashboard_tile("number-sql", 10, raw("number")),
            dashboard_tile(
                "pie-builder",
                11,
                serde_json::json!({
                    "displayType":"pie", "sourceId":"src-1", "select":select,
                    "groupBy":"service", "limit":5, "orderBy":"duration", "numberFormat":number_format()
                }),
            ),
            dashboard_tile("pie-sql", 12, raw("pie")),
            dashboard_tile(
                "heatmap",
                13,
                serde_json::json!({
                    "displayType":"heatmap", "sourceId":"src-1", "where":"true",
                    "whereLanguage":"sql", "numberFormat":number_format(),
                    "select":[{"valueExpression":"Duration","countExpression":"count()","heatmapScaleType":"log"}]
                }),
            ),
            dashboard_tile(
                "search",
                14,
                serde_json::json!({
                    "displayType":"search", "sourceId":"src-1", "select":"*",
                    "where":"level:error", "whereLanguage":"lucene"
                }),
            ),
            dashboard_tile(
                "event-patterns",
                15,
                serde_json::json!({
                    "displayType":"event_patterns", "sourceId":"src-1", "select":"Body",
                    "where":"level:error", "whereLanguage":"lucene"
                }),
            ),
            dashboard_tile(
                "markdown",
                16,
                serde_json::json!({
                    "displayType":"markdown", "markdown":"# Service health"
                }),
            ),
            dashboard_tile(
                "stacked-line-builder",
                17,
                serde_json::json!({
                    "displayType":"stacked_line", "sourceId":"src-1", "select":select,
                    "groupBy":"service", "asRatio":false, "alignDateRangeToGranularity":true,
                    "fillNulls":true, "lineInterpolation":"linear", "seriesLimit":3,
                    "showOperandSeries":false, "numberFormat":number_format(),
                    "formulas":[{"expression":"A"}]
                }),
            ),
            dashboard_tile("stacked-line-sql", 18, {
                let mut config = raw("stacked_line");
                config["lineInterpolation"] = Value::String("smooth".into());
                config["fillNulls"] = Value::Bool(true);
                config
            }),
            dashboard_tile(
                "heatmap-series",
                19,
                serde_json::json!({
                    "displayType":"heatmap", "heatmapMode":"series", "sourceId":"src-1",
                    "select":select, "groupBy":"ServiceName", "numberFormat":number_format()
                }),
            ),
        ];
        let promql = |display: &str, fields: Value| {
            let mut config = serde_json::json!({
                "configType":"promql", "displayType":display, "sourceId":"prom-1",
                "granularity":"1m", "numberFormat":number_format()
            });
            config
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            config
        };
        let range =
            serde_json::json!([{"expression":"sum(rate(http_requests_total[5m]))","alias":"rps"}]);
        let reducible = serde_json::json!([{"expression":"up","alias":"up","queryType":"instant","reducer":"lastNotNull"}]);
        for config in [
            promql(
                "line",
                serde_json::json!({
                    "expressions":range, "alignDateRangeToGranularity":true,
                    "compareToPreviousPeriod":true, "fillNulls":true, "legendTemplate":"{{service}}",
                    "lineInterpolation":"step", "seriesLimit":5
                }),
            ),
            promql(
                "stacked_bar",
                serde_json::json!({
                    "expressions":range, "alignDateRangeToGranularity":false, "fillNulls":false,
                    "legendTemplate":"{{service}}", "seriesLimit":3
                }),
            ),
            promql(
                "stacked_line",
                serde_json::json!({
                    "expressions":range, "alignDateRangeToGranularity":true, "fillNulls":true,
                    "legendTemplate":"{{service}}", "lineInterpolation":"smooth", "seriesLimit":3
                }),
            ),
            promql(
                "bar",
                serde_json::json!({"expressions":reducible, "legendTemplate":"{{pod}}", "limit":10}),
            ),
            promql(
                "table",
                serde_json::json!({"expressions":[{"expression":"up","alias":"up","queryType":"instant"}]}),
            ),
            promql(
                "number",
                serde_json::json!({
                    "expressions":reducible, "color":"chart-blue",
                    "backgroundChart":{"type":"line","color":"chart-green"},
                    "colorRules":[{"operator":"lt","value":1.0,"color":"chart-error"}]
                }),
            ),
            promql(
                "pie",
                serde_json::json!({"expressions":reducible, "legendTemplate":"{{pod}}", "limit":5}),
            ),
            promql(
                "heatmap",
                serde_json::json!({
                    "expressions":range, "heatmapMode":"histogram", "heatmapScaleType":"linear",
                    "legendTemplate":"{{le}}"
                }),
            ),
        ] {
            let name = format!("{}-promql", config["displayType"].as_str().unwrap());
            tiles.push(dashboard_tile(&name, tiles.len() as i64, config));
        }
        tiles[0]["id"] = Value::String("tile-1".into());
        tiles[0]["containerId"] = Value::String("health".into());
        tiles[0]["tabId"] = Value::String("errors".into());
        let mut filters = [
            serde_json::json!({
                "name":"Service", "expression":"ServiceName", "sourceId":"src-1",
                "type":"QUERY_EXPRESSION", "where":"true", "whereLanguage":"sql",
                "sourceMetricType":"gauge", "appliesToSourceIds":["src-1"],
                "isBroadcastEnabled":true, "isVariableEnabled":true, "variableName":"service",
                "minSelections":1, "maxSelections":1
            }),
            serde_json::json!({
                "type":"STATIC_LIST", "name":"Environment", "options":["prod","staging"],
                "isBroadcastEnabled":false, "isVariableEnabled":true, "variableName":"env",
                "isGlobalRequirement":false, "minSelections":0, "maxSelections":1
            }),
            serde_json::json!({
                "type":"PROMETHEUS_LABEL", "name":"Pod", "sourceId":"src-2", "label":"pod",
                "match":"up{job=\"api\"}", "isBroadcastEnabled":false,
                "isVariableEnabled":true, "variableName":"pod"
            }),
            serde_json::json!({
                "type":"SOURCE_FILTER", "name":"Cluster", "sourceId":"src-1",
                "expression":"cluster", "appliesToSourceIds":["src-1"],
                "isBroadcastEnabled":true, "isVariableEnabled":true, "variableName":"cluster"
            }),
        ];
        if update {
            for (index, filter) in filters.iter_mut().enumerate() {
                filter["id"] = Value::String(format!("filter-{index}"));
            }
        }
        serde_json::json!({
            "name":"Service overview", "tiles":tiles, "tags":["production","api"],
            "filters":filters, "savedQuery":"level:error", "savedQueryLanguage":"lucene",
            "savedFilterValues":[
                {"type":"sql","condition":"ServiceName = 'api'"},
                {"type":"variable","name":"service","values":["api","worker"]}
            ],
            "containers":[{"id":"health","title":"Health","collapsed":false,"collapsible":true,
                "bordered":true,"tabs":[{"id":"errors","title":"Errors"}]}]
        })
    }

    fn is_promql_tile(config: &clickhouse_cloud_api::models::ClickStackTileConfig) -> bool {
        use clickhouse_cloud_api::models::{
            ClickStackBarChartConfig as Bar, ClickStackCategoricalBarChartConfig as CategoricalBar,
            ClickStackHeatmapChartConfig as Heatmap, ClickStackLineChartConfig as Line,
            ClickStackNumberChartConfig as Number, ClickStackPieChartConfig as Pie,
            ClickStackStackedLineChartConfig as StackedLine, ClickStackTableChartConfig as Table,
            ClickStackTileConfig as Tile,
        };
        matches!(
            config,
            Tile::ClickStackLineChartConfig(Line::ClickStackLinePromqlChartConfig(_))
                | Tile::ClickStackBarChartConfig(Bar::ClickStackBarPromqlChartConfig(_))
                | Tile::ClickStackStackedLineChartConfig(
                    StackedLine::ClickStackStackedLinePromqlChartConfig(_)
                )
                | Tile::ClickStackCategoricalBarChartConfig(
                    CategoricalBar::ClickStackCategoricalBarPromqlChartConfig(_)
                )
                | Tile::ClickStackTableChartConfig(Table::ClickStackTablePromqlChartConfig(_))
                | Tile::ClickStackNumberChartConfig(Number::ClickStackNumberPromqlChartConfig(_))
                | Tile::ClickStackPieChartConfig(Pie::ClickStackPiePromqlChartConfig(_))
                | Tile::ClickStackHeatmapChartConfig(Heatmap::ClickStackHeatmapPromqlChartConfig(
                    _
                ))
        )
    }

    #[test]
    fn dashboard_builders_cover_minimal_and_every_configuration_variant() {
        let directory = tempfile::tempdir().unwrap();
        let config_file = directory.path().join("dashboard.json");
        std::fs::write(&config_file, r#"{"name":"empty","tiles":[]}"#).unwrap();
        let minimal =
            read_lossless_config::<ClickStackCreateDashboardRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(minimal.name, "empty");
        assert!(minimal.tiles.is_empty());

        let create_body = complete_dashboard(false);
        std::fs::write(&config_file, create_body.to_string()).unwrap();
        let create =
            read_lossless_config::<ClickStackCreateDashboardRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(create.tiles.len(), 28);
        // An `Unknown` tile config also round-trips, so pin the typed variants.
        assert!(
            create.tiles[20..]
                .iter()
                .all(|tile| tile.config.as_ref().is_some_and(is_promql_tile)),
            "{:?}",
            &create.tiles[20..]
        );
        use clickhouse_cloud_api::models::{ClickStackFilter, ClickStackFilterInput};
        let Some(
            [
                ClickStackFilterInput::ClickStackQueryExpressionFilterInput(filter),
                ClickStackFilterInput::ClickStackStaticListFilterInput(static_list),
                ClickStackFilterInput::ClickStackPrometheusLabelFilterInput(label),
                ClickStackFilterInput::ClickStackSourceFilterInput(source_filter),
            ],
        ) = create.filters.as_deref()
        else {
            panic!("expected one filter of each kind: {:?}", create.filters);
        };
        assert_eq!(filter.variable_name.as_deref(), Some("service"));
        assert_eq!(static_list.options, ["prod", "staging"]);
        assert_eq!(label.label, "pod");
        assert_eq!(source_filter.variable_name, "cluster");
        assert!(matches!(
            &create.tiles[17].config,
            Some(clickhouse_cloud_api::models::ClickStackTileConfig::ClickStackStackedLineChartConfig(_))
        ));
        assert!(matches!(
            &create.tiles[19].config,
            Some(clickhouse_cloud_api::models::ClickStackTileConfig::ClickStackHeatmapChartConfig(
                clickhouse_cloud_api::models::ClickStackHeatmapChartConfig::ClickStackHeatmapSeriesChartConfig(_)
            ))
        ));
        assert_eq!(create.saved_filter_values.as_ref().unwrap().len(), 2);
        assert_eq!(serde_json::to_value(&create).unwrap(), create_body);

        let update_body = complete_dashboard(true);
        std::fs::write(&config_file, update_body.to_string()).unwrap();
        let update =
            read_lossless_config::<ClickStackUpdateDashboardRequest>(config_file.to_str().unwrap())
                .unwrap();
        let Some(
            [
                ClickStackFilter::ClickStackQueryExpressionFilter(filter),
                ClickStackFilter::ClickStackStaticListFilter(static_list),
                ClickStackFilter::ClickStackPrometheusLabelFilter(label),
                ClickStackFilter::ClickStackSourceFilter(source_filter),
            ],
        ) = update.filters.as_deref()
        else {
            panic!("expected one filter of each kind: {:?}", update.filters);
        };
        assert_eq!(
            [&filter.id, &static_list.id, &label.id, &source_filter.id],
            ["filter-0", "filter-1", "filter-2", "filter-3"]
        );
        assert_eq!(
            update.containers.as_ref().unwrap()[0]
                .tabs
                .as_ref()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(serde_json::to_value(&update).unwrap(), update_body);
    }

    #[test]
    fn source_builders_accept_minimal_and_maximal_variants() {
        let directory = tempfile::tempdir().unwrap();
        let config_file = directory.path().join("source.json");
        std::fs::write(
            &config_file,
            r#"{"kind":"promql","name":"p","connection":"c","from":{"databaseName":"d","tableName":"t"},"timestampValueExpression":"ts"}"#,
        )
        .unwrap();
        let minimal =
            read_lossless_config::<ClickStackSource>(config_file.to_str().unwrap()).unwrap();
        assert!(matches!(
            minimal,
            ClickStackSource::ClickStackPromqlSource(_)
        ));

        let mut maximal = serde_json::json!({
            "kind": "log", "id": "src", "name": "logs", "section": "prod", "disabled": false,
            "connection": "conn", "from": {"databaseName": "db", "tableName": "logs"},
            "querySettings": [{"setting": "max_threads", "value": "4"}],
            "filterSettings": {"databaseName": "db", "tableName": "filters", "columns": [
                {"name": "service", "label": "Service", "valueExpression": "ServiceName", "allowAll": true}
            ]},
            "defaultTableSelectExpression": "*", "timestampValueExpression": "Timestamp",
            "serviceNameExpression": "ServiceName", "serviceVersionExpression": "ServiceVersion",
            "severityTextExpression": "SeverityText", "bodyExpression": "Body",
            "eventAttributesExpression": "Events", "resourceAttributesExpression": "ResourceAttributes",
            "displayedTimestampValueExpression": "Timestamp", "metricSourceId": "metrics",
            "traceSourceId": "traces", "traceIdExpression": "TraceId", "spanIdExpression": "SpanId",
            "implicitColumnExpression": "Attributes", "knownColumnsListExpression": "known",
            "useTextIndexForImplicitColumn": "enabled",
            "highlightedTraceAttributeExpressions": [{"sqlExpression": "TraceId", "luceneExpression": "trace.id", "alias": "trace"}],
            "highlightedRowAttributeExpressions": [{"sqlExpression": "Body", "luceneExpression": "body", "alias": "body"}],
            "materializedViews": [{"databaseName": "db", "tableName": "mv", "dimensionColumns": "ServiceName",
                "minGranularity": "1m", "minDate": "2026-01-01T00:00:00Z", "timestampColumn": "Timestamp",
                "aggregatedColumns": [{"sourceColumn": "Body", "aggFn": "count", "mvColumn": "count"}]}],
            "metadataMaterializedViews": {"keyRollupTable": "keys", "kvRollupTable": "kv", "granularity": "1m"}
        });
        // Set outside `json!`, which hits its recursion limit on this body.
        maximal["eventNameExpression"] = "EventName".into();
        maximal["severityNumberExpression"] = "SeverityNumber".into();
        std::fs::write(&config_file, maximal.to_string()).unwrap();
        let source =
            read_lossless_config::<ClickStackSource>(config_file.to_str().unwrap()).unwrap();
        let ClickStackSource::ClickStackLogSource(source) = source else {
            panic!("expected log")
        };
        assert_eq!(
            source.service_version_expression.as_deref(),
            Some("ServiceVersion")
        );
        assert_eq!(source.event_name_expression.as_deref(), Some("EventName"));
        assert_eq!(
            source.severity_number_expression.as_deref(),
            Some("SeverityNumber")
        );
        let column = &source.filter_settings.unwrap().columns[0];
        assert_eq!(column.allow_all, Some(true));
        assert_eq!(column.value_expression.as_deref(), Some("ServiceName"));
    }

    #[test]
    fn every_source_variant_deserializes_as_its_request_type() {
        let bodies = [
            serde_json::json!({"kind":"log","name":"l","connection":"c","from":{"databaseName":"d","tableName":"t"},"defaultTableSelectExpression":"*","timestampValueExpression":"ts"}),
            serde_json::json!({"kind":"trace","name":"t","connection":"c","from":{"databaseName":"d","tableName":"t"},"defaultTableSelectExpression":"*","timestampValueExpression":"ts","durationExpression":"dur","durationPrecision":9,"traceIdExpression":"trace","spanIdExpression":"span","parentSpanIdExpression":"parent","spanNameExpression":"name","spanKindExpression":"kind"}),
            serde_json::json!({"kind":"metric","name":"m","connection":"c","from":{"databaseName":"d"},"metricTables":{"gauge":"g","histogram":"h","sum":"s","summary":"summary","exponential histogram":"eh"},"timestampValueExpression":"ts","resourceAttributesExpression":"r"}),
            serde_json::json!({"kind":"session","name":"s","connection":"c","from":{"databaseName":"d","tableName":"t"},"traceSourceId":"trace"}),
            serde_json::json!({"kind":"promql","name":"p","connection":"c","from":{"databaseName":"d","tableName":"t"},"timestampValueExpression":"ts"}),
        ];
        for body in bodies {
            let source = deserialize_lossless_config::<ClickStackSource>(body, "test").unwrap();
            assert!(!matches!(source, ClickStackSource::Unknown(_)));
        }
    }

    #[test]
    fn every_source_variant_round_trips_to_the_wire_unchanged() {
        let bodies = [
            serde_json::json!({
                "kind":"log", "name":"logs", "connection":"c",
                "from":{"databaseName":"d","tableName":"logs"},
                "defaultTableSelectExpression":"*", "timestampValueExpression":"Timestamp",
                "serviceVersionExpression":"ServiceVersion",
                "eventNameExpression":"EventName", "severityNumberExpression":"SeverityNumber",
                "filterSettings":{"databaseName":"d","tableName":"filters","columns":[
                    {"name":"service","label":"Service","allowAll":true,"valueExpression":"ServiceName"}
                ]},
                "materializedViews":[{"databaseName":"d","tableName":"mv","dimensionColumns":"ServiceName",
                    "minGranularity":"1m","timestampColumn":"Timestamp","aggregatedColumns":[
                        {"aggFn":"count","mvColumn":"count"}
                    ]}],
                "metadataMaterializedViews":{"keyRollupTable":"keys","kvRollupTable":"kv","granularity":"1m"}
            }),
            serde_json::json!({"kind":"trace","name":"traces","connection":"c","from":{"databaseName":"d","tableName":"traces"},"defaultTableSelectExpression":"*","timestampValueExpression":"ts","durationExpression":"duration","durationPrecision":9,"traceIdExpression":"trace","spanIdExpression":"span","parentSpanIdExpression":"parent","spanNameExpression":"name","spanKindExpression":"kind","serviceVersionExpression":"version"}),
            serde_json::json!({"kind":"metric","name":"metrics","connection":"c","from":{"databaseName":"d"},"metricTables":{"gauge":"g","histogram":"h","sum":"s","summary":"summary","exponential histogram":"eh"},"timestampValueExpression":"ts","resourceAttributesExpression":"resource"}),
            serde_json::json!({"kind":"session","name":"sessions","connection":"c","from":{"databaseName":"d","tableName":"sessions"},"traceSourceId":"traces"}),
            serde_json::json!({"kind":"promql","name":"promql","connection":"c","from":{"databaseName":"d","tableName":"metrics"},"timestampValueExpression":"ts"}),
        ];
        for body in bodies {
            let source =
                deserialize_lossless_config::<ClickStackSource>(body.clone(), "test").unwrap();
            assert_eq!(serde_json::to_value(source).unwrap(), body);
        }
    }

    #[test]
    fn role_builders_cover_minimal_and_complete_permissions() {
        use clickhouse_cloud_api::models::ClickStackCASLPermission;

        let directory = tempfile::tempdir().unwrap();
        let config_file = directory.path().join("role.json");
        std::fs::write(&config_file, r#"{"name":"reader","permissions":[]}"#).unwrap();
        let minimal =
            read_lossless_config::<ClickStackCreateRoleRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(minimal.name, "reader");

        let maximal = serde_json::json!({"name":"ops","description":"operators","permissions":[
            {"action":"manage","subject":"Dashboard","fields":["name"],"inverted":true,"integration":"mongodb","conditions":{"team":"team-1","name":{"$regex":"^prod-","$options":"i"}}},
            {"action":"read","subject":"Source","inverted":false,"integration":"clickhouse","conditions":{"connection":"connection-1","from":{"databaseName":"default","tableName":"otel_logs"},"where":"ServiceName = 'checkout'","whereLanguage":"sql"}}
        ]});
        std::fs::write(&config_file, maximal.to_string()).unwrap();
        let create =
            read_lossless_config::<ClickStackCreateRoleRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert!(matches!(
            create.permissions.as_slice(),
            [
                ClickStackCASLPermission::ClickStackMongoDBCASLPermission(_),
                ClickStackCASLPermission::ClickStackClickHouseCASLPermission(_),
            ]
        ));
        assert_eq!(serde_json::to_value(&create).unwrap(), maximal);
        let update =
            read_lossless_config::<ClickStackUpdateRoleRequest>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(
            serde_json::to_value(&update).unwrap()["permissions"],
            maximal["permissions"]
        );
    }

    #[test]
    fn saved_search_builder_preserves_minimal_maximal_and_empty_fields() {
        use clickhouse_cloud_api::models::{
            ClickStackSavedSearchFilterType, ClickStackSavedSearchInputWherelanguage,
        };

        let directory = tempfile::tempdir().unwrap();
        let config_file = directory.path().join("saved-search.json");
        std::fs::write(&config_file, r#"{"name":"errors","sourceId":"source-1"}"#).unwrap();
        let minimal =
            read_lossless_config::<ClickStackSavedSearchInput>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(minimal.name, "errors");
        assert_eq!(minimal.source_id, "source-1");
        assert_eq!(minimal.select, None);
        assert_eq!(minimal.r#where, None);
        assert_eq!(minimal.where_language, None);
        assert_eq!(minimal.order_by, None);
        assert_eq!(minimal.tags, None);
        assert_eq!(minimal.filters, None);

        std::fs::write(
            &config_file,
            serde_json::json!({
                "name": "production errors",
                "sourceId": "source-2",
                "select": "Timestamp, Body",
                "where": "SeverityText = 'ERROR'",
                "whereLanguage": "sql",
                "orderBy": "Timestamp DESC",
                "tags": ["production", "errors"],
                "filters": [{"type": "sql", "condition": "ServiceName = 'api'"}]
            })
            .to_string(),
        )
        .unwrap();
        let maximal =
            read_lossless_config::<ClickStackSavedSearchInput>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(maximal.select.as_deref(), Some("Timestamp, Body"));
        assert_eq!(maximal.r#where.as_deref(), Some("SeverityText = 'ERROR'"));
        assert_eq!(
            maximal.where_language,
            Some(ClickStackSavedSearchInputWherelanguage::Sql)
        );
        assert_eq!(maximal.order_by.as_deref(), Some("Timestamp DESC"));
        assert_eq!(
            maximal.tags.as_deref(),
            Some(&["production".into(), "errors".into()][..])
        );
        let filter = &maximal.filters.as_ref().unwrap()[0];
        assert_eq!(filter.condition, "ServiceName = 'api'");
        assert_eq!(filter.r#type, Some(ClickStackSavedSearchFilterType::Sql));

        std::fs::write(
            &config_file,
            r#"{"name":"","sourceId":"source-3","select":"","where":"","whereLanguage":"lucene","orderBy":"","tags":[],"filters":[]}"#,
        )
        .unwrap();
        let empty =
            read_lossless_config::<ClickStackSavedSearchInput>(config_file.to_str().unwrap())
                .unwrap();
        assert_eq!(empty.name, "");
        assert_eq!(empty.select.as_deref(), Some(""));
        assert_eq!(empty.r#where.as_deref(), Some(""));
        assert_eq!(
            empty.where_language,
            Some(ClickStackSavedSearchInputWherelanguage::Lucene)
        );
        assert_eq!(empty.order_by.as_deref(), Some(""));
        assert_eq!(empty.tags, Some(vec![]));
        assert_eq!(empty.filters, Some(vec![]));
    }

    fn sent<T: serde::de::DeserializeOwned + serde::Serialize>(body: &Value) -> CloudResult<Value> {
        deserialize_lossless_config::<T>(body.clone(), "test")
            .map(|request| serde_json::to_value(request).unwrap())
    }

    #[test]
    fn bodies_send_unknown_values_as_written_and_reject_dropped_keys() {
        let alert = serde_json::json!({
            "source":"future", "savedSearchId":"s", "threshold":1.0, "interval":"2m",
            "thresholdType":"around", "channel":{"type":"pager","to":"x"}, "channels":[],
            "chartConfig":{"displayType":"table","sourceId":"s","select":[{"aggFn":"count"}]}
        });
        let dashboard = serde_json::json!({"name":"d",
            "tiles":[{"name":"x","x":0,"y":0,"w":1,"h":1,"config":{"displayType":"map"}}],
            "filters":[{"type":"SOURCE","name":"f","expression":"e","sourceId":"s"}]});
        let role = serde_json::json!({"name":"r","permissions":[
            {"action":"read","subject":"Dashboard","integration":"slack"}]});
        for (body, sent) in [
            (&alert, sent::<ClickStackCreateAlertRequest>(&alert)),
            (&alert, sent::<ClickStackUpdateAlertRequest>(&alert)),
            (
                &dashboard,
                sent::<ClickStackCreateDashboardRequest>(&dashboard),
            ),
            (&role, sent::<ClickStackCreateRoleRequest>(&role)),
        ] {
            assert_eq!(&sent.unwrap(), body);
        }
        for body in [
            serde_json::json!({"name":"w","service":"slack_api","url":"https://example.com"}),
            serde_json::json!({"name":"w","service":"slack","url":"https://example.com","body":"b"}),
        ] {
            assert_eq!(sent::<ClickStackWebhookInput>(&body).unwrap(), body);
        }
        for body in [
            serde_json::json!({"kind":"logs","naem":"bad"}),
            serde_json::json!({"kind":"log","name":"missing required fields"}),
        ] {
            assert_eq!(sent::<ClickStackSource>(&body).unwrap(), body);
        }

        let inline = |chart: Value| {
            serde_json::json!({"source":"inline","threshold":1.0,"interval":"5m",
                "thresholdType":"above","chartConfig":chart})
        };
        for (error, path) in [
            (
                sent::<ClickStackCreateAlertRequest>(&inline(serde_json::json!(
                    {"displayType":"line","sourceId":"s","select":[{"aggFn":"count"}],"colour":"red"}
                ))),
                "chartConfig.colour",
            ),
            (
                sent::<ClickStackUpdateAlertRequest>(&serde_json::json!({
                    "threshold":1.0, "interval":"5m", "thresholdType":"above",
                    "channel":{"type":"webhook","webhookId":"h","severty":"warning"}
                })),
                "channel.severty",
            ),
            (
                sent::<ClickStackCreateDashboardRequest>(&serde_json::json!({"name":"d","tiles":[
                    {"name":"x","x":0,"y":0,"w":1,"h":1,"config":{"displayType":"line",
                        "sourceId":"s","select":[{"aggFn":"count","aliass":"x"}]}}
                ]})),
                "tiles[0].config.select[0].aliass",
            ),
            (
                sent::<ClickStackUpdateRoleRequest>(&serde_json::json!({"name":"r","permissions":[
                    {"action":"read","subject":"Dashboard","integration":"mongodb",
                        "conditions":{"name":{"$regex":"^a","$optons":"i"}}}
                ]})),
                "permissions[0].conditions.name.$optons",
            ),
            (
                sent::<ClickStackSource>(&serde_json::json!({"kind":"promql","name":"p",
                    "connection":"c","from":{"databaseName":"d","tableName":"t","tableNaem":"t"},
                    "timestampValueExpression":"ts"})),
                "from.tableNaem",
            ),
        ] {
            let error = error.unwrap_err();
            assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
            assert!(
                error.message.contains(&format!("`{path}`")),
                "{path}: {error}"
            );
        }
    }

    fn silence_args<'a>(extra: &[&'a str]) -> Vec<&'a str> {
        let mut args = vec![
            "clickhousectl",
            "cloud",
            "clickstack",
            "alert",
            "silence",
            "svc-1",
        ];
        args.extend_from_slice(extra);
        args
    }

    fn parse_silence(extra: &[&str]) -> (AlertSelector, SilenceEnd) {
        let ClickStackCommands::Alert {
            command: AlertCommands::Silence { target, end, .. },
        } = parse_clickstack(&silence_args(extra))
        else {
            panic!("expected alert silence")
        };
        (target, end)
    }

    #[test]
    fn alert_silence_takes_exactly_one_of_until_or_for() {
        use clap::error::ErrorKind;
        let (target, end) = parse_silence(&["alert-1", "--until", "2999-01-01T02:00:00+02:00"]);
        assert_eq!(target.id.as_deref(), Some("alert-1"));
        assert_eq!(
            end.until,
            Some("2999-01-01T00:00:00Z".parse::<jiff::Timestamp>().unwrap())
        );
        assert_eq!(end.duration, None);

        for (value, seconds) in [("30m", 30 * 60), ("2h", 2 * 3600), ("1d", 86_400)] {
            let (target, end) = parse_silence(&["--name", "Checkout errors", "--for", value]);
            assert_eq!(target.name.as_deref(), Some("Checkout errors"));
            assert_eq!(end.until, None);
            assert_eq!(
                end.duration,
                Some(jiff::SignedDuration::from_secs(seconds)),
                "{value}"
            );
        }

        for (extra, expected) in [
            (vec!["alert-1"], ErrorKind::MissingRequiredArgument),
            (
                vec!["alert-1", "--until", "2999-01-01T00:00:00Z", "--for", "1h"],
                ErrorKind::ArgumentConflict,
            ),
            (vec!["--for", "1h"], ErrorKind::MissingRequiredArgument),
        ] {
            let error = Cli::try_parse_from(silence_args(&extra)).err().unwrap();
            assert_eq!(error.kind(), expected, "{extra:?}");
        }
    }

    #[test]
    fn alert_silence_rejects_bad_durations_and_times_not_in_the_future() {
        use clap::error::ErrorKind;
        let past = jiff::Timestamp::now()
            .checked_sub(jiff::SignedDuration::from_secs(60))
            .unwrap()
            .to_string();
        for (flag, value) in [
            ("--for", "0m"),
            ("--for", "30"),
            ("--for", "m"),
            ("--for", ""),
            ("--for", "1.5h"),
            ("--for", "1h30m"),
            ("--for", "-5m"),
            ("--for", "+5m"),
            ("--for", "5s"),
            ("--for", "5M"),
            ("--for", "5 m"),
            ("--for", "5é"),
            ("--for", "99999999999999999999d"),
            ("--for", "99999999d"),
            ("--until", "2000-01-01T00:00:00Z"),
            ("--until", past.as_str()),
            ("--until", "2999-01-01"),
            ("--until", "tomorrow"),
        ] {
            // The `=` form keeps a value such as `-5m` from reading as a flag.
            let arg = format!("{flag}={value}");
            let error = Cli::try_parse_from(silence_args(&["alert-1", &arg]))
                .err()
                .unwrap();
            assert_eq!(error.kind(), ErrorKind::ValueValidation, "{flag} {value}");
            assert!(error.to_string().contains(flag), "{flag} {value}: {error}");
        }
    }

    #[test]
    fn alert_unsilence_selects_one_alert() {
        use clap::error::ErrorKind;
        let base = ["clickhousectl", "cloud", "clickstack", "alert", "unsilence"];
        let args = [&base[..], &["svc-1", "--name", "Checkout errors"]].concat();
        let ClickStackCommands::Alert {
            command: AlertCommands::Unsilence { service_id, target },
        } = parse_clickstack(&args)
        else {
            panic!("expected alert unsilence")
        };
        assert_eq!(service_id, "svc-1");
        assert_eq!(target.name.as_deref(), Some("Checkout errors"));
        for (suffix, expected) in [
            (&["svc-1"][..], ErrorKind::MissingRequiredArgument),
            (
                &["svc-1", "alert-1", "--name", "x"][..],
                ErrorKind::ArgumentConflict,
            ),
        ] {
            let error = Cli::try_parse_from([&base[..], suffix].concat())
                .err()
                .unwrap();
            assert_eq!(error.kind(), expected, "{suffix:?}");
        }
    }

    #[test]
    fn silence_builder_sends_until_as_given_and_counts_for_from_now() {
        let now: jiff::Timestamp = "2026-11-23T12:00:00.750Z".parse().unwrap();
        let until: jiff::Timestamp = "2026-11-24T08:30:00Z".parse().unwrap();
        let request = build_silence_alert_request(
            &SilenceEnd {
                until: Some(until),
                duration: None,
            },
            now,
        )
        .unwrap();
        assert_eq!(request.muted_until, until);
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({"mutedUntil":"2026-11-24T08:30:00Z"})
        );

        let request = build_silence_alert_request(
            &SilenceEnd {
                until: None,
                duration: Some(jiff::SignedDuration::from_hours(2)),
            },
            now,
        )
        .unwrap();
        assert_eq!(
            request.muted_until,
            "2026-11-23T14:00:00Z".parse::<jiff::Timestamp>().unwrap()
        );
    }

    #[test]
    fn newer_dashboard_filters_and_source_fields_round_trip_unchanged() {
        use clickhouse_cloud_api::models::{
            ClickStackFilter, ClickStackFilterInput, ClickStackSavedFilterValue,
        };
        let filters = || {
            vec![
                serde_json::json!({
                    "type":"DATA_SOURCE", "name":"Logs source", "variableName":"logs",
                    "allowedSourceKinds":["log"], "connectionId":"$conn",
                    "isGlobalRequirement":true, "minSelections":1, "maxSelections":1,
                    "isBroadcastEnabled":false, "isVariableEnabled":true
                }),
                serde_json::json!({
                    "type":"CONNECTION", "name":"Connection", "variableName":"conn",
                    "isGlobalRequirement":false, "minSelections":1, "maxSelections":1,
                    "isBroadcastEnabled":false, "isVariableEnabled":true
                }),
                serde_json::json!({
                    "type":"SQL_QUERY", "name":"Environment", "connectionId":"conn-1",
                    "sourceId":"src-1", "sqlTemplate":"SELECT DISTINCT env FROM default.envs",
                    "variableName":"env", "minSelections":0, "maxSelections":1,
                    "isGlobalRequirement":true, "isBroadcastEnabled":false, "isVariableEnabled":true
                }),
                serde_json::json!({
                    "type":"ADHOC", "name":"Conditions", "sourceType":"sql", "sources":["src-1"],
                    "where":"ServiceName:api", "whereLanguage":"lucene",
                    "appliesToSourceIds":["src-1"], "isBroadcastEnabled":true,
                    "isVariableEnabled":true, "variableName":"conditions"
                }),
            ]
        };
        let dashboard = |filters: Vec<Value>| {
            serde_json::json!({
                "name":"Filters", "tiles":[], "filters":filters,
                "savedFilterValues":[{"type":"adhoc", "name":"conditions", "conditions":[
                    {"key":"ServiceName", "operator":"=", "value":"api"},
                    {"key":"SeverityText", "operator":"IN", "value":"error"}
                ]}]
            })
        };

        let create_body = dashboard(filters());
        let create = deserialize_lossless_config::<ClickStackCreateDashboardRequest>(
            create_body.clone(),
            "test",
        )
        .unwrap();
        assert!(
            matches!(
                create.filters.as_deref(),
                Some([
                    ClickStackFilterInput::ClickStackDataSourceFilterInput(_),
                    ClickStackFilterInput::ClickStackConnectionFilterInput(_),
                    ClickStackFilterInput::ClickStackSqlQueryFilterInput(_),
                    ClickStackFilterInput::ClickStackAdhocFilterInput(_),
                ])
            ),
            "{:?}",
            create.filters
        );
        assert!(matches!(
            create.saved_filter_values.as_deref(),
            Some(
                [ClickStackSavedFilterValue::ClickStackAdhocSavedFilterValue(
                    _
                )]
            )
        ));
        assert_eq!(serde_json::to_value(&create).unwrap(), create_body);

        let mut with_ids = filters();
        for (index, filter) in with_ids.iter_mut().enumerate() {
            filter["id"] = Value::String(format!("filter-{index}"));
        }
        let update_body = dashboard(with_ids);
        let update = deserialize_lossless_config::<ClickStackUpdateDashboardRequest>(
            update_body.clone(),
            "test",
        )
        .unwrap();
        assert!(
            matches!(
                update.filters.as_deref(),
                Some([
                    ClickStackFilter::ClickStackDataSourceFilter(_),
                    ClickStackFilter::ClickStackConnectionFilter(_),
                    ClickStackFilter::ClickStackSqlQueryFilter(_),
                    ClickStackFilter::ClickStackAdhocFilter(_),
                ])
            ),
            "{:?}",
            update.filters
        );
        assert_eq!(serde_json::to_value(&update).unwrap(), update_body);

        let text_index = |mut body: Value| {
            body["rowKeyExpression"] = "Timestamp, ServiceName".into();
            body["mapKeyIndexMaxParts"] = 40.into();
            body["mapKeyIndexPartSelection"] = "largest".into();
            body
        };
        let log = text_index(serde_json::json!({
            "kind":"log", "name":"logs", "connection":"c",
            "from":{"databaseName":"d","tableName":"logs"},
            "defaultTableSelectExpression":"*", "timestampValueExpression":"Timestamp"
        }));
        let trace = text_index(serde_json::json!({
            "kind":"trace", "name":"traces", "connection":"c",
            "from":{"databaseName":"d","tableName":"traces"},
            "defaultTableSelectExpression":"*", "timestampValueExpression":"ts",
            "durationExpression":"duration", "durationPrecision":9,
            "traceIdExpression":"trace", "spanIdExpression":"span",
            "parentSpanIdExpression":"parent", "spanNameExpression":"name",
            "spanKindExpression":"kind"
        }));
        let promql = serde_json::json!({
            "kind":"promql", "name":"promql", "connection":"c",
            "from":{"databaseName":"d","tableName":"metrics"},
            "timestampValueExpression":"ts", "promqlBackend":"table-function"
        });
        for body in [log, trace, promql] {
            let source =
                deserialize_lossless_config::<ClickStackSource>(body.clone(), "test").unwrap();
            match &source {
                ClickStackSource::ClickStackLogSource(source) => {
                    assert_eq!(
                        source.row_key_expression.as_deref(),
                        Some("Timestamp, ServiceName")
                    );
                    assert_eq!(source.map_key_index_max_parts, Some(40));
                }
                ClickStackSource::ClickStackTraceSource(source) => {
                    assert_eq!(
                        source.map_key_index_part_selection.as_deref(),
                        Some("largest")
                    );
                }
                ClickStackSource::ClickStackPromqlSource(source) => {
                    assert_eq!(
                        source.promql_backend,
                        Some(
                            clickhouse_cloud_api::models::ClickStackPromqlSourcePromqlbackend::TableFunction
                        )
                    );
                }
                other => panic!("unexpected source variant {other:?}"),
            }
            assert_eq!(serde_json::to_value(&source).unwrap(), body);
        }
    }

    #[test]
    fn clickstack_app_commands_parse_and_classify_read_write() {
        use crate::cli::{Cli, Commands};
        use crate::cloud::cli::CloudCommands;
        use clap::Parser;

        for (args, expected_write) in [
            (
                &[
                    "clickhousectl",
                    "cloud",
                    "clickstack",
                    "app",
                    "list",
                    "svc-1",
                ][..],
                false,
            ),
            (
                &[
                    "clickhousectl",
                    "cloud",
                    "clickstack",
                    "app",
                    "get",
                    "svc-1",
                    "app-1",
                ][..],
                false,
            ),
            (
                &[
                    "clickhousectl",
                    "cloud",
                    "clickstack",
                    "app",
                    "get",
                    "svc-1",
                    "--name",
                    "Checkout",
                ][..],
                false,
            ),
            (
                &[
                    "clickhousectl",
                    "cloud",
                    "clickstack",
                    "app",
                    "create",
                    "svc-1",
                    "--file",
                    "-",
                ][..],
                true,
            ),
            (
                &[
                    "clickhousectl",
                    "cloud",
                    "clickstack",
                    "app",
                    "validate",
                    "svc-1",
                    "--file",
                    "-",
                ][..],
                true,
            ),
            (
                &[
                    "clickhousectl",
                    "cloud",
                    "clickstack",
                    "app",
                    "update",
                    "svc-1",
                    "app-1",
                    "--file",
                    "-",
                ][..],
                true,
            ),
            (
                &[
                    "clickhousectl",
                    "cloud",
                    "clickstack",
                    "app",
                    "delete",
                    "svc-1",
                    "app-1",
                ][..],
                true,
            ),
        ] {
            let cli = Cli::try_parse_from(args).unwrap();
            let Commands::Cloud(cloud) = cli.command else {
                panic!("expected cloud command");
            };
            assert_eq!(cloud.command.is_write_command(), expected_write, "{args:?}");
            assert!(matches!(
                cloud.command,
                CloudCommands::ClickStack {
                    command: ClickStackCommands::App { .. }
                }
            ));
        }
    }
}
