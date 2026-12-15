use clickhouse_cloud_api::models::*;

#[test]
fn serialize_byoc_infrastructure_post_request() {
    let req = ByocInfrastructurePostRequest {
        access_model: None,
        restricted_facts: None,
        account_id: "123456789012".to_string(),
        availability_zone_suffixes: Some(vec![
            ByocAvailabilityZoneSuffix::A,
            ByocAvailabilityZoneSuffix::B,
            ByocAvailabilityZoneSuffix::C,
            ByocAvailabilityZoneSuffix::D,
            ByocAvailabilityZoneSuffix::E,
            ByocAvailabilityZoneSuffix::F,
        ]),
        display_name: Some("My BYOC".to_string()),
        external_id: None,
        gcp_pod_cidr_range_names: None,
        gcp_shared_vpc_host_project_id: None,
        private_subnet_ids: None,
        public_subnet_ids: None,
        region_id: ByocInfrastructurePostRequestRegionid::Ap_northeast_1,
        service_principal_client_id: None,
        tags: None,
        tenant_id: None,
        vpc_cidr_range: None,
        vpc_id: None,
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["accountId"], "123456789012");
    assert_eq!(
        json["availabilityZoneSuffixes"],
        serde_json::json!(["a", "b", "c", "d", "e", "f"])
    );
    assert_eq!(json["displayName"], "My BYOC");
}

#[test]
fn byoc_infrastructure_post_request_requires_only_account_and_region() {
    let req = ByocInfrastructurePostRequest {
        access_model: None,
        restricted_facts: None,
        account_id: "123456789012".to_string(),
        region_id: ByocInfrastructurePostRequestRegionid::Eastus,
        availability_zone_suffixes: None,
        display_name: None,
        external_id: None,
        gcp_pod_cidr_range_names: None,
        gcp_shared_vpc_host_project_id: None,
        private_subnet_ids: None,
        public_subnet_ids: None,
        service_principal_client_id: None,
        tags: None,
        tenant_id: None,
        vpc_cidr_range: None,
        vpc_id: None,
    };
    assert_eq!(
        serde_json::to_value(&req).unwrap(),
        serde_json::json!({"accountId": "123456789012", "regionId": "eastus"})
    );
}

#[test]
fn byoc_infrastructure_post_request_serializes_every_optional_field() {
    let req = ByocInfrastructurePostRequest {
        access_model: None,
        restricted_facts: None,
        account_id: "project-1".to_string(),
        region_id: ByocInfrastructurePostRequestRegionid::Us_central1,
        availability_zone_suffixes: Some(vec![ByocAvailabilityZoneSuffix::A]),
        display_name: Some("gcp".to_string()),
        external_id: Some("ext".to_string()),
        gcp_pod_cidr_range_names: Some(vec!["pods".to_string()]),
        gcp_shared_vpc_host_project_id: Some("host".to_string()),
        private_subnet_ids: Some(vec!["private".to_string()]),
        public_subnet_ids: Some(vec!["public".to_string()]),
        service_principal_client_id: Some("sp".to_string()),
        tags: Some(ByocInfrastructureTags::from([(
            "env".to_string(),
            "prod".to_string(),
        )])),
        tenant_id: Some("tenant".to_string()),
        vpc_cidr_range: Some("10.0.0.0/16".to_string()),
        vpc_id: Some("network".to_string()),
    };
    assert_eq!(
        serde_json::to_value(&req).unwrap(),
        serde_json::json!({
            "accountId": "project-1",
            "regionId": "us-central1",
            "availabilityZoneSuffixes": ["a"],
            "displayName": "gcp",
            "externalId": "ext",
            "gcpPodCidrRangeNames": ["pods"],
            "gcpSharedVpcHostProjectId": "host",
            "privateSubnetIds": ["private"],
            "publicSubnetIds": ["public"],
            "servicePrincipalClientId": "sp",
            "tags": {"env": "prod"},
            "tenantId": "tenant",
            "vpcCidrRange": "10.0.0.0/16",
            "vpcId": "network"
        })
    );
}

#[test]
fn byoc_infrastructure_validate_post_request_is_strict_on_account_and_region() {
    let req = ByocInfrastructureValidatePostRequest {
        access_model: None,
        restricted_facts: None,
        account_id: "sub-1".to_string(),
        region_id: ByocInfrastructureValidatePostRequestRegionid::Westus3,
        availability_zone_suffixes: None,
        external_id: None,
        gcp_pod_cidr_range_names: None,
        gcp_shared_vpc_host_project_id: None,
        private_subnet_ids: None,
        public_subnet_ids: None,
        service_principal_client_id: Some("sp".to_string()),
        tags: None,
        tenant_id: Some("tenant".to_string()),
        vpc_cidr_range: None,
        vpc_id: None,
    };
    assert_eq!(
        serde_json::to_value(&req).unwrap(),
        serde_json::json!({
            "accountId": "sub-1",
            "regionId": "westus3",
            "servicePrincipalClientId": "sp",
            "tenantId": "tenant"
        })
    );
}

#[test]
fn byoc_infrastructure_tags_preserve_dynamic_keys() {
    let tags: ByocInfrastructureTags =
        serde_json::from_str(r#"{"team":"data","kubernetes.io/cluster":"owned","":"empty"}"#)
            .unwrap();
    assert_eq!(tags.len(), 3);
    assert_eq!(tags["team"], "data");
    assert_eq!(tags["kubernetes.io/cluster"], "owned");
    assert_eq!(tags[""], "empty");
    assert_eq!(
        serde_json::to_value(&tags).unwrap(),
        serde_json::json!({"team": "data", "kubernetes.io/cluster": "owned", "": "empty"})
    );
}

#[test]
fn byoc_infrastructure_details_missing_and_null_fields_are_none() {
    let missing: ByocInfrastructureDetails = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ByocInfrastructureDetails::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ByocInfrastructureDetails = serde_json::from_value(serde_json::json!({
        "id": null, "state": null, "accountId": null, "regionId": null,
        "cloudProvider": null, "displayName": null, "enablePrivateLink": null,
        "enablePrivateLoadBalancer": null, "enablePublicLoadBalancer": null,
        "vpcCidrRange": null, "vpcAvailabilityZoneList": null, "isByoVpc": null,
        "byoVpcId": null, "byoVpcPrivateSubnetIds": null, "byoVpcPodCidrRangeNames": null,
        "byoVpcSharedVpcHostProjectId": null, "gcpPscSubnetId": null
    }))
    .unwrap();
    assert_eq!(null, ByocInfrastructureDetails::default());
}

#[test]
fn byoc_infrastructure_details_enums_preserve_unknown_values() {
    let details: ByocInfrastructureDetails = serde_json::from_value(serde_json::json!({
        "state": "infra-hibernating",
        "regionId": "mars-north-1",
        "cloudProvider": "oci"
    }))
    .unwrap();
    assert_eq!(
        details.state,
        Some(ByocInfrastructureDetailsState::Unknown(
            "infra-hibernating".to_string()
        ))
    );
    assert_eq!(
        details.region_id,
        Some(ByocInfrastructureDetailsRegionid::Unknown(
            "mars-north-1".to_string()
        ))
    );
    assert_eq!(
        details.cloud_provider,
        Some(ByocInfrastructureDetailsCloudprovider::Unknown(
            "oci".to_string()
        ))
    );
}

#[test]
fn byoc_infrastructure_progress_missing_and_null_fields_are_none() {
    let missing: ByocInfrastructureProgress = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ByocInfrastructureProgress::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ByocInfrastructureProgress = serde_json::from_value(serde_json::json!({
        "id": null, "status": null, "updatedAt": null, "stages": null
    }))
    .unwrap();
    assert_eq!(null, ByocInfrastructureProgress::default());
}

#[test]
fn byoc_infrastructure_progress_stage_missing_and_null_fields_are_none() {
    let missing: ByocInfrastructureProgressStage = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ByocInfrastructureProgressStage::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ByocInfrastructureProgressStage = serde_json::from_value(serde_json::json!({
        "name": null, "status": null, "updatedAt": null, "message": null, "subStages": null
    }))
    .unwrap();
    assert_eq!(null, ByocInfrastructureProgressStage::default());
}

#[test]
fn byoc_infrastructure_progress_stages_nest_recursively() {
    let progress: ByocInfrastructureProgress = serde_json::from_value(serde_json::json!({
        "id": "byoc-1",
        "status": "waiting",
        "stages": [{
            "name": "network",
            "status": "in_progress",
            "subStages": [{
                "name": "vpc",
                "status": "ready",
                "updatedAt": "2026-09-30T10:00:00Z",
                "subStages": [{
                    "name": "subnet-a",
                    "status": "not_started",
                    "message": "queued"
                }]
            }]
        }]
    }))
    .unwrap();
    assert_eq!(
        progress.status,
        Some(ByocInfrastructureProgressStatus::Waiting)
    );
    let network = &progress.stages.as_ref().unwrap()[0];
    assert_eq!(
        network.status,
        Some(ByocInfrastructureProgressStageStatus::InProgress)
    );
    let vpc = &network.sub_stages.as_ref().unwrap()[0];
    assert_eq!(vpc.name.as_deref(), Some("vpc"));
    assert!(vpc.updated_at.is_some());
    let leaf = &vpc.sub_stages.as_ref().unwrap()[0];
    assert_eq!(leaf.name.as_deref(), Some("subnet-a"));
    assert_eq!(
        leaf.status,
        Some(ByocInfrastructureProgressStageStatus::NotStarted)
    );
    assert_eq!(leaf.message.as_deref(), Some("queued"));
    assert_eq!(leaf.sub_stages, None);

    let reserialized = serde_json::to_value(&progress).unwrap();
    assert_eq!(
        reserialized["stages"][0]["subStages"][0]["subStages"][0]["status"],
        "not_started"
    );
    assert!(
        reserialized["stages"][0]["subStages"][0]["subStages"][0]
            .get("subStages")
            .is_none()
    );
}

#[test]
fn byoc_infrastructure_progress_status_preserves_unknown_values() {
    let status: ByocInfrastructureProgressStatus =
        serde_json::from_str(r#""rolling_back""#).unwrap();
    assert_eq!(
        status,
        ByocInfrastructureProgressStatus::Unknown("rolling_back".to_string())
    );
    assert_eq!(status.to_string(), "rolling_back");
    assert_eq!(
        ByocInfrastructureProgressStageStatus::NotStarted.to_string(),
        "not_started"
    );
}

#[test]
fn byoc_infrastructure_validation_missing_and_null_fields_are_none() {
    let missing: ByocInfrastructureValidation = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ByocInfrastructureValidation::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ByocInfrastructureValidation = serde_json::from_value(serde_json::json!({
        "cloudProvider": null, "allPassed": null, "anyPassed": null,
        "supported": null, "checks": null
    }))
    .unwrap();
    assert_eq!(null, ByocInfrastructureValidation::default());
}

#[test]
fn byoc_infrastructure_validation_check_missing_and_null_fields_are_none() {
    let missing: ByocInfrastructureValidationCheck = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ByocInfrastructureValidationCheck::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ByocInfrastructureValidationCheck = serde_json::from_value(serde_json::json!({
        "name": null, "action": null, "allowed": null, "reason": null, "group": null
    }))
    .unwrap();
    assert_eq!(null, ByocInfrastructureValidationCheck::default());
}

#[test]
fn byoc_availability_zone_suffix_preserves_unknown_values() {
    let suffix: ByocAvailabilityZoneSuffix = serde_json::from_str(r#""future""#).unwrap();
    assert_eq!(
        suffix,
        ByocAvailabilityZoneSuffix::Unknown("future".to_string())
    );
    assert_eq!(serde_json::to_string(&suffix).unwrap(), r#""future""#);
}

#[test]
fn serialize_byoc_infrastructure_patch_request() {
    let req = ByocInfrastructurePatchRequest {
        display_name: Some("Renamed".to_string()),
        ..Default::default()
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json, serde_json::json!({"displayName": "Renamed"}));
}

#[test]
fn serialize_byoc_infrastructure_patch_request_full() {
    let req = ByocInfrastructurePatchRequest {
        display_name: Some("Renamed".to_string()),
        enable_private_link: Some(true),
        enable_private_load_balancer: Some(true),
        enable_public_load_balancer: Some(false),
        gcp_psc_subnet_id: Some("psc-subnet".to_string()),
        tags: Some(ByocInfrastructureTags::from([(
            "team".to_string(),
            "data".to_string(),
        )])),
    };
    assert_eq!(
        serde_json::to_value(&req).unwrap(),
        serde_json::json!({
            "displayName": "Renamed",
            "enablePrivateLink": true,
            "enablePrivateLoadBalancer": true,
            "enablePublicLoadBalancer": false,
            "gcpPscSubnetId": "psc-subnet",
            "tags": {"team": "data"}
        })
    );
    assert_eq!(
        serde_json::to_value(ByocInfrastructurePatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn byoc_infrastructure_private_endpoint_config_missing_and_null_fields_are_none() {
    let missing: ByocInfrastructurePrivateEndpointConfig = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ByocInfrastructurePrivateEndpointConfig::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ByocInfrastructurePrivateEndpointConfig = serde_json::from_value(serde_json::json!({
        "endpointName": null, "privateDnsHostname": null
    }))
    .unwrap();
    assert_eq!(null, ByocInfrastructurePrivateEndpointConfig::default());
}

#[test]
fn byoc_infrastructure_tags_response_missing_and_null_fields_are_none() {
    let missing: ByocInfrastructureTagsResponse = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ByocInfrastructureTagsResponse::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ByocInfrastructureTagsResponse =
        serde_json::from_value(serde_json::json!({"tags": null})).unwrap();
    assert_eq!(null, ByocInfrastructureTagsResponse::default());

    let empty: ByocInfrastructureTagsResponse =
        serde_json::from_value(serde_json::json!({"tags": {}})).unwrap();
    assert_eq!(empty.tags, Some(ByocInfrastructureTags::new()));
}

#[test]
fn byoc_config_regionid_ca_central_1() {
    let parsed: ByocConfigRegionid = serde_json::from_str("\"ca-central-1\"").unwrap();
    assert_eq!(parsed, ByocConfigRegionid::Ca_central_1);
    assert_eq!(parsed.to_string(), "ca-central-1");
}

#[test]
fn byoc_config_state_new_values_round_trip() {
    let cases = [
        ("infra-degraded", ByocConfigState::Infra_degraded),
        ("infra-terminating", ByocConfigState::Infra_terminating),
        ("infra-upgrading", ByocConfigState::Infra_upgrading),
    ];
    for (wire, expected) in cases {
        let parsed: ByocConfigState = serde_json::from_str(&format!("\"{wire}\"")).unwrap();
        assert_eq!(parsed, expected, "{wire} should not be Unknown");
        assert_eq!(parsed.to_string(), wire);
        assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
    }
}

#[test]
fn byoc_config_account_id_deserializes_and_tolerates_absence() {
    let config: ByocConfig = serde_json::from_value(serde_json::json!({
        "accountId": "123456789012",
        "state": "infra-ready"
    }))
    .unwrap();
    assert_eq!(config.account_id.as_deref(), Some("123456789012"));
    assert_eq!(
        serde_json::to_value(&config).unwrap()["accountId"],
        "123456789012"
    );

    for wire in [
        serde_json::json!({}),
        serde_json::json!({ "accountId": null }),
    ] {
        let config: ByocConfig = serde_json::from_value(wire).unwrap();
        assert_eq!(config.account_id, None);
        assert!(
            serde_json::to_value(&config)
                .unwrap()
                .get("accountId")
                .is_none()
        );
    }
}

#[cfg(not(feature = "deprecated-fields"))]
#[test]
fn byoc_config_deprecated_account_name_is_hidden_by_default() {
    let config: ByocConfig = serde_json::from_value(serde_json::json!({
        "accountId": "123456789012",
        "accountName": "123456789012"
    }))
    .unwrap();
    assert!(
        serde_json::to_value(&config)
            .unwrap()
            .get("accountName")
            .is_none()
    );
}

#[test]
fn byoc_customer_authorized_access_missing_and_null_fields_are_none() {
    let missing: ByocCustomerAuthorizedAccess = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ByocCustomerAuthorizedAccess::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ByocCustomerAuthorizedAccess = serde_json::from_value(serde_json::json!({
        "mode": null, "startTimestamp": null, "durationSeconds": null,
        "allowed": null, "windowEndTimestamp": null, "futureField": 1
    }))
    .unwrap();
    assert_eq!(null, ByocCustomerAuthorizedAccess::default());
}

#[test]
fn byoc_customer_authorized_access_keeps_window_fields_and_open_mode() {
    let access: ByocCustomerAuthorizedAccess = serde_json::from_value(serde_json::json!({
        "mode": "window", "startTimestamp": "2026-11-09T10:00:00Z",
        "durationSeconds": 3600, "allowed": true,
        "windowEndTimestamp": "2026-11-09T11:00:00Z"
    }))
    .unwrap();
    assert_eq!(access.mode.as_deref(), Some("window"));
    assert_eq!(access.duration_seconds, Some(3600));
    assert_eq!(access.allowed, Some(true));
    assert_eq!(
        access.start_timestamp.unwrap().to_string(),
        "2026-11-09T10:00:00Z"
    );
    assert!(access.window_end_timestamp.is_some());

    let future: ByocCustomerAuthorizedAccess =
        serde_json::from_value(serde_json::json!({"mode": "on_request", "allowed": false}))
            .unwrap();
    assert_eq!(future.mode.as_deref(), Some("on_request"));
}

#[test]
fn byoc_customer_authorized_access_patch_request_omits_unset_fields() {
    let always = ByocCustomerAuthorizedAccessPatchRequest {
        mode: Some("always".into()),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&always).unwrap(),
        serde_json::json!({"mode": "always"})
    );

    let window = ByocCustomerAuthorizedAccessPatchRequest {
        mode: Some("window".into()),
        start_timestamp: Some("2026-11-09T10:00:00Z".parse().unwrap()),
        duration_seconds: Some(172_800),
    };
    assert_eq!(
        serde_json::to_value(&window).unwrap(),
        serde_json::json!({
            "mode": "window",
            "startTimestamp": "2026-11-09T10:00:00Z",
            "durationSeconds": 172800
        })
    );
}

fn minimal_restricted_facts() -> ByocRestrictedFacts {
    ByocRestrictedFacts {
        backup_bucket: "backups".to_string(),
        cluster_name: "eks-1".to_string(),
        data_bucket: "data".to_string(),
        image_mode: "direct".to_string(),
        storage_role_arn: "arn:aws:iam::1:role/storage".to_string(),
        availability_zones: None,
        enable_autoscaler: None,
        enable_monitoring: None,
        executor_role_arn: None,
        image_registry: None,
        namespace_prefix: None,
        node_role_arns: None,
        platform_node_group: None,
        scraper_endpoint: None,
    }
}

#[test]
fn byoc_restricted_facts_minimal_sends_only_required_facts() {
    assert_eq!(
        serde_json::to_value(minimal_restricted_facts()).unwrap(),
        serde_json::json!({
            "backupBucket": "backups",
            "clusterName": "eks-1",
            "dataBucket": "data",
            "imageMode": "direct",
            "storageRoleArn": "arn:aws:iam::1:role/storage"
        })
    );
}

#[test]
fn byoc_restricted_facts_serializes_every_optional_fact() {
    let facts = ByocRestrictedFacts {
        availability_zones: Some(vec![
            "use1-az1".into(),
            "use1-az2".into(),
            "use1-az4".into(),
        ]),
        enable_autoscaler: Some(true),
        enable_monitoring: Some(false),
        executor_role_arn: Some("arn:aws:iam::1:role/executor".into()),
        image_registry: Some("registry.example/ch".into()),
        namespace_prefix: Some("svc-".into()),
        node_role_arns: Some(vec!["arn:aws:iam::1:role/node".into()]),
        platform_node_group: Some("platform".into()),
        scraper_endpoint: Some("http://scraper:9093/api/v1/write".into()),
        ..minimal_restricted_facts()
    };
    assert_eq!(
        serde_json::to_value(&facts).unwrap(),
        serde_json::json!({
            "availabilityZones": ["use1-az1", "use1-az2", "use1-az4"],
            "backupBucket": "backups",
            "clusterName": "eks-1",
            "dataBucket": "data",
            "enableAutoscaler": true,
            "enableMonitoring": false,
            "executorRoleArn": "arn:aws:iam::1:role/executor",
            "imageMode": "direct",
            "imageRegistry": "registry.example/ch",
            "namespacePrefix": "svc-",
            "nodeRoleArns": ["arn:aws:iam::1:role/node"],
            "platformNodeGroup": "platform",
            "scraperEndpoint": "http://scraper:9093/api/v1/write",
            "storageRoleArn": "arn:aws:iam::1:role/storage"
        })
    );
}

#[test]
fn byoc_restricted_facts_request_rejects_missing_required_facts() {
    let err = serde_json::from_value::<ByocRestrictedFacts>(serde_json::json!({
        "clusterName": "eks-1",
        "imageMode": "direct"
    }))
    .unwrap_err();
    assert!(err.to_string().contains("backupBucket"), "{err}");
}

#[test]
fn byoc_restricted_facts_response_writes_back_through_try_from() {
    let response: ByocRestrictedFactsResponse = serde_json::from_value(serde_json::json!({
        "clusterName": "eks-1",
        "imageMode": "direct",
        "dataBucket": "data",
        "backupBucket": "backups",
        "storageRoleArn": "arn:aws:iam::1:role/storage",
        "nodeRoleArns": ["arn:aws:iam::1:role/node"],
        "enableMonitoring": false
    }))
    .unwrap();
    let request = ByocRestrictedFacts::try_from(response).unwrap();
    assert_eq!(
        request,
        ByocRestrictedFacts {
            node_role_arns: Some(vec!["arn:aws:iam::1:role/node".into()]),
            enable_monitoring: Some(false),
            ..minimal_restricted_facts()
        }
    );
}

#[test]
fn byoc_restricted_facts_response_missing_required_facts_names_them() {
    let response = ByocRestrictedFactsResponse {
        cluster_name: Some("eks-1".into()),
        image_mode: Some("direct".into()),
        ..Default::default()
    };
    let err = ByocRestrictedFacts::try_from(response).unwrap_err();
    assert_eq!(
        err.fields(),
        ["backupBucket", "dataBucket", "storageRoleArn"]
    );
}

#[test]
fn byoc_infrastructure_requests_send_access_model_and_restricted_facts() {
    let create = ByocInfrastructurePostRequest {
        access_model: Some("restricted".into()),
        restricted_facts: Some(minimal_restricted_facts()),
        account_id: "1".into(),
        region_id: ByocInfrastructurePostRequestRegionid::Us_east_1,
        availability_zone_suffixes: None,
        display_name: None,
        external_id: None,
        gcp_pod_cidr_range_names: None,
        gcp_shared_vpc_host_project_id: None,
        private_subnet_ids: None,
        public_subnet_ids: None,
        service_principal_client_id: None,
        tags: None,
        tenant_id: None,
        vpc_cidr_range: None,
        vpc_id: None,
    };
    let validate = ByocInfrastructureValidatePostRequest {
        access_model: Some("restricted".into()),
        restricted_facts: Some(minimal_restricted_facts()),
        account_id: "1".into(),
        region_id: ByocInfrastructureValidatePostRequestRegionid::Us_east_1,
        availability_zone_suffixes: None,
        external_id: None,
        gcp_pod_cidr_range_names: None,
        gcp_shared_vpc_host_project_id: None,
        private_subnet_ids: None,
        public_subnet_ids: None,
        service_principal_client_id: None,
        tags: None,
        tenant_id: None,
        vpc_cidr_range: None,
        vpc_id: None,
    };
    let expected = serde_json::json!({
        "accessModel": "restricted",
        "accountId": "1",
        "regionId": "us-east-1",
        "restrictedFacts": serde_json::to_value(minimal_restricted_facts()).unwrap()
    });
    assert_eq!(serde_json::to_value(&create).unwrap(), expected);
    assert_eq!(serde_json::to_value(&validate).unwrap(), expected);
}

#[test]
fn byoc_config_and_details_decode_access_model_facts_and_connector() {
    let config: ByocConfig =
        serde_json::from_value(serde_json::json!({"id": "infra-1", "accessModel": "standard"}))
            .unwrap();
    assert_eq!(config.access_model.as_deref(), Some("standard"));

    let details: ByocInfrastructureDetails = serde_json::from_value(serde_json::json!({
        "id": "infra-1",
        "accessModel": "restricted",
        "restrictedFacts": {"clusterName": "eks-1", "imageMode": "bundle"},
        "connector": {
            "lastHeartbeatAt": "2026-11-23T10:00:00Z",
            "platformState": "waiting",
            "platformDetail": "approve the node group",
            "components": [{
                "name": "executor",
                "state": "healthy",
                "version": "1.2.3",
                "lastHeartbeatAt": "2026-11-23T10:00:05Z"
            }]
        }
    }))
    .unwrap();
    assert_eq!(details.access_model.as_deref(), Some("restricted"));
    let facts = details.restricted_facts.unwrap();
    assert_eq!(facts.cluster_name.as_deref(), Some("eks-1"));
    assert_eq!(facts.image_mode.as_deref(), Some("bundle"));
    assert_eq!(facts.data_bucket, None);
    let connector = details.connector.unwrap();
    assert_eq!(
        connector.last_heartbeat_at,
        Some("2026-11-23T10:00:00Z".parse().unwrap())
    );
    assert_eq!(
        connector.platform_detail.as_deref(),
        Some("approve the node group")
    );
    let component = &connector.components.unwrap()[0];
    assert_eq!(component.name.as_deref(), Some("executor"));
    assert_eq!(component.version.as_deref(), Some("1.2.3"));
    assert_eq!(
        component.last_heartbeat_at,
        Some("2026-11-23T10:00:05Z".parse().unwrap())
    );

    let empty: ByocConnector = serde_json::from_str("{}").unwrap();
    assert_eq!(serde_json::to_value(&empty).unwrap(), serde_json::json!({}));
}

#[test]
fn byoc_enrollment_token_models() {
    assert_eq!(
        serde_json::to_value(ByocInfrastructureEnrollmentTokenPostRequest::default()).unwrap(),
        serde_json::json!({})
    );
    assert_eq!(
        serde_json::to_value(ByocInfrastructureEnrollmentTokenPostRequest {
            ttl_seconds: Some(3600)
        })
        .unwrap(),
        serde_json::json!({"ttlSeconds": 3600})
    );
    let wire = serde_json::json!({
        "token": "enroll-secret",
        "expiresAt": "2026-11-23T14:00:00Z",
        "enrollEndpoint": "https://a1b2c3d4e5.enroll.amer-aws.pcm.clickhouse.cloud"
    });
    let token: ByocInfrastructureEnrollmentToken = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(token.token.as_deref(), Some("enroll-secret"));
    assert_eq!(
        token.expires_at,
        Some("2026-11-23T14:00:00Z".parse().unwrap())
    );
    assert_eq!(
        token.enroll_endpoint.as_deref(),
        Some("https://a1b2c3d4e5.enroll.amer-aws.pcm.clickhouse.cloud")
    );
    assert_eq!(serde_json::to_value(&token).unwrap(), wire);

    let empty: ByocInfrastructureEnrollmentToken = serde_json::from_str("{}").unwrap();
    assert_eq!(empty, ByocInfrastructureEnrollmentToken::default());
    assert_eq!(serde_json::to_value(&empty).unwrap(), serde_json::json!({}));

    let null: ByocInfrastructureEnrollmentToken = serde_json::from_value(serde_json::json!({
        "token": null,
        "expiresAt": null,
        "enrollEndpoint": null,
        "futureField": 1
    }))
    .unwrap();
    assert_eq!(null, ByocInfrastructureEnrollmentToken::default());
    assert_eq!(serde_json::to_value(&null).unwrap(), serde_json::json!({}));
}
