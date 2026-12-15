use super::permissions::{CLICKHOUSE_BY_NAME, Conditional, Declaration as Permission};
use clickhouse_cloud_api::meta::operations as op;

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("udf list", &[&op::UDF_LIST]),
    Permission::api("udf get", &[&op::UDF_GET])
        .when(&[Conditional::flag("version", &[&op::UDF_VERSION_LIST])]),
    Permission::api(
        "udf create",
        &[&op::UDF_UPLOAD_SESSION_CREATE, &op::UDF_CREATE],
    )
    .when(&[Conditional::flag(
        "wait",
        &[&op::UDF_GET, &op::UDF_VERSION_LIST],
    )]),
    Permission::api(
        "udf deploy",
        &[
            &op::INSTANCE_GET,
            &op::UDF_GET,
            &op::UDF_UPLOAD_SESSION_CREATE,
            &op::UDF_ATTACH,
            &op::UDF_ATTACHMENT_GET,
        ],
    )
    .when(&[
        Conditional::new("If the UDF does not exist", &[&op::UDF_CREATE]),
        Conditional::new("If the UDF exists", &[&op::UDF_VERSION_CREATE]),
        Conditional::new(
            "If a newer version appears during the build",
            &[&op::UDF_VERSION_LIST],
        ),
        Conditional::new("Without --no-wake", &[&op::INSTANCE_STATE_UPDATE]),
        CLICKHOUSE_BY_NAME,
    ]),
    Permission::api("udf delete", &[&op::UDF_DELETE]),
    Permission::api("udf attach", &[&op::UDF_ATTACH]).when(&[
        Conditional::flag("wake", &[&op::INSTANCE_STATE_UPDATE, &op::INSTANCE_GET]),
        Conditional::flag("wait", &[&op::UDF_ATTACHMENT_GET]),
        CLICKHOUSE_BY_NAME,
    ]),
    Permission::api("udf detach", &[&op::UDF_DETACH]).when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("udf attachment list", &[&op::UDF_ATTACHMENT_LIST]),
    Permission::api("udf attachment get", &[&op::UDF_ATTACHMENT_GET]).when(&[CLICKHOUSE_BY_NAME]),
    Permission::api("udf version list", &[&op::UDF_VERSION_LIST]),
    Permission::api(
        "udf version create",
        &[&op::UDF_UPLOAD_SESSION_CREATE, &op::UDF_VERSION_CREATE],
    )
    .when(&[Conditional::flag(
        "wait",
        &[&op::UDF_GET, &op::UDF_VERSION_LIST],
    )]),
    Permission::api("udf version delete", &[&op::UDF_VERSION_DELETE]),
];

use crate::cloud::client::{
    CloudClient, CloudError, CloudErrorKind, ResourceKind, ResourceLookup, Result as CloudResult,
};
use crate::cloud::config::{deserialize_strict_config, read_config_value};
use crate::cloud::output::{
    CloudErrorCode, CloudErrorDetail, NextStep, json_with_next, or_absent, print_human,
};
use crate::cloud::selectors::ClickHouseSelector;
use crate::cloud::shared::resolve_org_id;
use crate::cloud::types::DeleteResponse;
use crate::cloud::wait::{
    Completion, Outcome, Subject, WAIT_TIMEOUT_HELP, WAIT_TRIGGER, Wait, WaitArgs, WaitTimeout,
    Waiter, wait_for, wait_timeout_parser, wait_trigger_group,
};
use crate::failure::{ApiFailure, FailureKind};
use crate::udf::{self, DEFINITION_FILE, SourceEntry, UdfDirArg, UdfInputError, UdfRuntimeKind};
use clap::{Args, Subcommand};
use clickhouse_cloud_api::models::*;
use serde::Serialize;
use serde_json::Value;
use std::cell::RefCell;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use tabled::{Table, Tabled, settings::Style};

#[derive(Args)]
pub struct UdfArgs {
    #[command(subcommand)]
    command: UdfCommands,
}

/// Both `cloud udf create` forms; clap would otherwise derive one line that
/// puts --name after the `--file`/`--artifact` flags it conflicts with.
const CREATE_USAGE: &str = "clickhousectl cloud udf create [OPTIONS] --name <NAME>
       clickhousectl cloud udf create [OPTIONS] --file <PATH> --artifact <PATH>";

#[cfg(unix)]
const UDF_DEPLOY_AFTER_HELP: &str = "CONTEXT FOR AGENTS:\n  Creates the UDF, or a new version when the name exists, from <project root>/clickhouse/udfs/NAME/ (or --dir PATH).\n  Waits for the build, attaches that exact version, then waits until it is deployed, all within --wait-timeout.\n  The service is checked first: an unknown or stopped one, or an idle one with --no-wake, fails before any upload.\n  Otherwise an idle service is woken when attaching.\n  Typical flow: `local udf deploy NAME` to test locally, then `cloud udf deploy --udf NAME --clickhouse <ID_OR_NAME>`.";

#[cfg(not(unix))]
const UDF_DEPLOY_AFTER_HELP: &str = "CONTEXT FOR AGENTS:\n  Creates the UDF, or a new version when the name exists, from <project root>/clickhouse/udfs/NAME/ (or --dir PATH).\n  Waits for the build, attaches that exact version, then waits until it is deployed, all within --wait-timeout.\n  The service is checked first: an unknown or stopped one, or an idle one with --no-wake, fails before any upload.\n  Otherwise an idle service is woken when attaching.\n  Typical flow: `cloud udf deploy --udf NAME --clickhouse <ID_OR_NAME>`.";

#[derive(Subcommand)]
pub enum UdfCommands {
    /// List UDFs
    List(UdfPageArgs),
    /// Get UDF details
    Get {
        #[command(flatten)]
        name: UdfNameArgs,
        /// UDF version number; omit for the latest
        #[arg(long, value_parser = clap::value_parser!(i64).range(1..))]
        version: Option<i64>,
    },
    /// Create a UDF
    #[command(
        override_usage = CREATE_USAGE,
        after_help = "CONTEXT FOR AGENTS:\n  NAME/ must hold udf.json, the definition; symbolic links are rejected before any upload.\n  python3.11 archives need main.py at the root; native ones ship only amd64/main and arm64/main.\n  Returns while the build runs: pass --wait, or poll `next` until status is `ready` or `error`.",
        mut_arg("wait", |arg| arg.help("Wait until the build is ready (progress on stderr)"))
    )]
    Create(UdfCreateArgs),
    /// Deploy a UDF directory and attach it to a service
    #[command(after_help = UDF_DEPLOY_AFTER_HELP)]
    Deploy(UdfDeployArgs),
    /// Delete a UDF
    #[command(
        after_help = "CONTEXT FOR AGENTS:\n  Deletes every version and detaches the UDF from all services.\n  A UDF cannot be deleted while any version is still building.\n  Service removal completes asynchronously."
    )]
    Delete(UdfNameArgs),
    /// Attach a UDF to a service
    #[command(
        after_help = "CONTEXT FOR AGENTS:\n  Replaces the service's attached version; omission selects the latest ready version.\n  Fails on an idle service unless --wake, which waits within --wait-timeout for it to run; start a stopped one first.\n  Returns while it provisions: pass --wait, or poll `next` until `deployed` or `standby`.",
        group(wait_trigger_group()),
        mut_arg("wait", |arg| arg.help("Wait until the attachment is deployed or standby (progress on stderr)"))
    )]
    Attach {
        #[command(flatten)]
        target: UdfAttachmentArgs,
        /// UDF version number
        #[arg(long, value_parser = clap::value_parser!(i64).range(1..))]
        version: Option<i64>,
        /// Wake an idle service before attaching
        #[arg(long, group = WAIT_TRIGGER)]
        wake: bool,
        #[command(flatten)]
        wait: WaitArgs,
    },
    /// Detach a UDF from a service
    Detach(UdfAttachmentArgs),
    /// Manage UDF service attachments
    Attachment {
        #[command(subcommand)]
        command: UdfAttachmentCommands,
    },
    /// Manage UDF versions
    Version {
        #[command(subcommand)]
        command: UdfVersionCommands,
    },
}

#[derive(Subcommand)]
pub enum UdfAttachmentCommands {
    /// List UDF attachments
    List {
        #[command(flatten)]
        name: UdfNameArgs,
        #[command(flatten)]
        page: UdfPageArgs,
    },
    /// Get UDF attachment details
    Get(UdfAttachmentArgs),
}

#[derive(Subcommand)]
pub enum UdfVersionCommands {
    /// List UDF versions
    List {
        #[command(flatten)]
        name: UdfNameArgs,
        #[command(flatten)]
        page: UdfPageArgs,
    },
    /// Create a UDF version
    #[command(
        after_help = "CONTEXT FOR AGENTS:\n  Supply the complete definition; omitted options use defaults, not previous values.\n  Without --artifact, archives NAME/ under --dir; its udf.json must name NAME.\n  Returns while the build runs: pass --wait, or poll `next` until status is `ready` or `error`.",
        mut_arg("wait", |arg| arg.help("Wait until the build is ready (progress on stderr)"))
    )]
    Create {
        #[command(flatten)]
        name: UdfNameArgs,
        #[command(flatten)]
        input: UdfVersionInputArgs,
        #[command(flatten)]
        wait: WaitArgs,
    },
    /// Delete a UDF version
    #[command(
        after_help = "CONTEXT FOR AGENTS:\n  Detach the UDF from every service before deleting a version.\n  The latest version and versions still building cannot be deleted."
    )]
    Delete {
        #[command(flatten)]
        name: UdfNameArgs,
        /// UDF version number
        #[arg(long, value_parser = clap::value_parser!(i64).range(1..))]
        version: i64,
    },
}

#[derive(Args)]
pub struct UdfNameArgs {
    /// UDF function name (from `cloud udf list`)
    #[arg(long = "udf", value_name = "NAME", value_parser = parse_udf_name)]
    function_name: String,
}

#[derive(Args)]
pub struct UdfAttachmentArgs {
    #[command(flatten)]
    name: UdfNameArgs,
    #[command(flatten)]
    service: ClickHouseSelector,
}

#[derive(Args)]
pub struct UdfPageArgs {
    /// Cursor from nextCursor
    #[arg(long, allow_hyphen_values = true)]
    cursor: Option<String>,
    /// Maximum records per page (1–100)
    #[arg(long, value_parser = clap::value_parser!(i64).range(1..=100))]
    limit: Option<i64>,
}

/// `create --name NAME [--dir PATH]` archives a directory holding `udf.json`;
/// `create --file PATH --artifact PATH` uploads a ZIP as is.
#[derive(Args)]
pub struct UdfCreateArgs {
    /// Function name; archives NAME/ under --dir instead of --artifact
    #[arg(
        long,
        value_name = "NAME",
        value_parser = parse_udf_name,
        required_unless_present_any = ["config", "artifact"],
        conflicts_with = "artifact"
    )]
    name: Option<String>,
    #[command(flatten)]
    dir: UdfDirArg,
    /// JSON definition with functionName, no uploadId (path or - for stdin)
    #[arg(
        long = "file",
        value_name = "PATH",
        aliases = ["config-file", "config"],
        requires = "artifact",
        conflicts_with_all = ["name", "dir"]
    )]
    config: Option<String>,
    /// Source archive path in ZIP format; requires --file
    #[arg(
        long,
        value_name = "PATH",
        requires = "config",
        conflicts_with_all = ["name", "dir"]
    )]
    artifact: Option<PathBuf>,
    #[command(flatten)]
    wait: WaitArgs,
}

/// `version create --udf NAME [--dir PATH]` archives the directory holding `udf.json`;
/// `--file PATH --artifact PATH` uploads a ZIP as is.
#[derive(Args)]
pub struct UdfVersionInputArgs {
    #[command(flatten)]
    dir: UdfDirArg,
    /// JSON definition; functionName only if it is NAME (path or - for stdin)
    #[arg(
        long = "file",
        value_name = "PATH",
        aliases = ["config-file", "config"],
        requires = "artifact"
    )]
    config: Option<String>,
    /// Source archive path in ZIP format; requires --file
    #[arg(long, value_name = "PATH", requires = "config", conflicts_with = "dir")]
    artifact: Option<PathBuf>,
}

#[derive(Args)]
pub struct UdfDeployArgs {
    /// Function name; its sources are NAME/ under --dir
    #[arg(long = "udf", value_name = "NAME", value_parser = parse_udf_name)]
    name: String,
    #[command(flatten)]
    service: ClickHouseSelector,
    #[command(flatten)]
    dir: UdfDirArg,
    #[arg(
        long,
        value_name = "SECONDS",
        value_parser = wait_timeout_parser(),
        help = WAIT_TIMEOUT_HELP
    )]
    wait_timeout: Option<u64>,
    /// Fail on an idle service instead of waking it
    #[arg(long)]
    no_wake: bool,
}

impl UdfArgs {
    pub fn is_write(&self) -> bool {
        match &self.command {
            UdfCommands::List(_) | UdfCommands::Get { .. } => false,
            UdfCommands::Create(_)
            | UdfCommands::Deploy(_)
            | UdfCommands::Delete(_)
            | UdfCommands::Attach { .. }
            | UdfCommands::Detach(_) => true,
            UdfCommands::Attachment { command } => match command {
                UdfAttachmentCommands::List { .. } | UdfAttachmentCommands::Get(_) => false,
            },
            UdfCommands::Version { command } => match command {
                UdfVersionCommands::List { .. } => false,
                UdfVersionCommands::Create { .. } | UdfVersionCommands::Delete { .. } => true,
            },
        }
    }
}

fn parse_udf_name(value: &str) -> Result<String, String> {
    crate::udf::validate_function_name(value).map(|()| value.to_owned())
}

pub async fn run(client: &CloudClient, args: UdfArgs, json: bool) -> CloudResult<()> {
    // Validate and package inputs before resolving the org so invalid inputs make no API calls.
    match args.command {
        UdfCommands::Create(input) => {
            let source = match &input.name {
                Some(name) => Some(resolve_source(&input.dir, name)?),
                None => None,
            };
            let definition = definition_source(input.config.as_deref(), source.as_deref())?;
            if let Some(name) = &input.name {
                check_definition_name(
                    &definition,
                    input.config.as_deref(),
                    source.as_deref(),
                    name,
                )?;
            }
            warn_local_only_fields(&definition);
            let origin = definition_origin(input.config.as_deref(), source.as_deref());
            let mut request = build_udf_create_request(definition, "pending", &origin)
                .map_err(definition_invalid)?;
            let artifact = resolve_artifact(
                input.artifact.as_deref(),
                source.as_deref(),
                create_request_runtime(&request)?,
            )?;
            let file = open_artifact(&artifact).await?;
            let org = resolve_org_id(client).await?;
            let upload_id = upload_artifact(client, &org, file).await?;
            match &mut request {
                UdfCreateRequest::UdfCreateRequestV1(body) => body.upload_id = upload_id,
                UdfCreateRequest::UdfCreateRequestV2(body) => body.upload_id = upload_id,
                UdfCreateRequest::Unknown(_) => unreachable!("builder accepts known variants only"),
            }
            let created = client.create_udf(&org, &request).await?;
            drop(artifact);
            settle_build(
                client,
                &org,
                created,
                input.wait.waiter(json),
                "create",
                json,
            )
            .await
        }
        UdfCommands::Version {
            command: UdfVersionCommands::Create { name, input, wait },
        } => {
            let source = match &input.artifact {
                Some(_) => None,
                None => Some(resolve_source(&input.dir, &name.function_name)?),
            };
            let mut definition = definition_source(input.config.as_deref(), source.as_deref())?;
            check_definition_name(
                &definition,
                input.config.as_deref(),
                source.as_deref(),
                &name.function_name,
            )?;
            udf::strip_function_name(&mut definition);
            warn_local_only_fields(&definition);
            let origin = definition_origin(input.config.as_deref(), source.as_deref());
            let mut request = build_udf_version_create_request(definition, "pending", &origin)
                .map_err(definition_invalid)?;
            let artifact = resolve_artifact(
                input.artifact.as_deref(),
                source.as_deref(),
                version_request_runtime(&request)?,
            )?;
            let file = open_artifact(&artifact).await?;
            let org = resolve_org_id(client).await?;
            let upload_id = upload_artifact(client, &org, file).await?;
            match &mut request {
                UdfVersionCreateRequest::UdfVersionCreateRequestV1(body) => {
                    body.upload_id = upload_id
                }
                UdfVersionCreateRequest::UdfVersionCreateRequestV2(body) => {
                    body.upload_id = upload_id
                }
                UdfVersionCreateRequest::Unknown(_) => {
                    unreachable!("builder accepts known variants only")
                }
            }
            let created = client
                .create_udf_version(&org, &name.function_name, &request)
                .await?;
            drop(artifact);
            let waiter = wait.waiter(json);
            settle_build(client, &org, created, waiter, "version create", json).await
        }
        UdfCommands::Deploy(args) => deploy(client, args, json).await,
        command => {
            // Like the inputs above, a missing service fails before the org is resolved.
            let service = match &command {
                UdfCommands::Attach { target, .. }
                | UdfCommands::Detach(target)
                | UdfCommands::Attachment {
                    command: UdfAttachmentCommands::Get(target),
                } => target.service.resolve(client).await?,
                _ => String::new(),
            };
            let org = resolve_org_id(client).await?;
            match command {
                UdfCommands::List(page) => {
                    let data = client
                        .list_udfs(&org, page.cursor.as_deref(), page.limit)
                        .await?;
                    if json {
                        output(&data, true)
                    } else {
                        print_udfs(data, "UDFs")
                    }
                }
                UdfCommands::Get { name, version } => {
                    let udf = match version {
                        Some(version) => {
                            fetch_udf_version(client, &org, &name.function_name, version).await?
                        }
                        None => client.get_udf(&org, &name.function_name).await?,
                    };
                    output(&udf, json)
                }
                UdfCommands::Delete(name) => {
                    let data = client.delete_udf(&org, &name.function_name).await?;
                    if json {
                        output(&data, true)
                    } else {
                        println!("UDF {} deleted", name.function_name);
                        Ok(())
                    }
                }
                UdfCommands::Attach {
                    target,
                    version,
                    wake,
                    wait,
                } => {
                    // One deadline covers the wake `--wake` waits for and, with `--wait`, the deployment.
                    let waiter = wait.waiter(json);
                    let name = target.name.function_name.as_str();
                    let attachment = attach_with_wake(
                        client,
                        &org,
                        name,
                        &service,
                        version,
                        WakePolicy {
                            wake,
                            caller: AttachCaller::Attach,
                            verbose: !json,
                        },
                        &waiter,
                    )
                    .await?;
                    let completion = Completion::new(
                        udf_attachment_subject(name, &service, "attach"),
                        udf_attachment_next(&org, name, &service),
                        || client.get_udf_attachment(&org, name, &service),
                    );
                    waiter
                        .settle(attachment, completion)
                        .await
                        .print(|attachment, next| output_with_next(&attachment, next, json))
                }
                UdfCommands::Detach(target) => output(
                    &client
                        .detach_udf(&org, &target.name.function_name, &service)
                        .await?,
                    json,
                ),
                UdfCommands::Attachment { command } => match command {
                    UdfAttachmentCommands::Get(target) => output(
                        &client
                            .get_udf_attachment(&org, &target.name.function_name, &service)
                            .await?,
                        json,
                    ),
                    UdfAttachmentCommands::List { name, page } => {
                        let data = client
                            .list_udf_attachments(
                                &org,
                                &name.function_name,
                                page.cursor.as_deref(),
                                page.limit,
                            )
                            .await?;
                        if json {
                            output(&data, true)
                        } else {
                            print_attachments(data)
                        }
                    }
                },
                UdfCommands::Version { command } => match command {
                    UdfVersionCommands::List { name, page } => {
                        let data = client
                            .list_udf_versions(
                                &org,
                                &name.function_name,
                                page.cursor.as_deref(),
                                page.limit,
                            )
                            .await?;
                        if json {
                            output(&data, true)
                        } else {
                            print_udfs(data, "UDF versions")
                        }
                    }
                    UdfVersionCommands::Delete { name, version } => {
                        let data = client
                            .delete_udf_version(&org, &name.function_name, version)
                            .await?;
                        if json {
                            output(&data, true)
                        } else {
                            println!("UDF {} version {} deleted", name.function_name, version);
                            Ok(())
                        }
                    }
                    UdfVersionCommands::Create { .. } => unreachable!("handled above"),
                },
                UdfCommands::Create(_) | UdfCommands::Deploy(_) => {
                    unreachable!("handled above")
                }
            }
        }
    }
}

fn output<T: Serialize>(data: &T, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(data)?);
    } else {
        print_human(data)?;
    }
    Ok(())
}

/// [`output`], with the `next` hint in JSON while the change is still running.
fn output_with_next<T: Serialize>(data: &T, next: Option<NextStep>, json: bool) -> CloudResult<()> {
    if json {
        println!("{}", json_with_next(data, next)?);
    } else {
        print_human(data)?;
    }
    Ok(())
}

#[derive(Serialize)]
struct UdfPage<T> {
    result: Vec<T>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<i64>,
    #[serde(rename = "totalCount", skip_serializing_if = "Option::is_none")]
    total_count: Option<i64>,
    #[serde(rename = "nextCursor", skip_serializing_if = "Option::is_none")]
    next_cursor: Option<String>,
}

impl<T> UdfPage<T> {
    fn from_response(mut response: ApiResponse<Vec<T>>) -> CloudResult<Self> {
        let limit = response.limit;
        let total_count = response.total_count;
        let next_cursor = response.next_cursor.take();
        Ok(Self {
            result: CloudClient::unwrap_response(response)?,
            limit,
            total_count,
            next_cursor,
        })
    }
}

fn print_udfs(page: UdfPage<Udf>, label: &str) -> CloudResult<()> {
    #[derive(Tabled)]
    struct Row {
        name: String,
        version: String,
        runtime: String,
        status: String,
    }
    if page.result.is_empty() {
        println!("No {label} found");
    } else {
        let rows = page.result.into_iter().map(|item| Row {
            name: or_absent(item.function_name),
            version: or_absent(item.version),
            runtime: or_absent(item.runtime),
            status: or_absent(item.status),
        });
        println!("{}", Table::new(rows).with(Style::markdown()));
    }
    print_pagination(page.limit, page.total_count, page.next_cursor);
    Ok(())
}

fn print_attachments(page: UdfPage<UdfAttachment>) -> CloudResult<()> {
    #[derive(Tabled)]
    struct Row {
        name: String,
        service_id: String,
        version: String,
        status: String,
    }
    if page.result.is_empty() {
        println!("No UDF attachments found");
    } else {
        let rows = page.result.into_iter().map(|item| Row {
            name: or_absent(item.function_name),
            service_id: or_absent(item.service_id),
            version: or_absent(item.version),
            status: or_absent(item.status),
        });
        println!("{}", Table::new(rows).with(Style::markdown()));
    }
    print_pagination(page.limit, page.total_count, page.next_cursor);
    Ok(())
}

fn print_pagination(limit: Option<i64>, total_count: Option<i64>, next_cursor: Option<String>) {
    let mut details = Vec::new();
    if let Some(total) = total_count {
        details.push(format!("{total} total records"));
    }
    if let Some(limit) = limit {
        details.push(format!("page limit {limit}"));
    }
    if let Some(cursor) = next_cursor {
        details.push(format!("next cursor: {cursor}"));
    }
    if !details.is_empty() {
        println!("Pagination: {}", details.join("; "));
    }
}

fn resolve_source(dir: &UdfDirArg, name: &str) -> CloudResult<PathBuf> {
    let parent = dir.parent()?;
    udf::resolve_source_dir(&parent, name).map_err(|error| CloudError::usage(error.to_string()))
}

fn definition_source(config: Option<&str>, source: Option<&Path>) -> CloudResult<Value> {
    match (config, source) {
        (Some(config), _) => read_config_value(config),
        (None, Some(dir)) => udf::load_definition_from_dir(dir).map_err(input_error),
        (None, None) => Err(CloudError::usage("Pass --name, or --file with --artifact")),
    }
}

fn input_error(error: UdfInputError) -> CloudError {
    let code = match &error {
        UdfInputError::Read { path, source }
            if source.kind() == std::io::ErrorKind::NotFound
                && path.file_name() == Some(OsStr::new(DEFINITION_FILE)) =>
        {
            CloudErrorCode::UdfSourceInvalid
        }
        UdfInputError::Read { .. } => {
            return CloudError::new(error.to_string())
                .with_failure(ApiFailure::new(FailureKind::Io));
        }
        UdfInputError::Parse { .. } => CloudErrorCode::UdfDefinitionInvalid,
        UdfInputError::Invalid { .. } | UdfInputError::Missing { .. } => {
            CloudErrorCode::UdfSourceInvalid
        }
    };
    let message = error.to_string();
    CloudError::new(message.clone()).with_details(CloudErrorDetail::new(code, message))
}

fn definition_invalid(error: CloudError) -> CloudError {
    if error.kind != CloudErrorKind::Generic || error.details.is_some() {
        return error;
    }
    let detail = CloudErrorDetail::new(CloudErrorCode::UdfDefinitionInvalid, error.message.clone());
    error.with_details(detail)
}

fn definition_origin(config: Option<&str>, source: Option<&Path>) -> String {
    match (config, source) {
        (Some("-"), _) => "<stdin>".to_owned(),
        (Some(config), _) => config.to_owned(),
        (None, Some(dir)) => dir.join(DEFINITION_FILE).display().to_string(),
        (None, None) => DEFINITION_FILE.to_owned(),
    }
}

fn check_definition_name(
    definition: &Value,
    config: Option<&str>,
    source: Option<&Path>,
    name: &str,
) -> CloudResult<()> {
    udf::check_function_name(definition, name).map_err(|reason| {
        let origin = definition_origin(config, source);
        CloudError::usage(format!("{origin}: {reason}"))
    })
}

/// Accepted by `local udf` but rejected by ClickHouse Cloud; stripped with a warning.
const LOCAL_ONLY_SANDBOX_VERSION: &str = "sandboxVersion";

fn warn_local_only_fields(definition: &Value) {
    if definition.get(LOCAL_ONLY_SANDBOX_VERSION).is_some() {
        eprintln!(
            "Warning: ignoring sandboxVersion in the UDF definition; ClickHouse Cloud no longer \
             accepts it"
        );
    }
}

fn validate_udf_config(value: &mut Value, upload_id: &str, create: bool) -> CloudResult<String> {
    let kind = crate::udf::validate_definition(value, create).map_err(CloudError::new)?;
    if let Some(object) = value.as_object_mut() {
        object.remove(LOCAL_ONLY_SANDBOX_VERSION);
        object.insert("uploadId".into(), Value::String(upload_id.to_owned()));
    }
    Ok(kind)
}

fn validate_udf_enums(
    runtime: &UdfRuntime,
    sandbox_type: Option<&UdfSandboxType>,
) -> CloudResult<()> {
    if matches!(runtime, UdfRuntime::Unknown(_)) {
        return Err(CloudError::new("Unsupported UDF runtime"));
    }
    if matches!(sandbox_type, Some(UdfSandboxType::Unknown(_))) {
        return Err(CloudError::new("Unsupported UDF sandboxType"));
    }
    Ok(())
}

fn build_udf_create_request(
    mut value: Value,
    upload_id: &str,
    origin: &str,
) -> CloudResult<UdfCreateRequest> {
    match validate_udf_config(&mut value, upload_id, true)?.as_str() {
        "executable" => {
            let body: UdfCreateRequestV1 = deserialize_strict_config(value, origin)?;
            validate_udf_enums(&body.runtime, body.sandbox_type.as_ref())?;
            Ok(UdfCreateRequest::UdfCreateRequestV1(body))
        }
        "executable_pool" => {
            let body: UdfCreateRequestV2 = deserialize_strict_config(value, origin)?;
            validate_udf_enums(&body.runtime, body.sandbox_type.as_ref())?;
            Ok(UdfCreateRequest::UdfCreateRequestV2(body))
        }
        _ => Err(CloudError::new("Unsupported UDF type")),
    }
}

fn build_udf_version_create_request(
    mut value: Value,
    upload_id: &str,
    origin: &str,
) -> CloudResult<UdfVersionCreateRequest> {
    match validate_udf_config(&mut value, upload_id, false)?.as_str() {
        "executable" => {
            let body: UdfVersionCreateRequestV1 = deserialize_strict_config(value, origin)?;
            validate_udf_enums(&body.runtime, body.sandbox_type.as_ref())?;
            Ok(UdfVersionCreateRequest::UdfVersionCreateRequestV1(body))
        }
        "executable_pool" => {
            let body: UdfVersionCreateRequestV2 = deserialize_strict_config(value, origin)?;
            validate_udf_enums(&body.runtime, body.sandbox_type.as_ref())?;
            Ok(UdfVersionCreateRequest::UdfVersionCreateRequestV2(body))
        }
        _ => Err(CloudError::new("Unsupported UDF type")),
    }
}

fn runtime_kind(runtime: &UdfRuntime) -> CloudResult<UdfRuntimeKind> {
    match runtime {
        UdfRuntime::Python3_11 => Ok(UdfRuntimeKind::Python311),
        UdfRuntime::Native => Ok(UdfRuntimeKind::Native),
        UdfRuntime::Unknown(_) => Err(CloudError::new("Unsupported UDF runtime")),
    }
}

fn create_request_runtime(request: &UdfCreateRequest) -> CloudResult<UdfRuntimeKind> {
    match request {
        UdfCreateRequest::UdfCreateRequestV1(body) => runtime_kind(&body.runtime),
        UdfCreateRequest::UdfCreateRequestV2(body) => runtime_kind(&body.runtime),
        UdfCreateRequest::Unknown(_) => Err(CloudError::new("Unsupported UDF type")),
    }
}

fn version_request_runtime(request: &UdfVersionCreateRequest) -> CloudResult<UdfRuntimeKind> {
    match request {
        UdfVersionCreateRequest::UdfVersionCreateRequestV1(body) => runtime_kind(&body.runtime),
        UdfVersionCreateRequest::UdfVersionCreateRequestV2(body) => runtime_kind(&body.runtime),
        UdfVersionCreateRequest::Unknown(_) => Err(CloudError::new("Unsupported UDF type")),
    }
}

enum Artifact {
    File(PathBuf),
    Packaged(tempfile::NamedTempFile),
}

impl Artifact {
    fn path(&self) -> &Path {
        match self {
            Self::File(path) => path,
            Self::Packaged(file) => file.path(),
        }
    }
}

fn resolve_artifact(
    artifact: Option<&Path>,
    source: Option<&Path>,
    runtime: UdfRuntimeKind,
) -> CloudResult<Artifact> {
    match (artifact, source) {
        (Some(path), _) => Ok(Artifact::File(path.to_path_buf())),
        (None, Some(dir)) => package_source_dir(dir, runtime).map(Artifact::Packaged),
        (None, None) => Err(CloudError::usage("Pass --name, or --file with --artifact")),
    }
}

/// Packages a UDF directory into a deterministic ZIP (fixed timestamps, preserved
/// Unix mode bits so native entrypoints stay executable).
fn package_source_dir(dir: &Path, runtime: UdfRuntimeKind) -> CloudResult<tempfile::NamedTempFile> {
    let entries = udf::collect_source_entries(dir, runtime).map_err(input_error)?;
    let mut archive = tempfile::Builder::new()
        .prefix("chctl-udf-")
        .suffix(".zip")
        .tempfile()
        .map_err(|error| CloudError::new(format!("Cannot create a temporary archive: {error}")))?;
    write_archive(archive.as_file_mut(), &entries)
        .map_err(|error| CloudError::new(format!("Cannot archive {}: {error}", dir.display())))?;
    Ok(archive)
}

/// Format a relative UDF path as a forward-slash ZIP entry name so archives
/// built on Windows never contain backslash separators (e.g. `amd64\main`).
fn zip_entry_name(relative: &Path) -> std::io::Result<String> {
    let mut parts = Vec::new();
    for component in relative.components() {
        match component {
            std::path::Component::Normal(segment) => {
                let text = segment.to_str().ok_or_else(|| {
                    std::io::Error::other(format!("path {} is not valid UTF-8", relative.display()))
                })?;
                parts.push(text);
            }
            _ => {
                return Err(std::io::Error::other(format!(
                    "path {} is not a clean relative path",
                    relative.display()
                )));
            }
        }
    }
    if parts.is_empty() {
        return Err(std::io::Error::other("empty archive entry path"));
    }
    Ok(parts.join("/"))
}

fn write_archive(file: &mut std::fs::File, entries: &[SourceEntry]) -> std::io::Result<()> {
    let mut writer = zip::ZipWriter::new(file);
    for entry in entries {
        let name = zip_entry_name(&entry.relative)?;
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .last_modified_time(zip::DateTime::default())
            // Without an explicit system, zip stamps entries packaged on Windows as DOS,
            // whose readers ignore the Unix mode bits.
            .system(zip::System::Unix)
            .unix_permissions(entry.mode);
        if entry.is_dir {
            writer.add_directory(name, options)?;
        } else {
            writer.start_file(name, options)?;
            let mut source = std::fs::File::open(&entry.absolute)?;
            std::io::copy(&mut source, &mut writer)?;
        }
    }
    writer.finish()?;
    Ok(())
}

async fn open_artifact(artifact: &Artifact) -> CloudResult<tokio::fs::File> {
    let read_error = |error: std::io::Error| match artifact {
        Artifact::File(path) => CloudError::file_read("--artifact", path, error),
        Artifact::Packaged(file) => CloudError::new(format!(
            "Cannot read the packaged UDF archive '{}': {error}",
            file.path().display()
        ))
        .with_failure(ApiFailure::new(FailureKind::Io)),
    };
    let file = match tokio::fs::File::open(artifact.path()).await {
        Ok(file) => file,
        Err(error) => {
            // Windows refuses to open a directory with PermissionDenied, which
            // would otherwise hide the nonempty-file shape error below.
            if tokio::fs::metadata(artifact.path())
                .await
                .is_ok_and(|meta| !meta.is_file())
            {
                return Err(CloudError::new("UDF ZIP archive must be a nonempty file"));
            }
            return Err(read_error(error));
        }
    };
    let metadata = file.metadata().await.map_err(read_error)?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err(CloudError::new("UDF ZIP archive must be a nonempty file"));
    }
    Ok(file)
}

async fn upload_artifact(
    client: &CloudClient,
    org: &str,
    file: tokio::fs::File,
) -> CloudResult<String> {
    let session = client.create_udf_upload_session(org).await?;
    let id = session
        .upload_id
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            CloudError::new("Upload session omitted uploadId; retry to create a fresh session")
        })?;
    let url = session.upload_url.ok_or_else(|| {
        CloudError::new("Upload session omitted uploadUrl; retry to create a fresh session")
    })?;
    let url = reqwest::Url::parse(&url)
        .map_err(|_| CloudError::new("Upload session returned an invalid URL"))?;
    let local = url
        .host_str()
        .is_some_and(|host| matches!(host, "localhost" | "127.0.0.1" | "[::1]"));
    if (url.scheme() != "https" && !(cfg!(debug_assertions) && local && url.scheme() == "http"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
    {
        return Err(CloudError::new(
            "Upload session requires an HTTPS URL without user credentials or a fragment",
        ));
    }
    let length = file
        .metadata()
        .await
        .map_err(|_| CloudError::new("Cannot inspect UDF ZIP archive"))?
        .len();
    // Dedicated client: Cloud API authentication never reaches the artifact
    // host. Do not follow redirects, retry single-use uploads, print the URL,
    // expose transport errors containing it, or echo storage response bodies.
    let upload_client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|_| CloudError::new("Cannot initialize artifact upload"))?;
    let response = upload_client
        .put(url)
        .header(reqwest::header::CONTENT_TYPE, "application/zip")
        .header(reqwest::header::CONTENT_LENGTH, length)
        .body(file)
        .send()
        .await
        .map_err(|_| CloudError::new("Artifact upload failed; retry to create a fresh session"))?;
    if !response.status().is_success() {
        return Err(CloudError::new(format!(
            "Artifact upload failed (HTTP {}); retry to create a fresh session",
            response.status().as_u16()
        )));
    }
    Ok(id)
}

fn check_hint(follow_up: &str) -> String {
    format!("it may still complete, check `{follow_up}`")
}

/// States `--wake`'s wait fails on: the service will not run without a start.
const WAKE_FAILURE_STATES: &[ServiceState] = &[
    ServiceState::Stopped,
    ServiceState::Stopping,
    ServiceState::Terminating,
    ServiceState::Terminated,
    ServiceState::Softdeleting,
    ServiceState::Softdeleted,
    ServiceState::Failed,
];

fn classify_wake_state(state: Option<&ServiceState>) -> CloudResult<Outcome> {
    match state {
        Some(ServiceState::Running) => Ok(Outcome::Done),
        Some(state) if WAKE_FAILURE_STATES.contains(state) => {
            let code = match state {
                ServiceState::Stopped | ServiceState::Stopping => CloudErrorCode::ServiceStopped,
                _ => CloudErrorCode::ServiceNotRunning,
            };
            Ok(Outcome::Failed(
                format!(
                    "the service is {state}; start it with `cloud clickhouse start --clickhouse <ID_OR_NAME>` before attaching"
                ),
                code,
            ))
        }
        Some(state) => Ok(Outcome::Pending(state.to_string())),
        None => Err(CloudError::new("service response omitted state")),
    }
}

/// `--wake`'s wait for the service to run, on the command's one deadline. It
/// fails on more states than `clickhouse wake --wait`, each with a code naming
/// what to do next, so it keeps its own classifier.
async fn wait_for_service_running(
    client: &CloudClient,
    org: &str,
    service: &str,
    waiter: &Waiter,
) -> CloudResult<Service> {
    let subject = Subject::new(
        "clickhouse",
        service,
        "wake",
        format!("the wake of service {service}"),
    );
    let next = NextStep::poll(
        &["clickhouse", "get", "--clickhouse", service],
        org,
        "state",
    )
    .until(&[ServiceState::Running])
    .fail_on(WAKE_FAILURE_STATES)
    .every(5);
    let mut progress = waiter.progress(&subject, &next);
    let hint = check_hint(&format!(
        "clickhousectl cloud clickhouse get --clickhouse {service}"
    ));
    let wait = Wait {
        what: &subject.what,
        deadline: waiter.deadline(),
        hint: &hint,
        settle_first: false,
    };
    wait_for(
        wait,
        || client.get_service(org, service),
        |service| classify_wake_state(service.state.as_ref()),
        |service, _| progress.state(&or_absent(service.state.as_ref()), None),
    )
    .await
}

/// How `udf create` and `udf version create` complete, and the build phase of
/// `udf deploy`: the version just created reads `ready`.
fn udf_version_next(org: &str, name: &str, version: i64) -> NextStep {
    let version = version.to_string();
    NextStep::poll(
        &["udf", "get", "--udf", name, "--version", &version],
        org,
        "status",
    )
    .until(&[UdfStatus::Ready])
    .fail_on(&[UdfStatus::Error])
    .every(5)
}

fn udf_version_subject(name: &str, version: i64, operation: &'static str) -> Subject {
    Subject::new(
        "udf",
        name,
        operation,
        format!("the build of UDF {name} version {version}"),
    )
}

/// The build probe: reads `version` exactly, keeping the last read so that a
/// failed build can report the build's own error.
async fn probe_udf_version(
    client: &CloudClient,
    org: &str,
    name: &str,
    version: i64,
    last: &RefCell<Option<Udf>>,
) -> CloudResult<Udf> {
    let udf = fetch_udf_version(client, org, name, version).await?;
    last.replace(Some(udf.clone()));
    Ok(udf)
}

/// Adds the build's own error text to a build wait that ended on `error`.
fn with_build_error(error: CloudError, last: Option<&Udf>) -> CloudError {
    let reason = last
        .and_then(|udf| udf.error.as_deref())
        .map(str::trim)
        .filter(|reason| !reason.is_empty());
    match reason {
        Some(reason) if error.code() == CloudErrorCode::OperationFailed => {
            with_resume(error, reason)
        }
        _ => error,
    }
}

/// `udf create` and `udf version create`: prints the created version with
/// `next`, or with `--wait` the version once its build is ready.
async fn settle_build(
    client: &CloudClient,
    org: &str,
    created: Udf,
    waiter: Waiter,
    operation: &'static str,
    json: bool,
) -> CloudResult<()> {
    let (name, version) = match build_identity(&created) {
        Ok(identity) => identity,
        // Nothing names the version to follow: print what was accepted.
        Err(error) => {
            output(&created, json)?;
            return if waiter.requested() {
                Err(error)
            } else {
                Ok(())
            };
        }
    };
    let last = RefCell::new(None);
    let completion = Completion::new(
        udf_version_subject(&name, version, operation),
        udf_version_next(org, &name, version),
        || probe_udf_version(client, org, &name, version, &last),
    );
    waiter
        .settle(created, completion)
        .await
        .print(|udf, next| output_with_next(&udf, next, json))
        .map_err(|error| with_build_error(error, last.borrow().as_ref()))
}

/// How `udf attach` completes, and the deployment phase of `udf deploy`.
fn udf_attachment_next(org: &str, name: &str, service: &str) -> NextStep {
    use UdfAttachmentStatus::*;
    NextStep::poll(
        &[
            "udf",
            "attachment",
            "get",
            "--udf",
            name,
            "--clickhouse",
            service,
        ],
        org,
        "status",
    )
    .until(&[Deployed, Standby])
    .fail_on(&[Error, Deprovisioning])
    .every(5)
}

fn udf_attachment_subject(name: &str, service: &str, operation: &'static str) -> Subject {
    Subject::new(
        "udf",
        name,
        operation,
        format!("the deployment of UDF {name} to service {service}"),
    )
}

fn build_identity(udf: &Udf) -> CloudResult<(String, i64)> {
    match (udf.function_name.as_deref(), udf.version) {
        (Some(name), Some(version)) => Ok((name.to_owned(), version)),
        _ => Err(CloudError::new(
            "UDF response omitted functionName or version; follow the build with `cloud udf get`",
        )),
    }
}

/// Fast-path via `udf_get` (latest version), falling back to version-list scan if another version raced ahead.
async fn fetch_udf_version(
    client: &CloudClient,
    org: &str,
    name: &str,
    version: i64,
) -> CloudResult<Udf> {
    let latest = client.get_udf(org, name).await?;
    if latest.version == Some(version) {
        return Ok(latest);
    }
    let mut cursor: Option<String> = None;
    loop {
        let page = client
            .list_udf_versions(org, name, cursor.as_deref(), Some(100))
            .await?;
        if let Some(found) = page
            .result
            .into_iter()
            .find(|udf| udf.version == Some(version))
        {
            return Ok(found);
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            let message = format!("UDF {name} version {version} was not found");
            return Err(
                CloudError::new(message.clone()).with_details(CloudErrorDetail::new(
                    CloudErrorCode::ResourceNotFound,
                    message,
                )),
            );
        }
    }
}

#[derive(Serialize)]
struct UdfDeployResult {
    action: &'static str,
    udf: Udf,
    attachment: UdfAttachment,
}

/// Pins the newly built version when attaching so a concurrent/previous ready
/// version cannot be attached instead.
async fn deploy(client: &CloudClient, args: UdfDeployArgs, json: bool) -> CloudResult<()> {
    let name = args.name.as_str();
    let source = resolve_source(&args.dir, name)?;
    let definition = definition_source(None, Some(&source))?;
    check_definition_name(&definition, None, Some(&source), name)?;
    warn_local_only_fields(&definition);
    let origin = definition_origin(None, Some(&source));
    let create_request = build_udf_create_request(definition.clone(), "pending", &origin)
        .map_err(definition_invalid)?;
    let mut version_definition = definition;
    udf::strip_function_name(&mut version_definition);
    let version_request = build_udf_version_create_request(version_definition, "pending", &origin)
        .map_err(definition_invalid)?;
    let runtime = create_request_runtime(&create_request)?;
    let artifact = Artifact::Packaged(package_source_dir(&source, runtime)?);
    // Deploy always waits: one deadline covers the build, the wake and the deployment.
    let waiter = Waiter::new(false, WaitTimeout::from_flag(args.wait_timeout), json);

    let service = args.service.resolve(client).await?;
    let service = service.as_str();
    let org = resolve_org_id(client).await?;
    check_deploy_target(client, &org, service, !args.no_wake).await?;
    let existing = client.get_udf_if_exists(&org, name).await?;
    let file = open_artifact(&artifact).await?;
    let upload_id = upload_artifact(client, &org, file).await?;
    let (action, created) = match existing {
        None => {
            let mut request = create_request;
            match &mut request {
                UdfCreateRequest::UdfCreateRequestV1(body) => body.upload_id = upload_id,
                UdfCreateRequest::UdfCreateRequestV2(body) => body.upload_id = upload_id,
                UdfCreateRequest::Unknown(_) => unreachable!("builder accepts known variants only"),
            }
            ("created", client.create_udf(&org, &request).await?)
        }
        Some(_) => {
            let mut request = version_request;
            match &mut request {
                UdfVersionCreateRequest::UdfVersionCreateRequestV1(body) => {
                    body.upload_id = upload_id
                }
                UdfVersionCreateRequest::UdfVersionCreateRequestV2(body) => {
                    body.upload_id = upload_id
                }
                UdfVersionCreateRequest::Unknown(_) => {
                    unreachable!("builder accepts known variants only")
                }
            }
            (
                "version_created",
                client.create_udf_version(&org, name, &request).await?,
            )
        }
    };
    drop(artifact);

    let (name, version) = build_identity(&created)?;
    let resume = DeployResume {
        name: &name,
        service,
        version,
    };
    let last = RefCell::new(None);
    let build = Completion::new(
        udf_version_subject(&name, version, "deploy"),
        udf_version_next(&org, &name, version),
        || probe_udf_version(client, &org, &name, version, &last),
    );
    let built = waiter
        .run(build)
        .await
        .map(|built| built.expect("a build wait has no completing error code"))
        .map_err(|error| with_build_error(error, last.borrow().as_ref()))
        .map_err(|error| resume.after_build_wait(error))?;
    attach_with_wake(
        client,
        &org,
        &name,
        service,
        Some(version),
        WakePolicy {
            wake: !args.no_wake,
            caller: AttachCaller::Deploy,
            verbose: !json,
        },
        &waiter,
    )
    .await
    .map_err(|error| resume.after_build(error))?;
    let deployment = Completion::new(
        udf_attachment_subject(&name, service, "deploy"),
        udf_attachment_next(&org, &name, service),
        || client.get_udf_attachment(&org, &name, service),
    );
    let attachment = waiter
        .run(deployment)
        .await
        .map(|attachment| attachment.expect("a deployment wait has no completing error code"))
        .map_err(|error| resume.after_build(error))?;

    let result = UdfDeployResult {
        action,
        udf: built,
        attachment,
    };
    if json {
        output(&result, true)
    } else {
        println!("{}", deploy_summary(action, &name, version, service));
        Ok(())
    }
}

/// Pre-flights the target service before uploading. Does not wake an idle service
/// here because it could idle again during the multi-minute UDF build.
async fn check_deploy_target(
    client: &CloudClient,
    org: &str,
    service: &str,
    wake: bool,
) -> CloudResult<()> {
    let Some(state) = client.get_service(org, service).await?.state else {
        // Absent state cannot be pre-checked; defer to attach.
        return Ok(());
    };
    if !wake && state == ServiceState::Idle {
        let command = format!("clickhousectl cloud clickhouse wake --clickhouse {service}");
        return Err(deploy_target_error(
            format!(
                "Service {service} is idle; rerun without --no-wake, or run `{command}` and retry once it is running."
            ),
            CloudErrorCode::ServiceIdle,
            command,
        ));
    }
    let Outcome::Failed(_, code) = classify_wake_state(Some(&state))? else {
        return Ok(());
    };
    if code == CloudErrorCode::ServiceStopped {
        let command = format!("clickhousectl cloud clickhouse start --clickhouse {service}");
        return Err(deploy_target_error(
            format!("Service {service} is {state}; start it with `{command}` and retry."),
            code,
            command,
        ));
    }
    let message =
        format!("Service {service} is {state}; UDFs can only be deployed to a running service.");
    Err(CloudError::new(message.clone()).with_details(CloudErrorDetail::new(code, message)))
}

fn deploy_target_error(message: String, code: CloudErrorCode, command: String) -> CloudError {
    CloudError::new(message.clone()).with_details(CloudErrorDetail {
        command: Some(command),
        ..CloudErrorDetail::new(code, message)
    })
}

fn deploy_summary(action: &str, name: &str, version: i64, service: &str) -> String {
    if action == "created" {
        format!("Created UDF {name} version {version} and deployed it to service {service}")
    } else {
        format!("Added version {version} of UDF {name} and deployed it to service {service}")
    }
}

/// Formats resume-by-attach hints after a version is published so users avoid rebuilding.
struct DeployResume<'a> {
    name: &'a str,
    service: &'a str,
    version: i64,
}

impl DeployResume<'_> {
    fn attach_command(&self, wake: bool) -> String {
        let DeployResume {
            name,
            service,
            version,
        } = self;
        let wake = if wake { " --wake" } else { "" };
        format!(
            "clickhousectl cloud udf attach --udf {name} --clickhouse {service} --version {version}{wake}"
        )
    }

    fn after_build_wait(&self, error: CloudError) -> CloudError {
        let may_finish = matches!(
            error.failure.map(|failure| failure.kind),
            Some(
                FailureKind::Timeout
                    | FailureKind::Transport
                    | FailureKind::Http5xx
                    | FailureKind::RateLimited
            )
        );
        if !may_finish {
            return error;
        }
        let DeployResume { name, version, .. } = self;
        let command = self.attach_command(false);
        with_resume(
            error,
            &format!(
                "UDF {name} version {version} is still building; once it is ready, resume with `{command}`"
            ),
        )
    }

    /// Adds `--wake` when resuming on an idle/starting service since `attach` does not wake by default.
    fn after_build(&self, error: CloudError) -> CloudError {
        let wake = matches!(
            error.details.as_deref().map(|details| details.code),
            Some(CloudErrorCode::ServiceIdle | CloudErrorCode::ServiceNotRunning)
        );
        let DeployResume { name, version, .. } = self;
        let command = self.attach_command(wake);
        let mut error = with_resume(
            error,
            &format!("UDF {name} version {version} is built; resume with `{command}`"),
        );
        if wake && let Some(details) = error.details.as_deref_mut() {
            details.command = Some(command);
        }
        error
    }
}

fn with_resume(error: CloudError, resume: &str) -> CloudError {
    let message = format!("{}\n{resume}", error.message);
    let details = error.details.map(|details| {
        Box::new(CloudErrorDetail {
            message: message.clone(),
            ..*details
        })
    });
    CloudError {
        message,
        details,
        ..error
    }
}

#[derive(Debug, PartialEq, Eq)]
enum WakeAction {
    Wake,
    WaitOnly,
    GiveUp,
}

fn wake_action(response: &UdfAttachResponse424) -> WakeAction {
    match (&response.code, response.can_wake, &response.service_state) {
        (Some(UdfAttachErrorCode::ServiceIdle), Some(true), _) => WakeAction::Wake,
        (
            Some(UdfAttachErrorCode::ServiceNotRunning),
            _,
            Some(ServiceState::Awaking | ServiceState::Starting | ServiceState::Provisioning),
        ) => WakeAction::WaitOnly,
        _ => WakeAction::GiveUp,
    }
}

fn attach_unavailable_code(response: &UdfAttachResponse424) -> Option<CloudErrorCode> {
    match response.code.as_ref()? {
        UdfAttachErrorCode::ServiceIdle => Some(CloudErrorCode::ServiceIdle),
        UdfAttachErrorCode::ServiceStopped => Some(CloudErrorCode::ServiceStopped),
        UdfAttachErrorCode::ServiceNotRunning => Some(CloudErrorCode::ServiceNotRunning),
        UdfAttachErrorCode::Unknown(_) => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AttachCaller {
    Attach,
    /// Suppresses rerun-with-`--wake` hints; `DeployResume` appends the resume command instead.
    Deploy,
}

fn attach_unavailable_error(
    error: CloudError,
    response: &UdfAttachResponse424,
    service: &str,
    caller: AttachCaller,
) -> CloudError {
    let mut message = error.message.clone();
    let mut context = Vec::new();
    if let Some(code) = &response.code {
        context.push(code.to_string());
    }
    let state_is_redundant = matches!(
        (&response.code, &response.service_state),
        (
            Some(UdfAttachErrorCode::ServiceIdle),
            Some(ServiceState::Idle)
        ) | (
            Some(UdfAttachErrorCode::ServiceStopped),
            Some(ServiceState::Stopped)
        )
    );
    if let Some(state) = &response.service_state
        && !state_is_redundant
    {
        context.push(format!("service state {state}"));
    }
    if !context.is_empty() {
        message.push_str(&format!(" ({})", context.join(", ")));
    }
    let wake_command = format!("clickhousectl cloud clickhouse wake --clickhouse {service}");
    let start_command = format!("clickhousectl cloud clickhouse start --clickhouse {service}");
    let (hint, command) = match wake_action(response) {
        // Deploy appends the attach that resumes it, `--wake` included.
        WakeAction::Wake | WakeAction::WaitOnly if caller == AttachCaller::Deploy => (None, None),
        WakeAction::Wake => (
            Some(format!(
                "Rerun with --wake, or run `{wake_command}` and retry once it is running."
            )),
            Some(wake_command),
        ),
        WakeAction::WaitOnly => (
            Some(
                "The service is starting; retry shortly, or rerun with --wake to wait for it."
                    .into(),
            ),
            None,
        ),
        WakeAction::GiveUp if matches!(response.code, Some(UdfAttachErrorCode::ServiceStopped)) => {
            let hint = match caller {
                AttachCaller::Attach => format!("Start it with `{start_command}` and retry."),
                AttachCaller::Deploy => format!("Start it with `{start_command}`."),
            };
            (Some(hint), Some(start_command))
        }
        WakeAction::GiveUp => (None, None),
    };
    if let Some(hint) = hint {
        message.push('\n');
        message.push_str(&hint);
    }
    let details = attach_unavailable_code(response).map(|code| CloudErrorDetail {
        command,
        ..CloudErrorDetail::new(code, message.clone())
    });
    let error = CloudError { message, ..error };
    match details {
        Some(details) => error.with_details(details),
        None => error,
    }
}

#[derive(Clone, Copy)]
struct WakePolicy {
    wake: bool,
    caller: AttachCaller,
    /// Say on stderr that the service is being woken (human mode).
    verbose: bool,
}

/// Retries attach once after waking/waiting if `policy.wake` is set, within
/// `waiter`'s deadline; does not wait for `deployed`.
async fn attach_with_wake(
    client: &CloudClient,
    org: &str,
    name: &str,
    service: &str,
    version: Option<i64>,
    policy: WakePolicy,
    waiter: &Waiter,
) -> CloudResult<UdfAttachment> {
    let verbose = policy.verbose;
    let (response, error) = match client
        .attach_udf_checked(org, name, service, version)
        .await?
    {
        UdfAttachOutcome::Attached(attachment) => return Ok(attachment),
        UdfAttachOutcome::Unavailable { response, error } => (response, error),
    };
    let action = wake_action(&response);
    if !policy.wake || action == WakeAction::GiveUp {
        return Err(attach_unavailable_error(
            error,
            &response,
            service,
            policy.caller,
        ));
    }
    if action == WakeAction::Wake {
        if verbose {
            eprintln!("Service {service} is idle; waking it before attaching");
        }
        if let Err(wake_error) = client
            .change_service_state(org, service, ServiceStatePatchRequestCommand::Awake)
            .await
        {
            // Another caller may have woken it first; only give up when the
            // service is in a state the wait would fail on anyway.
            let state = client.get_service(org, service).await?.state;
            if let Outcome::Failed(..) = classify_wake_state(state.as_ref())? {
                return Err(wake_error);
            }
        }
    } else if verbose {
        eprintln!("Service {service} is starting; waiting before attaching");
    }
    wait_for_service_running(client, org, service, waiter).await?;
    match client
        .attach_udf_checked(org, name, service, version)
        .await?
    {
        UdfAttachOutcome::Attached(attachment) => Ok(attachment),
        UdfAttachOutcome::Unavailable { response, error } => Err(attach_unavailable_error(
            error,
            &response,
            service,
            policy.caller,
        )),
    }
}

pub(crate) enum UdfAttachOutcome {
    Attached(UdfAttachment),
    Unavailable {
        response: Box<UdfAttachResponse424>,
        /// Original converted error, preserved when the caller reports the 424.
        error: CloudError,
    },
}

impl CloudClient {
    async fn list_udfs(
        &self,
        org: &str,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> CloudResult<UdfPage<Udf>> {
        let response = self
            .api()
            .udf_list(org, cursor, limit)
            .await
            .map_err(|error| {
                self.convert_error_for_resource(error, ResourceLookup::organization(org))
            })?;
        UdfPage::from_response(response)
    }
    async fn get_udf_if_exists(&self, org: &str, name: &str) -> CloudResult<Option<Udf>> {
        match self.api().udf_get(org, name).await {
            Ok(response) => Self::unwrap_response(response).map(Some),
            Err(clickhouse_cloud_api::Error::Api { status: 404, .. }) => Ok(None),
            Err(error) => Err(self.convert_error_for_organization(error, org)),
        }
    }
    async fn get_udf(&self, org: &str, name: &str) -> CloudResult<Udf> {
        let response = self.api().udf_get(org, name).await.map_err(|error| {
            self.convert_error_for_resource(
                error,
                ResourceLookup::in_org(ResourceKind::Udf, name, org),
            )
        })?;
        Self::unwrap_response(response)
    }
    async fn delete_udf(&self, org: &str, name: &str) -> CloudResult<DeleteResponse> {
        let response = self.api().udf_delete(org, name).await.map_err(|error| {
            self.convert_error_for_resource(
                error,
                ResourceLookup::in_org(ResourceKind::Udf, name, org),
            )
        })?;
        Ok(DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }
    async fn list_udf_attachments(
        &self,
        org: &str,
        name: &str,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> CloudResult<UdfPage<UdfAttachment>> {
        let response = self
            .api()
            .udf_attachment_list(org, name, cursor, limit)
            .await
            .map_err(|error| {
                self.convert_error_for_resource(
                    error,
                    ResourceLookup::in_org(ResourceKind::Udf, name, org),
                )
            })?;
        UdfPage::from_response(response)
    }
    async fn get_udf_attachment(
        &self,
        org: &str,
        name: &str,
        service: &str,
    ) -> CloudResult<UdfAttachment> {
        let response = match self.api().udf_attachment_get(org, name, service).await {
            Ok(response) => response,
            Err(error) => {
                return Err(self
                    .convert_attachment_error(error, org, name, service)
                    .await);
            }
        };
        Self::unwrap_response(response)
    }
    async fn attach_udf_checked(
        &self,
        org: &str,
        name: &str,
        service: &str,
        version: Option<i64>,
    ) -> CloudResult<UdfAttachOutcome> {
        match self.api().udf_attach(org, name, service, version).await {
            Ok(response) => Ok(UdfAttachOutcome::Attached(Self::unwrap_response(response)?)),
            Err(clickhouse_cloud_api::Error::UdfAttachmentUnavailable {
                status,
                message,
                response,
            }) => {
                let error = self.convert_error_for_organization(
                    clickhouse_cloud_api::Error::UdfAttachmentUnavailable {
                        status,
                        message,
                        response: response.clone(),
                    },
                    org,
                );
                Ok(UdfAttachOutcome::Unavailable { response, error })
            }
            Err(error) => Err(self
                .convert_attachment_error(error, org, name, service)
                .await),
        }
    }
    async fn detach_udf(
        &self,
        org: &str,
        name: &str,
        service: &str,
    ) -> CloudResult<DeleteResponse> {
        let response = match self.api().udf_detach(org, name, service).await {
            Ok(response) => response,
            Err(error) => {
                return Err(self
                    .convert_attachment_error(error, org, name, service)
                    .await);
            }
        };
        Ok(DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }
    /// Disambiguates a 404 on an attachment by checking the UDF then the service;
    /// falls back to the original error if both exist or a check fails.
    async fn convert_attachment_error(
        &self,
        error: clickhouse_cloud_api::Error,
        org: &str,
        name: &str,
        service: &str,
    ) -> CloudError {
        if !crate::cloud::client::is_not_found(&error) {
            return self.convert_error_for_organization(error, org);
        }
        let missing = match self.get_udf_if_exists(org, name).await {
            Ok(None) => Some(ResourceLookup::in_org(ResourceKind::Udf, name, org)),
            Ok(Some(_)) => match self.get_service_if_exists(org, service).await {
                Ok(None) => Some(ResourceLookup::in_org(ResourceKind::Service, service, org)),
                _ => None,
            },
            Err(_) => None,
        };
        match missing {
            Some(lookup) => self.convert_error_for_resource(error, lookup),
            None => self.convert_error_for_organization(error, org),
        }
    }
    async fn list_udf_versions(
        &self,
        org: &str,
        name: &str,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> CloudResult<UdfPage<Udf>> {
        let response = self
            .api()
            .udf_version_list(org, name, cursor, limit)
            .await
            .map_err(|error| {
                self.convert_error_for_resource(
                    error,
                    ResourceLookup::in_org(ResourceKind::Udf, name, org),
                )
            })?;
        UdfPage::from_response(response)
    }
    async fn delete_udf_version(
        &self,
        org: &str,
        name: &str,
        version: i64,
    ) -> CloudResult<DeleteResponse> {
        let response = self
            .api()
            .udf_version_delete(org, name, version)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org))?;
        Ok(DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }
    async fn create_udf(&self, org: &str, body: &UdfCreateRequest) -> CloudResult<Udf> {
        let response = self
            .api()
            .udf_create(org, body)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org))?;
        Self::unwrap_response(response)
    }
    async fn create_udf_version(
        &self,
        org: &str,
        name: &str,
        body: &UdfVersionCreateRequest,
    ) -> CloudResult<Udf> {
        let response = self
            .api()
            .udf_version_create(org, name, body)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org))?;
        Self::unwrap_response(response)
    }
    async fn create_udf_upload_session(&self, org: &str) -> CloudResult<UdfUploadSession> {
        let response = self
            .api()
            .udf_upload_session_create(org)
            .await
            .map_err(|error| {
                let error = self.convert_error_for_organization(error, org);
                CloudError {
                    message: "Could not create UDF upload session; retry to create a fresh session"
                        .into(),
                    details: None,
                    ..error
                }
            })?;
        Self::unwrap_response(response)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn primary_json_file_argument_contract() {
        crate::cloud::config::assert_primary_json_input(
            &["cloud", "udf", "create", "--artifact", "source.zip"],
            "config",
            &["config-file", "config"],
        );
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "udf",
                "version",
                "create",
                "--udf",
                "my_udf",
                "--artifact",
                "source.zip",
            ],
            "config",
            &["config-file", "config"],
        );
    }

    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::cli::CloudCommands;
    use crate::cloud::client::CloudErrorKind;
    use crate::cloud::wait::wait_timeout_error;
    use clap::Parser;
    use serde_json::json;
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use std::time::Duration;

    fn definition(kind: &str, create: bool) -> Value {
        let mut value = json!({"type": kind, "runtime": "native", "arguments": [{"name": "x", "type": "UInt64"}], "returnType": "UInt64"});
        if create {
            value["functionName"] = json!("my_udf");
        }
        value
    }

    #[tokio::test]
    async fn open_artifact_rejects_missing_empty_and_non_file_paths() {
        let directory = tempfile::tempdir().unwrap();
        let empty = directory.path().join("empty.zip");
        std::fs::write(&empty, b"").unwrap();
        let archive = directory.path().join("code.zip");
        std::fs::write(&archive, b"PK\x03\x04archive").unwrap();
        let missing = directory.path().join("missing.zip");
        let mut messages = Vec::new();
        for path in [missing.clone(), empty, directory.path().to_path_buf()] {
            let error = open_artifact(&Artifact::File(path)).await.unwrap_err();
            assert_eq!(error.kind, CloudErrorKind::Generic);
            messages.push(error.message);
        }
        assert_eq!(messages[1], messages[2]);
        assert_ne!(messages[0], messages[1]);
        let error = open_artifact(&Artifact::File(missing.clone()))
            .await
            .unwrap_err();
        assert_eq!(error.failure, Some(ApiFailure::new(FailureKind::Io)));
        assert!(error.message.contains("--artifact"), "{error}");
        assert!(error.message.contains(missing.to_str().unwrap()), "{error}");
        assert!(open_artifact(&Artifact::File(archive)).await.is_ok());
    }

    #[test]
    fn udf_pages_preserve_zero_and_omit_absent_metadata() {
        for (wire, expected) in [
            (
                json!({"result":[],"limit":25,"totalCount":0,"nextCursor":null}),
                Some(json!({"result":[],"limit":25,"totalCount":0})),
            ),
            (
                json!({"result":[],"limit":null,"totalCount":null,"nextCursor":null}),
                Some(json!({"result":[]})),
            ),
            (
                json!({"result":[{}],"nextCursor":"next page"}),
                Some(json!({"result":[{}],"nextCursor":"next page"})),
            ),
            (json!({"result":null}), None),
            (json!({}), None),
        ] {
            let response: ApiResponse<Vec<Udf>> = serde_json::from_value(wire.clone()).unwrap();
            match (UdfPage::from_response(response), expected) {
                (Ok(page), Some(expected)) => {
                    assert_eq!(serde_json::to_value(page).unwrap(), expected, "{wire}")
                }
                (Err(_), None) => {}
                (result, expected) => panic!(
                    "{wire}: got {:?}, expected {expected:?}",
                    result.map(|page| serde_json::to_value(page).unwrap())
                ),
            }
        }
    }

    #[test]
    fn udf_builders_cover_minimal_and_maximal_variants() {
        for create in [true, false] {
            for kind in ["executable", "executable_pool"] {
                for full in [false, true] {
                    let mut input = definition(kind, create);
                    if full {
                        input.as_object_mut().unwrap().extend(json!({
                            "commandReadTimeout": 5000, "commandWriteTimeout": 6000,
                            "memoryLimitMib": 128, "deterministic": false,
                            "sendChunkHeader": false, "format": "JSONEachRow", "returnName": "result",
                            "sandboxType": "netenable", "sandboxVersion": "v3",
                            "maxCommandExecutionTime": 20,
                            "poolSize": if kind == "executable_pool" { json!(4) } else { Value::Null }
                        }).as_object().unwrap().clone());
                    }
                    let output = if create {
                        let request =
                            build_udf_create_request(input.clone(), "upload-1", DEFINITION_FILE)
                                .unwrap();
                        match &request {
                            UdfCreateRequest::UdfCreateRequestV1(body) => {
                                assert_eq!(body.upload_id, "upload-1");
                                assert_eq!(body.deterministic, full.then_some(false));
                                assert_eq!(body.memory_limit_mib, full.then_some(128));
                            }
                            UdfCreateRequest::UdfCreateRequestV2(body) => {
                                assert_eq!(body.pool_size, full.then_some(4));
                                assert_eq!(body.memory_limit_mib, full.then_some(128));
                            }
                            _ => panic!("unexpected union variant"),
                        }
                        serde_json::to_value(request).unwrap()
                    } else {
                        let request = build_udf_version_create_request(
                            input.clone(),
                            "upload-1",
                            DEFINITION_FILE,
                        )
                        .unwrap();
                        match &request {
                            UdfVersionCreateRequest::UdfVersionCreateRequestV1(body) => {
                                assert_eq!(body.upload_id, "upload-1");
                                assert_eq!(body.deterministic, full.then_some(false));
                                assert_eq!(body.memory_limit_mib, full.then_some(128));
                            }
                            UdfVersionCreateRequest::UdfVersionCreateRequestV2(body) => {
                                assert_eq!(body.pool_size, full.then_some(4));
                                assert_eq!(body.memory_limit_mib, full.then_some(128));
                            }
                            _ => panic!("unexpected union variant"),
                        }
                        serde_json::to_value(request).unwrap()
                    };
                    input["uploadId"] = json!("upload-1");
                    // Builder strips local-only sandboxVersion.
                    input.as_object_mut().unwrap().remove("sandboxVersion");
                    if kind == "executable" {
                        input.as_object_mut().unwrap().remove("poolSize");
                    }
                    assert_eq!(output, input);
                }
            }
        }
    }

    #[test]
    fn udf_builders_omit_sandbox_version() {
        for value in [json!("v3"), json!("future")] {
            for kind in ["executable", "executable_pool"] {
                let mut create = definition(kind, true);
                create["sandboxVersion"] = value.clone();
                let request = build_udf_create_request(create, "fresh", DEFINITION_FILE).unwrap();
                let body = serde_json::to_value(request).unwrap();
                assert!(body.get("sandboxVersion").is_none(), "{kind}");
                assert_eq!(body["uploadId"], json!("fresh"));

                let mut version = definition(kind, false);
                version["sandboxVersion"] = value.clone();
                let request =
                    build_udf_version_create_request(version, "fresh", DEFINITION_FILE).unwrap();
                let body = serde_json::to_value(request).unwrap();
                assert!(body.get("sandboxVersion").is_none(), "{kind}");
            }
        }
    }

    #[test]
    fn udf_builders_reject_lossy_or_incomplete_requests() {
        for (key, value) in [
            ("type", json!("future")),
            ("runtime", json!("future")),
            ("sandboxType", json!("future")),
            ("deterministic", Value::Null),
            ("deterministic", json!("false")),
            ("memoryLimitMib", json!(0)),
            ("memoryLimitMib", json!(1048577)),
            ("commandReadTimeout", json!(-1)),
            ("poolSize", json!(2)),
            ("typo", Value::Null),
            ("uploadId", json!("old")),
            (
                "arguments",
                json!([{"name": "x", "type": "String", "typo": null}]),
            ),
            ("functionName", json!("../oops")),
        ] {
            let mut input = definition("executable", true);
            input[key] = value;
            assert!(
                build_udf_create_request(input, "fresh", DEFINITION_FILE).is_err(),
                "{key}"
            );
        }
        for required in ["type", "runtime", "arguments", "returnType", "functionName"] {
            let mut input = definition("executable", true);
            input.as_object_mut().unwrap().remove(required);
            assert!(
                build_udf_create_request(input, "fresh", DEFINITION_FILE).is_err(),
                "{required}"
            );
        }
        assert!(build_udf_version_create_request(json!({}), "fresh", DEFINITION_FILE).is_err());
        assert!(
            build_udf_version_create_request(
                definition("executable", true),
                "fresh",
                DEFINITION_FILE
            )
            .is_err()
        );
        let mut nullable = definition("executable", true);
        nullable["memoryLimitMib"] = Value::Null;
        assert!(build_udf_create_request(nullable, "fresh", DEFINITION_FILE).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn local_udf_scaffold_definition_builds_a_cloud_create_request() {
        use crate::local::cli::{UdfRuntimeArg, UdfTypeArg};
        for (runtime, kind, expected) in [
            (
                UdfRuntimeArg::Python311,
                UdfTypeArg::Executable,
                UdfRuntime::Python3_11,
            ),
            (
                UdfRuntimeArg::Native,
                UdfTypeArg::ExecutablePool,
                UdfRuntime::Native,
            ),
        ] {
            let text = crate::local::udf::definition_template("my_fn", runtime, kind);
            let value: Value = serde_json::from_str(&text).unwrap();
            match build_udf_create_request(value, "fresh", DEFINITION_FILE).unwrap() {
                UdfCreateRequest::UdfCreateRequestV1(body) => {
                    assert_eq!(kind, UdfTypeArg::Executable);
                    assert_eq!(body.runtime, expected);
                    assert_eq!(body.function_name, "my_fn");
                }
                UdfCreateRequest::UdfCreateRequestV2(body) => {
                    assert_eq!(kind, UdfTypeArg::ExecutablePool);
                    assert_eq!(body.runtime, expected);
                    assert_eq!(body.upload_id, "fresh");
                }
                UdfCreateRequest::Unknown(_) => panic!("known variant"),
            }
        }
    }

    fn write_python_dir(dir: &Path) {
        std::fs::create_dir_all(dir.join("lib/__pycache__")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let mut udf = definition("executable", true);
        udf["runtime"] = json!("python3.11");
        std::fs::write(dir.join("udf.json"), udf.to_string()).unwrap();
        std::fs::write(dir.join("main.py"), "import sys\n").unwrap();
        std::fs::write(dir.join("lib/helper.py"), "x = 1\n").unwrap();
        std::fs::write(dir.join("lib/__pycache__/helper.pyc"), "").unwrap();
        std::fs::write(dir.join(".env"), "SECRET=1\n").unwrap();
        std::fs::write(dir.join("bin/tool"), "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(dir.join("bin/tool"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }

    fn write_native_dir(dir: &Path) {
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("udf.json"),
            definition("executable", true).to_string(),
        )
        .unwrap();
        std::fs::write(dir.join("Cargo.toml"), "[package]\n").unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        for arch in ["amd64", "arm64"] {
            std::fs::create_dir_all(dir.join(arch)).unwrap();
            std::fs::write(dir.join(arch).join("main"), "binary\n").unwrap();
            #[cfg(unix)]
            std::fs::set_permissions(
                dir.join(arch).join("main"),
                std::fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }
        std::fs::write(dir.join("amd64/model.bin"), "weights\n").unwrap();
    }

    fn archive_names(file: &tempfile::NamedTempFile) -> Vec<String> {
        let bytes = std::fs::read(file.path()).unwrap();
        assert!(bytes.starts_with(b"PK\x03\x04"));
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        (0..archive.len())
            .map(|index| archive.by_index(index).unwrap().name().unwrap().to_string())
            .collect()
    }

    #[test]
    fn zip_entry_name_always_uses_forward_slashes() {
        assert_eq!(zip_entry_name(Path::new("main.py")).unwrap(), "main.py");
        assert_eq!(
            zip_entry_name(&Path::new("amd64").join("main")).unwrap(),
            "amd64/main"
        );
        assert_eq!(
            zip_entry_name(&Path::new("lib").join("nested").join("helper.py")).unwrap(),
            "lib/nested/helper.py"
        );
        assert!(zip_entry_name(Path::new("")).is_err());
        assert!(zip_entry_name(&Path::new("..").join("escape")).is_err());
    }

    #[test]
    fn package_source_dir_is_deterministic_and_applies_the_shared_walk() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("my_udf");
        write_python_dir(&dir);

        let first = package_source_dir(&dir, UdfRuntimeKind::Python311).unwrap();
        let second = package_source_dir(&dir, UdfRuntimeKind::Python311).unwrap();
        assert_eq!(
            std::fs::read(first.path()).unwrap(),
            std::fs::read(second.path()).unwrap()
        );
        assert_eq!(
            archive_names(&first),
            ["bin/", "bin/tool", "lib/", "lib/helper.py", "main.py"]
        );
        let mut archive = zip::ZipArchive::new(std::fs::File::open(first.path()).unwrap()).unwrap();
        #[cfg(unix)]
        {
            let tool = archive.by_name("bin/tool").unwrap();
            assert_eq!(tool.unix_mode().unwrap() & 0o111, 0o111);
        }
        let mut main = archive.by_name("main.py").unwrap();
        let mut contents = String::new();
        std::io::Read::read_to_string(&mut main, &mut contents).unwrap();
        assert_eq!(contents, "import sys\n");
    }

    #[test]
    fn native_archives_hold_only_the_architecture_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("my_udf");
        write_native_dir(&dir);
        let archive = package_source_dir(&dir, UdfRuntimeKind::Native).unwrap();
        assert_eq!(
            archive_names(&archive),
            [
                "amd64/",
                "amd64/main",
                "amd64/model.bin",
                "arm64/",
                "arm64/main"
            ]
        );
        let mut zip = zip::ZipArchive::new(std::fs::File::open(archive.path()).unwrap()).unwrap();
        assert_eq!(
            zip.by_name("arm64/main").unwrap().unix_mode().unwrap() & 0o111,
            0o111
        );

        std::fs::remove_file(dir.join("arm64/main")).unwrap();
        let error = package_source_dir(&dir, UdfRuntimeKind::Native).unwrap_err();
        let message = error.to_string();
        assert!(message.starts_with(&dir.display().to_string()), "{error}");
        assert!(
            message.contains("amd64/main") && message.contains("arm64/main"),
            "{error}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn package_source_dir_rejects_symlinks_and_missing_entrypoints_without_an_archive() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("my_udf");
        write_python_dir(&dir);
        std::fs::remove_file(dir.join("main.py")).unwrap();
        let error = package_source_dir(&dir, UdfRuntimeKind::Python311).unwrap_err();
        assert!(
            error.message.starts_with(&dir.display().to_string()),
            "{error}"
        );
        assert!(error.message.contains("main.py"), "{error}");
        assert_eq!(
            error.details.unwrap().code,
            CloudErrorCode::UdfSourceInvalid
        );

        std::fs::write(dir.join("main.py"), "").unwrap();
        std::os::unix::fs::symlink(dir.join("lib/helper.py"), dir.join("link.py")).unwrap();
        let error = package_source_dir(&dir, UdfRuntimeKind::Python311).unwrap_err();
        assert!(error.message.contains("link.py"), "{error}");
        assert_eq!(
            error.details.unwrap().code,
            CloudErrorCode::UdfSourceInvalid
        );

        let missing = tmp.path().join("missing");
        let error = package_source_dir(&missing, UdfRuntimeKind::Native).unwrap_err();
        assert!(
            error.message.starts_with(&missing.display().to_string()),
            "{error}"
        );
    }

    #[test]
    fn udf_json_failures_carry_the_local_udf_codes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("my_udf");
        write_python_dir(&dir);
        let code = |error: CloudError| error.details.map(|detail| detail.code);

        std::fs::write(dir.join("udf.json"), "{ not json").unwrap();
        let parse = definition_source(None, Some(&dir)).unwrap_err();
        assert_eq!(code(parse), Some(CloudErrorCode::UdfDefinitionInvalid));

        std::fs::remove_file(dir.join("udf.json")).unwrap();
        let missing = definition_source(None, Some(&dir)).unwrap_err();
        assert_eq!(missing.kind, CloudErrorKind::Generic);
        assert_eq!(code(missing), Some(CloudErrorCode::UdfSourceInvalid));

        let invalid = build_udf_create_request(serde_json::json!({}), "pending", DEFINITION_FILE)
            .map_err(definition_invalid)
            .unwrap_err();
        assert_eq!(code(invalid), Some(CloudErrorCode::UdfDefinitionInvalid));

        let read = input_error(UdfInputError::Read {
            path: dir.join("udf.json"),
            source: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        });
        assert!(read.details.is_none());
        assert_eq!(read.failure.unwrap().kind, FailureKind::Io);

        let usage = definition_invalid(CloudError::usage("bad"));
        assert!(usage.details.is_none());
        let structured =
            definition_invalid(input_error(UdfInputError::Missing { path: dir.clone() }));
        assert_eq!(code(structured), Some(CloudErrorCode::UdfSourceInvalid));
    }

    #[test]
    fn sources_resolve_under_dir_and_definitions_prefer_file() {
        let tmp = tempfile::tempdir().unwrap();
        let parent = tmp.path().join("udfs");
        let dir = parent.join("my_udf");
        write_python_dir(&dir);
        let dir_arg = UdfDirArg {
            dir: Some(parent.clone()),
        };
        assert_eq!(resolve_source(&dir_arg, "my_udf").unwrap(), dir);
        let missing = resolve_source(&dir_arg, "nope").unwrap_err();
        assert_eq!(missing.kind, CloudErrorKind::Usage);
        let nope = parent.join("nope").display().to_string();
        assert!(missing.message.starts_with(&nope), "{missing}");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&dir, parent.join("linked")).unwrap();
            let linked = resolve_source(&dir_arg, "linked").unwrap_err();
            assert_eq!(linked.kind, CloudErrorKind::Usage);
            let linked_path = parent.join("linked").display().to_string();
            assert!(linked.message.starts_with(&linked_path), "{linked}");
            assert_ne!(
                missing.message.strip_prefix(&nope),
                linked.message.strip_prefix(&linked_path)
            );
        }

        let override_path = tmp.path().join("override.json");
        std::fs::write(
            &override_path,
            definition("executable_pool", true).to_string(),
        )
        .unwrap();
        let from_dir = definition_source(None, Some(&dir)).unwrap();
        assert_eq!(from_dir["runtime"], "python3.11");
        let from_file =
            definition_source(Some(override_path.to_str().unwrap()), Some(&dir)).unwrap();
        assert_eq!(from_file["type"], "executable_pool");
        assert_eq!(
            definition_source(None, None).unwrap_err().kind,
            CloudErrorKind::Usage
        );

        assert!(check_definition_name(&from_dir, None, Some(&dir), "my_udf").is_ok());
        let mismatch = check_definition_name(&from_dir, None, Some(&dir), "other").unwrap_err();
        assert_eq!(mismatch.kind, CloudErrorKind::Usage);
        let label = format!("{}: ", dir.join("udf.json").display());
        let detail = mismatch.message.strip_prefix(&label).expect("source label");
        let at = |needle: &str| detail.find(needle).expect(needle);
        assert!(at("functionName") < at("my_udf") && at("my_udf") < at("other"));
        let from_file = check_definition_name(&from_dir, Some("def.json"), None, "other");
        let from_file = from_file.unwrap_err();
        assert_eq!(from_file.kind, CloudErrorKind::Usage);
        assert!(
            from_file.to_string().starts_with("def.json: "),
            "{from_file}"
        );
        let from_stdin = check_definition_name(&from_dir, Some("-"), None, "other").unwrap_err();
        assert!(
            from_stdin.to_string().starts_with("<stdin>: "),
            "{from_stdin}"
        );
        assert!(check_definition_name(&from_dir, Some("def.json"), None, "my_udf").is_ok());
    }

    #[test]
    fn schema_errors_name_the_definition_file_and_path() {
        let origin = "defs/fn.json";
        let mut create = definition("executable", true);
        create["deterministic"] = json!("yes");
        let mut version = definition("executable_pool", false);
        version["deterministic"] = json!("yes");
        for error in [
            build_udf_create_request(create, "fresh", origin).unwrap_err(),
            build_udf_version_create_request(version, "fresh", origin).unwrap_err(),
        ] {
            assert_eq!(error.kind, CloudErrorKind::Usage);
            assert!(error.message.contains(origin), "{error}");
            assert!(error.message.contains("`deterministic`"), "{error}");
        }
    }

    #[test]
    fn request_runtimes_map_to_the_shared_kind() {
        let python = build_udf_create_request(
            {
                let mut value = definition("executable", true);
                value["runtime"] = json!("python3.11");
                value
            },
            "fresh",
            DEFINITION_FILE,
        )
        .unwrap();
        assert_eq!(
            create_request_runtime(&python).unwrap(),
            UdfRuntimeKind::Python311
        );
        let native = build_udf_version_create_request(
            definition("executable_pool", false),
            "fresh",
            DEFINITION_FILE,
        )
        .unwrap();
        assert_eq!(
            version_request_runtime(&native).unwrap(),
            UdfRuntimeKind::Native
        );
        assert!(runtime_kind(&UdfRuntime::Unknown("future".into())).is_err());
    }

    fn outcome(result: CloudResult<Outcome>) -> String {
        match result {
            Ok(Outcome::Done) => "done".into(),
            Ok(Outcome::Pending(state)) => format!("pending:{state}"),
            Ok(Outcome::Failed(reason, _)) => format!("failed:{reason}"),
            Err(error) => format!("error:{error}"),
        }
    }

    #[test]
    fn wake_states_are_classified_closed_and_timeouts_name_their_follow_up() {
        assert_eq!(
            outcome(classify_wake_state(Some(&ServiceState::Running))),
            "done"
        );
        assert_eq!(
            outcome(classify_wake_state(Some(&ServiceState::Awaking))),
            "pending:awaking"
        );
        assert_eq!(
            outcome(classify_wake_state(Some(&ServiceState::Idle))),
            "pending:idle"
        );
        assert_eq!(
            outcome(classify_wake_state(Some(&ServiceState::Unknown(
                "warming".into()
            )))),
            "pending:warming"
        );
        let stopped = outcome(classify_wake_state(Some(&ServiceState::Stopped)));
        assert!(stopped.starts_with("failed:"), "{stopped}");
        assert!(stopped.contains("stopped"), "{stopped}");
        assert!(
            stopped.contains("`cloud clickhouse start --clickhouse <ID_OR_NAME>`"),
            "{stopped}"
        );
        assert!(outcome(classify_wake_state(None)).starts_with("error:"));

        let timeout = wait_timeout_error(
            "the wake of service svc-1",
            Duration::from_secs(7),
            "awaking",
            &check_hint("clickhousectl cloud clickhouse get --clickhouse svc-1"),
        );
        assert!(
            timeout.message.starts_with("the wake of service svc-1"),
            "{timeout}"
        );
        assert!(timeout.message.contains("7s"), "{timeout}");
        assert!(
            timeout
                .message
                .ends_with("`clickhousectl cloud clickhouse get --clickhouse svc-1`"),
            "{timeout}"
        );
        assert_eq!(timeout.failure.unwrap().kind, FailureKind::Timeout);
    }

    #[test]
    fn wake_actions_and_messages_follow_the_typed_424_payload() {
        let detail = |error: &CloudError| {
            error
                .details
                .as_deref()
                .map(|detail| (detail.code, detail.command.clone()))
        };
        let idle = UdfAttachResponse424 {
            code: Some(UdfAttachErrorCode::ServiceIdle),
            service_state: Some(ServiceState::Idle),
            can_wake: Some(true),
            ..Default::default()
        };
        assert_eq!(wake_action(&idle), WakeAction::Wake);
        let error = attach_unavailable_error(
            CloudError::new("service is idle")
                .with_failure(ApiFailure::with_status(FailureKind::Http4xx, 424)),
            &idle,
            "svc-1",
            AttachCaller::Attach,
        );
        let (first, hint) = error.message.split_once('\n').expect("a hint line");
        assert_eq!(first, "service is idle (SERVICE_IDLE)");
        assert!(hint.contains("--wake"), "{hint}");
        assert!(
            hint.contains("`clickhousectl cloud clickhouse wake --clickhouse svc-1`"),
            "{hint}"
        );
        assert_eq!(
            detail(&error),
            Some((
                CloudErrorCode::ServiceIdle,
                Some("clickhousectl cloud clickhouse wake --clickhouse svc-1".into())
            ))
        );
        assert_eq!(error.details.as_deref().unwrap().message, error.message);
        assert_eq!(
            error.failure,
            Some(ApiFailure::with_status(FailureKind::Http4xx, 424))
        );

        let awaking = UdfAttachResponse424 {
            code: Some(UdfAttachErrorCode::ServiceNotRunning),
            service_state: Some(ServiceState::Awaking),
            can_wake: Some(false),
            ..Default::default()
        };
        assert_eq!(wake_action(&awaking), WakeAction::WaitOnly);
        let error = attach_unavailable_error(
            CloudError::new("not running"),
            &awaking,
            "svc-1",
            AttachCaller::Attach,
        );
        let (first, hint) = error.message.split_once('\n').expect("a hint line");
        assert!(first.starts_with("not running ("), "{first}");
        assert!(
            first.contains("SERVICE_NOT_RUNNING") && first.contains("awaking"),
            "{first}"
        );
        assert!(hint.contains("--wake"), "{hint}");
        assert!(!hint.contains("cloud clickhouse wake"), "{hint}");
        assert_eq!(
            detail(&error),
            Some((CloudErrorCode::ServiceNotRunning, None))
        );

        let stopped = UdfAttachResponse424 {
            code: Some(UdfAttachErrorCode::ServiceStopped),
            service_state: Some(ServiceState::Stopped),
            can_wake: Some(false),
            ..Default::default()
        };
        assert_eq!(wake_action(&stopped), WakeAction::GiveUp);
        let error = attach_unavailable_error(
            CloudError::new("stopped"),
            &stopped,
            "svc-1",
            AttachCaller::Attach,
        );
        let (first, hint) = error.message.split_once('\n').expect("a hint line");
        assert_eq!(first, "stopped (SERVICE_STOPPED)");
        assert!(
            hint.contains("`clickhousectl cloud clickhouse start --clickhouse svc-1`"),
            "{hint}"
        );
        assert!(!hint.contains("--wake"), "{hint}");
        assert_eq!(
            detail(&error),
            Some((
                CloudErrorCode::ServiceStopped,
                Some("clickhousectl cloud clickhouse start --clickhouse svc-1".into())
            ))
        );

        let not_running_stopped = UdfAttachResponse424 {
            code: Some(UdfAttachErrorCode::ServiceNotRunning),
            service_state: Some(ServiceState::Stopped),
            ..Default::default()
        };
        let error = attach_unavailable_error(
            CloudError::new("not running"),
            &not_running_stopped,
            "svc-1",
            AttachCaller::Attach,
        );
        assert_eq!(error.message.lines().count(), 1, "{error}");
        assert!(error.message.starts_with("not running ("), "{error}");
        assert!(
            error.message.contains("SERVICE_NOT_RUNNING") && error.message.contains("stopped"),
            "{error}"
        );
        assert_eq!(
            detail(&error),
            Some((CloudErrorCode::ServiceNotRunning, None))
        );

        let untyped = UdfAttachResponse424::default();
        assert_eq!(wake_action(&untyped), WakeAction::GiveUp);
        let plain = CloudError::new("dependency unavailable")
            .with_failure(ApiFailure::new(FailureKind::Http4xx));
        let error = attach_unavailable_error(plain, &untyped, "svc-1", AttachCaller::Attach);
        assert_eq!(error.to_string(), "dependency unavailable");
        assert_eq!(error.failure.unwrap().kind, FailureKind::Http4xx);
        assert!(error.details.is_none());

        let unknown = UdfAttachResponse424 {
            code: Some(UdfAttachErrorCode::Unknown("SERVICE_FUTURE".into())),
            ..Default::default()
        };
        assert_eq!(attach_unavailable_code(&unknown), None);
    }

    #[test]
    fn deploy_attach_failures_resume_with_the_built_version() {
        let resume = DeployResume {
            name: "my_udf",
            service: "svc-1",
            version: 5,
        };
        let detail = |error: &CloudError| {
            let detail = error.details.as_deref().unwrap();
            assert_eq!(detail.message, error.message);
            (detail.code, detail.command.clone())
        };
        let deploy_error = |response: &UdfAttachResponse424| {
            resume.after_build(attach_unavailable_error(
                CloudError::new("unavailable"),
                response,
                "svc-1",
                AttachCaller::Deploy,
            ))
        };

        for response in [
            UdfAttachResponse424 {
                code: Some(UdfAttachErrorCode::ServiceIdle),
                service_state: Some(ServiceState::Idle),
                can_wake: Some(true),
                ..Default::default()
            },
            UdfAttachResponse424 {
                code: Some(UdfAttachErrorCode::ServiceNotRunning),
                service_state: Some(ServiceState::Awaking),
                ..Default::default()
            },
        ] {
            let error = deploy_error(&response);
            assert_eq!(error.message.lines().count(), 2, "{error}");
            let (_, command) = detail(&error);
            assert_eq!(
                command.as_deref(),
                Some(
                    "clickhousectl cloud udf attach --udf my_udf --clickhouse svc-1 --version 5 --wake"
                )
            );
            assert!(
                error
                    .message
                    .ends_with("`clickhousectl cloud udf attach --udf my_udf --clickhouse svc-1 --version 5 --wake`"),
                "{error}"
            );
        }

        let stopped = UdfAttachResponse424 {
            code: Some(UdfAttachErrorCode::ServiceStopped),
            service_state: Some(ServiceState::Stopped),
            ..Default::default()
        };
        let error = deploy_error(&stopped);
        assert_eq!(
            detail(&error),
            (
                CloudErrorCode::ServiceStopped,
                Some("clickhousectl cloud clickhouse start --clickhouse svc-1".into())
            )
        );
        assert!(
            error
                .message
                .contains("`clickhousectl cloud clickhouse start --clickhouse svc-1`")
        );
        assert!(
            error.message.ends_with(
                "`clickhousectl cloud udf attach --udf my_udf --clickhouse svc-1 --version 5`"
            ),
            "{error}"
        );

        let error = resume.after_build(CloudError::new("boom"));
        assert!(error.details.is_none());
        let (first, resume_line) = error.message.split_once('\n').expect("a resume line");
        assert_eq!(first, "boom");
        assert!(
            resume_line.ends_with(
                "`clickhousectl cloud udf attach --udf my_udf --clickhouse svc-1 --version 5`"
            ),
            "{error}"
        );
    }

    #[test]
    fn deploy_build_waits_resume_only_while_the_build_may_finish() {
        let resume = DeployResume {
            name: "my_udf",
            service: "svc-1",
            version: 5,
        };
        let timeout = resume.after_build_wait(wait_timeout_error(
            "the build of UDF my_udf version 5",
            Duration::from_secs(1),
            "building",
            &check_hint("clickhousectl cloud udf get --udf my_udf"),
        ));
        let (first, resume_line) = timeout.message.split_once('\n').expect("a resume line");
        assert!(
            first.starts_with("the build of UDF my_udf version 5"),
            "{first}"
        );
        assert!(
            resume_line.ends_with(
                "`clickhousectl cloud udf attach --udf my_udf --clickhouse svc-1 --version 5`"
            ),
            "{resume_line}"
        );
        assert_eq!(timeout.failure.unwrap().kind, FailureKind::Timeout);

        let transient = resume.after_build_wait(
            CloudError::new("bad gateway")
                .with_failure(ApiFailure::with_status(FailureKind::Http5xx, 502)),
        );
        assert!(transient.message.contains("--version 5"));

        let failed = CloudError::new("the build failed: boom").with_details(CloudErrorDetail::new(
            CloudErrorCode::Other,
            "the build failed: boom",
        ));
        assert_eq!(
            resume.after_build_wait(failed).message,
            "the build failed: boom"
        );
        let missing = CloudError::new("not found")
            .with_failure(ApiFailure::with_status(FailureKind::Http4xx, 404));
        assert_eq!(resume.after_build_wait(missing).message, "not found");
    }

    #[test]
    fn deploy_summaries_name_the_udf_version_and_service() {
        let created = deploy_summary("created", "my_udf", 5, "svc-1");
        let added = deploy_summary("version_created", "my_udf", 5, "svc-1");
        for summary in [&created, &added] {
            assert_eq!(summary.lines().count(), 1, "{summary}");
            for id in ["my_udf", "5", "svc-1"] {
                assert!(summary.contains(id), "{summary}");
            }
        }
        assert_ne!(created, added);
    }

    #[test]
    fn wake_wait_failures_carry_a_service_state_code() {
        let code = |state: ServiceState| match classify_wake_state(Some(&state)) {
            Ok(Outcome::Failed(_, code)) => code,
            _ => panic!("{state} should fail the wait"),
        };
        for state in [ServiceState::Stopped, ServiceState::Stopping] {
            assert_eq!(code(state), CloudErrorCode::ServiceStopped);
        }
        for state in [
            ServiceState::Terminating,
            ServiceState::Terminated,
            ServiceState::Softdeleting,
            ServiceState::Softdeleted,
            ServiceState::Failed,
        ] {
            assert_eq!(code(state), CloudErrorCode::ServiceNotRunning);
        }
    }

    #[test]
    fn build_and_deployment_next_steps_poll_the_exact_version_and_attachment() {
        let build = udf_version_next("org-1", "my_udf", 3);
        assert_eq!(
            build.command,
            "clickhousectl cloud udf get --udf my_udf --version 3 --org org-1 --json"
        );
        assert_eq!(build.field, "status");
        assert_eq!(build.until, [json!("ready")]);
        assert_eq!(build.fail_on, [json!("error")]);
        assert_eq!(build.until_error_code, None);
        // The poll command parses, and reads that version, not the latest.
        let get = build.command.split_whitespace().skip(1).collect::<Vec<_>>();
        let cli = Cli::try_parse_from(std::iter::once("chctl").chain(get)).unwrap();
        let Commands::Cloud(cloud) = cli.command else {
            panic!("cloud");
        };
        let CloudCommands::Udf(udf) = cloud.command else {
            panic!("udf");
        };
        let UdfCommands::Get { name, version } = udf.command else {
            panic!("udf get");
        };
        assert_eq!((name.function_name.as_str(), version), ("my_udf", Some(3)));

        let deployment = udf_attachment_next("org-1", "my_udf", "svc-1");
        assert_eq!(
            deployment.command,
            "clickhousectl cloud udf attachment get --udf my_udf --clickhouse svc-1 --org org-1 --json"
        );
        assert_eq!(deployment.field, "status");
        assert_eq!(deployment.until, [json!("deployed"), json!("standby")]);
        assert_eq!(
            deployment.fail_on,
            [json!("error"), json!("deprovisioning")]
        );
        assert_eq!(deployment.until_error_code, None);
    }

    #[test]
    fn a_failed_build_wait_carries_the_build_error() {
        let failed = || {
            CloudError::new("the build failed: status is error").with_details(
                CloudErrorDetail::new(
                    CloudErrorCode::OperationFailed,
                    "the build failed: status is error",
                ),
            )
        };
        let udf = |error: Option<&str>| Udf {
            status: Some(UdfStatus::Error),
            error: error.map(str::to_owned),
            ..Default::default()
        };
        let error = with_build_error(failed(), Some(&udf(Some("pip failed\n"))));
        assert_eq!(error.code(), CloudErrorCode::OperationFailed);
        assert!(error.message.ends_with("\npip failed"), "{error}");
        assert_eq!(error.details.unwrap().message, error.message);
        for last in [None, Some(udf(None)), Some(udf(Some("  ")))] {
            assert_eq!(
                with_build_error(failed(), last.as_ref()).message,
                failed().message
            );
        }
        // Only a build that ended on `error` has a build error to add.
        let timeout =
            CloudError::new("timed out").with_failure(ApiFailure::new(FailureKind::Timeout));
        assert_eq!(
            with_build_error(timeout, Some(&udf(Some("pip failed")))).message,
            "timed out"
        );

        assert_eq!(
            build_identity(&Udf {
                function_name: Some("my_udf".into()),
                version: Some(3),
                ..Default::default()
            })
            .unwrap(),
            ("my_udf".to_string(), 3)
        );
        assert!(build_identity(&Udf::default()).is_err());
        assert_eq!(
            with_resume(CloudError::new("boom"), "resume here").to_string(),
            "boom\nresume here"
        );
    }

    #[test]
    fn udf_deploy_parses_its_flags_and_takes_the_service_from_the_flag_or_pin() {
        use clap::error::ErrorKind;
        let UdfCommands::Deploy(args) =
            parse_udf(&["deploy", "--udf", "my_udf", "--clickhouse", "svc-1"]).command
        else {
            panic!("deploy");
        };
        assert_eq!(args.name, "my_udf");
        assert_eq!(args.service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(args.dir.dir, None);
        assert_eq!(args.wait_timeout, None);
        assert_eq!(
            WaitTimeout::from_flag(args.wait_timeout),
            WaitTimeout::Default(crate::cloud::wait::DEFAULT_WAIT_TIMEOUT)
        );
        assert!(!args.no_wake);

        // Deploy always waits, so --wait-timeout needs no --wait.
        let UdfCommands::Deploy(args) = parse_udf(&[
            "deploy",
            "--udf",
            "my_udf",
            "--dir",
            "funcs",
            "--wait-timeout",
            "30",
            "--no-wake",
        ])
        .command
        else {
            panic!("deploy");
        };
        assert!(args.service.clickhouse.is_none());
        assert_eq!(args.dir.dir, Some(PathBuf::from("funcs")));
        assert_eq!(args.wait_timeout, Some(30));
        assert!(args.no_wake);

        for (args, kind) in [
            (
                vec!["deploy", "--clickhouse", "svc-1"],
                ErrorKind::MissingRequiredArgument,
            ),
            (vec!["deploy", "--udf", "../x"], ErrorKind::ValueValidation),
            (
                vec!["deploy", "--udf", "my_udf", "--wait"],
                ErrorKind::UnknownArgument,
            ),
        ] {
            let mut all = vec!["chctl", "cloud", "udf"];
            all.extend(args.iter().copied());
            assert_eq!(
                Cli::try_parse_from(all).err().unwrap().kind(),
                kind,
                "{args:?}"
            );
        }
    }

    #[test]
    fn udf_wait_flags_need_a_wait_and_wake_starts_one() {
        use clap::error::ErrorKind;
        let UdfCommands::Attach { wake, wait, .. } = parse_udf(&[
            "attach",
            "--udf",
            "my_udf",
            "--wake",
            "--wait-timeout",
            "30",
        ])
        .command
        else {
            panic!("attach");
        };
        assert!(wake);
        assert_eq!(
            wait,
            WaitArgs {
                wait: false,
                wait_timeout: Some(30)
            }
        );
        let UdfCommands::Attach { wake, wait, .. } =
            parse_udf(&["attach", "--udf", "my_udf", "--wake", "--wait"]).command
        else {
            panic!("attach");
        };
        assert!(wake && wait.wait);

        let UdfCommands::Create(input) = parse_udf(&[
            "create",
            "--name",
            "my_udf",
            "--wait",
            "--wait-timeout",
            "5",
        ])
        .command
        else {
            panic!("create");
        };
        assert_eq!(
            input.wait,
            WaitArgs {
                wait: true,
                wait_timeout: Some(5)
            }
        );
        let UdfCommands::Version {
            command: UdfVersionCommands::Create { wait, .. },
        } = parse_udf(&["version", "create", "--udf", "my_udf", "--wait"]).command
        else {
            panic!("version create");
        };
        assert!(wait.wait);

        for args in [
            vec!["attach", "--udf", "my_udf", "--wait-timeout", "30"],
            vec!["create", "--name", "my_udf", "--wait-timeout", "30"],
            vec![
                "version",
                "create",
                "--udf",
                "my_udf",
                "--wait-timeout",
                "30",
            ],
        ] {
            let mut all = vec!["chctl", "cloud", "udf"];
            all.extend(args.iter().copied());
            let error = Cli::try_parse_from(all).err().unwrap();
            assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument, "{args:?}");
        }
    }

    fn parse_udf(args: &[&str]) -> UdfArgs {
        let mut all = vec!["chctl", "cloud", "udf"];
        all.extend_from_slice(args);
        all.extend(["--org", "org-1"]);
        let cli = Cli::try_parse_from(all).unwrap();
        let Commands::Cloud(cloud) = cli.command else {
            panic!("cloud");
        };
        let CloudCommands::Udf(udf) = cloud.command else {
            panic!("udf");
        };
        udf
    }

    #[test]
    fn udf_name_dir_and_wake_flags_parse_and_conflict() {
        use clap::error::ErrorKind;
        let UdfCommands::Create(input) = parse_udf(&["create", "--name", "my_udf"]).command else {
            panic!("create");
        };
        assert_eq!(input.name.as_deref(), Some("my_udf"));
        assert_eq!(input.dir.dir, None);
        assert!(input.config.is_none());
        assert!(input.artifact.is_none());

        let UdfCommands::Create(input) =
            parse_udf(&["create", "--name", "my_udf", "--dir", "../shared/udfs"]).command
        else {
            panic!("create");
        };
        assert_eq!(input.dir.dir, Some(PathBuf::from("../shared/udfs")));
        assert!(input.config.is_none());

        let UdfCommands::Create(input) =
            parse_udf(&["create", "--file", "def.json", "--artifact", "code.zip"]).command
        else {
            panic!("create");
        };
        assert!(input.name.is_none());
        assert_eq!(input.artifact, Some(PathBuf::from("code.zip")));

        let UdfCommands::Version {
            command: UdfVersionCommands::Create { input, name, .. },
        } = parse_udf(&["version", "create", "--udf", "my_udf", "--dir", "funcs"]).command
        else {
            panic!("version create");
        };
        assert_eq!(name.function_name, "my_udf");
        assert_eq!(input.dir.dir, Some(PathBuf::from("funcs")));
        assert!(input.artifact.is_none());

        let UdfCommands::Attach {
            target,
            wake,
            version,
            ..
        } = parse_udf(&[
            "attach",
            "--udf",
            "my_udf",
            "--clickhouse",
            "svc-1",
            "--wake",
        ])
        .command
        else {
            panic!("attach");
        };
        assert_eq!(target.name.function_name, "my_udf");
        assert_eq!(target.service.clickhouse.as_deref(), Some("svc-1"));
        assert!(wake);
        assert_eq!(version, None);
        let UdfCommands::Attach { target, wake, .. } =
            parse_udf(&["attach", "--udf", "my_udf"]).command
        else {
            panic!("attach");
        };
        assert!(target.service.clickhouse.is_none());
        assert!(!wake);

        for (args, kind) in [
            (
                vec!["create", "--name", "my_udf", "--artifact", "z.zip"],
                ErrorKind::ArgumentConflict,
            ),
            (
                vec!["create", "--dir", "d", "--file", "f", "--artifact", "z.zip"],
                ErrorKind::ArgumentConflict,
            ),
            (
                vec!["create", "--file", "f"],
                ErrorKind::MissingRequiredArgument,
            ),
            (
                vec!["create", "--artifact", "z.zip"],
                ErrorKind::MissingRequiredArgument,
            ),
            (vec!["create"], ErrorKind::MissingRequiredArgument),
            (vec!["create", "--name", "../x"], ErrorKind::ValueValidation),
            (
                vec![
                    "version",
                    "create",
                    "--udf",
                    "my_udf",
                    "--artifact",
                    "z.zip",
                ],
                ErrorKind::MissingRequiredArgument,
            ),
            (
                vec![
                    "version",
                    "create",
                    "--udf",
                    "my_udf",
                    "--dir",
                    "d",
                    "--artifact",
                    "z",
                    "--file",
                    "f",
                ],
                ErrorKind::ArgumentConflict,
            ),
            (
                vec!["create", "--name", "my_udf", "--file", "f.json"],
                ErrorKind::ArgumentConflict,
            ),
            (
                vec!["version", "create", "--udf", "my_udf", "--file", "f.json"],
                ErrorKind::MissingRequiredArgument,
            ),
            (
                vec!["attach", "--clickhouse", "svc-1"],
                ErrorKind::MissingRequiredArgument,
            ),
        ] {
            let mut all = vec!["chctl", "cloud", "udf"];
            all.extend(args.iter().copied());
            assert_eq!(
                Cli::try_parse_from(all).err().unwrap().kind(),
                kind,
                "{args:?}"
            );
        }
    }

    #[test]
    fn udf_create_usage_and_missing_input_lead_with_name() {
        use clap::CommandFactory;
        use clap::error::{ContextKind, ContextValue};
        let mut cli = Cli::command();
        let create = cli
            .find_subcommand_mut("cloud")
            .and_then(|c| c.find_subcommand_mut("udf"))
            .and_then(|c| c.find_subcommand_mut("create"))
            .expect("cloud udf create");
        let usage = create.render_usage().to_string();
        let forms: Vec<&str> = usage.lines().collect();
        assert_eq!(forms.len(), 2, "{usage}");
        assert!(
            forms[0].ends_with("create [OPTIONS] --name <NAME>"),
            "{usage}"
        );
        assert!(!forms[1].contains("NAME"), "{usage}");
        assert!(
            forms[1].contains("--file <PATH>") && forms[1].contains("--artifact <PATH>"),
            "{usage}"
        );

        let error = Cli::try_parse_from(["chctl", "cloud", "udf", "create"])
            .err()
            .unwrap();
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
        assert_eq!(error.exit_code(), 2);
        let Some(ContextValue::Strings(missing)) = error.get(ContextKind::InvalidArg) else {
            panic!("missing arguments");
        };
        assert_eq!(missing, &["--name <NAME>".to_string()]);
    }

    #[test]
    fn udf_clap_auth_classification_and_values() {
        for (args, write) in [
            (vec!["list", "--cursor", "-next", "--limit", "2"], false),
            (vec!["get", "--udf", "my_udf"], false),
            (vec!["delete", "--udf", "my_udf"], true),
            (
                vec!["create", "--file", "-", "--artifact", "code.zip"],
                true,
            ),
            (vec!["create", "--name", "my_udf"], true),
            (
                vec!["deploy", "--udf", "my_udf", "--clickhouse", "svc-1"],
                true,
            ),
            (
                vec![
                    "attach",
                    "--udf",
                    "my_udf",
                    "--clickhouse",
                    "svc-1",
                    "--version",
                    "2",
                ],
                true,
            ),
            (vec!["attach", "--udf", "my_udf", "--wake"], true),
            (
                vec!["detach", "--udf", "my_udf", "--clickhouse", "svc-1"],
                true,
            ),
            (vec!["detach", "--udf", "my_udf"], true),
            (
                vec![
                    "attachment",
                    "list",
                    "--udf",
                    "my_udf",
                    "--cursor",
                    "next",
                    "--limit",
                    "100",
                ],
                false,
            ),
            (
                vec![
                    "attachment",
                    "get",
                    "--udf",
                    "my_udf",
                    "--clickhouse",
                    "svc-1",
                ],
                false,
            ),
            (vec!["attachment", "get", "--udf", "my_udf"], false),
            (vec!["version", "list", "--udf", "my_udf"], false),
            (
                vec![
                    "version",
                    "create",
                    "--udf",
                    "my_udf",
                    "--file",
                    "file.json",
                    "--artifact",
                    "code.zip",
                ],
                true,
            ),
            (vec!["version", "create", "--udf", "my_udf"], true),
            (
                vec!["version", "delete", "--udf", "my_udf", "--version", "3"],
                true,
            ),
        ] {
            let mut all = vec!["chctl", "cloud", "udf"];
            all.extend(args);
            all.extend(["--org", "org-1"]);
            let cli = Cli::try_parse_from(all).unwrap();
            let Commands::Cloud(cloud) = cli.command else {
                panic!("cloud");
            };
            assert_eq!(cloud.org.as_deref(), Some("org-1"));
            assert_eq!(cloud.command.is_write_command(), write);
            let CloudCommands::Udf(udf) = cloud.command else {
                panic!("udf");
            };

            match udf.command {
                UdfCommands::List(page) => {
                    assert_eq!(page.cursor.as_deref(), Some("-next"));
                    assert_eq!(page.limit, Some(2));
                }
                UdfCommands::Create(input) if input.name.is_none() => {
                    assert_eq!(input.config.as_deref(), Some("-"));
                    assert_eq!(input.artifact, Some(PathBuf::from("code.zip")));
                }
                UdfCommands::Attach { version, wake, .. } => {
                    assert!(version == Some(2) || wake);
                }
                UdfCommands::Version {
                    command: UdfVersionCommands::Create { input, .. },
                } if input.artifact.is_some() => {
                    assert_eq!(input.config.as_deref(), Some("file.json"));
                    assert_eq!(input.artifact, Some(PathBuf::from("code.zip")));
                }
                UdfCommands::Version {
                    command: UdfVersionCommands::Delete { name, version },
                } => {
                    assert_eq!(name.function_name, "my_udf");
                    assert_eq!(version, 3);
                }
                _ => {}
            }
        }
        for args in [
            vec!["list", "--limit", "0"],
            vec!["list", "--limit", "101"],
            vec!["list", "--udf", "my_udf"],
            vec!["attach", "--udf", "my_udf", "--version", "0"],
            vec!["version", "delete", "--udf", "my_udf", "--version", "0"],
            vec!["version", "delete", "--udf", "my_udf"],
            vec!["version", "delete", "--udf", "my_udf", "3"],
            vec!["get", "--udf", "../oops"],
            vec!["get", "my_udf"],
            vec!["create", "--file", "config.json"],
        ] {
            assert!(
                Cli::try_parse_from(["chctl", "cloud", "udf"].into_iter().chain(args)).is_err()
            );
        }
    }
}
