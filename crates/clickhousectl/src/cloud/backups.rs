use super::permissions::{
    CLICKHOUSE_BY_NAME, CONFIRM_SERVICE, Conditional, Declaration as Permission,
};
use clickhouse_cloud_api::meta::operations as op;

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("backup list", &[&op::BACKUP_GET_LIST]).when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("backup get", &[&op::BACKUP_GET]).when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api("backup bucket get", &[&op::BACKUP_BUCKET_GET])
        .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api("backup bucket create", &[&op::BACKUP_BUCKET_CREATE])
        .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api("backup bucket update", &[&op::BACKUP_BUCKET_UPDATE])
        .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api("backup bucket delete", &[&op::BACKUP_BUCKET_DELETE])
        .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api("clickhouse snapshot list", &[&op::SNAPSHOT_GET_LIST])
        .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("clickhouse snapshot get", &[&op::SNAPSHOT_GET])
        .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse snapshot config get",
        &[&op::SNAPSHOT_CONFIGURATION_GET],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse snapshot config update",
        &[&op::SNAPSHOT_CONFIGURATION_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse backup-config get",
        &[&op::BACKUP_CONFIGURATION_GET],
    )
    .when(&[CLICKHOUSE_BY_NAME, CONFIRM_SERVICE]),
    Permission::api(
        "clickhouse backup-config update",
        &[&op::BACKUP_CONFIGURATION_UPDATE],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        Conditional::new(
            "Start time without period",
            &[&op::BACKUP_CONFIGURATION_GET],
        ),
        CONFIRM_SERVICE,
    ]),
];

use crate::cloud::client::{
    CloudClient, CloudError, ResourceKind, ResourceLookup, Result as CloudResult,
};
use crate::cloud::config::{deserialize_strict_config, read_config_value};
use crate::cloud::output::{or_absent, print_human};
use crate::cloud::pagination::{Page, PageArgs, print_continuation_hint, print_empty};
use crate::cloud::selectors::{ClickHouseSelector, ExplicitClickHouseSelector};
use crate::cloud::shared::resolve_org_id;
use crate::cloud::types::DeleteResponse;
use clap::builder::NonEmptyStringValueParser;
use clap::{ArgGroup, Subcommand};
use clickhouse_cloud_api::models::{
    AwsBackupBucketPatchRequestV1, AwsBackupBucketPostRequestV1, AzureBackupBucketPatchRequestV1,
    AzureBackupBucketPostRequestV1, BackupBucket, BackupBucketPatchRequest,
    BackupBucketPostRequest, BackupConfigurationPatchRequest, GcpBackupBucketPatchRequestV1,
    GcpBackupBucketPostRequestV1,
};
use serde_json::Value;
use tabled::{Table, Tabled, settings::Style};

#[derive(Subcommand)]
pub enum SnapshotCommands {
    /// List service snapshots
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Returns one page by default; use --all to fetch every page.
  JSON pages expose result, nextCursor, limit and totalCount when provided; --all gives {result}.")]
    List {
        #[command(flatten)]
        service: ClickHouseSelector,
        #[command(flatten)]
        page: PageArgs,
    },
    /// Get snapshot details
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
        /// Snapshot ID (from `cloud clickhouse snapshot list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        snapshot_id: String,
    },
    /// Manage snapshot configuration
    #[command(subcommand)]
    Config(SnapshotConfigCommands),
}

impl SnapshotCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::List { .. } | Self::Get { .. } => false,
            Self::Config(command) => command.is_write(),
        }
    }
}

#[derive(Subcommand)]
pub enum SnapshotConfigCommands {
    /// Get snapshot configuration
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
    },
    /// Update snapshot configuration
    #[command(after_help = "CONTEXT FOR AGENTS:
  Requires an ADMIN API key.
  Omitted fields stay unchanged; Cloud validates the resulting configuration.")]
    Update {
        #[command(flatten)]
        service: ClickHouseSelector,
        #[command(flatten)]
        options: SnapshotConfigUpdateOptions,
    },
}

impl SnapshotConfigCommands {
    pub fn is_write(&self) -> bool {
        match self {
            Self::Get { .. } => false,
            Self::Update { .. } => true,
        }
    }
}

#[derive(clap::Args, Default)]
#[group(required = true, multiple = true)]
pub struct SnapshotConfigUpdateOptions {
    /// Enable or disable scheduled snapshots
    #[arg(long, action = clap::ArgAction::Set)]
    enabled: Option<bool>,
    /// Interval in minutes: 10, 20, 30 or 60; requires --time-frame
    #[arg(long, requires = "time_frame")]
    gap: Option<u32>,
    /// Retention in minutes, a multiple of 1440; requires --gap
    #[arg(long, requires = "gap")]
    time_frame: Option<u32>,
}

fn build_snapshot_config_update_request(
    options: &SnapshotConfigUpdateOptions,
) -> CloudResult<clickhouse_cloud_api::models::SnapshotConfigurationPatchRequest> {
    if options.enabled.is_none() && options.gap.is_none() && options.time_frame.is_none() {
        return Err(CloudError::usage(
            "provide at least one snapshot configuration change",
        ));
    }
    if options.gap.is_some() != options.time_frame.is_some() {
        return Err(CloudError::usage(
            "--gap and --time-frame must be supplied together",
        ));
    }
    Ok(
        clickhouse_cloud_api::models::SnapshotConfigurationPatchRequest {
            enabled: options.enabled,
            gap: options.gap.map(f64::from),
            time_frame: options.time_frame.map(f64::from),
        },
    )
}

pub async fn run_snapshot(
    client: &CloudClient,
    command: SnapshotCommands,
    json: bool,
) -> CloudResult<()> {
    let org = resolve_org_id(client).await?;
    match command {
        SnapshotCommands::List { service, page } => {
            let id = service.resolve(client).await?;
            let snapshots = if page.all {
                Page::all(client.list_snapshots(&org, &id, page.limit).await?)
            } else {
                client
                    .list_snapshots_page(&org, &id, page.limit, page.cursor.as_deref())
                    .await?
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&snapshots)?);
            } else if snapshots.result.is_empty() {
                print_empty("snapshots", &page, snapshots.next_cursor.as_deref());
            } else {
                #[derive(Tabled)]
                struct Row {
                    #[tabled(rename = "ID")]
                    id: String,
                    #[tabled(rename = "Status")]
                    status: String,
                    #[tabled(rename = "Size")]
                    size: String,
                    #[tabled(rename = "Created")]
                    created: String,
                }
                let rows = snapshots.result.into_iter().map(|snapshot| Row {
                    id: or_absent(snapshot.id),
                    status: or_absent(snapshot.status.as_ref()),
                    size: or_absent(snapshot.size_in_bytes.map(format_bytes)),
                    created: format_backup_created(snapshot.started_at),
                });
                println!("{}", Table::new(rows).with(Style::markdown()));
            }
            if !json {
                print_continuation_hint(
                    "snapshots",
                    &["clickhouse", "snapshot", "list"],
                    &[("--clickhouse", &id), ("--org", &org)],
                    page.limit,
                    snapshots.next_cursor.as_deref(),
                );
            }
        }
        SnapshotCommands::Get {
            service,
            snapshot_id,
        } => {
            let id = service.resolve(client).await?;
            let snapshot = client.get_snapshot(&org, &id, &snapshot_id).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&snapshot)?);
            } else {
                print_human(&snapshot)?;
            }
        }
        SnapshotCommands::Config(command) => {
            let config = match command {
                SnapshotConfigCommands::Get { service } => {
                    let id = service.resolve(client).await?;
                    client.get_snapshot_config(&org, &id).await?
                }
                SnapshotConfigCommands::Update { service, options } => {
                    let request = build_snapshot_config_update_request(&options)?;
                    let id = service.resolve(client).await?;
                    client.update_snapshot_config(&org, &id, &request).await?
                }
            };
            if json {
                println!("{}", serde_json::to_string_pretty(&config)?);
            } else {
                print_human(&config)?;
            }
        }
    }
    Ok(())
}

#[derive(Subcommand)]
pub enum BackupCommands {
    /// List backups for a service
    List {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Get backup details
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Backup ID (from `cloud backup list`)
        #[arg(long, value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
        backup_id: String,
    },

    /// Manage a service backup bucket
    #[command(subcommand)]
    Bucket(BackupBucketCommands),
}

impl BackupCommands {
    pub fn is_write(&self) -> bool {
        match self {
            BackupCommands::List { .. } => false,
            BackupCommands::Get { .. } => false,
            BackupCommands::Bucket(command) => command.is_write(),
        }
    }
}

const BUCKET_CREATE_CONTEXT: &str = "\
CONTEXT FOR AGENTS:
  `bucketProvider` (AWS, GCP or AZURE) selects the body. AWS: bucketPath, iamRoleArn,
  iamRoleSessionName, plus iamRoleExternalId only if the org has the external-ID feature
  (otherwise omit it). GCP: bucketPath, accessKeyId, secretAccessKey. AZURE:
  containerName, connectionString.
  AWS bucketPath is a URL: https://<bucket>.s3.<region>.amazonaws.com/<prefix>.
  The body holds credentials: use a restricted file or `--file -`.";

const BUCKET_UPDATE_CONTEXT: &str = "\
CONTEXT FOR AGENTS:
  Send the provider's complete body, as for `bucket create`; AWS iamRoleSessionName and
  iamRoleExternalId are optional, and `\"iamRoleExternalId\": null` clears the stored ID.
  The body holds credentials: use a restricted file or `--file -`.";

#[derive(Subcommand)]
pub enum BackupBucketCommands {
    /// Get backup bucket details
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Create a backup bucket
    #[command(after_help = BUCKET_CREATE_CONTEXT)]
    Create {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Provider-specific JSON file, or - to read from stdin
        #[arg(long = "file", value_name = "PATH", aliases = ["config-file", "config"])]
        config_file: String,
    },

    /// Update a backup bucket
    #[command(after_help = BUCKET_UPDATE_CONTEXT)]
    Update {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Provider-specific update JSON file, or - to read from stdin
        #[arg(long = "file", value_name = "PATH", aliases = ["config-file", "config"])]
        config_file: String,
    },

    /// Delete a backup bucket
    Delete {
        #[command(flatten)]
        service: ExplicitClickHouseSelector,
    },
}

impl BackupBucketCommands {
    pub fn is_write(&self) -> bool {
        match self {
            BackupBucketCommands::Get { .. } => false,
            BackupBucketCommands::Create { .. }
            | BackupBucketCommands::Update { .. }
            | BackupBucketCommands::Delete { .. } => true,
        }
    }
}

#[derive(Subcommand)]
pub enum BackupConfigCommands {
    /// Get the backup configuration
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Update the backup configuration
    #[command(group(
        ArgGroup::new("backup_config_change")
            .required(true)
            .multiple(true)
            .args([
                "backup_period_hours",
                "backup_retention_period_hours",
                "backup_start_time",
                "clear_backup_start_time",
            ])
    ))]
    Update {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Interval in hours between backups
        ///
        /// With a backup start time in effect, an explicitly supplied period must be 24 or 48.
        #[arg(long)]
        backup_period_hours: Option<u32>,

        /// Retention in hours (24-1080, in multiples of 24)
        #[arg(long)]
        backup_retention_period_hours: Option<u32>,

        /// Backup start time in UTC, on the hour (HH:00)
        ///
        /// Requires a backup period of 24 or 48 hours, passed in the same call or already stored.
        /// Clear it with --clear-backup-start-time.
        #[arg(long, value_parser = parse_backup_start_time)]
        backup_start_time: Option<String>,

        /// Remove the stored backup start time
        ///
        /// Lifts the 24/48 hour restriction on the period, so it can be combined with
        /// --backup-period-hours; conflicts with --backup-start-time.
        #[arg(long, conflicts_with = "backup_start_time")]
        clear_backup_start_time: bool,
    },
}

impl BackupConfigCommands {
    pub fn is_write(&self) -> bool {
        match self {
            BackupConfigCommands::Get { .. } => false,
            BackupConfigCommands::Update { .. } => true,
        }
    }
}

pub async fn run(client: &CloudClient, command: BackupCommands, json: bool) -> CloudResult<()> {
    match command {
        BackupCommands::List { service } => {
            backup_list(client, &service.resolve(client).await?, json).await
        }
        BackupCommands::Get { service, backup_id } => {
            backup_get(client, &service.resolve(client).await?, &backup_id, json).await
        }
        BackupCommands::Bucket(command) => run_bucket(client, command, json).await,
    }
}

async fn run_bucket(
    client: &CloudClient,
    command: BackupBucketCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        BackupBucketCommands::Get { service } => {
            backup_bucket_get(client, &service.resolve(client).await?, json).await
        }
        BackupBucketCommands::Create {
            service,
            config_file,
        } => {
            let request =
                build_backup_bucket_create_request(read_config_value(&config_file)?, &config_file)?;
            backup_bucket_create(client, &service.resolve(client).await?, request, json).await
        }
        BackupBucketCommands::Update {
            service,
            config_file,
        } => {
            let request =
                build_backup_bucket_update_request(read_config_value(&config_file)?, &config_file)?;
            backup_bucket_update(client, &service.resolve(client).await?, request, json).await
        }
        BackupBucketCommands::Delete { service } => {
            backup_bucket_delete(client, &service.resolve(client).await?, json).await
        }
    }
}

pub async fn run_config(
    client: &CloudClient,
    command: BackupConfigCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        BackupConfigCommands::Get { service } => {
            backup_config_get(client, &service.resolve(client).await?, json).await
        }
        BackupConfigCommands::Update {
            service,
            backup_period_hours,
            backup_retention_period_hours,
            backup_start_time,
            clear_backup_start_time,
        } => {
            let options = BackupConfigUpdateOptions {
                backup_period_hours,
                backup_retention_period_hours,
                backup_start_time,
                clear_backup_start_time,
            };
            backup_config_update(client, &service.resolve(client).await?, options, json).await
        }
    }
}

#[derive(Default)]
struct BackupConfigUpdateOptions {
    backup_period_hours: Option<u32>,
    backup_retention_period_hours: Option<u32>,
    backup_start_time: Option<String>,
    clear_backup_start_time: bool,
}

fn parse_backup_start_time(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let valid_syntax = bytes.len() == 5
        && bytes[0].is_ascii_digit()
        && bytes[1].is_ascii_digit()
        && bytes[2] == b':'
        && bytes[3] == b'0'
        && bytes[4] == b'0';
    let valid_hour = valid_syntax && (bytes[0] - b'0') * 10 + (bytes[1] - b'0') <= 23;

    if !valid_hour {
        return Err(format!(
            "invalid backup start time '{}': expected HH:00 with HH from 00 to 23",
            value
        ));
    }

    Ok(value.to_string())
}

fn build_backup_config_update_request(
    options: &BackupConfigUpdateOptions,
) -> CloudResult<BackupConfigurationPatchRequest> {
    if options.backup_start_time.is_some() && options.clear_backup_start_time {
        return Err(CloudError::usage(
            "--backup-start-time and --clear-backup-start-time cannot be used together",
        ));
    }

    if options.backup_start_time.is_some()
        && matches!(options.backup_period_hours, Some(period) if period != 24 && period != 48)
    {
        return Err(CloudError::usage(
            "--backup-period-hours must be 24 or 48 when --backup-start-time is set",
        ));
    }

    // Send explicit `null` (`Some(None)`) when clearing; the API clears start time before validating the period.
    let backup_start_time = match (&options.backup_start_time, options.clear_backup_start_time) {
        (Some(time), _) => Some(Some(time.clone())),
        (None, true) => Some(None),
        (None, false) => None,
    };

    Ok(BackupConfigurationPatchRequest {
        backup_period_in_hours: options.backup_period_hours.map(f64::from),
        backup_retention_period_in_hours: options.backup_retention_period_hours.map(f64::from),
        backup_start_time,
    })
}

/// Pre-check the stored period when setting `--backup-start-time` without `--backup-period-hours`:
/// the API validates against the stored period and returns an opaque `BAD_REQUEST` if it isn't 24 or 48.
fn check_stored_period_allows_start_time(stored_period_hours: Option<f64>) -> CloudResult<()> {
    match stored_period_hours {
        Some(period) if period != 24.0 && period != 48.0 => Err(CloudError::new(format!(
            "the stored backup period is {period} hours, but --backup-start-time requires 24 or \
             48. Pass --backup-period-hours 24 or --backup-period-hours 48 in the same call."
        ))),
        _ => Ok(()),
    }
}

fn bucket_provider<'a>(value: &'a Value, source: &str) -> CloudResult<&'a str> {
    value
        .as_object()
        .ok_or_else(|| {
            CloudError::usage(format!(
                "invalid request body in config {source}: expected a JSON object"
            ))
        })?
        .get("bucketProvider")
        .ok_or_else(|| {
            CloudError::usage(format!(
                "invalid request body in config {source}: missing field `bucketProvider`"
            ))
        })?
        .as_str()
        .ok_or_else(|| {
            CloudError::usage(format!(
                "invalid request body in config {source}: `bucketProvider` must be a string"
            ))
        })
}

fn unsupported_bucket_provider(source: &str, provider: &str) -> CloudError {
    CloudError::usage(format!(
        "invalid request body in config {source}: unsupported `bucketProvider` {provider:?}; expected AWS, GCP, or AZURE"
    ))
}

fn build_backup_bucket_create_request(
    value: Value,
    source: &str,
) -> CloudResult<BackupBucketPostRequest> {
    match bucket_provider(&value, source)? {
        "AWS" => deserialize_strict_config::<AwsBackupBucketPostRequestV1>(value, source)
            .map(BackupBucketPostRequest::AwsBackupBucketPostRequestV1),
        "GCP" => deserialize_strict_config::<GcpBackupBucketPostRequestV1>(value, source)
            .map(BackupBucketPostRequest::GcpBackupBucketPostRequestV1),
        "AZURE" => deserialize_strict_config::<AzureBackupBucketPostRequestV1>(value, source)
            .map(BackupBucketPostRequest::AzureBackupBucketPostRequestV1),
        provider => Err(unsupported_bucket_provider(source, provider)),
    }
}

fn build_backup_bucket_update_request(
    value: Value,
    source: &str,
) -> CloudResult<BackupBucketPatchRequest> {
    match bucket_provider(&value, source)? {
        "AWS" => deserialize_strict_config::<AwsBackupBucketPatchRequestV1>(value, source)
            .map(BackupBucketPatchRequest::AwsBackupBucketPatchRequestV1),
        "GCP" => deserialize_strict_config::<GcpBackupBucketPatchRequestV1>(value, source)
            .map(BackupBucketPatchRequest::GcpBackupBucketPatchRequestV1),
        "AZURE" => deserialize_strict_config::<AzureBackupBucketPatchRequestV1>(value, source)
            .map(BackupBucketPatchRequest::AzureBackupBucketPatchRequestV1),
        provider => Err(unsupported_bucket_provider(source, provider)),
    }
}

async fn backup_list(client: &CloudClient, service_id: &str, json: bool) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let backups = client.list_backups(&org_id, service_id).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&backups)?);
    } else {
        if backups.is_empty() {
            println!("No backups found");
            return Ok(());
        }
        #[derive(Tabled)]
        struct Row {
            #[tabled(rename = "ID")]
            id: String,
            #[tabled(rename = "Status")]
            status: String,
            #[tabled(rename = "Size")]
            size: String,
            #[tabled(rename = "Created")]
            created: String,
        }
        let rows: Vec<Row> = backups
            .into_iter()
            .map(|backup| Row {
                id: or_absent(backup.id),
                status: or_absent(backup.status.as_ref()),
                size: or_absent(backup.size_in_bytes.map(format_bytes)),
                created: format_backup_created(backup.started_at),
            })
            .collect();
        println!("{}", Table::new(rows).with(Style::markdown()));
    }
    Ok(())
}

async fn backup_get(
    client: &CloudClient,
    service_id: &str,
    backup_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let backup = client.get_backup(&org_id, service_id, backup_id).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&backup)?);
    } else {
        print_human(&backup)?;
    }
    Ok(())
}

async fn backup_bucket_get(client: &CloudClient, service_id: &str, json: bool) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let bucket = client.get_backup_bucket(&org_id, service_id).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&bucket)?);
    } else {
        print_human(&bucket)?;
    }
    Ok(())
}

async fn backup_bucket_create(
    client: &CloudClient,
    service_id: &str,
    request: BackupBucketPostRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let bucket = client
        .create_backup_bucket(&org_id, service_id, &request)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&bucket)?);
    } else {
        print_human(&bucket)?;
    }
    Ok(())
}

async fn backup_bucket_update(
    client: &CloudClient,
    service_id: &str,
    request: BackupBucketPatchRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let bucket = client
        .update_backup_bucket(&org_id, service_id, &request)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&bucket)?);
    } else {
        print_human(&bucket)?;
    }
    Ok(())
}

async fn backup_bucket_delete(
    client: &CloudClient,
    service_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let response = client.delete_backup_bucket(&org_id, service_id).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else {
        println!("Backup bucket deleted for service {service_id}");
    }
    Ok(())
}

async fn backup_config_get(client: &CloudClient, service_id: &str, json: bool) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let config = client.get_backup_config(&org_id, service_id).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&config)?);
    } else {
        print_human(&config)?;
    }
    Ok(())
}

async fn backup_config_update(
    client: &CloudClient,
    service_id: &str,
    options: BackupConfigUpdateOptions,
    json: bool,
) -> CloudResult<()> {
    let request = build_backup_config_update_request(&options)?;
    let org_id = resolve_org_id(client).await?;

    // Only check the stored period when setting a start time, not when clearing it.
    if matches!(request.backup_start_time, Some(Some(_)))
        && request.backup_period_in_hours.is_none()
    {
        let stored = client.get_backup_config(&org_id, service_id).await?;
        check_stored_period_allows_start_time(stored.backup_period_in_hours)?;
    }

    let config = client
        .update_backup_config(&org_id, service_id, &request)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&config)?);
    } else {
        println!("Backup configuration updated for service {}", service_id);
        println!(
            "  Backup period: {} hours",
            or_absent(config.backup_period_in_hours)
        );
        println!(
            "  Retention: {} hours",
            or_absent(config.backup_retention_period_in_hours)
        );
        println!(
            "  Start time: {}",
            or_absent(config.backup_start_time.as_deref())
        );
    }
    Ok(())
}

fn format_bytes(bytes: f64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;

    if bytes >= GB {
        format!("{:.2} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes / MB)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes / KB)
    } else {
        format!("{} B", bytes)
    }
}

fn format_backup_created(value: Option<jiff::Timestamp>) -> String {
    or_absent(value.map(crate::cloud::shared::format_rfc3339))
}

impl CloudClient {
    /// One page of the service's snapshots.
    async fn list_snapshots_page(
        &self,
        org_id: &str,
        service_id: &str,
        limit: Option<i64>,
        cursor: Option<&str>,
    ) -> CloudResult<Page<clickhouse_cloud_api::models::Snapshot>> {
        let response = self
            .api()
            .snapshot_get_list(org_id, service_id, limit, cursor)
            .await
            .map_err(|error| {
                self.convert_error_for_resource(
                    error,
                    ResourceLookup::in_org(ResourceKind::Service, service_id, org_id),
                )
            })?;
        Page::from_response(response)
    }

    /// Every snapshot of the service, read across pages of `limit` records.
    pub async fn list_snapshots(
        &self,
        org_id: &str,
        service_id: &str,
        limit: Option<i64>,
    ) -> CloudResult<Vec<clickhouse_cloud_api::models::Snapshot>> {
        Self::collect_cursor_pages("snapshot", |cursor| async move {
            self.api()
                .snapshot_get_list(org_id, service_id, limit, cursor.as_deref())
                .await
                .map_err(|error| {
                    self.convert_error_for_resource(
                        error,
                        ResourceLookup::in_org(ResourceKind::Service, service_id, org_id),
                    )
                })
        })
        .await
    }
    pub async fn get_snapshot(
        &self,
        org_id: &str,
        service_id: &str,
        snapshot_id: &str,
    ) -> CloudResult<clickhouse_cloud_api::models::Snapshot> {
        let response = self
            .request_in_service(
                ResourceLookup::in_service(ResourceKind::Snapshot, snapshot_id, org_id, service_id),
                self.api().snapshot_get(org_id, service_id, snapshot_id),
            )
            .await?;
        Self::unwrap_response(response)
    }
    pub async fn get_snapshot_config(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> CloudResult<clickhouse_cloud_api::models::SnapshotConfiguration> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api().snapshot_configuration_get(org_id, service_id),
            )
            .await?;
        Self::unwrap_response(response)
    }
    pub async fn update_snapshot_config(
        &self,
        org_id: &str,
        service_id: &str,
        request: &clickhouse_cloud_api::models::SnapshotConfigurationPatchRequest,
    ) -> CloudResult<clickhouse_cloud_api::models::SnapshotConfiguration> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api()
                    .snapshot_configuration_update(org_id, service_id, request),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn list_backups(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> crate::cloud::client::Result<Vec<clickhouse_cloud_api::models::Backup>> {
        let response = self
            .api()
            .backup_get_list(org_id, service_id)
            .await
            .map_err(|error| {
                self.convert_error_for_resource(
                    error,
                    ResourceLookup::in_org(ResourceKind::Service, service_id, org_id),
                )
            })?;
        Self::unwrap_response(response)
    }

    pub async fn get_backup(
        &self,
        org_id: &str,
        service_id: &str,
        backup_id: &str,
    ) -> crate::cloud::client::Result<clickhouse_cloud_api::models::Backup> {
        let response = self
            .request_in_service(
                ResourceLookup::in_service(ResourceKind::Backup, backup_id, org_id, service_id),
                self.api().backup_get(org_id, service_id, backup_id),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn get_backup_bucket(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> crate::cloud::client::Result<BackupBucket> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api().backup_bucket_get(org_id, service_id),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn create_backup_bucket(
        &self,
        org_id: &str,
        service_id: &str,
        request: &BackupBucketPostRequest,
    ) -> crate::cloud::client::Result<BackupBucket> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api().backup_bucket_create(org_id, service_id, request),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn update_backup_bucket(
        &self,
        org_id: &str,
        service_id: &str,
        request: &BackupBucketPatchRequest,
    ) -> crate::cloud::client::Result<BackupBucket> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api().backup_bucket_update(org_id, service_id, request),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn delete_backup_bucket(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> crate::cloud::client::Result<DeleteResponse> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api().backup_bucket_delete(org_id, service_id),
            )
            .await?;
        Ok(DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }

    pub async fn get_backup_config(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> crate::cloud::client::Result<clickhouse_cloud_api::models::BackupConfiguration> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api().backup_configuration_get(org_id, service_id),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn update_backup_config(
        &self,
        org_id: &str,
        service_id: &str,
        request: &BackupConfigurationPatchRequest,
    ) -> crate::cloud::client::Result<clickhouse_cloud_api::models::BackupConfiguration> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api()
                    .backup_configuration_update(org_id, service_id, request),
            )
            .await?;
        Self::unwrap_response(response)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn snapshot_parsing_classifies_reads_and_updates() {
        for (args, write) in [
            (vec!["list"], false),
            (
                vec![
                    "get",
                    "--clickhouse",
                    "analytics",
                    "--snapshot-id",
                    "snap-1",
                ],
                false,
            ),
            (vec!["config", "get"], false),
            (vec!["config", "update", "--enabled", "false"], true),
            (
                vec![
                    "config",
                    "update",
                    "--clickhouse",
                    "svc-1",
                    "--enabled",
                    "true",
                    "--gap",
                    "30",
                    "--time-frame",
                    "1440",
                ],
                true,
            ),
        ] {
            let mut full = vec!["chctl", "cloud", "clickhouse", "snapshot"];
            full.extend(args);
            let cli = Cli::try_parse_from(full).unwrap();
            let Commands::Cloud(cloud) = cli.command else {
                panic!("cloud");
            };
            assert_eq!(cloud.command.is_write_command(), write);
            if let crate::cloud::cli::CloudCommands::Service {
                command:
                    crate::cloud::services::ServiceCommands::Snapshot {
                        command:
                            SnapshotCommands::Config(SnapshotConfigCommands::Update { options, .. }),
                    },
            } = cloud.command
            {
                assert_eq!(options.enabled, Some(options.gap.is_some()));
                if options.gap.is_some() {
                    assert_eq!(options.gap, Some(30));
                    assert_eq!(options.time_frame, Some(1440));
                }
            }
        }
        for flags in [vec![], vec!["--gap", "30"], vec!["--time-frame", "1440"]] {
            let mut full = vec![
                "chctl",
                "cloud",
                "clickhouse",
                "snapshot",
                "config",
                "update",
            ];
            full.extend(flags);
            assert_eq!(
                Cli::try_parse_from(full).err().unwrap().kind(),
                clap::error::ErrorKind::MissingRequiredArgument
            );
        }
    }

    #[test]
    fn snapshot_config_builder_preserves_partial_and_complete_updates() {
        let minimal = build_snapshot_config_update_request(&SnapshotConfigUpdateOptions {
            enabled: Some(false),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(minimal.enabled, Some(false));
        assert!(minimal.gap.is_none());
        assert!(minimal.time_frame.is_none());
        assert_eq!(
            serde_json::to_value(minimal).unwrap(),
            serde_json::json!({"enabled": false})
        );
        for (gap, time_frame) in [(30, 1440), (60, 2880)] {
            let maximal = build_snapshot_config_update_request(&SnapshotConfigUpdateOptions {
                enabled: Some(true),
                gap: Some(gap),
                time_frame: Some(time_frame),
            })
            .unwrap();
            assert_eq!(maximal.enabled, Some(true));
            assert_eq!(maximal.gap, Some(f64::from(gap)));
            assert_eq!(maximal.time_frame, Some(f64::from(time_frame)));
        }
        let pair_only = build_snapshot_config_update_request(&SnapshotConfigUpdateOptions {
            gap: Some(60),
            time_frame: Some(2880),
            ..Default::default()
        })
        .unwrap();
        assert!(pair_only.enabled.is_none());
        assert!(
            build_snapshot_config_update_request(&SnapshotConfigUpdateOptions::default()).is_err()
        );
        assert!(
            build_snapshot_config_update_request(&SnapshotConfigUpdateOptions {
                gap: Some(30),
                ..Default::default()
            })
            .is_err()
        );
    }

    #[test]
    fn primary_json_file_argument_contract() {
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "backup", "bucket", "create"],
            "config_file",
            &["config-file", "config"],
        );
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "backup", "bucket", "update"],
            "config_file",
            &["config-file", "config"],
        );
    }

    use super::*;
    use crate::cli::{Cli, Commands};
    use clap::Parser;

    fn parse_backup(args: &[&str]) -> BackupCommands {
        let cli = Cli::try_parse_from(args).expect("parse");
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud command");
        };
        crate::cloud::cli::tests::assert_org_selector(&cloud, args);
        let crate::cloud::cli::CloudCommands::Backup { command } = cloud.command else {
            panic!("expected backup command");
        };
        command
    }

    #[test]
    fn the_service_flag_is_optional_except_on_bucket_delete_and_ids_are_flags() {
        let BackupCommands::List { service } =
            parse_backup(&["clickhousectl", "cloud", "backup", "list"])
        else {
            panic!("expected backup list");
        };
        assert!(service.clickhouse.is_none());
        let BackupCommands::Get { service, backup_id } = parse_backup(&[
            "clickhousectl",
            "cloud",
            "backup",
            "get",
            "--backup-id",
            "bk-1",
            "--clickhouse",
            "analytics",
            "--org",
            "acme",
        ]) else {
            panic!("expected backup get");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("analytics"));
        assert_eq!(backup_id, "bk-1");
        let BackupCommands::Bucket(BackupBucketCommands::Delete { service }) = parse_backup(&[
            "clickhousectl",
            "cloud",
            "backup",
            "bucket",
            "delete",
            "--clickhouse",
            "svc-1",
        ]) else {
            panic!("expected backup bucket delete");
        };
        assert_eq!(service.clickhouse, "svc-1");
        for (args, kind) in [
            (
                vec!["backup", "bucket", "delete"],
                clap::error::ErrorKind::MissingRequiredArgument,
            ),
            (
                vec!["backup", "get"],
                clap::error::ErrorKind::MissingRequiredArgument,
            ),
            (
                vec!["clickhouse", "snapshot", "get"],
                clap::error::ErrorKind::MissingRequiredArgument,
            ),
        ] {
            let argv = ["clickhousectl", "cloud"]
                .into_iter()
                .chain(args.iter().copied());
            assert_eq!(
                Cli::try_parse_from(argv).err().unwrap().kind(),
                kind,
                "{args:?}"
            );
        }
    }

    fn parse_backup_config(args: &[&str]) -> BackupConfigCommands {
        let cli = Cli::try_parse_from(args).expect("parse");
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud command");
        };
        crate::cloud::cli::tests::assert_org_selector(&cloud, args);
        let crate::cloud::cli::CloudCommands::Service { command } = cloud.command else {
            panic!("expected service command");
        };
        let crate::cloud::cli::ServiceCommands::BackupConfig { command } = command else {
            panic!("expected backup-config command");
        };
        command
    }

    #[test]
    fn rejects_backup_config_update_without_changes() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "backup-config",
            "update",
        ])
        .err()
        .expect("empty backup configuration update should be rejected");

        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
    }

    #[test]
    fn formats_backup_created_as_utc_with_subseconds_and_missing_values() {
        let offset = "2026-09-15T10:34:56+02:00"
            .parse::<jiff::Timestamp>()
            .unwrap();
        assert_eq!(format_backup_created(Some(offset)), "2026-09-15T08:34:56Z");

        let subsecond = "2026-09-15T08:34:56.123Z"
            .parse::<jiff::Timestamp>()
            .unwrap();
        assert_eq!(
            format_backup_created(Some(subsecond)),
            "2026-09-15T08:34:56.123Z"
        );
        assert_eq!(format_backup_created(None), "-");
    }

    #[test]
    fn parses_hourly_backup_start_time_boundaries() {
        for value in ["00:00", "02:00", "23:00"] {
            assert_eq!(parse_backup_start_time(value).unwrap(), value);
        }
    }

    #[test]
    fn rejects_non_hourly_or_out_of_range_backup_start_times() {
        for value in ["2:00", "02:30", "24:00", "25:00", "02:000", "aa:00"] {
            let error = parse_backup_start_time(value).unwrap_err();
            assert!(error.contains(&format!("'{value}'")), "{value}: {error}");
            assert!(error.contains("HH:00"), "{value}: {error}");
        }

        let result = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "backup-config",
            "update",
            "--backup-start-time",
            "02:30",
        ]);

        match result {
            Ok(_) => panic!("expected invalid backup start time to be rejected"),
            Err(error) => {
                assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
                assert!(error.to_string().contains("'02:30'"), "{error}");
            }
        }
    }

    #[test]
    fn backup_write_classification_is_exhaustive() {
        let backup = |args: &[&str]| {
            let argv: Vec<_> = ["clickhousectl", "cloud", "backup"]
                .into_iter()
                .chain(args.iter().copied())
                .collect();
            parse_backup(&argv).is_write()
        };
        let config = |args: &[&str]| {
            let argv: Vec<_> = ["clickhousectl", "cloud", "clickhouse", "backup-config"]
                .into_iter()
                .chain(args.iter().copied())
                .collect();
            parse_backup_config(&argv).is_write()
        };
        assert!(!backup(&["list"]));
        assert!(!backup(&["get", "--backup-id", "backup-1"]));
        assert!(!config(&["get"]));
        assert!(config(&["update", "--backup-retention-period-hours", "0"]));
        assert!(!backup(&["bucket", "get"]));
        for action in ["create", "update"] {
            assert!(backup(&["bucket", action, "--file", "bucket.json"]));
        }
        assert!(backup(&["bucket", "delete", "--clickhouse", "svc-1"]));
    }

    #[test]
    fn builds_all_backup_bucket_create_variants() {
        let cases = [
            serde_json::json!({
                "bucketProvider": "AWS",
                "bucketPath": "s3://backups/prefix",
                "iamRoleArn": "arn:aws:iam::123456789012:role/backups",
                "iamRoleSessionName": "clickhouse-cloud",
                "iamRoleExternalId": "trust-policy-id",
            }),
            serde_json::json!({
                "bucketProvider": "GCP",
                "bucketPath": "gs://backups/prefix",
                "accessKeyId": "gcp-access-key",
                "secretAccessKey": "gcp-secret-key",
            }),
            serde_json::json!({
                "bucketProvider": "AZURE",
                "containerName": "backups",
                "connectionString": "DefaultEndpointsProtocol=https;AccountName=account",
            }),
        ];

        for expected in cases {
            let request =
                build_backup_bucket_create_request(expected.clone(), "test input").unwrap();
            assert_eq!(serde_json::to_value(request).unwrap(), expected);
        }
    }

    #[test]
    fn builds_all_backup_bucket_update_variants() {
        let cases = [
            serde_json::json!({
                "bucketProvider": "AWS",
                "bucketPath": "s3://backups/new-prefix",
                "iamRoleArn": "arn:aws:iam::123456789012:role/backups",
            }),
            serde_json::json!({
                "bucketProvider": "AWS",
                "bucketPath": "s3://backups/new-prefix",
                "iamRoleArn": "arn:aws:iam::123456789012:role/backups",
                "iamRoleSessionName": "rotated-session",
                "iamRoleExternalId": "rotated-external-id",
            }),
            serde_json::json!({
                "bucketProvider": "GCP",
                "bucketPath": "gs://backups/new-prefix",
                "accessKeyId": "new-gcp-access-key",
                "secretAccessKey": "new-gcp-secret-key",
            }),
            serde_json::json!({
                "bucketProvider": "AZURE",
                "containerName": "new-backups",
                "connectionString": "DefaultEndpointsProtocol=https;AccountName=new-account",
            }),
        ];

        for expected in cases {
            let request =
                build_backup_bucket_update_request(expected.clone(), "test input").unwrap();
            assert_eq!(serde_json::to_value(request).unwrap(), expected);
        }
    }

    #[test]
    fn backup_bucket_create_requires_every_provider_field() {
        let cases = [
            serde_json::json!({
                "bucketProvider": "AWS",
                "bucketPath": "s3://backups",
                "iamRoleArn": "arn:aws:iam::123456789012:role/backups",
            }),
            serde_json::json!({
                "bucketProvider": "GCP",
                "bucketPath": "gs://backups",
                "accessKeyId": "key",
            }),
            serde_json::json!({
                "bucketProvider": "AZURE",
                "containerName": "backups",
            }),
        ];

        for value in cases {
            assert!(build_backup_bucket_create_request(value, "test input").is_err());
        }
    }

    #[test]
    fn aws_backup_bucket_external_id_preserves_update_states_and_unknown_field_checks() {
        let base = serde_json::json!({
            "bucketProvider": "AWS", "bucketPath": "s3://backups",
            "iamRoleArn": "arn:aws:iam::123:role/backups"
        });
        for external_id in [
            None,
            Some(serde_json::json!("trust-policy-id")),
            Some(Value::Null),
        ] {
            let mut wire = base.clone();
            if let Some(value) = external_id {
                wire["iamRoleExternalId"] = value;
            }
            let request = build_backup_bucket_update_request(wire.clone(), "test input").unwrap();
            assert_eq!(serde_json::to_value(request).unwrap(), wire);
        }
        for invalid in [serde_json::json!(42), serde_json::json!({"value": "id"})] {
            let mut wire = base.clone();
            wire["iamRoleExternalId"] = invalid;
            assert!(build_backup_bucket_update_request(wire, "test input").is_err());
        }
        let mut unknown = base;
        unknown["iamRoleExternalIdTypo"] = serde_json::json!("id");
        assert!(build_backup_bucket_update_request(unknown, "test input").is_err());
    }

    #[test]
    fn backup_bucket_input_rejects_unknown_providers_and_fields() {
        let unknown_provider = build_backup_bucket_create_request(
            serde_json::json!({"bucketProvider": "S3"}),
            "test input",
        )
        .unwrap_err();
        for identifier in ["\"S3\"", "bucketProvider", "AWS", "GCP", "AZURE"] {
            assert!(
                unknown_provider.message.contains(identifier),
                "{unknown_provider}"
            );
        }

        let contradictory_field = build_backup_bucket_update_request(
            serde_json::json!({
                "bucketProvider": "AZURE",
                "containerName": "backups",
                "connectionString": "secret",
                "bucketPath": "s3://wrong-provider",
            }),
            "test input",
        )
        .unwrap_err();
        assert!(contradictory_field.message.contains("bucketPath"));
    }

    #[test]
    fn build_backup_config_update_request_sends_exact_bodies_or_names_the_conflict() {
        let options =
            |period: Option<u32>, start: Option<&str>, clear: bool| BackupConfigUpdateOptions {
                backup_period_hours: period,
                backup_retention_period_hours: None,
                backup_start_time: start.map(str::to_owned),
                clear_backup_start_time: clear,
            };
        let maximal = BackupConfigUpdateOptions {
            backup_retention_period_hours: Some(336),
            ..options(Some(48), Some("03:00"), false)
        };
        let cases: Vec<(
            BackupConfigUpdateOptions,
            Result<serde_json::Value, Vec<&str>>,
        )> = vec![
            (options(None, None, false), Ok(serde_json::json!({}))),
            (
                maximal,
                Ok(serde_json::json!({
                    "backupPeriodInHours": 48.0,
                    "backupRetentionPeriodInHours": 336.0,
                    "backupStartTime": "03:00"
                })),
            ),
            (
                options(None, Some("03:00"), false),
                Ok(serde_json::json!({"backupStartTime": "03:00"})),
            ),
            (
                options(Some(24), Some("03:00"), false),
                Ok(serde_json::json!({"backupPeriodInHours": 24.0, "backupStartTime": "03:00"})),
            ),
            (
                options(Some(12), None, false),
                Ok(serde_json::json!({"backupPeriodInHours": 12.0})),
            ),
            (
                options(None, None, true),
                Ok(serde_json::json!({"backupStartTime": null})),
            ),
            (
                options(Some(12), None, true),
                Ok(serde_json::json!({"backupPeriodInHours": 12.0, "backupStartTime": null})),
            ),
            (
                options(Some(12), Some("03:00"), false),
                Err(vec!["--backup-period-hours", "--backup-start-time"]),
            ),
            (
                options(None, Some("03:00"), true),
                Err(vec!["--backup-start-time", "--clear-backup-start-time"]),
            ),
        ];
        for (options, expected) in cases {
            let actual = build_backup_config_update_request(&options)
                .map(|request| serde_json::to_value(request).unwrap())
                .map_err(|error| {
                    let flags = [
                        "--backup-period-hours",
                        "--backup-start-time",
                        "--clear-backup-start-time",
                    ];
                    flags
                        .into_iter()
                        .filter(|flag| {
                            error
                                .message
                                .split(|c: char| c.is_whitespace() || c == ',' || c == '.')
                                .any(|token| token == *flag)
                        })
                        .collect::<Vec<_>>()
                });
            assert_eq!(
                actual,
                expected,
                "period {:?}, start {:?}, clear {}",
                options.backup_period_hours,
                options.backup_start_time,
                options.clear_backup_start_time
            );
        }
    }

    #[test]
    fn stored_period_check_allows_24_48_or_absent_and_names_the_flag_otherwise() {
        for stored in [Some(24.0), Some(48.0), None] {
            check_stored_period_allows_start_time(stored).unwrap();
        }
        for (stored, shown) in [(12.0, " 12 "), (12.5, " 12.5 ")] {
            let error = check_stored_period_allows_start_time(Some(stored)).unwrap_err();
            for identifier in [
                shown,
                "--backup-start-time",
                "--backup-period-hours 24",
                "--backup-period-hours 48",
            ] {
                assert!(error.message.contains(identifier), "{error}");
            }
        }
    }

    #[test]
    fn parses_clear_backup_start_time() {
        let cli = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "backup-config",
            "update",
            "--clear-backup-start-time",
            "--backup-period-hours",
            "12",
        ])
        .unwrap();
        let Commands::Cloud(args) = cli.command else {
            panic!("expected cloud command");
        };
        let crate::cloud::cli::CloudCommands::Service { command } = args.command else {
            panic!("expected service command");
        };
        let crate::cloud::cli::ServiceCommands::BackupConfig { command } = command else {
            panic!("expected backup-config command");
        };
        let crate::cloud::backups::BackupConfigCommands::Update {
            backup_period_hours,
            backup_start_time,
            clear_backup_start_time,
            ..
        } = command
        else {
            panic!("expected backup-config update");
        };
        assert_eq!(backup_period_hours, Some(12));
        assert!(backup_start_time.is_none());
        assert!(clear_backup_start_time);
    }

    #[test]
    fn rejects_setting_and_clearing_the_start_time_together() {
        let error = Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "backup-config",
            "update",
            "--backup-start-time",
            "02:00",
            "--clear-backup-start-time",
        ])
        .err()
        .expect("conflicting flags should be rejected");

        assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
        let message = error.to_string();
        assert!(message.contains("--clear-backup-start-time"), "{message}");
        assert!(message.contains("--backup-start-time <"), "{message}");
    }
}
