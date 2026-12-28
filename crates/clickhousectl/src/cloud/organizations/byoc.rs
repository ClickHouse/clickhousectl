use super::cli::{
    ByocAccessArgs, ByocAccessMode, ByocAccessModel, ByocInfrastructureArgs, ByocTarget,
    ByocUpdateArgs,
};
use crate::cloud::client::{CloudClient, CloudError, ResourceKind, Result as CloudResult, Scope};
use crate::cloud::config::{
    config_source_label, deserialize_strict_config, read_flag_config_value,
};
use crate::cloud::output::{or_absent, print_human};
use crate::cloud::selectors::{IdPattern, ResourceFlag};
use crate::cloud::shared::{format_rfc3339, resolve_org_id};
use clickhouse_cloud_api::models::{
    ByocAvailabilityZoneSuffix, ByocCustomerAuthorizedAccessPatchRequest,
    ByocInfrastructureEnrollmentToken, ByocInfrastructureEnrollmentTokenPostRequest,
    ByocInfrastructurePatchRequest, ByocInfrastructurePostRequest,
    ByocInfrastructurePostRequestRegionid, ByocInfrastructureTags,
    ByocInfrastructureValidatePostRequest, ByocInfrastructureValidatePostRequestRegionid,
    ByocInfrastructureValidation, ByocRestrictedFacts,
};

fn parse_known_byoc_value<T: serde::de::DeserializeOwned>(
    field: &str,
    unknown: &str,
    value: &str,
    is_unknown: fn(&T) -> bool,
) -> CloudResult<T> {
    let parsed = serde_json::from_value::<T>(serde_json::Value::String(value.to_string()))
        .map_err(|error| CloudError::usage(format!("invalid {field}: {error}")))?;
    if is_unknown(&parsed) {
        return Err(CloudError::usage(format!(
            "invalid {field}: {unknown} '{value}'"
        )));
    }
    Ok(parsed)
}

fn parse_byoc_region(value: &str) -> CloudResult<ByocInfrastructurePostRequestRegionid> {
    parse_known_byoc_value("region", "unsupported BYOC region", value, |region| {
        matches!(region, ByocInfrastructurePostRequestRegionid::Unknown(_))
    })
}

fn parse_byoc_validate_region(
    value: &str,
) -> CloudResult<ByocInfrastructureValidatePostRequestRegionid> {
    parse_known_byoc_value("region", "unsupported BYOC region", value, |region| {
        matches!(
            region,
            ByocInfrastructureValidatePostRequestRegionid::Unknown(_)
        )
    })
}

fn parse_byoc_availability_zone_suffix(value: &str) -> CloudResult<ByocAvailabilityZoneSuffix> {
    parse_known_byoc_value(
        "availability zone suffix",
        "unsupported suffix",
        value,
        |suffix| matches!(suffix, ByocAvailabilityZoneSuffix::Unknown(_)),
    )
}

fn parse_byoc_tags(values: &[String]) -> CloudResult<Option<ByocInfrastructureTags>> {
    if values.is_empty() {
        return Ok(None);
    }
    let mut tags = ByocInfrastructureTags::new();
    for raw in values {
        let Some((key, value)) = raw.split_once('=') else {
            return Err(CloudError::usage(format!(
                "invalid tag '{raw}': expected KEY=VALUE"
            )));
        };
        let key = key.trim();
        if key.is_empty() {
            return Err(CloudError::usage(format!(
                "invalid tag '{raw}': tag key cannot be empty"
            )));
        }
        if tags.insert(key.to_string(), value.to_string()).is_some() {
            return Err(CloudError::usage(format!(
                "invalid tag '{raw}': duplicate tag key '{key}'"
            )));
        }
    }
    Ok(Some(tags))
}

fn non_empty(values: &[String]) -> Option<Vec<String>> {
    (!values.is_empty()).then(|| values.to_vec())
}

/// Shared BYOC create/validate fields (excluding `region_id`, which uses distinct API enum types).
struct ByocInfrastructureFields {
    access_model: Option<String>,
    account_id: String,
    availability_zone_suffixes: Option<Vec<ByocAvailabilityZoneSuffix>>,
    external_id: Option<String>,
    gcp_pod_cidr_range_names: Option<Vec<String>>,
    gcp_shared_vpc_host_project_id: Option<String>,
    private_subnet_ids: Option<Vec<String>>,
    public_subnet_ids: Option<Vec<String>>,
    restricted_facts: Option<ByocRestrictedFacts>,
    service_principal_client_id: Option<String>,
    tags: Option<ByocInfrastructureTags>,
    tenant_id: Option<String>,
    vpc_cidr_range: Option<String>,
    vpc_id: Option<String>,
}

fn parse_byoc_infrastructure_fields(
    args: &ByocInfrastructureArgs,
) -> CloudResult<ByocInfrastructureFields> {
    let availability_zone_suffixes = args
        .availability_zone_suffix
        .iter()
        .map(|suffix| parse_byoc_availability_zone_suffix(suffix))
        .collect::<CloudResult<Vec<_>>>()?;
    let restricted_facts = read_byoc_restricted_facts(args)?;
    Ok(ByocInfrastructureFields {
        access_model: args.access_model.map(|model| model.as_str().to_string()),
        account_id: args.account_id.clone(),
        availability_zone_suffixes: (!availability_zone_suffixes.is_empty())
            .then_some(availability_zone_suffixes),
        external_id: args.external_id.clone(),
        gcp_pod_cidr_range_names: non_empty(&args.gcp_pod_cidr_range_name),
        gcp_shared_vpc_host_project_id: args.gcp_shared_vpc_host_project_id.clone(),
        private_subnet_ids: non_empty(&args.private_subnet_id),
        public_subnet_ids: non_empty(&args.public_subnet_id),
        restricted_facts,
        service_principal_client_id: args.service_principal_client_id.clone(),
        tags: parse_byoc_tags(&args.tags)?,
        tenant_id: args.tenant_id.clone(),
        vpc_cidr_range: args.vpc_cidr_range.clone(),
        vpc_id: args.vpc_id.clone(),
    })
}

/// Clap requires `--restricted-facts` with `--access-model restricted` and vice versa,
/// but cannot forbid it for `--access-model standard` (depends on the flag's value).
fn read_byoc_restricted_facts(
    args: &ByocInfrastructureArgs,
) -> CloudResult<Option<ByocRestrictedFacts>> {
    let Some(source) = args.restricted_facts.as_deref() else {
        return Ok(None);
    };
    if args.access_model != Some(ByocAccessModel::Restricted) {
        return Err(CloudError::usage(
            "--restricted-facts can only be used with --access-model restricted",
        ));
    }
    let value = read_flag_config_value("--restricted-facts", source)?;
    deserialize_strict_config(value, config_source_label(source)).map(Some)
}

pub(super) fn build_byoc_create_request(
    args: &ByocInfrastructureArgs,
    display_name: Option<&str>,
) -> CloudResult<ByocInfrastructurePostRequest> {
    let region_id = parse_byoc_region(&args.region)?;
    let fields = parse_byoc_infrastructure_fields(args)?;
    Ok(ByocInfrastructurePostRequest {
        access_model: fields.access_model,
        account_id: fields.account_id,
        availability_zone_suffixes: fields.availability_zone_suffixes,
        display_name: display_name.map(str::to_string),
        external_id: fields.external_id,
        gcp_pod_cidr_range_names: fields.gcp_pod_cidr_range_names,
        gcp_shared_vpc_host_project_id: fields.gcp_shared_vpc_host_project_id,
        private_subnet_ids: fields.private_subnet_ids,
        public_subnet_ids: fields.public_subnet_ids,
        region_id,
        restricted_facts: fields.restricted_facts,
        service_principal_client_id: fields.service_principal_client_id,
        tags: fields.tags,
        tenant_id: fields.tenant_id,
        vpc_cidr_range: fields.vpc_cidr_range,
        vpc_id: fields.vpc_id,
    })
}

pub(super) fn build_byoc_validate_request(
    args: &ByocInfrastructureArgs,
) -> CloudResult<ByocInfrastructureValidatePostRequest> {
    let region_id = parse_byoc_validate_region(&args.region)?;
    let fields = parse_byoc_infrastructure_fields(args)?;
    Ok(ByocInfrastructureValidatePostRequest {
        access_model: fields.access_model,
        account_id: fields.account_id,
        availability_zone_suffixes: fields.availability_zone_suffixes,
        external_id: fields.external_id,
        gcp_pod_cidr_range_names: fields.gcp_pod_cidr_range_names,
        gcp_shared_vpc_host_project_id: fields.gcp_shared_vpc_host_project_id,
        private_subnet_ids: fields.private_subnet_ids,
        public_subnet_ids: fields.public_subnet_ids,
        region_id,
        restricted_facts: fields.restricted_facts,
        service_principal_client_id: fields.service_principal_client_id,
        tags: fields.tags,
        tenant_id: fields.tenant_id,
        vpc_cidr_range: fields.vpc_cidr_range,
        vpc_id: fields.vpc_id,
    })
}

pub(super) fn build_byoc_update_request(
    changes: &ByocUpdateArgs,
) -> CloudResult<ByocInfrastructurePatchRequest> {
    Ok(ByocInfrastructurePatchRequest {
        display_name: changes.display_name.clone(),
        enable_private_link: changes.enable_private_link,
        enable_private_load_balancer: changes.enable_private_load_balancer,
        enable_public_load_balancer: changes.enable_public_load_balancer,
        gcp_psc_subnet_id: changes.gcp_psc_subnet_id.clone(),
        tags: parse_byoc_tags(&changes.tags)?,
    })
}

/// Clap requires `--start` and `--duration` for `--mode window`, but cannot reject
/// them for other `--mode` values; enforce that here.
pub(super) fn build_byoc_access_update_request(
    args: &ByocAccessArgs,
) -> CloudResult<ByocCustomerAuthorizedAccessPatchRequest> {
    if args.mode != ByocAccessMode::Window {
        for (flag, present) in [
            ("--start", args.start.is_some()),
            ("--duration", args.duration.is_some()),
        ] {
            if present {
                return Err(CloudError::usage(format!(
                    "{flag} can only be used with --mode window"
                )));
            }
        }
    }
    let start_timestamp = args
        .start
        .as_deref()
        .map(|start| {
            crate::cloud::shared::parse_rfc3339(start)
                .map_err(|error| CloudError::usage(format!("invalid --start '{start}': {error}")))
        })
        .transpose()?;
    Ok(ByocCustomerAuthorizedAccessPatchRequest {
        duration_seconds: args.duration,
        mode: Some(args.mode.as_str().to_string()),
        start_timestamp,
    })
}

/// `--byoc <ID_OR_NAME>`: BYOC infrastructure IDs are UUIDs; names are display names.
const BYOC: ResourceFlag = ResourceFlag::new("byoc", ResourceKind::Byoc, IdPattern::UUID);

impl ByocTarget {
    /// The BYOC infrastructure ID: the value itself, else the one display-name match in
    /// `org get`'s `byocConfig` (BYOC infrastructure has no list endpoint).
    pub(super) async fn resolve(&self, client: &CloudClient) -> CloudResult<String> {
        if BYOC.is_id(&self.byoc) {
            return Ok(self.byoc.clone());
        }
        let org_id = resolve_org_id(client).await?;
        BYOC.resolve(Scope::Organization(&org_id), &self.byoc, || async {
            let rows = client
                .get_organization(&org_id)
                .await?
                .byoc_config
                .ok_or_else(|| CloudError::new("organization response is missing byocConfig"))?;
            Ok(rows
                .into_iter()
                .map(|row| (row.display_name, row.id))
                .collect())
        })
        .await
    }
}

pub(super) async fn byoc_access_get(
    client: &CloudClient,
    byoc_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let access = client
        .get_byoc_customer_authorized_access(&org_id, byoc_id)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&access)?);
    } else {
        print_human(&access)?;
    }
    Ok(())
}

pub(super) async fn byoc_access_update(
    client: &CloudClient,
    byoc_id: &str,
    request: ByocCustomerAuthorizedAccessPatchRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let access = client
        .update_byoc_customer_authorized_access(&org_id, byoc_id, &request)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&access)?);
    } else {
        print_human(&access)?;
    }
    Ok(())
}

pub(super) async fn byoc_get(client: &CloudClient, byoc_id: &str, json: bool) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let infrastructure = client.get_byoc_infrastructure(&org_id, byoc_id).await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&infrastructure)?);
    } else {
        print_human(&infrastructure)?;
    }
    Ok(())
}

pub(super) async fn byoc_private_endpoint_config(
    client: &CloudClient,
    byoc_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let config = client
        .get_byoc_private_endpoint_config(&org_id, byoc_id)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&config)?);
    } else {
        print_human(&config)?;
    }
    Ok(())
}

pub(super) async fn byoc_tags(client: &CloudClient, byoc_id: &str, json: bool) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let tags = client
        .get_byoc_infrastructure_tags(&org_id, byoc_id)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&tags)?);
    } else {
        print_human(&tags)?;
    }
    Ok(())
}

pub(super) async fn byoc_progress(
    client: &CloudClient,
    byoc_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let progress = client
        .get_byoc_infrastructure_progress(&org_id, byoc_id)
        .await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&progress)?);
    } else {
        print_human(&progress)?;
    }
    Ok(())
}

/// Fails only on explicit `allPassed: false` or an explicitly denied check;
/// unsupported configs (`supported: false`) verify nothing and are not errors.
fn byoc_validation_failure(validation: &ByocInfrastructureValidation) -> Option<CloudError> {
    let checks = validation.checks.as_deref().unwrap_or_default();
    let denied = checks
        .iter()
        .filter(|check| check.allowed == Some(false))
        .count();
    if validation.all_passed != Some(false) && denied == 0 {
        return None;
    }
    Some(CloudError::new(format!(
        "BYOC validation failed: {denied} of {} checks denied",
        checks.len()
    )))
}

pub(super) async fn byoc_validate(
    client: &CloudClient,
    request: ByocInfrastructureValidatePostRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let validation = client
        .validate_byoc_infrastructure(&org_id, &request)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&validation)?);
    } else {
        print_human(&validation)?;
        if validation.supported == Some(false) {
            println!(
                "Preflight validation is not supported for this cloud and configuration; nothing was verified."
            );
        }
    }
    match byoc_validation_failure(&validation) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

pub(super) async fn byoc_create(
    client: &CloudClient,
    request: ByocInfrastructurePostRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let infrastructure = client.create_byoc_infrastructure(&org_id, &request).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&infrastructure)?);
    } else {
        print_human(&infrastructure)?;
    }
    Ok(())
}

pub(super) async fn byoc_update(
    client: &CloudClient,
    byoc_id: &str,
    request: ByocInfrastructurePatchRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let infrastructure = client
        .update_byoc_infrastructure(&org_id, byoc_id, &request)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&infrastructure)?);
    } else {
        print_human(&infrastructure)?;
    }
    Ok(())
}

pub(super) async fn byoc_delete(
    client: &CloudClient,
    byoc_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let response = client.delete_byoc_infrastructure(&org_id, byoc_id).await?;
    if json {
        println!("{}", serde_json::to_string_pretty(&response)?);
    } else {
        println!("BYOC infrastructure {byoc_id} deleted");
    }
    Ok(())
}

pub(super) fn build_byoc_enrollment_token_request(
    ttl_seconds: Option<i64>,
) -> ByocInfrastructureEnrollmentTokenPostRequest {
    ByocInfrastructureEnrollmentTokenPostRequest { ttl_seconds }
}

fn render_enrollment_token(
    byoc_id: &str,
    enrollment: &ByocInfrastructureEnrollmentToken,
) -> CloudResult<String> {
    let token = enrollment.token.as_deref().ok_or_else(|| {
        CloudError::new(format!(
            "the API response omitted the enrollment token for BYOC infrastructure {byoc_id}, \
             so it cannot be shown; create another with `cloud org byoc enrollment-token --byoc {byoc_id}`"
        ))
    })?;
    let mut out = String::from("Enrollment token created!\n");
    out.push_str(&format!("  Token: {token}\n"));
    out.push_str(&format!(
        "  Expires: {}\n",
        or_absent(enrollment.expires_at.map(format_rfc3339))
    ));
    if let Some(endpoint) = enrollment
        .enroll_endpoint
        .as_deref()
        .filter(|endpoint| !endpoint.is_empty())
    {
        out.push_str(&format!("  Enroll endpoint: {endpoint}\n"));
    }
    out.push('\n');
    out.push_str("Save the token now — it will not be shown again.\n");
    Ok(out)
}

pub(super) async fn byoc_enrollment_token(
    client: &CloudClient,
    byoc_id: &str,
    request: ByocInfrastructureEnrollmentTokenPostRequest,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let enrollment = client
        .create_byoc_enrollment_token(&org_id, byoc_id, &request)
        .await?;
    // Validate token presence before either output branch (including `--json`); the token is shown only once.
    let human = render_enrollment_token(byoc_id, &enrollment)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&enrollment)?);
    } else {
        print!("{human}");
    }
    Ok(())
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub(in crate::cloud::organizations) fn minimal_infrastructure_args() -> ByocInfrastructureArgs {
        ByocInfrastructureArgs {
            region: "us-east-1".into(),
            account_id: "123456789012".into(),
            availability_zone_suffix: vec![],
            vpc_cidr_range: None,
            vpc_id: None,
            private_subnet_id: vec![],
            public_subnet_id: vec![],
            external_id: None,
            gcp_pod_cidr_range_name: vec![],
            gcp_shared_vpc_host_project_id: None,
            tenant_id: None,
            service_principal_client_id: None,
            tags: vec![],
            access_model: None,
            restricted_facts: None,
        }
    }

    pub(in crate::cloud::organizations) fn maximal_infrastructure_args() -> ByocInfrastructureArgs {
        ByocInfrastructureArgs {
            region: "eastus".into(),
            account_id: "subscription-1".into(),
            availability_zone_suffix: ["a", "b", "c", "d", "e", "f"].map(String::from).to_vec(),
            vpc_cidr_range: None,
            vpc_id: Some("vpc-1".into()),
            private_subnet_id: vec!["subnet-a".into(), "subnet-b".into()],
            public_subnet_id: vec!["subnet-pub".into()],
            external_id: Some("external-1".into()),
            gcp_pod_cidr_range_name: vec!["pods-1".into(), "pods-2".into()],
            gcp_shared_vpc_host_project_id: Some("host-project".into()),
            tenant_id: Some("tenant-1".into()),
            service_principal_client_id: Some("client-1".into()),
            tags: vec!["team=data".into(), "note=a=b".into(), "empty=".into()],
            access_model: None,
            restricted_facts: None,
        }
    }

    #[test]
    fn build_byoc_create_request_minimal_sends_only_region_and_account() {
        let minimal = build_byoc_create_request(&minimal_infrastructure_args(), None).unwrap();
        assert_eq!(
            minimal.region_id,
            ByocInfrastructurePostRequestRegionid::Us_east_1
        );
        assert_eq!(minimal.account_id, "123456789012");
        assert_eq!(minimal.availability_zone_suffixes, None);
        assert_eq!(minimal.display_name, None);
        assert_eq!(minimal.vpc_cidr_range, None);
        assert_eq!(minimal.vpc_id, None);
        assert_eq!(minimal.private_subnet_ids, None);
        assert_eq!(minimal.public_subnet_ids, None);
        assert_eq!(minimal.external_id, None);
        assert_eq!(minimal.gcp_pod_cidr_range_names, None);
        assert_eq!(minimal.gcp_shared_vpc_host_project_id, None);
        assert_eq!(minimal.tenant_id, None);
        assert_eq!(minimal.service_principal_client_id, None);
        assert_eq!(minimal.tags, None);
        assert_eq!(
            serde_json::to_value(&minimal).unwrap(),
            serde_json::json!({"accountId": "123456789012", "regionId": "us-east-1"})
        );
    }

    #[test]
    fn build_byoc_create_request_keeps_the_managed_vpc_shape() {
        let args = ByocInfrastructureArgs {
            availability_zone_suffix: vec!["a".into()],
            vpc_cidr_range: Some("10.0.0.0/16".into()),
            ..minimal_infrastructure_args()
        };
        let request = build_byoc_create_request(&args, Some("production")).unwrap();
        assert_eq!(
            request.availability_zone_suffixes,
            Some(vec![ByocAvailabilityZoneSuffix::A])
        );
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({
                "accountId": "123456789012",
                "availabilityZoneSuffixes": ["a"],
                "displayName": "production",
                "regionId": "us-east-1",
                "vpcCidrRange": "10.0.0.0/16"
            })
        );
    }

    fn expected_tags() -> ByocInfrastructureTags {
        ByocInfrastructureTags::from([
            ("team".to_string(), "data".to_string()),
            ("note".to_string(), "a=b".to_string()),
            ("empty".to_string(), String::new()),
        ])
    }

    #[test]
    fn build_byoc_create_request_maximal_maps_every_flag() {
        let maximal =
            build_byoc_create_request(&maximal_infrastructure_args(), Some("all-zones")).unwrap();
        assert_eq!(
            maximal.region_id,
            ByocInfrastructurePostRequestRegionid::Eastus
        );
        assert_eq!(maximal.account_id, "subscription-1");
        assert_eq!(
            maximal.availability_zone_suffixes.as_ref().map(Vec::len),
            Some(6)
        );
        assert_eq!(maximal.display_name.as_deref(), Some("all-zones"));
        assert_eq!(maximal.vpc_cidr_range, None);
        assert_eq!(maximal.vpc_id.as_deref(), Some("vpc-1"));
        assert_eq!(
            maximal.private_subnet_ids,
            Some(vec!["subnet-a".to_string(), "subnet-b".to_string()])
        );
        assert_eq!(
            maximal.public_subnet_ids,
            Some(vec!["subnet-pub".to_string()])
        );
        assert_eq!(maximal.external_id.as_deref(), Some("external-1"));
        assert_eq!(
            maximal.gcp_pod_cidr_range_names,
            Some(vec!["pods-1".to_string(), "pods-2".to_string()])
        );
        assert_eq!(
            maximal.gcp_shared_vpc_host_project_id.as_deref(),
            Some("host-project")
        );
        assert_eq!(maximal.tenant_id.as_deref(), Some("tenant-1"));
        assert_eq!(
            maximal.service_principal_client_id.as_deref(),
            Some("client-1")
        );
        assert_eq!(maximal.tags, Some(expected_tags()));
        assert_eq!(maximal.access_model, None);
        assert_eq!(maximal.restricted_facts, None);
    }

    #[test]
    fn build_byoc_validate_request_minimal_and_maximal() {
        let minimal = build_byoc_validate_request(&minimal_infrastructure_args()).unwrap();
        assert_eq!(
            minimal.region_id,
            ByocInfrastructureValidatePostRequestRegionid::Us_east_1
        );
        assert_eq!(minimal.account_id, "123456789012");
        assert_eq!(minimal.availability_zone_suffixes, None);
        assert_eq!(minimal.tags, None);
        assert_eq!(
            serde_json::to_value(&minimal).unwrap(),
            serde_json::json!({"accountId": "123456789012", "regionId": "us-east-1"})
        );

        let maximal = build_byoc_validate_request(&maximal_infrastructure_args()).unwrap();
        assert_eq!(
            maximal.region_id,
            ByocInfrastructureValidatePostRequestRegionid::Eastus
        );
        assert_eq!(maximal.account_id, "subscription-1");
        assert_eq!(
            maximal.availability_zone_suffixes.as_ref().map(Vec::len),
            Some(6)
        );
        assert_eq!(maximal.vpc_cidr_range, None);
        assert_eq!(maximal.vpc_id.as_deref(), Some("vpc-1"));
        assert_eq!(
            maximal.private_subnet_ids,
            Some(vec!["subnet-a".to_string(), "subnet-b".to_string()])
        );
        assert_eq!(
            maximal.public_subnet_ids,
            Some(vec!["subnet-pub".to_string()])
        );
        assert_eq!(maximal.external_id.as_deref(), Some("external-1"));
        assert_eq!(
            maximal.gcp_pod_cidr_range_names,
            Some(vec!["pods-1".to_string(), "pods-2".to_string()])
        );
        assert_eq!(
            maximal.gcp_shared_vpc_host_project_id.as_deref(),
            Some("host-project")
        );
        assert_eq!(maximal.tenant_id.as_deref(), Some("tenant-1"));
        assert_eq!(
            maximal.service_principal_client_id.as_deref(),
            Some("client-1")
        );
        assert_eq!(maximal.tags, Some(expected_tags()));
        assert_eq!(maximal.access_model, None);
        assert_eq!(maximal.restricted_facts, None);

        let mut create = serde_json::to_value(
            build_byoc_create_request(&maximal_infrastructure_args(), None).unwrap(),
        )
        .unwrap();
        assert_eq!(create, serde_json::to_value(&maximal).unwrap());
        create["displayName"] = serde_json::json!("ignored");
        assert_ne!(create, serde_json::to_value(&maximal).unwrap());
    }

    #[test]
    fn build_byoc_requests_reject_bad_tags_as_usage_errors() {
        for (tags, expected) in [
            (vec!["team"], "expected KEY=VALUE"),
            (vec!["=data"], "tag key cannot be empty"),
            (vec![" =data"], "tag key cannot be empty"),
            (vec!["team=a", "team=b"], "duplicate tag key 'team'"),
        ] {
            let args = ByocInfrastructureArgs {
                tags: tags.iter().map(|tag| tag.to_string()).collect(),
                ..minimal_infrastructure_args()
            };
            for error in [
                build_byoc_create_request(&args, None).unwrap_err(),
                build_byoc_validate_request(&args).unwrap_err(),
            ] {
                assert!(error.to_string().contains(expected), "{tags:?}: {error}");
                assert_eq!(
                    error.kind,
                    crate::cloud::client::CloudErrorKind::Usage,
                    "{tags:?}"
                );
            }
        }
    }

    #[test]
    fn build_byoc_requests_validate_enums_and_update_only_the_name() {
        let unknown_region = ByocInfrastructureArgs {
            region: "future-region".into(),
            ..minimal_infrastructure_args()
        };
        assert!(build_byoc_create_request(&unknown_region, None).is_err());
        assert!(build_byoc_validate_request(&unknown_region).is_err());
        let unknown_zone = ByocInfrastructureArgs {
            availability_zone_suffix: vec!["z".into()],
            ..minimal_infrastructure_args()
        };
        assert!(build_byoc_create_request(&unknown_zone, None).is_err());
        assert!(build_byoc_validate_request(&unknown_zone).is_err());

        let update = build_byoc_update_request(&ByocUpdateArgs {
            display_name: Some("renamed".into()),
            ..minimal_update_args()
        })
        .unwrap();
        assert_eq!(update.display_name.as_deref(), Some("renamed"));
        assert_eq!(
            serde_json::to_value(update).unwrap(),
            serde_json::json!({"displayName": "renamed"})
        );
    }

    fn minimal_update_args() -> ByocUpdateArgs {
        ByocUpdateArgs {
            display_name: None,
            enable_private_link: None,
            enable_private_load_balancer: None,
            enable_public_load_balancer: None,
            gcp_psc_subnet_id: None,
            tags: vec![],
        }
    }

    #[test]
    fn build_byoc_update_request_minimal_sends_only_the_given_field() {
        let request = build_byoc_update_request(&ByocUpdateArgs {
            enable_public_load_balancer: Some(false),
            ..minimal_update_args()
        })
        .unwrap();
        assert_eq!(request.enable_public_load_balancer, Some(false));
        assert_eq!(request.display_name, None);
        assert_eq!(request.enable_private_link, None);
        assert_eq!(request.enable_private_load_balancer, None);
        assert_eq!(request.gcp_psc_subnet_id, None);
        assert_eq!(request.tags, None);
    }

    #[test]
    fn build_byoc_update_request_maximal_maps_every_flag() {
        let request = build_byoc_update_request(&ByocUpdateArgs {
            display_name: Some("renamed".into()),
            enable_private_link: Some(true),
            enable_private_load_balancer: Some(true),
            enable_public_load_balancer: Some(false),
            gcp_psc_subnet_id: Some("psc-nat".into()),
            tags: vec!["team=data".into(), "note=a=b".into(), "empty=".into()],
        })
        .unwrap();
        assert_eq!(request.display_name.as_deref(), Some("renamed"));
        assert_eq!(request.enable_private_link, Some(true));
        assert_eq!(request.enable_private_load_balancer, Some(true));
        assert_eq!(request.enable_public_load_balancer, Some(false));
        assert_eq!(request.gcp_psc_subnet_id.as_deref(), Some("psc-nat"));
        assert_eq!(request.tags, Some(expected_tags()));
    }

    #[test]
    fn build_byoc_update_request_rejects_bad_tags_as_usage_errors() {
        let error = build_byoc_update_request(&ByocUpdateArgs {
            tags: vec!["team=a".into(), "team=b".into()],
            ..minimal_update_args()
        })
        .unwrap_err();
        assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
    }

    fn access_args(
        mode: ByocAccessMode,
        start: Option<&str>,
        duration: Option<i64>,
    ) -> ByocAccessArgs {
        ByocAccessArgs {
            mode,
            start: start.map(str::to_string),
            duration,
        }
    }

    #[test]
    fn build_byoc_access_update_request_minimal_sends_only_the_mode() {
        for (mode, wire) in [
            (ByocAccessMode::Always, "always"),
            (ByocAccessMode::Never, "never"),
        ] {
            let request = build_byoc_access_update_request(&access_args(mode, None, None)).unwrap();
            assert_eq!(request.mode.as_deref(), Some(wire));
            assert_eq!(request.start_timestamp, None);
            assert_eq!(request.duration_seconds, None);
        }
    }

    #[test]
    fn build_byoc_access_update_request_window_sends_start_in_utc_and_duration() {
        let request = build_byoc_access_update_request(&access_args(
            ByocAccessMode::Window,
            Some("2026-11-10T09:00:00+02:00"),
            Some(14400),
        ))
        .unwrap();
        assert_eq!(request.mode.as_deref(), Some("window"));
        assert_eq!(
            request.start_timestamp,
            Some("2026-11-10T07:00:00Z".parse::<jiff::Timestamp>().unwrap())
        );
        assert_eq!(request.duration_seconds, Some(14400));
    }

    #[test]
    fn build_byoc_access_update_request_rejects_window_flags_for_other_modes() {
        for mode in [ByocAccessMode::Always, ByocAccessMode::Never] {
            for (args, flag) in [
                (
                    access_args(mode, Some("2026-11-10T09:00:00Z"), None),
                    "--start",
                ),
                (access_args(mode, None, Some(60)), "--duration"),
            ] {
                let error = build_byoc_access_update_request(&args).unwrap_err();
                assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
                assert!(error.message.contains(flag), "{error}");
            }
        }
    }

    fn numbers(text: &str) -> Vec<u64> {
        text.split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().unwrap())
            .collect()
    }

    fn validation(value: serde_json::Value) -> ByocInfrastructureValidation {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn byoc_validation_fails_only_on_explicit_denial() {
        assert!(
            byoc_validation_failure(&validation(serde_json::json!({
                "allPassed": true,
                "checks": [{"name": "a", "allowed": true}]
            })))
            .is_none()
        );
        assert!(
            byoc_validation_failure(&validation(serde_json::json!({
                "supported": false,
                "checks": []
            })))
            .is_none()
        );
        assert!(byoc_validation_failure(&validation(serde_json::json!({}))).is_none());
        assert!(
            byoc_validation_failure(&validation(serde_json::json!({
                "checks": [{"name": "a"}]
            })))
            .is_none()
        );

        let error = byoc_validation_failure(&validation(serde_json::json!({
            "allPassed": false,
            "checks": [{"name": "a", "allowed": true}, {"name": "b", "allowed": false}]
        })))
        .expect("a denied check fails");
        assert_eq!(numbers(&error.message), [1, 2], "{}", error.message);
        assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Generic);

        let error = byoc_validation_failure(&validation(serde_json::json!({
            "checks": [{"name": "b", "allowed": false}]
        })))
        .expect("a denied check fails even without allPassed");
        assert_eq!(numbers(&error.message), [1, 1], "{}", error.message);
        assert!(
            byoc_validation_failure(&validation(serde_json::json!({"allPassed": false}))).is_some()
        );
    }

    fn restricted_facts_file(facts: serde_json::Value) -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), facts.to_string()).unwrap();
        file
    }

    fn required_restricted_facts() -> serde_json::Value {
        serde_json::json!({
            "backupBucket": "backups",
            "clusterName": "eks-1",
            "dataBucket": "data",
            "imageMode": "direct",
            "storageRoleArn": "arn:aws:iam::123456789012:role/storage"
        })
    }

    fn restricted_args(file: &tempfile::NamedTempFile) -> ByocInfrastructureArgs {
        ByocInfrastructureArgs {
            access_model: Some(ByocAccessModel::Restricted),
            restricted_facts: Some(file.path().to_str().unwrap().to_string()),
            ..minimal_infrastructure_args()
        }
    }

    #[test]
    fn build_byoc_requests_send_the_restricted_access_model_and_facts() {
        let mut facts = required_restricted_facts();
        facts["executorRoleArn"] = serde_json::json!("arn:aws:iam::123456789012:role/executor");
        facts["nodeRoleArns"] = serde_json::json!(["arn:aws:iam::123456789012:role/node"]);
        facts["enableMonitoring"] = serde_json::json!(false);
        let file = restricted_facts_file(facts.clone());
        let expected = serde_json::json!({
            "accessModel": "restricted",
            "accountId": "123456789012",
            "regionId": "us-east-1",
            "restrictedFacts": facts
        });

        let create = build_byoc_create_request(&restricted_args(&file), None).unwrap();
        assert_eq!(create.access_model.as_deref(), Some("restricted"));
        let sent = create.restricted_facts.as_ref().unwrap();
        assert_eq!(sent.cluster_name, "eks-1");
        assert_eq!(sent.enable_monitoring, Some(false));
        assert_eq!(serde_json::to_value(&create).unwrap(), expected);

        let validate = build_byoc_validate_request(&restricted_args(&file)).unwrap();
        assert_eq!(serde_json::to_value(&validate).unwrap(), expected);
    }

    #[test]
    fn build_byoc_requests_send_the_standard_access_model_without_facts() {
        let args = ByocInfrastructureArgs {
            access_model: Some(ByocAccessModel::Standard),
            ..minimal_infrastructure_args()
        };
        let create = build_byoc_create_request(&args, None).unwrap();
        assert_eq!(create.access_model.as_deref(), Some("standard"));
        assert_eq!(create.restricted_facts, None);
        let validate = build_byoc_validate_request(&args).unwrap();
        assert_eq!(validate.access_model.as_deref(), Some("standard"));
        assert_eq!(validate.restricted_facts, None);
    }

    #[test]
    fn build_byoc_requests_name_a_missing_or_unknown_restricted_fact() {
        for (facts, field) in [
            {
                let mut facts = required_restricted_facts();
                facts.as_object_mut().unwrap().remove("clusterName");
                (facts, "clusterName")
            },
            {
                let mut facts = required_restricted_facts();
                facts.as_object_mut().unwrap().remove("storageRoleArn");
                (facts, "storageRoleArn")
            },
            {
                let mut facts = required_restricted_facts();
                facts["clusterNmae"] = serde_json::json!("typo");
                (facts, "clusterNmae")
            },
        ] {
            let file = restricted_facts_file(facts);
            for error in [
                build_byoc_create_request(&restricted_args(&file), None).unwrap_err(),
                build_byoc_validate_request(&restricted_args(&file)).unwrap_err(),
            ] {
                assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
                assert!(error.message.contains(field), "{field}: {error}");
            }
        }
    }

    #[test]
    fn build_byoc_requests_reject_restricted_facts_with_the_standard_model() {
        let file = restricted_facts_file(required_restricted_facts());
        let args = ByocInfrastructureArgs {
            access_model: Some(ByocAccessModel::Standard),
            ..restricted_args(&file)
        };
        for error in [
            build_byoc_create_request(&args, None).unwrap_err(),
            build_byoc_validate_request(&args).unwrap_err(),
        ] {
            assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
            assert!(error.message.contains("--restricted-facts"), "{error}");
        }
    }

    #[test]
    fn build_byoc_enrollment_token_request_omits_or_sends_the_ttl() {
        assert_eq!(
            serde_json::to_value(build_byoc_enrollment_token_request(None)).unwrap(),
            serde_json::json!({})
        );
        let request = build_byoc_enrollment_token_request(Some(7200));
        assert_eq!(request.ttl_seconds, Some(7200));
        assert_eq!(
            serde_json::to_value(request).unwrap(),
            serde_json::json!({"ttlSeconds": 7200})
        );
    }

    #[test]
    fn enrollment_token_render_needs_the_token_and_shows_its_expiry_and_endpoint() {
        let enrollment: ByocInfrastructureEnrollmentToken =
            serde_json::from_value(serde_json::json!({
                "token": "enroll-secret",
                "expiresAt": "2026-11-23T16:00:00Z",
                "enrollEndpoint": "https://enroll.byoc.clickhouse.cloud/v1/enroll"
            }))
            .unwrap();
        let rendered = render_enrollment_token("byoc-1", &enrollment).unwrap();
        assert!(rendered.contains("enroll-secret"), "{rendered}");
        assert!(rendered.contains("2026-11-23T16:00:00Z"), "{rendered}");
        assert!(
            rendered.contains("Enroll endpoint: https://enroll.byoc.clickhouse.cloud/v1/enroll"),
            "{rendered}"
        );

        for empty_endpoint in [None, Some(String::new())] {
            let without_endpoint = render_enrollment_token(
                "byoc-1",
                &ByocInfrastructureEnrollmentToken {
                    enroll_endpoint: empty_endpoint,
                    ..enrollment.clone()
                },
            )
            .unwrap();
            assert!(
                !without_endpoint.contains("Enroll endpoint:"),
                "{without_endpoint}"
            );
        }

        let error = render_enrollment_token(
            "byoc-1",
            &ByocInfrastructureEnrollmentToken {
                token: None,
                ..enrollment
            },
        )
        .unwrap_err();
        assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Generic);
        assert!(error.message.contains("byoc-1"), "{error}");
    }
}
