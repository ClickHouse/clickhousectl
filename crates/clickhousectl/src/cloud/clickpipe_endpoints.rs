//! `clickhousectl cloud clickpipe reverse-private-endpoint` — CRUD for ClickPipes reverse private endpoints.

use super::permissions::{CLICKHOUSE_BY_NAME, Conditional, Declaration as Permission};
use clickhouse_cloud_api::meta::operations as op;

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api(
        "clickpipe reverse-private-endpoint list",
        &[&op::CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_GET_LIST],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickpipe reverse-private-endpoint get",
        &[&op::CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_GET],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickpipe reverse-private-endpoint create",
        &[&op::CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_CREATE],
    )
    .when(&[
        CLICKHOUSE_BY_NAME,
        Conditional::flag("wait", &[&op::CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_GET]),
    ]),
    Permission::api(
        "clickpipe reverse-private-endpoint update",
        &[&op::CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_UPDATE],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
    Permission::api(
        "clickpipe reverse-private-endpoint delete",
        &[&op::CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_DELETE],
    )
    .when(&[CLICKHOUSE_BY_NAME]),
];

use crate::cloud::client::{
    CloudClient, CloudError, ResourceKind, ResourceLookup, Result as CloudResult,
};
use crate::cloud::output::{ABSENT, NextStep, json_with_next, or_absent, print_human};
use crate::cloud::selectors::ClickHouseSelector;
use crate::cloud::shared::{parse_serde_enum, resolve_org_id};
use crate::cloud::wait::{Completion, Subject, WaitArgs};
use clap::builder::NonEmptyStringValueParser;
use clap::builder::PossibleValuesParser;
use clap::{ArgGroup, Args, Subcommand};
use clickhouse_cloud_api::models::{
    CreateReversePrivateEndpoint, CreateReversePrivateEndpointMskauthentication,
    CreateReversePrivateEndpointType, CustomPrivateDnsMapping, ReversePrivateEndpoint,
    ReversePrivateEndpointStatus, UpdateReversePrivateEndpoint,
};
use tabled::{Table, Tabled, settings::Style};

const TYPE_VPC_ENDPOINT_SERVICE: &str = "VPC_ENDPOINT_SERVICE";
const TYPE_VPC_RESOURCE: &str = "VPC_RESOURCE";
const TYPE_MSK_MULTI_VPC: &str = "MSK_MULTI_VPC";
const TYPE_GCP_PSC_SERVICE_ATTACHMENT: &str = "GCP_PSC_SERVICE_ATTACHMENT";

#[derive(Subcommand)]
pub enum ReversePrivateEndpointCommands {
    /// List reverse private endpoints for a service
    List {
        #[command(flatten)]
        service: ClickHouseSelector,
    },

    /// Get reverse private endpoint details
    Get {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Reverse private endpoint ID (from `cloud clickpipe reverse-private-endpoint list`)
        #[arg(
            long = "endpoint-id",
            value_name = "ID",
            value_parser = NonEmptyStringValueParser::new()
        )]
        endpoint_id: String,
    },

    /// Create a reverse private endpoint
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Returns once the endpoint is created: pass --wait, or poll `next` until Ready.
  An AWS PrivateLink endpoint stays PendingAcceptance until the source account accepts it;
  --wait keeps waiting through that, up to --wait-timeout.")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the endpoint is Ready (progress on stderr)")))]
    Create(Box<ReversePrivateEndpointCreateArgs>),

    /// Replace a reverse private endpoint's DNS mappings
    #[command(group(
        ArgGroup::new("mapping_change")
            .required(true)
            .args(["custom_private_dns_mappings", "clear_custom_private_dns_mappings"])
    ))]
    Update {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Reverse private endpoint ID (from `cloud clickpipe reverse-private-endpoint list`)
        #[arg(
            long = "endpoint-id",
            value_name = "ID",
            value_parser = NonEmptyStringValueParser::new()
        )]
        endpoint_id: String,

        /// Custom private DNS name (repeatable; replaces the whole list)
        ///
        /// =TARGET_ID (VPC_RESOURCE, VPC_ENDPOINT_SERVICE) routes the name to that
        /// `dnsTargets` ID from `get`.
        #[arg(
            long = "custom-private-dns-mapping",
            value_name = "NAME[=TARGET_ID]",
            value_parser = parse_custom_private_dns_mapping
        )]
        custom_private_dns_mappings: Vec<CustomDnsMappingArg>,

        /// Remove all custom private DNS mappings
        #[arg(long)]
        clear_custom_private_dns_mappings: bool,
    },

    /// Delete a reverse private endpoint
    Delete {
        #[command(flatten)]
        service: ClickHouseSelector,

        /// Reverse private endpoint ID (from `cloud clickpipe reverse-private-endpoint list`)
        #[arg(
            long = "endpoint-id",
            value_name = "ID",
            value_parser = NonEmptyStringValueParser::new()
        )]
        endpoint_id: String,
    },
}

#[derive(Args, Debug)]
pub struct ReversePrivateEndpointCreateArgs {
    #[command(flatten)]
    pub service: ClickHouseSelector,

    /// Endpoint type
    ///
    /// A flag belonging to another type is rejected before any request is made.
    #[arg(long = "type", value_name = "TYPE", value_parser = PossibleValuesParser::new(CreateReversePrivateEndpointType::VALUES))]
    pub endpoint_type: String,

    /// Endpoint description (max 255 characters)
    #[arg(long)]
    pub description: String,

    /// VPC endpoint service name (required for --type VPC_ENDPOINT_SERVICE)
    #[arg(long)]
    pub vpc_endpoint_service_name: Option<String>,

    /// VPC resource configuration ID (required for --type VPC_RESOURCE)
    #[arg(long)]
    pub vpc_resource_configuration_id: Option<String>,

    /// VPC resource share ARN (required for --type VPC_RESOURCE)
    #[arg(long)]
    pub vpc_resource_share_arn: Option<String>,

    /// MSK cluster ARN (required for --type MSK_MULTI_VPC)
    #[arg(long)]
    pub msk_cluster_arn: Option<String>,

    /// MSK cluster authentication (required for --type MSK_MULTI_VPC)
    #[arg(long, value_parser = PossibleValuesParser::new(CreateReversePrivateEndpointMskauthentication::VALUES))]
    pub msk_authentication: Option<String>,

    /// GCP PSC service attachment URI (required for --type GCP_PSC_SERVICE_ATTACHMENT)
    ///
    /// Form: projects/{project}/regions/{region}/serviceAttachments/{name}
    #[arg(long)]
    pub gcp_service_attachment: Option<String>,

    /// Custom private DNS name, exact or leading wildcard (repeatable)
    ///
    /// Rejected with --type MSK_MULTI_VPC. On the AWS PrivateLink types ClickHouse
    /// support must enable it first. =TARGET_ID (VPC_RESOURCE: resource configuration
    /// ID; VPC_ENDPOINT_SERVICE: AZ ID such as use1-az1) routes the name to that
    /// target; it is not served until `dnsTargets` lists it.
    #[arg(
        long = "custom-private-dns-mapping",
        value_name = "NAME[=TARGET_ID]",
        value_parser = parse_custom_private_dns_mapping
    )]
    pub custom_private_dns_mappings: Vec<CustomDnsMappingArg>,

    #[command(flatten)]
    pub wait: WaitArgs,
}

/// Parsed `NAME[=TARGET_ID]` value for `--custom-private-dns-mapping`; omitted `target_id` uses the default target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomDnsMappingArg {
    pub name: String,
    pub target_id: Option<String>,
}

fn parse_custom_private_dns_mapping(value: &str) -> Result<CustomDnsMappingArg, String> {
    let (name, target_id) = match value.split_once('=') {
        Some((name, target_id)) => (name, Some(target_id)),
        None => (value, None),
    };
    if name.is_empty() {
        return Err("expected NAME or NAME=TARGET_ID with a non-empty NAME".to_string());
    }
    if target_id.is_some_and(str::is_empty) {
        return Err("TARGET_ID after '=' must not be empty".to_string());
    }
    Ok(CustomDnsMappingArg {
        name: name.to_string(),
        target_id: target_id.map(str::to_string),
    })
}

impl ReversePrivateEndpointCommands {
    pub fn is_write(&self) -> bool {
        match self {
            ReversePrivateEndpointCommands::List { .. } => false,
            ReversePrivateEndpointCommands::Get { .. } => false,
            ReversePrivateEndpointCommands::Create(_) => true,
            ReversePrivateEndpointCommands::Update { .. } => true,
            ReversePrivateEndpointCommands::Delete { .. } => true,
        }
    }

    pub(crate) fn create_validation_error(&self) -> Option<String> {
        let ReversePrivateEndpointCommands::Create(args) = self else {
            return None;
        };
        validate_create_args(args).err().map(|error| error.message)
    }
}

pub async fn run(
    client: &CloudClient,
    command: ReversePrivateEndpointCommands,
    json: bool,
) -> CloudResult<()> {
    match command {
        ReversePrivateEndpointCommands::List { service } => {
            endpoint_list(client, &service.resolve(client).await?, json).await
        }
        ReversePrivateEndpointCommands::Get {
            service,
            endpoint_id,
        } => endpoint_get(client, &service.resolve(client).await?, &endpoint_id, json).await,
        ReversePrivateEndpointCommands::Create(args) => endpoint_create(client, &args, json).await,
        ReversePrivateEndpointCommands::Update {
            service,
            endpoint_id,
            custom_private_dns_mappings,
            clear_custom_private_dns_mappings,
        } => {
            endpoint_update(
                client,
                &service.resolve(client).await?,
                &endpoint_id,
                &custom_private_dns_mappings,
                clear_custom_private_dns_mappings,
                json,
            )
            .await
        }
        ReversePrivateEndpointCommands::Delete {
            service,
            endpoint_id,
        } => endpoint_delete(client, &service.resolve(client).await?, &endpoint_id, json).await,
    }
}

fn join_names(names: Option<&Vec<String>>) -> String {
    match names {
        Some(names) if !names.is_empty() => names.join(", "),
        _ => ABSENT.to_string(),
    }
}

fn count_entries<T>(entries: Option<&[T]>) -> String {
    match entries {
        Some(entries) if !entries.is_empty() => entries.len().to_string(),
        _ => ABSENT.to_string(),
    }
}

async fn endpoint_list(client: &CloudClient, service_id: &str, json: bool) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let endpoints = client
        .list_clickpipe_reverse_private_endpoints(&org_id, service_id)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&endpoints)?);
    } else {
        if endpoints.is_empty() {
            println!("No reverse private endpoints found");
            return Ok(());
        }
        #[derive(Tabled)]
        struct Row {
            #[tabled(rename = "ID")]
            id: String,
            #[tabled(rename = "Type")]
            endpoint_type: String,
            #[tabled(rename = "Description")]
            description: String,
            #[tabled(rename = "Status")]
            status: String,
            #[tabled(rename = "DNS Names")]
            dns_names: String,
            #[tabled(rename = "DNS Targets")]
            dns_targets: String,
        }
        let rows: Vec<Row> = endpoints
            .iter()
            .map(|endpoint| Row {
                id: or_absent(endpoint.id.as_ref()),
                endpoint_type: or_absent(endpoint.r#type.as_ref()),
                description: or_absent(endpoint.description.as_deref()),
                status: or_absent(endpoint.status.as_ref()),
                dns_names: join_names(endpoint.dns_names.as_ref()),
                dns_targets: count_entries(endpoint.dns_targets.as_deref()),
            })
            .collect();
        println!("{}", Table::new(rows).with(Style::markdown()));
    }
    Ok(())
}

async fn endpoint_get(
    client: &CloudClient,
    service_id: &str,
    endpoint_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let endpoint = client
        .get_clickpipe_reverse_private_endpoint(&org_id, service_id, endpoint_id)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&endpoint)?);
    } else {
        print_human(&endpoint)?;
    }
    Ok(())
}

fn endpoint_create_next(org_id: &str, service_id: &str, endpoint_id: &str) -> NextStep {
    use clickhouse_cloud_api::models::ReversePrivateEndpointStatus::*;
    let args = [
        "clickpipe",
        "reverse-private-endpoint",
        "get",
        "--clickhouse",
        service_id,
        "--endpoint-id",
        endpoint_id,
    ];
    NextStep::poll(&args, org_id, "status")
        .until(&[Ready])
        .fail_on(&[Failed, Rejected, Expired])
}

async fn endpoint_create(
    client: &CloudClient,
    args: &ReversePrivateEndpointCreateArgs,
    json: bool,
) -> CloudResult<()> {
    // Validate before resolving the org so invalid flag combinations make no network calls.
    let request = build_create_reverse_private_endpoint_request(args)?;
    let service_id = args.service.resolve(client).await?;
    let org_id = resolve_org_id(client).await?;
    let waiter = args.wait.waiter(json);
    let endpoint = client
        .create_clickpipe_reverse_private_endpoint(&org_id, &service_id, &request)
        .await?;

    let Some(endpoint_id) = endpoint.id.map(|id| id.to_string()) else {
        print_created_endpoint(&endpoint, None, json)?;
        if waiter.requested() {
            return Err(CloudError::new(
                "the reverse private endpoint was created, but the API response omitted its ID, \
                 so --wait cannot follow it; find it with `clickhousectl cloud clickpipe \
                 reverse-private-endpoint list`",
            ));
        }
        return Ok(());
    };
    let completion = Completion::new(
        Subject::new(
            "clickpipe reverse-private-endpoint",
            &endpoint_id,
            "create",
            format!("reverse private endpoint {endpoint_id} becoming Ready"),
        ),
        endpoint_create_next(&org_id, &service_id, &endpoint_id),
        || client.get_clickpipe_reverse_private_endpoint(&org_id, &service_id, &endpoint_id),
    )
    // Only the owner of the source account can move it on.
    .note(
        &ReversePrivateEndpointStatus::PendingAcceptance,
        "waiting for the source account to accept the endpoint",
    );
    waiter
        .settle(endpoint, completion)
        .await
        .print(|endpoint, next| print_created_endpoint(&endpoint, next, json))
}

fn print_created_endpoint(
    endpoint: &ReversePrivateEndpoint,
    next: Option<NextStep>,
    json: bool,
) -> CloudResult<()> {
    if json {
        println!("{}", json_with_next(endpoint, next)?);
    } else {
        println!("Reverse private endpoint created");
        println!("  ID: {}", or_absent(endpoint.id.as_ref()));
        println!("  Type: {}", or_absent(endpoint.r#type.as_ref()));
        println!("  Status: {}", or_absent(endpoint.status.as_ref()));
        println!("  DNS names: {}", join_names(endpoint.dns_names.as_ref()));
    }
    Ok(())
}

async fn endpoint_update(
    client: &CloudClient,
    service_id: &str,
    endpoint_id: &str,
    custom_private_dns_mappings: &[CustomDnsMappingArg],
    clear_custom_private_dns_mappings: bool,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let request = build_update_reverse_private_endpoint_request(
        custom_private_dns_mappings,
        clear_custom_private_dns_mappings,
    );
    let endpoint = client
        .update_clickpipe_reverse_private_endpoint(&org_id, service_id, endpoint_id, &request)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&endpoint)?);
    } else {
        print_human(&endpoint)?;
    }
    Ok(())
}

async fn endpoint_delete(
    client: &CloudClient,
    service_id: &str,
    endpoint_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    client
        .delete_clickpipe_reverse_private_endpoint(&org_id, service_id, endpoint_id)
        .await?;

    if json {
        println!("{}", serde_json::json!({ "deleted": endpoint_id }));
    } else {
        println!("Reverse private endpoint {} deleted", endpoint_id);
    }
    Ok(())
}

/// Pairs each type-specific create flag with its owning endpoint type (`vpcEndpointServiceName`
/// isn't marked required in the spec, but only applies to `VPC_ENDPOINT_SERVICE`).
fn type_specific_flags(
    args: &ReversePrivateEndpointCreateArgs,
) -> [(&'static str, &'static str, bool); 6] {
    [
        (
            "vpc-endpoint-service-name",
            TYPE_VPC_ENDPOINT_SERVICE,
            args.vpc_endpoint_service_name.is_some(),
        ),
        (
            "vpc-resource-configuration-id",
            TYPE_VPC_RESOURCE,
            args.vpc_resource_configuration_id.is_some(),
        ),
        (
            "vpc-resource-share-arn",
            TYPE_VPC_RESOURCE,
            args.vpc_resource_share_arn.is_some(),
        ),
        (
            "msk-cluster-arn",
            TYPE_MSK_MULTI_VPC,
            args.msk_cluster_arn.is_some(),
        ),
        (
            "msk-authentication",
            TYPE_MSK_MULTI_VPC,
            args.msk_authentication.is_some(),
        ),
        (
            "gcp-service-attachment",
            TYPE_GCP_PSC_SERVICE_ATTACHMENT,
            args.gcp_service_attachment.is_some(),
        ),
    ]
}

fn validate_create_args(args: &ReversePrivateEndpointCreateArgs) -> CloudResult<()> {
    let requested = args.endpoint_type.as_str();
    let flags = type_specific_flags(args);

    for (flag, owner, present) in flags {
        if present && owner != requested {
            return Err(CloudError::usage(format!(
                "--{flag} applies to --type {owner}, not --type {requested}"
            )));
        }
    }

    let missing: Vec<String> = flags
        .iter()
        .filter(|(_, owner, present)| *owner == requested && !*present)
        .map(|(flag, _, _)| format!("--{flag}"))
        .collect();
    if !missing.is_empty() {
        return Err(CloudError::usage(format!(
            "--type {requested} requires {}",
            missing.join(" and ")
        )));
    }

    if requested == TYPE_MSK_MULTI_VPC && !args.custom_private_dns_mappings.is_empty() {
        return Err(CloudError::usage(
            "--custom-private-dns-mapping is not supported for --type MSK_MULTI_VPC",
        ));
    }

    // `targetId` is only supported on VPC_RESOURCE and VPC_ENDPOINT_SERVICE (cross-region rejection is server-side).
    if requested != TYPE_VPC_RESOURCE
        && requested != TYPE_VPC_ENDPOINT_SERVICE
        && args
            .custom_private_dns_mappings
            .iter()
            .any(|mapping| mapping.target_id.is_some())
    {
        return Err(CloudError::usage(format!(
            "--custom-private-dns-mapping NAME=TARGET_ID applies to --type {TYPE_VPC_RESOURCE} \
             or --type {TYPE_VPC_ENDPOINT_SERVICE}, not --type {requested}"
        )));
    }

    Ok(())
}

fn build_custom_private_dns_mappings(
    mappings: &[CustomDnsMappingArg],
) -> Option<Vec<CustomPrivateDnsMapping>> {
    if mappings.is_empty() {
        return None;
    }
    Some(
        mappings
            .iter()
            .map(|mapping| CustomPrivateDnsMapping {
                private_dns_name: Some(mapping.name.clone()),
                target_id: mapping.target_id.clone(),
            })
            .collect(),
    )
}

fn build_create_reverse_private_endpoint_request(
    args: &ReversePrivateEndpointCreateArgs,
) -> CloudResult<CreateReversePrivateEndpoint> {
    validate_create_args(args)?;

    Ok(CreateReversePrivateEndpoint {
        description: args.description.clone(),
        r#type: parse_serde_enum(
            &args.endpoint_type,
            "type",
            CreateReversePrivateEndpointType::VALUES,
        )?,
        vpc_endpoint_service_name: args.vpc_endpoint_service_name.clone(),
        vpc_resource_configuration_id: args.vpc_resource_configuration_id.clone(),
        vpc_resource_share_arn: args.vpc_resource_share_arn.clone(),
        msk_cluster_arn: args.msk_cluster_arn.clone(),
        msk_authentication: args
            .msk_authentication
            .as_deref()
            .map(|value| {
                parse_serde_enum(
                    value,
                    "msk-authentication",
                    CreateReversePrivateEndpointMskauthentication::VALUES,
                )
            })
            .transpose()?,
        gcp_service_attachment: args.gcp_service_attachment.clone(),
        custom_private_dns_mappings: build_custom_private_dns_mappings(
            &args.custom_private_dns_mappings,
        ),
    })
}

fn build_update_reverse_private_endpoint_request(
    mappings: &[CustomDnsMappingArg],
    clear_custom_private_dns_mappings: bool,
) -> UpdateReversePrivateEndpoint {
    UpdateReversePrivateEndpoint {
        custom_private_dns_mappings: if clear_custom_private_dns_mappings {
            Some(Vec::new())
        } else {
            build_custom_private_dns_mappings(mappings)
        },
    }
}

impl CloudClient {
    pub async fn list_clickpipe_reverse_private_endpoints(
        &self,
        org_id: &str,
        service_id: &str,
    ) -> crate::cloud::client::Result<Vec<clickhouse_cloud_api::models::ReversePrivateEndpoint>>
    {
        let response = self
            .api()
            .click_pipe_reverse_private_endpoint_get_list(org_id, service_id)
            .await
            .map_err(|error| {
                self.convert_error_for_resource(
                    error,
                    ResourceLookup::in_org(ResourceKind::Service, service_id, org_id),
                )
            })?;
        Self::unwrap_response(response)
    }

    pub async fn get_clickpipe_reverse_private_endpoint(
        &self,
        org_id: &str,
        service_id: &str,
        endpoint_id: &str,
    ) -> crate::cloud::client::Result<clickhouse_cloud_api::models::ReversePrivateEndpoint> {
        let response = self
            .request_in_service(
                ResourceLookup::in_service(
                    ResourceKind::ReversePrivateEndpoint,
                    endpoint_id,
                    org_id,
                    service_id,
                ),
                self.api()
                    .click_pipe_reverse_private_endpoint_get(org_id, service_id, endpoint_id),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn create_clickpipe_reverse_private_endpoint(
        &self,
        org_id: &str,
        service_id: &str,
        request: &CreateReversePrivateEndpoint,
    ) -> crate::cloud::client::Result<clickhouse_cloud_api::models::ReversePrivateEndpoint> {
        let response = self
            .request_on_service(
                org_id,
                service_id,
                self.api()
                    .click_pipe_reverse_private_endpoint_create(org_id, service_id, request),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn update_clickpipe_reverse_private_endpoint(
        &self,
        org_id: &str,
        service_id: &str,
        endpoint_id: &str,
        request: &UpdateReversePrivateEndpoint,
    ) -> crate::cloud::client::Result<clickhouse_cloud_api::models::ReversePrivateEndpoint> {
        let response = self
            .request_in_service(
                ResourceLookup::in_service(
                    ResourceKind::ReversePrivateEndpoint,
                    endpoint_id,
                    org_id,
                    service_id,
                ),
                self.api().click_pipe_reverse_private_endpoint_update(
                    org_id,
                    service_id,
                    endpoint_id,
                    request,
                ),
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn delete_clickpipe_reverse_private_endpoint(
        &self,
        org_id: &str,
        service_id: &str,
        endpoint_id: &str,
    ) -> crate::cloud::client::Result<crate::cloud::types::DeleteResponse> {
        let response = self
            .request_in_service(
                ResourceLookup::in_service(
                    ResourceKind::ReversePrivateEndpoint,
                    endpoint_id,
                    org_id,
                    service_id,
                ),
                self.api().click_pipe_reverse_private_endpoint_delete(
                    org_id,
                    service_id,
                    endpoint_id,
                ),
            )
            .await?;
        Ok(crate::cloud::types::DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::cli::CloudCommands;
    use clap::Parser;

    #[test]
    fn endpoint_create_next_stops_on_states_that_never_become_ready() {
        let next = endpoint_create_next("org-1", "svc-1", "rpe-1");
        assert_eq!(next.field, "status");
        assert_eq!(
            next.fail_on,
            [
                serde_json::json!("Failed"),
                serde_json::json!("Rejected"),
                serde_json::json!("Expired")
            ]
        );
    }

    #[track_caller]
    fn assert_names(message: &str, names: &[&str]) {
        for name in names {
            assert!(message.contains(name), "expected `{name}` in: {message}");
        }
    }

    fn parse_endpoint_command(args: &[&str]) -> ReversePrivateEndpointCommands {
        let cli = Cli::try_parse_from(
            [
                "clickhousectl",
                "cloud",
                "clickpipe",
                "reverse-private-endpoint",
            ]
            .into_iter()
            .chain(args.iter().copied()),
        )
        .expect("reverse-private-endpoint command should parse");
        let Commands::Cloud(cloud) = cli.command else {
            panic!("expected cloud command");
        };
        crate::cloud::cli::tests::assert_org_selector(&cloud, args);
        let CloudCommands::ClickPipe { command } = cloud.command else {
            panic!("expected clickpipe command");
        };
        let crate::cloud::clickpipes::ClickPipeCommands::ReversePrivateEndpoint { command } =
            *command
        else {
            panic!("expected reverse-private-endpoint command");
        };
        command
    }

    fn parse_error(args: &[&str]) -> clap::Error {
        Cli::try_parse_from(
            [
                "clickhousectl",
                "cloud",
                "clickpipe",
                "reverse-private-endpoint",
            ]
            .into_iter()
            .chain(args.iter().copied()),
        )
        .err()
        .unwrap_or_else(|| panic!("expected parse failure for: {}", args.join(" ")))
    }

    fn create_args(extra: &[&str]) -> Box<ReversePrivateEndpointCreateArgs> {
        let mut args = vec![
            "create",
            "--clickhouse",
            "svc-1",
            "--description",
            "endpoint",
        ];
        args.extend_from_slice(extra);
        let ReversePrivateEndpointCommands::Create(args) = parse_endpoint_command(&args) else {
            panic!("expected create command");
        };
        args
    }

    fn mapping(name: &str, target_id: Option<&str>) -> CustomDnsMappingArg {
        CustomDnsMappingArg {
            name: name.to_string(),
            target_id: target_id.map(str::to_string),
        }
    }

    fn minimal_vpc_endpoint_service_args() -> Box<ReversePrivateEndpointCreateArgs> {
        create_args(&[
            "--type",
            TYPE_VPC_ENDPOINT_SERVICE,
            "--vpc-endpoint-service-name",
            "com.amazonaws.vpce.us-east-1.vpce-svc-1",
        ])
    }

    #[test]
    fn parses_update_with_repeatable_mappings() {
        let ReversePrivateEndpointCommands::Update {
            service,
            endpoint_id,
            custom_private_dns_mappings,
            clear_custom_private_dns_mappings,
        } = parse_endpoint_command(&[
            "update",
            "--clickhouse",
            "svc-1",
            "--endpoint-id",
            "rpe-1",
            "--custom-private-dns-mapping",
            "db.example.com",
            "--custom-private-dns-mapping",
            "*.example.com",
            "--org",
            "org-1",
        ])
        else {
            panic!("expected update command");
        };
        assert_eq!(service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(endpoint_id, "rpe-1");
        assert_eq!(
            custom_private_dns_mappings,
            vec![
                mapping("db.example.com", None),
                mapping("*.example.com", None)
            ]
        );
        assert!(!clear_custom_private_dns_mappings);
    }

    #[test]
    fn endpoint_targets_take_flags_and_fall_back_to_the_service_pin() {
        for command in ["get", "delete"] {
            let (ReversePrivateEndpointCommands::Get {
                service,
                endpoint_id,
            }
            | ReversePrivateEndpointCommands::Delete {
                service,
                endpoint_id,
            }) = parse_endpoint_command(&[command, "--endpoint-id", "rpe-1"])
            else {
                panic!("expected {command}");
            };
            assert!(service.clickhouse.is_none(), "{command}");
            assert_eq!(endpoint_id, "rpe-1");
            for (args, kind) in [
                (
                    vec![command],
                    clap::error::ErrorKind::MissingRequiredArgument,
                ),
                (
                    vec![command, "svc-1", "rpe-1"],
                    clap::error::ErrorKind::UnknownArgument,
                ),
            ] {
                assert_eq!(parse_error(&args).kind(), kind, "{args:?}");
            }
        }
        let ReversePrivateEndpointCommands::List { service } = parse_endpoint_command(&["list"])
        else {
            panic!("expected list");
        };
        assert!(service.clickhouse.is_none());
    }

    #[test]
    fn update_rejects_set_and_clear_mappings_together() {
        let error = parse_error(&[
            "update",
            "--clickhouse",
            "svc-1",
            "--endpoint-id",
            "rpe-1",
            "--custom-private-dns-mapping",
            "db.example.com",
            "--clear-custom-private-dns-mappings",
        ]);
        assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
    }

    #[test]
    fn update_requires_a_mapping_change() {
        let error = parse_error(&["update", "--clickhouse", "svc-1", "--endpoint-id", "rpe-1"]);
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument
        );
        assert!(
            error.to_string().contains("--custom-private-dns-mapping"),
            "error should name the flag: {error}"
        );
    }

    #[test]
    fn parses_create_flags_for_every_type() {
        let args = minimal_vpc_endpoint_service_args();
        assert_eq!(args.service.clickhouse.as_deref(), Some("svc-1"));
        assert_eq!(args.endpoint_type, TYPE_VPC_ENDPOINT_SERVICE);
        assert_eq!(args.description, "endpoint");
        assert_eq!(
            args.vpc_endpoint_service_name.as_deref(),
            Some("com.amazonaws.vpce.us-east-1.vpce-svc-1")
        );
        assert!(args.custom_private_dns_mappings.is_empty());

        let args = create_args(&[
            "--type",
            TYPE_VPC_RESOURCE,
            "--vpc-resource-configuration-id",
            "rcfg-1",
            "--vpc-resource-share-arn",
            "arn:aws:ram:us-east-1:1:resource-share/share-1",
        ]);
        assert_eq!(
            args.vpc_resource_configuration_id.as_deref(),
            Some("rcfg-1")
        );
        assert_eq!(
            args.vpc_resource_share_arn.as_deref(),
            Some("arn:aws:ram:us-east-1:1:resource-share/share-1")
        );

        let args = create_args(&[
            "--type",
            TYPE_MSK_MULTI_VPC,
            "--msk-cluster-arn",
            "arn:aws:kafka:us-east-1:1:cluster/c",
            "--msk-authentication",
            "SASL_SCRAM",
        ]);
        assert_eq!(
            args.msk_cluster_arn.as_deref(),
            Some("arn:aws:kafka:us-east-1:1:cluster/c")
        );
        assert_eq!(args.msk_authentication.as_deref(), Some("SASL_SCRAM"));

        let args = create_args(&[
            "--type",
            TYPE_GCP_PSC_SERVICE_ATTACHMENT,
            "--gcp-service-attachment",
            "projects/p/regions/us-central1/serviceAttachments/s",
            "--custom-private-dns-mapping",
            "db.example.com",
            "--custom-private-dns-mapping",
            "*.example.com",
            "--org",
            "org-1",
        ]);
        assert_eq!(
            args.gcp_service_attachment.as_deref(),
            Some("projects/p/regions/us-central1/serviceAttachments/s")
        );
        assert_eq!(
            args.custom_private_dns_mappings,
            vec![
                mapping("db.example.com", None),
                mapping("*.example.com", None)
            ]
        );
    }

    #[test]
    fn create_rejects_unknown_type_and_authentication_values() {
        for args in [
            vec![
                "create",
                "--clickhouse",
                "svc-1",
                "--description",
                "d",
                "--type",
                "VPC_ENDPOINT",
            ],
            vec![
                "create",
                "--clickhouse",
                "svc-1",
                "--description",
                "d",
                "--type",
                TYPE_MSK_MULTI_VPC,
                "--msk-cluster-arn",
                "arn",
                "--msk-authentication",
                "SASL_PLAIN",
            ],
        ] {
            assert_eq!(
                parse_error(&args).kind(),
                clap::error::ErrorKind::InvalidValue,
                "expected an invalid-value error for: {}",
                args.join(" ")
            );
        }
    }

    #[test]
    fn create_requires_type_and_description() {
        for args in [
            vec!["create", "--clickhouse", "svc-1", "--description", "d"],
            vec![
                "create",
                "--clickhouse",
                "svc-1",
                "--type",
                TYPE_VPC_RESOURCE,
            ],
        ] {
            assert_eq!(
                parse_error(&args).kind(),
                clap::error::ErrorKind::MissingRequiredArgument,
                "expected a missing-argument error for: {}",
                args.join(" ")
            );
        }
    }

    #[test]
    fn validation_names_the_flags_each_type_requires() {
        for (endpoint_type, required) in [
            (
                TYPE_VPC_ENDPOINT_SERVICE,
                &["--vpc-endpoint-service-name"][..],
            ),
            (
                TYPE_VPC_RESOURCE,
                &[
                    "--vpc-resource-configuration-id",
                    "--vpc-resource-share-arn",
                ][..],
            ),
            (
                TYPE_MSK_MULTI_VPC,
                &["--msk-cluster-arn", "--msk-authentication"][..],
            ),
            (
                TYPE_GCP_PSC_SERVICE_ATTACHMENT,
                &["--gcp-service-attachment"][..],
            ),
        ] {
            let args = create_args(&["--type", endpoint_type]);
            let error = validate_create_args(&args).expect_err("expected a validation error");
            assert_names(&error.message, &[&format!("--type {endpoint_type}")]);
            assert_names(&error.message, required);
            assert_eq!(
                ReversePrivateEndpointCommands::Create(args).create_validation_error(),
                Some(error.message)
            );
        }
    }

    #[test]
    fn validation_rejects_a_flag_belonging_to_another_type() {
        let args = create_args(&[
            "--type",
            TYPE_VPC_ENDPOINT_SERVICE,
            "--vpc-endpoint-service-name",
            "com.amazonaws.vpce.us-east-1.vpce-svc-1",
            "--msk-cluster-arn",
            "arn:aws:kafka:us-east-1:1:cluster/c",
        ]);
        assert_names(
            &validate_create_args(&args).unwrap_err().message,
            &[
                "--msk-cluster-arn",
                "--type MSK_MULTI_VPC",
                "--type VPC_ENDPOINT_SERVICE",
            ],
        );

        let args = create_args(&[
            "--type",
            TYPE_VPC_RESOURCE,
            "--vpc-resource-configuration-id",
            "rcfg-1",
            "--vpc-resource-share-arn",
            "arn:aws:ram:us-east-1:1:resource-share/share-1",
            "--gcp-service-attachment",
            "projects/p/regions/us-central1/serviceAttachments/s",
        ]);
        assert_names(
            &validate_create_args(&args).unwrap_err().message,
            &[
                "--gcp-service-attachment",
                "--type GCP_PSC_SERVICE_ATTACHMENT",
                "--type VPC_RESOURCE",
            ],
        );
    }

    #[test]
    fn validation_rejects_custom_dns_mappings_for_msk() {
        let args = create_args(&[
            "--type",
            TYPE_MSK_MULTI_VPC,
            "--msk-cluster-arn",
            "arn:aws:kafka:us-east-1:1:cluster/c",
            "--msk-authentication",
            "SASL_IAM",
            "--custom-private-dns-mapping",
            "db.example.com",
        ]);
        assert_names(
            &validate_create_args(&args).unwrap_err().message,
            &["--custom-private-dns-mapping", "--type MSK_MULTI_VPC"],
        );
    }

    #[test]
    fn every_valid_type_combination_passes_validation() {
        for args in [
            minimal_vpc_endpoint_service_args(),
            create_args(&[
                "--type",
                TYPE_VPC_RESOURCE,
                "--vpc-resource-configuration-id",
                "rcfg-1",
                "--vpc-resource-share-arn",
                "arn:aws:ram:us-east-1:1:resource-share/share-1",
            ]),
            create_args(&[
                "--type",
                TYPE_MSK_MULTI_VPC,
                "--msk-cluster-arn",
                "arn:aws:kafka:us-east-1:1:cluster/c",
                "--msk-authentication",
                "SASL_IAM",
            ]),
            create_args(&[
                "--type",
                TYPE_GCP_PSC_SERVICE_ATTACHMENT,
                "--gcp-service-attachment",
                "projects/p/regions/us-central1/serviceAttachments/s",
            ]),
        ] {
            validate_create_args(&args).expect("valid combination should pass");
            assert_eq!(
                ReversePrivateEndpointCommands::Create(args).create_validation_error(),
                None
            );
        }
    }

    #[test]
    fn create_validation_error_is_none_for_other_subcommands() {
        assert_eq!(
            parse_endpoint_command(&["list", "--clickhouse", "svc-1"]).create_validation_error(),
            None
        );
    }

    #[test]
    fn build_create_request_minimal_sends_only_the_type_and_description() {
        let request =
            build_create_reverse_private_endpoint_request(&minimal_vpc_endpoint_service_args())
                .expect("minimal create should build");

        assert_eq!(request.description, "endpoint");
        assert_eq!(
            request.r#type,
            CreateReversePrivateEndpointType::VPC_ENDPOINT_SERVICE
        );
        assert_eq!(
            request.vpc_endpoint_service_name.as_deref(),
            Some("com.amazonaws.vpce.us-east-1.vpce-svc-1")
        );
        assert_eq!(request.vpc_resource_configuration_id, None);
        assert_eq!(request.vpc_resource_share_arn, None);
        assert_eq!(request.msk_cluster_arn, None);
        assert_eq!(request.msk_authentication, None);
        assert_eq!(request.gcp_service_attachment, None);
        assert_eq!(request.custom_private_dns_mappings, None);
    }

    #[test]
    fn build_create_request_maximal_maps_every_flag() {
        let request = build_create_reverse_private_endpoint_request(&create_args(&[
            "--type",
            TYPE_GCP_PSC_SERVICE_ATTACHMENT,
            "--gcp-service-attachment",
            "projects/p/regions/us-central1/serviceAttachments/s",
            "--custom-private-dns-mapping",
            "db.example.com",
            "--custom-private-dns-mapping",
            "*.example.com",
        ]))
        .expect("maximal create should build");

        assert_eq!(
            request.r#type,
            CreateReversePrivateEndpointType::GCP_PSC_SERVICE_ATTACHMENT
        );
        assert_eq!(
            request.gcp_service_attachment.as_deref(),
            Some("projects/p/regions/us-central1/serviceAttachments/s")
        );
        assert_eq!(
            request.custom_private_dns_mappings,
            Some(vec![
                CustomPrivateDnsMapping {
                    private_dns_name: Some("db.example.com".into()),
                    target_id: None,
                },
                CustomPrivateDnsMapping {
                    private_dns_name: Some("*.example.com".into()),
                    target_id: None,
                },
            ])
        );
    }

    #[test]
    fn build_create_request_maps_the_msk_authentication_enum() {
        let request = build_create_reverse_private_endpoint_request(&create_args(&[
            "--type",
            TYPE_MSK_MULTI_VPC,
            "--msk-cluster-arn",
            "arn:aws:kafka:us-east-1:1:cluster/c",
            "--msk-authentication",
            "SASL_SCRAM",
        ]))
        .expect("MSK create should build");

        assert_eq!(
            request.msk_authentication,
            Some(CreateReversePrivateEndpointMskauthentication::SASL_SCRAM)
        );
        assert_eq!(
            request.r#type,
            CreateReversePrivateEndpointType::MSK_MULTI_VPC
        );
    }

    #[test]
    fn build_create_request_refuses_an_invalid_combination() {
        let error = build_create_reverse_private_endpoint_request(&create_args(&[
            "--type",
            TYPE_VPC_RESOURCE,
            "--vpc-resource-configuration-id",
            "rcfg-1",
        ]))
        .expect_err("expected a validation error");
        assert_names(
            &error.message,
            &["--type VPC_RESOURCE", "--vpc-resource-share-arn"],
        );
        assert!(
            !error.message.contains("--vpc-resource-configuration-id"),
            "{}",
            error.message
        );
    }

    #[test]
    fn build_update_request_sends_the_complete_mapping_list() {
        let request = build_update_reverse_private_endpoint_request(
            &[
                mapping("db.example.com", None),
                mapping("*.example.com", None),
            ],
            false,
        );
        assert_eq!(
            request.custom_private_dns_mappings,
            Some(vec![
                CustomPrivateDnsMapping {
                    private_dns_name: Some("db.example.com".into()),
                    target_id: None,
                },
                CustomPrivateDnsMapping {
                    private_dns_name: Some("*.example.com".into()),
                    target_id: None,
                },
            ])
        );

        // Unreachable via clap's required group, but the builder still distinguishes omitted vs. cleared.
        assert_eq!(
            build_update_reverse_private_endpoint_request(&[], false).custom_private_dns_mappings,
            None
        );
        assert_eq!(
            build_update_reverse_private_endpoint_request(&[], true).custom_private_dns_mappings,
            Some(Vec::new())
        );
    }

    #[test]
    fn join_names_renders_absence_and_an_empty_list_alike() {
        assert_eq!(join_names(None), ABSENT);
        assert_eq!(join_names(Some(&vec![])), ABSENT);
        assert_eq!(
            join_names(Some(&vec!["a.example.com".to_string(), "b".to_string()])),
            "a.example.com, b"
        );
    }

    #[test]
    fn parses_custom_private_dns_mapping_with_and_without_target_id() {
        let args = create_args(&[
            "--type",
            TYPE_VPC_RESOURCE,
            "--vpc-resource-configuration-id",
            "rcfg-1",
            "--vpc-resource-share-arn",
            "arn:aws:ram:us-east-1:1:resource-share/share-1",
            "--custom-private-dns-mapping",
            "db.example.com=rcfg-097648d8068504966",
            "--custom-private-dns-mapping",
            "*.example.com",
        ]);
        assert_eq!(
            args.custom_private_dns_mappings,
            vec![
                mapping("db.example.com", Some("rcfg-097648d8068504966")),
                mapping("*.example.com", None),
            ]
        );

        let ReversePrivateEndpointCommands::Update {
            custom_private_dns_mappings,
            ..
        } = parse_endpoint_command(&[
            "update",
            "--clickhouse",
            "svc-1",
            "--endpoint-id",
            "rpe-1",
            "--custom-private-dns-mapping",
            "db.example.com",
            "--custom-private-dns-mapping",
            "*.example.com=rcfg-2",
        ])
        else {
            panic!("expected update command");
        };
        assert_eq!(
            custom_private_dns_mappings,
            vec![
                mapping("db.example.com", None),
                mapping("*.example.com", Some("rcfg-2")),
            ]
        );
    }

    #[test]
    fn custom_private_dns_mapping_rejects_an_empty_name_or_target_id() {
        for value in ["", "=rcfg-1", "db.example.com="] {
            let error = parse_error(&[
                "update",
                "--clickhouse",
                "svc-1",
                "--endpoint-id",
                "rpe-1",
                "--custom-private-dns-mapping",
                value,
            ]);
            assert_eq!(
                error.kind(),
                clap::error::ErrorKind::ValueValidation,
                "expected a validation error for {value:?}"
            );
        }
    }

    #[test]
    fn validation_rejects_a_target_id_outside_vpc_resource() {
        let args = create_args(&[
            "--type",
            TYPE_GCP_PSC_SERVICE_ATTACHMENT,
            "--gcp-service-attachment",
            "projects/p/regions/us-central1/serviceAttachments/s",
            "--custom-private-dns-mapping",
            "db.example.com=rcfg-1",
        ]);
        assert_names(
            &validate_create_args(&args).unwrap_err().message,
            &[
                "--custom-private-dns-mapping NAME=TARGET_ID",
                "--type VPC_RESOURCE",
                "--type VPC_ENDPOINT_SERVICE",
                "--type GCP_PSC_SERVICE_ATTACHMENT",
            ],
        );
    }

    #[test]
    fn validation_accepts_an_availability_zone_target_for_vpc_endpoint_service() {
        let args = create_args(&[
            "--type",
            TYPE_VPC_ENDPOINT_SERVICE,
            "--vpc-endpoint-service-name",
            "com.amazonaws.vpce.us-east-1.vpce-svc-1",
            "--custom-private-dns-mapping",
            "db.example.com=use1-az1",
        ]);
        assert!(validate_create_args(&args).is_ok());
    }

    #[test]
    fn build_create_request_maximal_vpc_resource_maps_target_ids() {
        let request = build_create_reverse_private_endpoint_request(&create_args(&[
            "--type",
            TYPE_VPC_RESOURCE,
            "--vpc-resource-configuration-id",
            "rcfg-1",
            "--vpc-resource-share-arn",
            "arn:aws:ram:us-east-1:1:resource-share/share-1",
            "--custom-private-dns-mapping",
            "db.example.com=rcfg-097648d8068504966",
            "--custom-private-dns-mapping",
            "*.example.com",
        ]))
        .expect("VPC_RESOURCE create should build");

        assert_eq!(
            request.r#type,
            CreateReversePrivateEndpointType::VPC_RESOURCE
        );
        assert_eq!(
            request.vpc_resource_configuration_id.as_deref(),
            Some("rcfg-1")
        );
        assert_eq!(
            request.vpc_resource_share_arn.as_deref(),
            Some("arn:aws:ram:us-east-1:1:resource-share/share-1")
        );
        assert_eq!(
            request.custom_private_dns_mappings,
            Some(vec![
                CustomPrivateDnsMapping {
                    private_dns_name: Some("db.example.com".into()),
                    target_id: Some("rcfg-097648d8068504966".into()),
                },
                CustomPrivateDnsMapping {
                    private_dns_name: Some("*.example.com".into()),
                    target_id: None,
                },
            ])
        );
    }

    #[test]
    fn build_update_request_maps_target_ids() {
        let request = build_update_reverse_private_endpoint_request(
            &[
                mapping("db.example.com", Some("rcfg-1")),
                mapping("*.example.com", None),
            ],
            false,
        );
        assert_eq!(
            request.custom_private_dns_mappings,
            Some(vec![
                CustomPrivateDnsMapping {
                    private_dns_name: Some("db.example.com".into()),
                    target_id: Some("rcfg-1".into()),
                },
                CustomPrivateDnsMapping {
                    private_dns_name: Some("*.example.com".into()),
                    target_id: None,
                },
            ])
        );
    }

    #[test]
    fn count_entries_renders_absence_and_an_empty_list_alike() {
        assert_eq!(count_entries::<u8>(None), ABSENT);
        assert_eq!(count_entries::<u8>(Some(&[])), ABSENT);
        assert_eq!(count_entries(Some(&[1, 2])), "2");
    }

    #[test]
    fn read_and_write_classification() {
        assert!(!parse_endpoint_command(&["list", "--clickhouse", "svc-1"]).is_write());
        assert!(
            !parse_endpoint_command(&["get", "--clickhouse", "svc-1", "--endpoint-id", "rpe-1"])
                .is_write()
        );
        assert!(
            ReversePrivateEndpointCommands::Create(minimal_vpc_endpoint_service_args()).is_write()
        );
        assert!(
            parse_endpoint_command(&[
                "update",
                "--clickhouse",
                "svc-1",
                "--endpoint-id",
                "rpe-1",
                "--custom-private-dns-mapping",
                "db.example.com",
            ])
            .is_write()
        );
        assert!(
            parse_endpoint_command(&["delete", "--clickhouse", "svc-1", "--endpoint-id", "rpe-1"])
                .is_write()
        );
    }
}
