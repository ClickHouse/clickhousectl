use clickhouse_cloud_api::models::*;

#[test]
fn deserialize_service() {
    let json = r#"{
        "id": "11111111-2222-3333-4444-555555555555",
        "name": "my-service",
        "provider": "aws",
        "region": "us-east-1",
        "state": "running",
        "tier": "production",
        "clickhouseVersion": "24.1",
        "endpoints": [
            {
                "protocol": "nativesecure",
                "host": "abc123.clickhouse.cloud",
                "port": 9440
            }
        ],
        "minTotalMemoryGb": 24,
        "maxTotalMemoryGb": 48,
        "numReplicas": 3,
        "idleScaling": true,
        "idleTimeoutMinutes": 5,
        "ipAccessList": [
            {"source": "0.0.0.0/0", "description": "Anywhere"}
        ],
        "createdAt": "2024-03-01T00:00:00Z",
        "privateEndpointIds": [],
        "isPrimary": true,
        "isReadonly": false,
        "releaseChannel": "default",
        "hasTransparentDataEncryption": false,
        "tags": []
    }"#;
    let svc: Service = serde_json::from_str(json).unwrap();
    assert_eq!(svc.name.as_deref(), Some("my-service"));
    assert_eq!(svc.provider, Some(ServiceProvider::Aws));
    assert_eq!(svc.region, Some(ServiceRegion::Us_east_1));
    assert_eq!(svc.state, Some(ServiceState::Running));
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(svc.tier, Some(ServiceTier::Production));
    assert_eq!(svc.num_replicas, Some(3));
    assert_eq!(svc.idle_scaling, Some(true));
    assert_eq!(svc.is_primary, Some(true));
}

#[test]
fn serialize_service_post_request() {
    let req = ServicePostRequest {
        name: "new-service".to_string(),
        provider: ServicePostRequestProvider::Aws,
        region: ServicePostRequestRegion::Us_east_1,
        #[cfg(feature = "deprecated-fields")]
        tier: Some(ServicePostRequestTier::Production),
        #[cfg(feature = "deprecated-fields")]
        min_total_memory_gb: Some(24.0),
        #[cfg(feature = "deprecated-fields")]
        max_total_memory_gb: Some(48.0),
        num_replicas: Some(3),
        idle_scaling: Some(true),
        idle_timeout_minutes: Some(5.0),
        ip_access_list: vec![IpAccessListEntry {
            source: "0.0.0.0/0".to_string(),
            description: Some("Anywhere".to_string()),
        }],
        autoscaling_mode: None,
        backup_id: None,
        backup_encryption_config: None,
        byoc_id: None,
        compliance_type: None,
        data_warehouse_id: None,
        data_warehouse_name: None,
        deletion_protection: None,
        enable_core_dumps: None,
        endpoints: None,
        has_transparent_data_encryption: None,
        is_readonly: None,
        max_replica_memory_gb: None,
        max_replicas: None,
        min_replica_memory_gb: None,
        min_replicas: None,
        #[cfg(feature = "deprecated-fields")]
        private_endpoint_ids: None,
        private_preview_terms_checked: None,
        profile: None,
        release_channel: None,
        tags: None,
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["name"], "new-service");
    assert_eq!(json["provider"], "aws");
    assert_eq!(json["region"], "us-east-1");
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(json["tier"], "production");
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(json["minTotalMemoryGb"], 24.0);
    assert_eq!(json["ipAccessList"][0]["source"], "0.0.0.0/0");
}

#[test]
fn serialize_service_post_request_horizontal_autoscaling() {
    let req = ServicePostRequest {
        name: "horizontal-service".to_string(),
        autoscaling_mode: Some(AutoscalingMode::Horizontal),
        min_replicas: Some(1),
        max_replicas: Some(5),
        backup_id: None,
        backup_encryption_config: None,
        byoc_id: None,
        compliance_type: None,
        data_warehouse_id: None,
        data_warehouse_name: None,
        deletion_protection: None,
        enable_core_dumps: None,
        endpoints: None,
        has_transparent_data_encryption: None,
        idle_scaling: None,
        idle_timeout_minutes: None,
        ip_access_list: Vec::new(),
        is_readonly: None,
        max_replica_memory_gb: None,
        #[cfg(feature = "deprecated-fields")]
        max_total_memory_gb: None,
        min_replica_memory_gb: None,
        #[cfg(feature = "deprecated-fields")]
        min_total_memory_gb: None,
        num_replicas: None,
        #[cfg(feature = "deprecated-fields")]
        private_endpoint_ids: None,
        private_preview_terms_checked: None,
        profile: None,
        provider: ServicePostRequestProvider::Aws,
        region: ServicePostRequestRegion::Ap_northeast_1,
        release_channel: None,
        tags: None,
        #[cfg(feature = "deprecated-fields")]
        tier: None,
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["autoscalingMode"], "horizontal");
    assert_eq!(json["minReplicas"], 1);
    assert_eq!(json["maxReplicas"], 5);

    // Mutually exclusive with vertical scaling fields; must be omitted when unset.
    let json = serde_json::to_value(ServicePostRequest {
        autoscaling_mode: None,
        backup_id: None,
        backup_encryption_config: None,
        byoc_id: None,
        compliance_type: None,
        data_warehouse_id: None,
        data_warehouse_name: None,
        deletion_protection: None,
        enable_core_dumps: None,
        endpoints: None,
        has_transparent_data_encryption: None,
        idle_scaling: None,
        idle_timeout_minutes: None,
        ip_access_list: Vec::new(),
        is_readonly: None,
        max_replica_memory_gb: None,
        max_replicas: None,
        #[cfg(feature = "deprecated-fields")]
        max_total_memory_gb: None,
        min_replica_memory_gb: None,
        min_replicas: None,
        #[cfg(feature = "deprecated-fields")]
        min_total_memory_gb: None,
        name: String::new(),
        num_replicas: None,
        #[cfg(feature = "deprecated-fields")]
        private_endpoint_ids: None,
        private_preview_terms_checked: None,
        profile: None,
        provider: ServicePostRequestProvider::Aws,
        region: ServicePostRequestRegion::Ap_northeast_1,
        release_channel: None,
        tags: None,
        #[cfg(feature = "deprecated-fields")]
        tier: None,
    })
    .unwrap();
    assert!(json.get("minReplicas").is_none());
    assert!(json.get("maxReplicas").is_none());
    assert!(json.get("autoscalingMode").is_none());
}

#[test]
fn roundtrip_service_state_patch_request() {
    let req = ServiceStatePatchRequest {
        command: Some(ServiceStatePatchRequestCommand::Start),
    };
    let json = serde_json::to_string(&req).unwrap();
    let deserialized: ServiceStatePatchRequest = serde_json::from_str(&json).unwrap();
    assert_eq!(
        deserialized.command,
        Some(ServiceStatePatchRequestCommand::Start)
    );
}

#[test]
fn deserialize_usage_cost() {
    let json = r#"{
        "costs": [],
        "grandTotalCHC": 50.25
    }"#;
    let cost: UsageCost = serde_json::from_str(json).unwrap();
    assert_eq!(cost.grand_total_chc, Some(50.25));
}

#[test]
fn deserialize_private_endpoint_config() {
    let json = r#"{
        "endpointServiceId": "vpce-svc-123456",
        "privateDnsHostname": "abc.vpce.clickhouse.cloud"
    }"#;
    let config: PrivateEndpointConfig = serde_json::from_str(json).unwrap();
    assert_eq!(
        config.endpoint_service_id.as_deref(),
        Some("vpce-svc-123456")
    );
}

#[test]
fn deserialize_service_endpoint() {
    let json = r#"{
        "protocol": "nativesecure",
        "host": "abc123.clickhouse.cloud",
        "port": 9440
    }"#;
    let ep: ServiceEndpoint = serde_json::from_str(json).unwrap();
    assert_eq!(ep.protocol, Some(ServiceEndpointProtocol::Nativesecure));
    assert_eq!(ep.host.as_deref(), Some("abc123.clickhouse.cloud"));
    assert_eq!(ep.port, Some(9440));
}

#[test]
fn api_integer_fields_round_trip_as_json_integers() {
    let response: ApiResponse<Service> = serde_json::from_value(serde_json::json!({
        "status": 200,
        "result": {
            "numReplicas": 3,
            "minReplicas": 1,
            "maxReplicas": 5,
            "endpoints": [{"port": 9440}]
        }
    }))
    .unwrap();

    let rendered = serde_json::to_string(&response).unwrap();
    assert!(
        !rendered.contains(".0"),
        "unexpected float JSON: {rendered}"
    );
    let json = serde_json::to_value(response).unwrap();
    assert!(json["status"].is_i64());
    assert!(json["result"]["numReplicas"].is_i64());
    assert!(json["result"]["minReplicas"].is_i64());
    assert!(json["result"]["maxReplicas"].is_i64());
    assert!(json["result"]["endpoints"][0]["port"].is_i64());
    assert_eq!(json["status"], 200);
    assert_eq!(json["result"]["numReplicas"], 3);
    assert_eq!(json["result"]["endpoints"][0]["port"], 9440);
}

#[test]
fn api_integer_fields_tolerate_missing_and_null_values() {
    let missing: ApiResponse<Service> = serde_json::from_str("{}").unwrap();
    assert_eq!(
        serde_json::to_value(missing).unwrap(),
        serde_json::json!({})
    );
    let missing_endpoint: ServiceEndpoint = serde_json::from_str("{}").unwrap();
    assert_eq!(missing_endpoint.port, None);

    let nulled: ApiResponse<Service> = serde_json::from_value(serde_json::json!({
        "status": null,
        "result": {
            "numReplicas": null,
            "minReplicas": null,
            "maxReplicas": null,
            "endpoints": [{"port": null}]
        }
    }))
    .unwrap();
    assert_eq!(nulled.status, None);
    let service = nulled.result.as_ref().unwrap();
    assert_eq!(service.num_replicas, None);
    assert_eq!(service.min_replicas, None);
    assert_eq!(service.max_replicas, None);
    assert_eq!(service.endpoints.as_ref().unwrap()[0].port, None);
    assert_eq!(
        serde_json::to_value(nulled).unwrap(),
        serde_json::json!({"result": {"endpoints": [{}]}})
    );
}

#[test]
fn de_facto_integer_fields_accept_integral_float_syntax() {
    let response: ApiResponse<Service> = serde_json::from_value(serde_json::json!({
        "status": 200.0,
        "result": {"endpoints": [{"port": 9440.0}]}
    }))
    .unwrap();
    assert_eq!(response.status, Some(200));
    assert_eq!(
        response
            .result
            .as_ref()
            .unwrap()
            .endpoints
            .as_ref()
            .unwrap()[0]
            .port,
        Some(9440)
    );
    assert_eq!(
        serde_json::to_value(response).unwrap(),
        serde_json::json!({"status": 200, "result": {"endpoints": [{"port": 9440}]}})
    );

    assert!(
        serde_json::from_value::<ApiResponse<Service>>(serde_json::json!({"status": 200.5}))
            .is_err()
    );
    assert!(
        serde_json::from_value::<ServiceEndpoint>(serde_json::json!({"port": 9440.5})).is_err()
    );
    assert!(
        serde_json::from_str::<ApiResponse<Service>>(r#"{"status":9007199254740993.0}"#).is_err()
    );
}

#[test]
fn service_provider_enum_values() {
    let aws: ServiceProvider = serde_json::from_str(r#""aws""#).unwrap();
    let gcp: ServiceProvider = serde_json::from_str(r#""gcp""#).unwrap();
    let azure: ServiceProvider = serde_json::from_str(r#""azure""#).unwrap();
    assert_eq!(aws, ServiceProvider::Aws);
    assert_eq!(gcp, ServiceProvider::Gcp);
    assert_eq!(azure, ServiceProvider::Azure);
}

#[test]
fn service_state_enum_roundtrip() {
    let states = [
        ("starting", ServiceState::Starting),
        ("stopping", ServiceState::Stopping),
        ("running", ServiceState::Running),
        ("stopped", ServiceState::Stopped),
        ("idle", ServiceState::Idle),
    ];
    for (json_val, expected) in states {
        let parsed: ServiceState = serde_json::from_str(&format!(r#""{json_val}""#)).unwrap();
        assert_eq!(parsed, expected);

        let serialized = serde_json::to_string(&expected).unwrap();
        assert_eq!(serialized, format!(r#""{json_val}""#));
    }
}

#[test]
fn default_response_struct_has_no_values() {
    let svc = Service::default();
    assert_eq!(svc.id, None);
    assert_eq!(svc.name, None);
    assert_eq!(svc.provider, None);
    assert_eq!(svc.state, None);
}

#[test]
fn unknown_enum_variant_deserializes() {
    let json = r#"{"state": "brand-new-state"}"#;
    let svc: Service = serde_json::from_str(json).unwrap();
    assert_eq!(
        svc.state,
        Some(ServiceState::Unknown("brand-new-state".to_string()))
    );
}

#[test]
fn unknown_enum_variant_roundtrips() {
    let state = ServiceState::Unknown("future-state".to_string());
    let json = serde_json::to_string(&state).unwrap();
    assert_eq!(json, r#""future-state""#);
    let back: ServiceState = serde_json::from_str(&json).unwrap();
    assert_eq!(back, state);
}

#[test]
fn known_enum_variant_still_deserializes() {
    let json = r#""running""#;
    let state: ServiceState = serde_json::from_str(json).unwrap();
    assert_eq!(state, ServiceState::Running);
}

#[test]
fn unknown_enum_display() {
    assert_eq!(ServiceState::Running.to_string(), "running");
    assert_eq!(
        ServiceState::Unknown("brand-new".to_string()).to_string(),
        "brand-new"
    );
}

#[test]
fn serialize_service_patch_request() {
    let req = ServicePatchRequest {
        name: Some("renamed".to_string()),
        release_channel: Some(ServicePatchRequestReleasechannel::Default),
        enable_core_dumps: Some(false),
        ..Default::default()
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["name"], "renamed");
    assert_eq!(json["releaseChannel"], "default");
    assert_eq!(json["enableCoreDumps"], false);
    assert!(json.get("ipAccessList").is_none());
    assert!(json.get("privateEndpointIds").is_none());
    assert!(json.get("endpoints").is_none());
    assert!(json.get("tags").is_none());
}

#[test]
fn serialize_service_state_patch_request_start() {
    let req = ServiceStatePatchRequest {
        command: Some(ServiceStatePatchRequestCommand::Start),
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["command"], "start");
}

#[test]
fn serialize_service_state_patch_request_stop() {
    let req = ServiceStatePatchRequest {
        command: Some(ServiceStatePatchRequestCommand::Stop),
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["command"], "stop");
}

#[test]
fn serialize_service_replica_scaling_patch_request() {
    let req = ServiceReplicaScalingPatchRequest {
        num_replicas: Some(5),
        min_replicas: None,
        max_replicas: None,
        min_replica_memory_gb: Some(16.0),
        max_replica_memory_gb: Some(64.0),
        idle_scaling: Some(true),
        idle_timeout_minutes: Some(10.0),
        ..Default::default()
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["numReplicas"], 5);
    assert_eq!(json["minReplicaMemoryGb"], 16.0);
    assert_eq!(json["maxReplicaMemoryGb"], 64.0);
    assert_eq!(json["idleScaling"], true);
    assert_eq!(json["idleTimeoutMinutes"], 10.0);
}

#[test]
fn service_replica_scaling_patch_request_sends_profile_only_when_set() {
    let unchanged = serde_json::to_value(ServiceReplicaScalingPatchRequest::default()).unwrap();
    assert_eq!(unchanged, serde_json::json!({}));

    let req = ServiceReplicaScalingPatchRequest {
        profile: Some("v1-highmem-s".to_string()),
        ..Default::default()
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json, serde_json::json!({"profile": "v1-highmem-s"}));
    let parsed: ServiceReplicaScalingPatchRequest = serde_json::from_value(json).unwrap();
    assert_eq!(parsed, req);
}

#[test]
fn serialize_service_scaling_patch_request() {
    let req = ServiceScalingPatchRequest {
        num_replicas: Some(3),
        #[cfg(feature = "deprecated-fields")]
        min_total_memory_gb: Some(24.0),
        #[cfg(feature = "deprecated-fields")]
        max_total_memory_gb: Some(48.0),
        ..Default::default()
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["numReplicas"], 3);
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(json["minTotalMemoryGb"], 24.0);
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(json["maxTotalMemoryGb"], 48.0);
    assert!(json.get("idleScaling").is_none());
}

#[test]
fn serialize_service_password_patch_request_default() {
    let req = ServicePasswordPatchRequest::default();
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json, serde_json::json!({}));
}

#[test]
fn serialize_instance_query_endpoint_post_request() {
    let req = InstanceServiceQueryApiEndpointsPostRequest {
        allowed_origins: Some("https://example.com".to_string()),
        roles: vec![QueryEndpointRole::SqlConsoleReadOnly],
        open_api_keys: Vec::new(),
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["allowedOrigins"], "https://example.com");
    assert_eq!(json["roles"], serde_json::json!(["sql_console_read_only"]));
}

#[test]
fn deserialize_query_endpoint_roles_tolerates_unknown_values() {
    let endpoint: ServiceQueryAPIEndpoint = serde_json::from_value(serde_json::json!({
        "roles": ["sql_console_admin", "future_role"]
    }))
    .unwrap();

    assert_eq!(
        endpoint.roles,
        Some(vec![
            QueryEndpointRole::SqlConsoleAdmin,
            QueryEndpointRole::Unknown("future_role".to_string()),
        ])
    );
}

#[test]
fn serialize_servic_private_endpointe_post_request() {
    let req = ServicPrivateEndpointePostRequest {
        id: "vpce-abc".to_string(),
        description: Some("My PE".to_string()),
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["id"], "vpce-abc");
    assert_eq!(json["description"], "My PE");
}

#[test]
fn deserialize_scaling_schedule_entry_fixed_scaling_fields() {
    let json = r#"{
        "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
        "name": "weekday-peak",
        "weekdays": [1, 2, 3, 4, 5],
        "startHourUtc": 8,
        "endHourUtc": 18,
        "isActiveNow": false,
        "autoscalingMode": "vertical",
        "minReplicaMemoryGb": 16,
        "maxReplicaMemoryGb": 32
    }"#;
    let entry: ScalingScheduleEntry = serde_json::from_str(json).unwrap();
    assert_eq!(entry.autoscaling_mode, Some(AutoscalingMode::Vertical));
    assert_eq!(entry.min_replica_memory_gb, Some(16.0));
    assert_eq!(entry.max_replica_memory_gb, Some(32.0));

    let req = ScalingScheduleEntryRequest::try_from(entry).unwrap();
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["autoscalingMode"], "vertical");
    assert_eq!(json["minReplicaMemoryGb"], 16.0);
    assert_eq!(json["maxReplicaMemoryGb"], 32.0);
}

#[test]
fn service_ignores_extra_fields() {
    let json = r#"{"name":"svc","state":"running","futureField":"v2","nested":{"a":1}}"#;
    let svc: Service = serde_json::from_str(json).unwrap();
    assert_eq!(svc.name.as_deref(), Some("svc"));
    assert_eq!(svc.state, Some(ServiceState::Running));
}

#[test]
fn service_minimal_response() {
    let json = r#"{"id":"11111111-2222-3333-4444-555555555555"}"#;
    let svc: Service = serde_json::from_str(json).unwrap();
    assert_eq!(
        svc.id,
        Some(
            "11111111-2222-3333-4444-555555555555"
                .parse::<uuid::Uuid>()
                .unwrap()
        )
    );
    assert_eq!(svc.name, None);
    assert_eq!(svc.provider, None);
    assert_eq!(svc.state, None);
    assert_eq!(svc.endpoints, None);
}

#[cfg(feature = "deprecated-fields")]
#[test]
fn service_deserializes_deprecated_fields() {
    let json = r#"{"tier":"production","minTotalMemoryGb":24,"maxTotalMemoryGb":48}"#;
    let svc: Service = serde_json::from_str(json).unwrap();
    assert_eq!(svc.min_total_memory_gb, Some(24.0));
    assert_eq!(svc.max_total_memory_gb, Some(48.0));
}

#[test]
#[cfg(not(feature = "deprecated-fields"))]
fn service_hides_deprecated_fields_when_serializing() {
    let svc: Service = serde_json::from_str(
        r#"{"name":"svc","tier":"production","minTotalMemoryGb":24,"maxTotalMemoryGb":48}"#,
    )
    .unwrap();
    let value = serde_json::to_value(&svc).unwrap();
    let obj = value.as_object().unwrap();
    assert!(!obj.contains_key("tier"), "tier should be hidden");
    assert!(!obj.contains_key("minTotalMemoryGb"));
    assert!(!obj.contains_key("maxTotalMemoryGb"));
    assert_eq!(obj.get("name").and_then(|v| v.as_str()), Some("svc"));
}

#[test]
#[cfg(feature = "deprecated-fields")]
fn service_shows_deprecated_fields_with_feature() {
    let svc: Service = serde_json::from_str(
        r#"{"tier":"production","minTotalMemoryGb":24,"maxTotalMemoryGb":48}"#,
    )
    .unwrap();
    let value = serde_json::to_value(&svc).unwrap();
    let obj = value.as_object().unwrap();
    assert!(obj.contains_key("tier"));
    assert!(obj.contains_key("minTotalMemoryGb"));
    assert!(obj.contains_key("maxTotalMemoryGb"));
}

#[test]
fn service_empty_object() {
    let svc: Service = serde_json::from_str("{}").unwrap();
    assert_eq!(svc, Service::default());
    assert_eq!(svc.id, None);
    assert_eq!(svc.name, None);
}

#[test]
fn service_response_tolerates_dropped_and_null_fields() {
    let dropped: Service = serde_json::from_str("{}").unwrap();
    let nulled: Service = serde_json::from_str(
        r#"{"id":null,"name":null,"state":null,"endpoints":null,"ipAccessList":null,
            "tags":null,"currentScaling":null,"scalingSchedule":null,"numReplicas":null}"#,
    )
    .unwrap();
    assert_eq!(dropped, Service::default());
    assert_eq!(nulled, Service::default());
    assert_eq!(nulled.endpoints, None);
    assert_eq!(nulled.ip_access_list, None);
    assert_eq!(nulled.tags, None);
}

#[test]
fn scaling_schedule_entry_response_converts_back_into_a_request_entry() {
    let entry = ScalingScheduleEntry {
        name: Some("weekday-peak".to_string()),
        weekdays: Some(vec![1, 2, 3]),
        start_hour_utc: Some(8),
        end_hour_utc: Some(18),
        autoscaling_mode: Some(AutoscalingMode::Vertical),
        min_replica_memory_gb: Some(16.0),
        ..Default::default()
    };
    let request = ScalingScheduleEntryRequest::try_from(entry).unwrap();
    assert_eq!(request.name, "weekday-peak");
    assert_eq!(request.weekdays, vec![1, 2, 3]);
    assert_eq!(request.start_hour_utc, 8);
    assert_eq!(request.end_hour_utc, 18);
    assert_eq!(request.min_replica_memory_gb, Some(16.0));

    let missing =
        ScalingScheduleEntryRequest::try_from(ScalingScheduleEntry::default()).unwrap_err();
    assert_eq!(
        missing.fields(),
        ["endHourUtc", "name", "startHourUtc", "weekdays"]
    );
}

#[test]
fn upgrade_window_response_converts_back_into_a_put_body() {
    let request = UpgradeWindowPutRequest::try_from(UpgradeWindow {
        duration: Some(UpgradeWindowDuration::SixHours),
        start_hour_utc: Some(UpgradeWindowStartHourUtc::Hour6),
        weekday: Some(2),
    })
    .unwrap();
    assert_eq!(request.start_hour_utc, UpgradeWindowStartHourUtc::Hour6);
    assert_eq!(request.weekday, 2);

    let missing = UpgradeWindowPutRequest::try_from(UpgradeWindow::default()).unwrap_err();
    assert_eq!(missing.fields(), ["startHourUtc", "weekday"]);
}

#[test]
fn deserialize_service_post_response() {
    let json = r#"{
        "service": {
            "id": "11111111-2222-3333-4444-555555555555",
            "name": "new-svc",
            "state": "provisioning"
        },
        "password": "gen-pw-123"
    }"#;
    let resp: ServicePostResponse = serde_json::from_str(json).unwrap();
    assert_eq!(resp.password.as_deref(), Some("gen-pw-123"));
    let service = resp.service.unwrap();
    assert_eq!(service.name.as_deref(), Some("new-svc"));
    assert_eq!(service.state, Some(ServiceState::Provisioning));
}

#[test]
fn deserialize_usage_cost_with_records() {
    let json = r#"{
        "costs": [
            {
                "name": "compute",
                "totalCHC": 25.5
            },
            {
                "name": "storage",
                "totalCHC": 10.0
            }
        ],
        "grandTotalCHC": 35.5
    }"#;
    let cost: UsageCost = serde_json::from_str(json).unwrap();
    assert_eq!(cost.grand_total_chc, Some(35.5));
    assert_eq!(cost.costs.as_deref().map(<[_]>::len), Some(2));
}

#[test]
fn deserialize_upgrade_window() {
    let json = r#"{
        "weekday": 2,
        "startHourUtc": 6,
        "duration": 6
    }"#;
    let w: UpgradeWindow = serde_json::from_str(json).unwrap();
    assert_eq!(w.weekday, Some(2));
    assert_eq!(w.start_hour_utc, Some(UpgradeWindowStartHourUtc::Hour6));
    assert_eq!(w.duration, Some(UpgradeWindowDuration::SixHours));

    let round_tripped = serde_json::to_value(&w).unwrap();
    assert_eq!(round_tripped["startHourUtc"], 6);
    assert_eq!(round_tripped["weekday"], 2);
    assert_eq!(round_tripped["duration"], 6);
}

#[test]
fn upgrade_window_numeric_enums_round_trip_every_known_value() {
    for (wire, value) in [
        (0, UpgradeWindowStartHourUtc::Hour0),
        (6, UpgradeWindowStartHourUtc::Hour6),
        (12, UpgradeWindowStartHourUtc::Hour12),
        (18, UpgradeWindowStartHourUtc::Hour18),
    ] {
        assert_eq!(serde_json::to_value(value).unwrap(), wire);
        assert_eq!(
            serde_json::from_value::<UpgradeWindowStartHourUtc>(wire.into()).unwrap(),
            value
        );
    }

    assert_eq!(
        serde_json::to_value(UpgradeWindowDuration::SixHours).unwrap(),
        6
    );
    assert_eq!(
        serde_json::from_value::<UpgradeWindowDuration>(serde_json::json!(6)).unwrap(),
        UpgradeWindowDuration::SixHours
    );
}

#[test]
fn deserialize_upgrade_window_tolerates_unknown_numeric_values() {
    let window: UpgradeWindow = serde_json::from_value(serde_json::json!({
        "startHourUtc": 3,
        "duration": 21600
    }))
    .unwrap();

    assert_eq!(
        window.start_hour_utc,
        Some(UpgradeWindowStartHourUtc::Unknown(3))
    );
    assert_eq!(window.duration, Some(UpgradeWindowDuration::Unknown(21600)));
    assert_eq!(
        serde_json::to_value(window).unwrap(),
        serde_json::json!({"startHourUtc": 3, "duration": 21600})
    );
}

#[test]
fn serialize_upgrade_window_put_request() {
    let req = UpgradeWindowPutRequest {
        weekday: 5,
        start_hour_utc: UpgradeWindowStartHourUtc::Hour18,
    };
    let v = serde_json::to_value(&req).unwrap();
    assert_eq!(v["weekday"], 5);
    assert_eq!(v["startHourUtc"], 18);
    assert!(v.get("start_hour_utc").is_none());
}

#[test]
fn autoscaling_mode_round_trip() {
    let v = serde_json::to_value(AutoscalingMode::Vertical).unwrap();
    assert_eq!(v, "vertical");
    let v = serde_json::to_value(AutoscalingMode::Horizontal).unwrap();
    assert_eq!(v, "horizontal");
    let parsed: AutoscalingMode = serde_json::from_str("\"vertical\"").unwrap();
    assert_eq!(parsed, AutoscalingMode::Vertical);
    let parsed: AutoscalingMode = serde_json::from_str("\"horizontal\"").unwrap();
    assert_eq!(parsed, AutoscalingMode::Horizontal);
    assert_eq!(AutoscalingMode::default(), AutoscalingMode::Vertical);
    assert_eq!(AutoscalingMode::Vertical.to_string(), "vertical");
    assert_eq!(AutoscalingMode::Horizontal.to_string(), "horizontal");
}

#[test]
fn autoscaling_mode_unknown_catch_all() {
    let parsed: AutoscalingMode = serde_json::from_str("\"crystal\"").unwrap();
    assert_eq!(parsed, AutoscalingMode::Unknown("crystal".to_string()));
    assert_eq!(parsed.to_string(), "crystal");
}

#[test]
fn service_region_ca_central_1() {
    let parsed: ServiceRegion = serde_json::from_str("\"ca-central-1\"").unwrap();
    assert_eq!(parsed, ServiceRegion::Ca_central_1);
    assert_eq!(parsed.to_string(), "ca-central-1");
}

#[test]
fn service_clickhouse_settings_typed_request_preserves_native_values() {
    let settings = serde_json::json!({
        "compatibility": "26.2", "max_query_size": 262146,
        "mark_cache_ram_ratio": "0.5", "signed": -42,
        "unsigned": u64::MAX
    });
    let map: ServiceClickhouseSettingsMap = serde_json::from_value(settings.clone()).unwrap();
    assert_eq!(
        map["compatibility"],
        ServiceClickhouseSettingValue::String("26.2".into())
    );
    assert_eq!(
        map["max_query_size"],
        ServiceClickhouseSettingValue::Integer(262146)
    );
    assert_eq!(
        map["unsigned"],
        ServiceClickhouseSettingValue::UnsignedInteger(u64::MAX)
    );
    let request = ServiceClickhouseSettingsPatchRequest {
        reset_settings: None,
        settings: Some(map),
    };
    assert_eq!(
        serde_json::to_value(request).unwrap(),
        serde_json::json!({"settings": settings})
    );
    let empty = ServiceClickhouseSettingsPatchRequest {
        reset_settings: None,
        settings: Some(ServiceClickhouseSettingsMap::new()),
    };
    assert!(serde_json::to_value(empty).is_err());
}

#[test]
fn service_clickhouse_settings_typed_request_rejects_unsupported_value_types() {
    for value in [
        serde_json::json!(true),
        serde_json::Value::Null,
        serde_json::json!(1.5),
        serde_json::json!({"nested": true}),
        serde_json::json!([1]),
    ] {
        assert!(
            serde_json::from_value::<ServiceClickhouseSettingsMap>(
                serde_json::json!({"setting": value})
            )
            .is_err()
        );
    }
}

#[test]
fn service_clickhouse_settings_preserves_dynamic_json_values() {
    let settings = serde_json::json!({
        "string": "26.2", "integer": 262144, "boolean": false, "null": null,
        "array": [1, "two"], "future": {"nested": true}
    });
    let request: ServiceClickhouseSettingsPatchRequest =
        serde_json::from_value(serde_json::json!({"settings": settings})).unwrap();
    assert_eq!(
        serde_json::to_value(request).unwrap(),
        serde_json::json!({"settings": settings})
    );
    let response: ServiceClickhouseSettingsPatchResponse =
        serde_json::from_value(serde_json::json!({"settings": settings})).unwrap();
    assert_eq!(
        serde_json::to_value(response).unwrap(),
        serde_json::json!({"settings": settings})
    );
    for sparse in [
        serde_json::json!({}),
        serde_json::json!({"settings": null, "warnings": null}),
    ] {
        let response: ServiceClickhouseSettingsPatchResponse =
            serde_json::from_value(sparse).unwrap();
        assert!(response.settings.is_none());
        assert!(response.warnings.is_none());
        assert_eq!(
            serde_json::to_value(response).unwrap(),
            serde_json::json!({})
        );
    }
    let empty = ServiceClickhouseSettingsPatchRequest {
        reset_settings: None,
        settings: Some(std::collections::BTreeMap::<String, serde_json::Value>::new()),
    };
    assert!(serde_json::to_value(empty).is_err());
}

#[test]
fn service_clickhouse_settings_patch_request_serializes_reset_settings() {
    let reset_only = ServiceClickhouseSettingsPatchRequest::<ServiceClickhouseSettingsMap> {
        reset_settings: Some(vec!["compatibility".into(), "keep_alive_timeout".into()]),
        settings: None,
    };
    assert_eq!(
        serde_json::to_value(&reset_only).unwrap(),
        serde_json::json!({"resetSettings": ["compatibility", "keep_alive_timeout"]})
    );

    let mut map = ServiceClickhouseSettingsMap::new();
    map.insert(
        "compatibility".into(),
        ServiceClickhouseSettingValue::String("26.2".into()),
    );
    let combined = ServiceClickhouseSettingsPatchRequest {
        reset_settings: Some(vec!["keep_alive_timeout".into()]),
        settings: Some(map),
    };
    assert_eq!(
        serde_json::to_value(&combined).unwrap(),
        serde_json::json!({
            "resetSettings": ["keep_alive_timeout"],
            "settings": {"compatibility": "26.2"}
        })
    );
}

#[test]
fn service_clickhouse_setting_preserves_json_value_types() {
    for value in [
        serde_json::json!(262146),
        serde_json::json!(18446744073709551615_u64),
        serde_json::json!(-42),
        serde_json::json!(1.25),
        serde_json::json!("26.2"),
        serde_json::json!("262146"),
        serde_json::json!(false),
        serde_json::json!({"future": [1, true]}),
    ] {
        let wire = serde_json::json!({"name": "setting", "value": value});
        let setting: ServiceClickhouseSetting = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(setting.value.as_ref(), Some(&value));
        assert_eq!(serde_json::to_value(&setting).unwrap(), wire);
        let list_wire = serde_json::json!({"settings": [wire]});
        let list: ServiceClickhouseSettingsList =
            serde_json::from_value(list_wire.clone()).unwrap();
        assert_eq!(serde_json::to_value(list).unwrap(), list_wire);
    }
}

#[test]
fn service_clickhouse_setting_missing_and_null_values_remain_absent() {
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"name": null, "value": null}),
    ] {
        let setting: ServiceClickhouseSetting = serde_json::from_value(wire).unwrap();
        assert_eq!(setting.name, None);
        assert_eq!(setting.value, None);
        assert_eq!(
            serde_json::to_value(setting).unwrap(),
            serde_json::json!({})
        );
    }
}

fn sample_backup_encryption_config() -> serde_json::Value {
    serde_json::json!({
        "schema_version": 1,
        "restore_key_pairs": [
            {
                "customer_managed_encryption_key": {
                    "aws_kms_key_arn": "arn:aws:kms:us-east-1:111122223333:key/1234abcd-12ab-34cd-56ef-1234567890ab"
                },
                "encrypted_dek": "d3JhcHBlZA==",
                "future_field": null
            }
        ],
        "provider_extension": {"nested": [1, 2.5, true, "x"]}
    })
}

#[test]
fn backup_encryption_config_round_trips_opaque_nested_contents() {
    let file = sample_backup_encryption_config();
    let config: BackupEncryptionConfig = serde_json::from_value(file.clone()).unwrap();
    assert_eq!(config["schema_version"], 1);
    assert_eq!(
        config["restore_key_pairs"][0]["customer_managed_encryption_key"]["aws_kms_key_arn"],
        "arn:aws:kms:us-east-1:111122223333:key/1234abcd-12ab-34cd-56ef-1234567890ab"
    );
    assert_eq!(serde_json::to_value(&config).unwrap(), file);

    assert!(serde_json::from_value::<BackupEncryptionConfig>(serde_json::json!([1])).is_err());
}

#[test]
fn service_post_request_backup_encryption_config_serialization() {
    let base = ServicePostRequest {
        name: "restored".to_string(),
        provider: ServicePostRequestProvider::Aws,
        region: ServicePostRequestRegion::Us_east_1,
        backup_id: Some(uuid::Uuid::nil()),
        autoscaling_mode: None,
        backup_encryption_config: None,
        byoc_id: None,
        compliance_type: None,
        data_warehouse_id: None,
        data_warehouse_name: None,
        deletion_protection: None,
        enable_core_dumps: None,
        endpoints: None,
        has_transparent_data_encryption: None,
        idle_scaling: None,
        idle_timeout_minutes: None,
        ip_access_list: Vec::new(),
        is_readonly: None,
        max_replica_memory_gb: None,
        max_replicas: None,
        #[cfg(feature = "deprecated-fields")]
        max_total_memory_gb: None,
        min_replica_memory_gb: None,
        min_replicas: None,
        #[cfg(feature = "deprecated-fields")]
        min_total_memory_gb: None,
        num_replicas: None,
        #[cfg(feature = "deprecated-fields")]
        private_endpoint_ids: None,
        private_preview_terms_checked: None,
        profile: None,
        release_channel: None,
        tags: None,
        #[cfg(feature = "deprecated-fields")]
        tier: None,
    };
    let json = serde_json::to_value(&base).unwrap();
    assert!(json.get("backupEncryptionConfig").is_none());

    let file = sample_backup_encryption_config();
    let req = ServicePostRequest {
        backup_encryption_config: Some(serde_json::from_value(file.clone()).unwrap()),
        ..base
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["backupEncryptionConfig"], file);
    assert_eq!(json["backupId"], uuid::Uuid::nil().to_string());

    let parsed: ServicePostRequest = serde_json::from_value(json).unwrap();
    assert_eq!(parsed, req);
}

#[test]
fn replica_aware_routing_missing_and_null_fields_are_none() {
    let missing: ReplicaAwareRouting = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, ReplicaAwareRouting::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: ReplicaAwareRouting = serde_json::from_value(serde_json::json!({
        "httpEnabled": null, "nativeEnabled": null
    }))
    .unwrap();
    assert_eq!(null, ReplicaAwareRouting::default());
}

#[test]
fn serialize_replica_aware_routing_patch_request() {
    assert_eq!(
        serde_json::to_value(ReplicaAwareRoutingPatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
    assert_eq!(
        serde_json::to_value(ReplicaAwareRoutingPatchRequest {
            http_enabled: Some(false),
            native_enabled: None,
        })
        .unwrap(),
        serde_json::json!({"httpEnabled": false})
    );
    assert_eq!(
        serde_json::to_value(ReplicaAwareRoutingPatchRequest {
            http_enabled: Some(true),
            native_enabled: Some(false),
        })
        .unwrap(),
        serde_json::json!({"httpEnabled": true, "nativeEnabled": false})
    );
}

#[test]
fn service_post_request_new_sends_only_required_fields() {
    let req = ServicePostRequest::new(
        "new-service".to_string(),
        ServicePostRequestProvider::Aws,
        ServicePostRequestRegion::Us_east_1,
        vec![IpAccessListEntry {
            source: "0.0.0.0/0".to_string(),
            description: None,
        }],
    );
    assert_eq!(
        serde_json::to_value(&req).unwrap(),
        serde_json::json!({
            "name": "new-service",
            "provider": "aws",
            "region": "us-east-1",
            "ipAccessList": [{"source": "0.0.0.0/0"}]
        })
    );
}

#[test]
fn service_deletion_protection_tolerates_missing_and_null() {
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"deletionProtection": null}),
    ] {
        let service: Service = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(service.deletion_protection, None);
        assert_eq!(
            serde_json::to_value(service).unwrap(),
            serde_json::json!({})
        );

        let scaled: ServiceScalingPatchResponse = serde_json::from_value(wire).unwrap();
        assert_eq!(scaled.deletion_protection, None);
        assert_eq!(serde_json::to_value(scaled).unwrap(), serde_json::json!({}));
    }
}

#[test]
fn service_key_rotation_and_password_reset_timestamps_round_trip_and_tolerate_null() {
    let wire = serde_json::json!({
        "dataEncryptionKeyRotatedAt": "2026-03-26T20:51:16Z",
        "passwordLastResetAt": "2026-04-01T08:00:00Z"
    });
    let rotated: jiff::Timestamp = "2026-03-26T20:51:16Z".parse().unwrap();
    let reset: jiff::Timestamp = "2026-04-01T08:00:00Z".parse().unwrap();

    let service: Service = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(service.data_encryption_key_rotated_at, Some(rotated));
    assert_eq!(service.password_last_reset_at, Some(reset));
    assert_eq!(serde_json::to_value(service).unwrap(), wire);

    let scaled: ServiceScalingPatchResponse = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(scaled.data_encryption_key_rotated_at, Some(rotated));
    assert_eq!(scaled.password_last_reset_at, Some(reset));
    assert_eq!(serde_json::to_value(scaled).unwrap(), wire);

    let null_wire = serde_json::json!({
        "dataEncryptionKeyRotatedAt": null,
        "passwordLastResetAt": null
    });
    let service: Service = serde_json::from_value(null_wire.clone()).unwrap();
    assert_eq!(service.data_encryption_key_rotated_at, None);
    assert_eq!(service.password_last_reset_at, None);
    assert_eq!(
        serde_json::to_value(service).unwrap(),
        serde_json::json!({})
    );
    let scaled: ServiceScalingPatchResponse = serde_json::from_value(null_wire).unwrap();
    assert_eq!(scaled, ServiceScalingPatchResponse::default());
}

#[test]
fn service_deletion_protection_round_trips_both_values() {
    for value in [true, false] {
        let wire = serde_json::json!({"deletionProtection": value});

        let service: Service = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(service.deletion_protection, Some(value));
        assert_eq!(serde_json::to_value(service).unwrap(), wire);

        let scaled: ServiceScalingPatchResponse = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(scaled.deletion_protection, Some(value));
        assert_eq!(serde_json::to_value(scaled).unwrap(), wire);
    }
}

#[test]
fn service_requests_send_deletion_protection_only_when_set() {
    let mut create = ServicePostRequest::new(
        "protected".to_string(),
        ServicePostRequestProvider::Aws,
        ServicePostRequestRegion::Us_east_1,
        Vec::new(),
    );
    assert!(
        serde_json::to_value(&create)
            .unwrap()
            .get("deletionProtection")
            .is_none()
    );
    create.deletion_protection = Some(true);
    assert_eq!(
        serde_json::to_value(&create).unwrap()["deletionProtection"],
        true
    );

    assert_eq!(
        serde_json::to_value(ServicePatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
    for value in [true, false] {
        assert_eq!(
            serde_json::to_value(ServicePatchRequest {
                deletion_protection: Some(value),
                ..Default::default()
            })
            .unwrap(),
            serde_json::json!({"deletionProtection": value})
        );
    }
}

#[test]
fn service_clickhouse_setting_delete_response_tolerates_missing_warnings() {
    let response: ServiceClickhouseSettingDeleteResponse = serde_json::from_value(
        serde_json::json!({"warnings": [{"name": "max_threads", "message": "Takes effect after a rollout restart."}]}),
    )
    .unwrap();
    assert_eq!(
        response.warnings,
        Some(vec![ServiceClickhouseSettingWarning {
            name: Some("max_threads".into()),
            message: Some("Takes effect after a rollout restart.".into()),
        }])
    );
    let empty: ServiceClickhouseSettingDeleteResponse =
        serde_json::from_str(r#"{"warnings":null}"#).unwrap();
    assert_eq!(empty, ServiceClickhouseSettingDeleteResponse::default());
    assert_eq!(serde_json::to_value(&empty).unwrap(), serde_json::json!({}));
}

#[test]
fn deserialize_inference_usage_cost() {
    let cost: InferenceUsageCost = serde_json::from_value(serde_json::json!({
        "grandTotalCHC": 3.0,
        "costs": [{
            "date": "2026-10-01",
            "provider": "anthropic",
            "model": "claude-opus-4-8",
            "modelName": "Claude Opus 4.8",
            "totalCHC": 3.0,
            "locked": false,
            "metrics": [
                {"metric": "input", "tokensMillions": 0.2, "pricePerMillionTokensCHC": 5.0, "totalCHC": 1.0},
                {"metric": "cache_write_5m", "tokensMillions": 0.1, "pricePerMillionTokensCHC": 20.0, "totalCHC": 2.0}
            ]
        }]
    }))
    .unwrap();
    assert_eq!(cost.grand_total_chc, Some(3.0));
    let record = &cost.costs.as_ref().unwrap()[0];
    assert_eq!(record.date.as_deref(), Some("2026-10-01"));
    assert_eq!(record.provider.as_deref(), Some("anthropic"));
    assert_eq!(record.model.as_deref(), Some("claude-opus-4-8"));
    assert_eq!(record.model_name.as_deref(), Some("Claude Opus 4.8"));
    assert_eq!(record.total_chc, Some(3.0));
    assert_eq!(record.locked, Some(false));
    let metrics = record.metrics.as_ref().unwrap();
    assert_eq!(metrics[1].metric.as_deref(), Some("cache_write_5m"));
    assert_eq!(metrics[1].price_per_million_tokens_chc, Some(20.0));
    assert_eq!(metrics[0].tokens_millions, Some(0.2));
    assert_eq!(metrics[0].total_chc, Some(1.0));

    let empty: InferenceUsageCost =
        serde_json::from_value(serde_json::json!({"costs": []})).unwrap();
    assert_eq!(empty.costs, Some(vec![]));
    assert_eq!(
        serde_json::to_value(&empty).unwrap(),
        serde_json::json!({"costs": []})
    );
}

#[test]
fn observability_usage_cost_decodes_full_and_sparse_payloads() {
    let parsed: ObservabilityUsageCost = serde_json::from_value(serde_json::json!({
        "grandTotalCHC": 4.5,
        "costs": [{
            "date": "2026-11-15",
            "entityId": "svc-1",
            "entityName": "obs",
            "cloudProvider": "gcp",
            "totalCHC": 4.5,
            "locked": false,
            "metrics": [{
                "metric": "metrics",
                "unit": "datapointMillions",
                "usage": 3.0,
                "unitPriceCHC": 1.5,
                "totalCHC": 4.5
            }]
        }]
    }))
    .unwrap();
    assert_eq!(parsed.grand_total_chc, Some(4.5));
    let record = &parsed.costs.as_ref().unwrap()[0];
    assert_eq!(record.entity_id.as_deref(), Some("svc-1"));
    assert_eq!(record.cloud_provider.as_deref(), Some("gcp"));
    let metric = &record.metrics.as_ref().unwrap()[0];
    assert_eq!(metric.unit.as_deref(), Some("datapointMillions"));

    let sparse: ObservabilityUsageCost = serde_json::from_str("{}").unwrap();
    assert_eq!(serde_json::to_value(sparse).unwrap(), serde_json::json!({}));
}

#[test]
fn transparent_data_encryption_azure_key_request_requires_every_field() {
    let wire = serde_json::json!({
        "keyVaultUri": "https://my-vault.vault.azure.net",
        "keyName": "my-tde-key",
        "keyTenantId": "00000000-0000-0000-0000-000000000000"
    });
    let key: TransparentDataEncryptionAzureKey = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(serde_json::to_value(&key).unwrap(), wire);

    for missing in ["keyVaultUri", "keyName", "keyTenantId"] {
        let mut partial = wire.clone();
        partial.as_object_mut().unwrap().remove(missing);
        assert!(
            serde_json::from_value::<TransparentDataEncryptionAzureKey>(partial).is_err(),
            "{missing} must be required"
        );
    }
}

#[test]
fn service_patch_request_sends_access_toggles_and_azure_key_only_when_set() {
    let request = ServicePatchRequest {
        mcp_enabled: Some(false),
        query_endpoints_enabled: Some(true),
        sql_console_jwt_auth_enabled: Some(false),
        transparent_data_encryption_azure_key: Some(TransparentDataEncryptionAzureKey {
            key_name: "my-tde-key".to_string(),
            key_tenant_id: "tenant".to_string(),
            key_vault_uri: "https://my-vault.vault.azure.net".to_string(),
        }),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        serde_json::json!({
            "mcpEnabled": false,
            "queryEndpointsEnabled": true,
            "sqlConsoleJwtAuthEnabled": false,
            "transparentDataEncryptionAzureKey": {
                "keyName": "my-tde-key",
                "keyTenantId": "tenant",
                "keyVaultUri": "https://my-vault.vault.azure.net"
            }
        })
    );
}

#[test]
fn service_responses_read_access_toggles_and_azure_key() {
    let wire = serde_json::json!({
        "mcpEnabled": true,
        "queryEndpointsEnabled": false,
        "sqlConsoleJwtAuthEnabled": true,
        "transparentDataEncryptionAzureKey": {
            "keyName": "my-tde-key",
            "keyTenantId": "tenant",
            "keyVaultUri": "https://my-vault.vault.azure.net"
        }
    });
    let expected_key = TransparentDataEncryptionAzureKeyResponse {
        key_name: Some("my-tde-key".to_string()),
        key_tenant_id: Some("tenant".to_string()),
        key_vault_uri: Some("https://my-vault.vault.azure.net".to_string()),
    };

    let service: Service = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(service.mcp_enabled, Some(true));
    assert_eq!(service.query_endpoints_enabled, Some(false));
    assert_eq!(service.sql_console_jwt_auth_enabled, Some(true));
    assert_eq!(
        service.transparent_data_encryption_azure_key.as_ref(),
        Some(&expected_key)
    );
    assert_eq!(serde_json::to_value(&service).unwrap(), wire);

    let scaled: ServiceScalingPatchResponse = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(scaled.mcp_enabled, Some(true));
    assert_eq!(scaled.query_endpoints_enabled, Some(false));
    assert_eq!(scaled.sql_console_jwt_auth_enabled, Some(true));
    assert_eq!(
        scaled.transparent_data_encryption_azure_key.as_ref(),
        Some(&expected_key)
    );
    assert_eq!(serde_json::to_value(&scaled).unwrap(), wire);
}

#[test]
fn transparent_data_encryption_azure_key_response_tolerates_dropped_and_null_fields() {
    for key in [
        serde_json::json!({}),
        serde_json::json!({"keyVaultUri": null, "keyName": null, "keyTenantId": null}),
    ] {
        let wire = serde_json::json!({"transparentDataEncryptionAzureKey": key});
        let service: Service = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(
            service.transparent_data_encryption_azure_key,
            Some(TransparentDataEncryptionAzureKeyResponse::default())
        );
        let scaled: ServiceScalingPatchResponse = serde_json::from_value(wire).unwrap();
        assert_eq!(
            scaled.transparent_data_encryption_azure_key,
            Some(TransparentDataEncryptionAzureKeyResponse::default())
        );
    }
    let nulled: Service =
        serde_json::from_value(serde_json::json!({"transparentDataEncryptionAzureKey": null}))
            .unwrap();
    assert_eq!(nulled, Service::default());
}
