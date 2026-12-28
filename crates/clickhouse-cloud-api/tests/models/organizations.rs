use clickhouse_cloud_api::models::*;

#[test]
fn deserialize_organization() {
    let json = r#"{
        "id": "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
        "name": "My Organization",
        "createdAt": "2024-01-15T10:30:00Z",
        "privateEndpoints": [],
        "byocConfig": [],
        "enableCoreDumps": false
    }"#;
    let org: Organization = serde_json::from_str(json).unwrap();
    assert_eq!(org.name.as_deref(), Some("My Organization"));
    assert_eq!(
        org.id,
        Some(
            "a1b2c3d4-e5f6-7890-abcd-ef1234567890"
                .parse::<uuid::Uuid>()
                .unwrap()
        )
    );
    assert_eq!(org.enable_core_dumps, Some(false));
}

#[test]
fn deserialize_organization_ai_settings() {
    let org: Organization = serde_json::from_value(serde_json::json!({
        "id": "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
        "aiDataUseForProductImprovementEnabled": false,
        "knowledgeBasedAiSupportEnabled": true
    }))
    .unwrap();
    assert_eq!(org.ai_data_use_for_product_improvement_enabled, Some(false));
    assert_eq!(org.knowledge_based_ai_support_enabled, Some(true));

    let older: Organization = serde_json::from_value(serde_json::json!({"name": "Org"})).unwrap();
    assert_eq!(older.ai_data_use_for_product_improvement_enabled, None);
    assert_eq!(older.knowledge_based_ai_support_enabled, None);
}

#[test]
fn serialize_organization() {
    let org = Organization {
        id: Some("a1b2c3d4-e5f6-7890-abcd-ef1234567890".parse().unwrap()),
        name: Some("Test Org".to_string()),
        ..Default::default()
    };
    let json = serde_json::to_value(&org).unwrap();
    assert_eq!(json["name"], "Test Org");
    assert_eq!(json["id"], "a1b2c3d4-e5f6-7890-abcd-ef1234567890");
    assert!(json.get("createdAt").is_none());
    assert!(json.get("enableCoreDumps").is_none());
}

#[test]
fn deserialize_member() {
    let json = r#"{
        "userId": "user-123",
        "name": "John Doe",
        "email": "john@example.com",
        "role": "admin",
        "joinedAt": "2024-01-01T00:00:00Z"
    }"#;
    let member: Member = serde_json::from_str(json).unwrap();
    assert_eq!(member.name.as_deref(), Some("John Doe"));
    assert_eq!(member.email.as_deref(), Some("john@example.com"));
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(member.role, Some(MemberRole::Admin));
}

#[test]
fn deserialize_invitation() {
    let json = r#"{
        "id": "33333333-4444-5555-6666-777777777777",
        "email": "new@example.com",
        "role": "developer",
        "createdAt": "2024-06-01T00:00:00Z"
    }"#;
    let inv: Invitation = serde_json::from_str(json).unwrap();
    assert_eq!(inv.email.as_deref(), Some("new@example.com"));
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(inv.role, Some(InvitationRole::Developer));
}

#[test]
fn absent_response_fields_are_omitted_when_serialized() {
    let org = Organization {
        name: Some("Test".to_string()),
        ..Default::default()
    };
    let json = serde_json::to_value(&org).unwrap();
    assert_eq!(json, serde_json::json!({ "name": "Test" }));
}

#[test]
fn serialize_invitation_post_request() {
    let req = InvitationPostRequest {
        email: "alice@example.com".to_string(),
        #[cfg(feature = "deprecated-fields")]
        role: Some(InvitationPostRequestRole::Developer),
        assigned_role_ids: None,
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["email"], "alice@example.com");
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(json["role"], "developer");
    #[cfg(not(feature = "deprecated-fields"))]
    assert!(json.get("role").is_none());
}

#[cfg(feature = "deprecated-fields")]
#[test]
fn serialize_member_patch_request() {
    let req = MemberPatchRequest {
        role: Some(MemberPatchRequestRole::Admin),
        ..Default::default()
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["role"], "admin");
}

#[test]
fn organization_ignores_extra_fields() {
    let json = r#"{"name":"Test","brandNewField":"surprise","anotherNew":42}"#;
    let org: Organization = serde_json::from_str(json).unwrap();
    assert_eq!(org.name.as_deref(), Some("Test"));
}

#[test]
fn member_ignores_extra_fields() {
    let json = r#"{"name":"Alice","role":"admin","department":"eng","mfa":true}"#;
    let m: Member = serde_json::from_str(json).unwrap();
    assert_eq!(m.name.as_deref(), Some("Alice"));
    #[cfg(feature = "deprecated-fields")]
    assert_eq!(m.role, Some(MemberRole::Admin));
}

#[test]
fn invitation_ignores_extra_fields() {
    let json = r#"{"email":"a@b.com","role":"developer","expiresIn":"7d"}"#;
    let inv: Invitation = serde_json::from_str(json).unwrap();
    assert_eq!(inv.email.as_deref(), Some("a@b.com"));
}

#[test]
fn organization_minimal_response() {
    let org: Organization = serde_json::from_str(r#"{"name":"X"}"#).unwrap();
    assert_eq!(org.name.as_deref(), Some("X"));
    assert_eq!(org.id, None);
    assert_eq!(org.created_at, None);
}

#[test]
fn organization_quota_typed_enums_round_trip() {
    let json = r#"{
        "quotaCode": "replicas-per-warehouse",
        "name": "Replicas per warehouse",
        "description": "Limits each warehouse individually.",
        "scope": "warehouse",
        "value": 20,
        "usage": 3,
        "adjustable": true
    }"#;
    let quota: OrganizationQuota = serde_json::from_str(json).unwrap();
    assert_eq!(
        quota.quota_code,
        Some(OrganizationQuotaQuotacode::Replicas_per_warehouse)
    );
    assert_eq!(quota.scope, Some(OrganizationQuotaScope::Warehouse));
    assert_eq!(quota.value, Some(20));
    assert_eq!(quota.usage, Some(3));
    assert_eq!(quota.adjustable, Some(true));

    let v = serde_json::to_value(&quota).unwrap();
    assert_eq!(v["quotaCode"], "replicas-per-warehouse");
    assert_eq!(v["scope"], "warehouse");
    assert_eq!(v["value"], 20);
    assert_eq!(v["usage"], 3);

    let back: OrganizationQuota = serde_json::from_value(v).unwrap();
    assert_eq!(back, quota);
}

#[test]
fn organization_api_key_quota_code_round_trips() {
    let parsed: OrganizationQuotaQuotacode =
        serde_json::from_str("\"api-keys-per-organization\"").unwrap();
    assert_eq!(
        parsed,
        OrganizationQuotaQuotacode::Api_keys_per_organization
    );
    assert_eq!(parsed.to_string(), "api-keys-per-organization");
    assert_eq!(
        serde_json::to_value(parsed).unwrap(),
        "api-keys-per-organization"
    );
}

#[test]
fn organization_quota_usage_optional_omitted() {
    let json = r#"{
        "quotaCode": "services-per-organization",
        "name": "Services per organization",
        "description": "Limits services.",
        "scope": "organization",
        "value": 20,
        "adjustable": false
    }"#;
    let quota: OrganizationQuota = serde_json::from_str(json).unwrap();
    assert_eq!(
        quota.quota_code,
        Some(OrganizationQuotaQuotacode::Services_per_organization)
    );
    assert_eq!(quota.scope, Some(OrganizationQuotaScope::Organization));
    assert_eq!(quota.usage, None);

    let v = serde_json::to_value(&quota).unwrap();
    assert!(v.get("usage").is_none(), "usage must be omitted when None");
}

#[test]
fn organization_quota_tolerates_explicit_null_fields() {
    let quota: OrganizationQuota = serde_json::from_str(
        r#"{"quotaCode":null,"name":null,"description":null,"scope":null,
            "value":null,"usage":null,"adjustable":null}"#,
    )
    .unwrap();
    assert_eq!(quota, OrganizationQuota::default());

    assert_eq!(
        serde_json::to_value(&quota).unwrap(),
        serde_json::json!({}),
        "absent response fields must be omitted from --json output"
    );
}

#[test]
fn organization_quota_quota_code_unknown_catch_all() {
    let parsed: OrganizationQuotaQuotacode =
        serde_json::from_str("\"queries-per-second\"").unwrap();
    assert_eq!(
        parsed,
        OrganizationQuotaQuotacode::Unknown("queries-per-second".to_string())
    );
    assert_eq!(parsed.to_string(), "queries-per-second");
    assert_eq!(serde_json::to_value(&parsed).unwrap(), "queries-per-second");
}

#[test]
fn role_update_request_omits_fields_that_are_not_being_changed() {
    let request = RoleUpdateRequest {
        name: Some("auditor".to_string()),
        actors: None,
        policies: None,
    };

    assert_eq!(
        serde_json::to_value(request).unwrap(),
        serde_json::json!({"name": "auditor"})
    );
}

#[test]
fn organization_capabilities_tolerate_absence_null_and_false() {
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"capabilities": null}),
    ] {
        let org: Organization = serde_json::from_value(wire).unwrap();
        assert_eq!(org.capabilities, None);
        assert_eq!(serde_json::to_value(org).unwrap(), serde_json::json!({}));
    }
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"snapshots": null}),
    ] {
        let capabilities: OrganizationCapabilities = serde_json::from_value(wire).unwrap();
        assert_eq!(capabilities.snapshots, None);
        assert_eq!(
            serde_json::to_value(capabilities).unwrap(),
            serde_json::json!({})
        );
    }
    let org: Organization = serde_json::from_value(serde_json::json!({
        "capabilities": {"snapshots": false}
    }))
    .unwrap();
    assert_eq!(org.capabilities.unwrap().snapshots, Some(false));
}

#[test]
fn notification_type_missing_and_null_fields_are_none() {
    let missing: NotificationType = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, NotificationType::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: NotificationType = serde_json::from_value(serde_json::json!({
        "name": null, "title": null, "description": null, "category": null,
        "severity": null, "resourceType": null, "isConfigurable": null,
        "isAvailable": null, "futureField": 1
    }))
    .unwrap();
    assert_eq!(null, NotificationType::default());
}

#[test]
fn notification_type_severity_round_trips_and_preserves_unknown() {
    for (wire, value) in [
        ("info", NotificationTypeSeverity::Info),
        ("warning", NotificationTypeSeverity::Warning),
        ("critical", NotificationTypeSeverity::Critical),
    ] {
        let parsed: NotificationTypeSeverity =
            serde_json::from_value(serde_json::json!(wire)).unwrap();
        assert_eq!(parsed, value);
        assert_eq!(value.to_string(), wire);
        assert_eq!(
            serde_json::to_value(&value).unwrap(),
            serde_json::json!(wire)
        );
    }
    let unknown: NotificationTypeSeverity =
        serde_json::from_value(serde_json::json!("emergency")).unwrap();
    assert_eq!(
        unknown,
        NotificationTypeSeverity::Unknown("emergency".to_string())
    );
    assert_eq!(unknown.to_string(), "emergency");
}

#[test]
fn prometheus_discovery_labels_keep_named_meta_and_additional_labels() {
    let json = serde_json::json!({
        "__scheme__": "https",
        "__meta_clickhouse_provider": "aws",
        "__meta_clickhouse_region": "us-east-1",
        "clickhouse_discovery_service_name": "analytics",
        "clickhouse_custom_label": "blue"
    });
    let mut with_unknown = json.clone();
    with_unknown["future_flag"] = serde_json::json!(true);
    let tolerant: PrometheusDiscoveryLabels = serde_json::from_value(with_unknown).unwrap();
    assert_eq!(serde_json::to_value(&tolerant).unwrap(), json);

    let labels: PrometheusDiscoveryLabels = serde_json::from_value(json.clone()).unwrap();

    assert_eq!(labels.meta_clickhouse_provider.as_deref(), Some("aws"));
    assert_eq!(labels.meta_clickhouse_region.as_deref(), Some("us-east-1"));
    assert_eq!(
        labels.additional_labels,
        Some(std::collections::BTreeMap::from([(
            "clickhouse_custom_label".to_string(),
            "blue".to_string()
        )]))
    );
    assert_eq!(serde_json::to_value(&labels).unwrap(), json);
}

#[test]
fn prometheus_discovery_labels_without_additional_labels_serialize_compactly() {
    let labels: PrometheusDiscoveryLabels =
        serde_json::from_str(r#"{"__meta_clickhouse_region":null}"#).unwrap();
    assert_eq!(labels.meta_clickhouse_region, None);
    assert_eq!(
        serde_json::to_value(&labels).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn notification_tolerates_missing_null_and_future_values() {
    let missing: Notification = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, Notification::default());
    let null: Notification = serde_json::from_value(serde_json::json!({
        "id": null, "type": null, "severity": null, "resourceType": null,
        "resourceId": null, "resourceName": null, "createdAt": null,
        "title": null, "description": null, "future": true
    }))
    .unwrap();
    assert_eq!(null, missing);
    assert_eq!(serde_json::to_value(null).unwrap(), serde_json::json!({}));
    let future: Notification = serde_json::from_value(serde_json::json!({
        "type": "future.type", "severity": "future.severity", "resourceType": "future.resource"
    }))
    .unwrap();
    assert_eq!(future.r#type.as_deref(), Some("future.type"));
    assert_eq!(future.severity.as_deref(), Some("future.severity"));
    assert_eq!(future.resource_type.as_deref(), Some("future.resource"));
}

#[test]
fn public_preview_missing_and_null_fields_are_none() {
    let missing: PublicPreview = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, PublicPreview::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: PublicPreview = serde_json::from_value(serde_json::json!({
        "id": null, "name": null, "description": null, "docsUrl": null,
        "enabled": null, "canToggle": null, "futureField": 1
    }))
    .unwrap();
    assert_eq!(null, PublicPreview::default());
}

#[test]
fn public_preview_patch_request_serializes_enabled() {
    let request = PublicPreviewPatchRequest {
        enabled: Some(false),
    };
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        serde_json::json!({"enabled": false})
    );
    assert_eq!(
        serde_json::to_value(PublicPreviewPatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn warehouse_patch_request_omits_unset_name() {
    let request = WarehousePatchRequest {
        name: Some("analytics-wh".into()),
    };
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        serde_json::json!({"name": "analytics-wh"})
    );
    assert_eq!(
        serde_json::to_value(WarehousePatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn notification_setting_missing_and_null_fields_are_none() {
    let missing: NotificationSetting = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, NotificationSetting::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: NotificationSetting = serde_json::from_value(serde_json::json!({
        "type": null, "resourceType": null, "resourceId": null,
        "channelType": null, "effect": null, "futureField": 1
    }))
    .unwrap();
    assert_eq!(null, NotificationSetting::default());
}

#[test]
fn member_notification_settings_patch_response_missing_and_null_fields_are_none() {
    let missing: MemberNotificationSettingsPatchResponse = serde_json::from_str("{}").unwrap();
    assert_eq!(missing, MemberNotificationSettingsPatchResponse::default());
    assert_eq!(
        serde_json::to_value(&missing).unwrap(),
        serde_json::json!({})
    );

    let null: MemberNotificationSettingsPatchResponse =
        serde_json::from_value(serde_json::json!({"settings": null})).unwrap();
    assert_eq!(null, MemberNotificationSettingsPatchResponse::default());
}

#[test]
fn notification_setting_rule_is_strict_on_required_fields() {
    let minimal = NotificationSettingRule {
        effect: "inherit".into(),
        notifications: vec!["service_backup_failed".into()],
        resources: vec!["service-1".into()],
        channels: None,
    };
    assert_eq!(
        serde_json::to_value(&minimal).unwrap(),
        serde_json::json!({
            "effect": "inherit",
            "notifications": ["service_backup_failed"],
            "resources": ["service-1"]
        })
    );

    let request = MemberNotificationSettingsPatchRequest {
        rules: Some(vec![NotificationSettingRule {
            channels: Some(vec!["email".into()]),
            ..minimal
        }]),
    };
    assert_eq!(
        serde_json::to_value(&request).unwrap(),
        serde_json::json!({"rules": [{
            "effect": "inherit",
            "notifications": ["service_backup_failed"],
            "resources": ["service-1"],
            "channels": ["email"]
        }]})
    );
    assert_eq!(
        serde_json::to_value(MemberNotificationSettingsPatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn invitation_post_request_new_sends_only_required_fields() {
    let req = InvitationPostRequest::new("alice@example.com".to_string());
    assert_eq!(
        serde_json::to_value(&req).unwrap(),
        serde_json::json!({"email": "alice@example.com"})
    );
}

#[test]
fn organization_private_endpoints_patch_new_sends_only_required_fields() {
    let patch = OrganizationPrivateEndpointsPatch::new(vec![OrganizationPatchPrivateEndpoint {
        cloud_provider: OrganizationPatchPrivateEndpointCloudprovider::Aws,
        description: None,
        id: "pe-1".to_string(),
        region: OrganizationPatchPrivateEndpointRegion::Us_east_1,
    }]);
    assert_eq!(
        serde_json::to_value(&patch).unwrap(),
        serde_json::json!({"remove": [{"cloudProvider": "aws", "id": "pe-1", "region": "us-east-1"}]})
    );
}

#[test]
fn assignable_role_required_fields_preserve_missing_null_and_empty_distinctions() {
    let role = serde_json::json!({"id": "00000000-0000-0000-0000-000000000001", "name": "role", "type": "system", "policies": []});
    for field in ["id", "name", "type", "policies"] {
        for null in [false, true] {
            let mut wire = role.clone();
            if null {
                wire[field] = serde_json::Value::Null;
            } else {
                wire.as_object_mut().unwrap().remove(field);
            }
            let parsed: AssignableRole = serde_json::from_value(wire).unwrap();
            match field {
                "id" => assert!(parsed.id.is_none()),
                "name" => assert!(parsed.name.is_none()),
                "type" => assert!(parsed.r#type.is_none()),
                "policies" => assert!(parsed.policies.is_none()),
                _ => unreachable!(),
            }
            assert!(serde_json::to_value(parsed).unwrap().get(field).is_none());
        }
    }
    let parsed: AssignableRole = serde_json::from_value(role).unwrap();
    assert_eq!(parsed.policies, Some(vec![]));
    let policy = serde_json::json!({"allowDeny": "DENY", "permissions": [], "resources": []});
    for field in ["allowDeny", "permissions", "resources", "tags"] {
        for null in [false, true] {
            let mut wire = policy.clone();
            if null {
                wire[field] = serde_json::Value::Null;
            } else {
                wire.as_object_mut().unwrap().remove(field);
            }
            let parsed: AssignableRolePolicy = serde_json::from_value(wire).unwrap();
            match field {
                "allowDeny" => assert!(parsed.allow_deny.is_none()),
                "permissions" => assert!(parsed.permissions.is_none()),
                "resources" => assert!(parsed.resources.is_none()),
                "tags" => assert!(parsed.tags.is_none()),
                _ => unreachable!(),
            }
            assert!(serde_json::to_value(parsed).unwrap().get(field).is_none());
        }
    }
    let parsed: AssignableRolePolicy = serde_json::from_value(policy).unwrap();
    assert_eq!(parsed.permissions, Some(vec![]));
    assert_eq!(parsed.resources, Some(vec![]));
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"grants": null, "roleV2": null}),
    ] {
        let parsed: AssignableRolePolicyTags = serde_json::from_value(wire).unwrap();
        assert!(parsed.grants.is_none());
        assert!(parsed.role_v2.is_none());
        assert_eq!(serde_json::to_value(parsed).unwrap(), serde_json::json!({}));
    }
    let parsed: AssignableRolePolicyTags =
        serde_json::from_value(serde_json::json!({"grants": []})).unwrap();
    assert_eq!(parsed.grants, Some(vec![]));
}

#[test]
fn assignable_role_preserves_unknown_enum_values_without_legacy_catalog_fields() {
    let wire = serde_json::json!({"id": "role", "name": "future", "type": "future-type", "policies": [
        {"allowDeny": "future-effect", "permissions": ["future:permission"], "resources": ["future/resource"], "tags": {"roleV2": "future-role", "grants": ["REVOKE ALL ON *.* FROM role"]}}
    ]});
    let mut extra = wire.clone();
    extra["actors"] = serde_json::json!(["internal"]);
    extra["tenantId"] = "tenant".into();
    extra["policies"][0]["id"] = "policy-db-id".into();
    extra["policies"][0]["futureField"] = true.into();
    let parsed: AssignableRole = serde_json::from_value(extra).unwrap();
    assert_eq!(
        parsed.r#type,
        Some(RBACRoleType::Unknown("future-type".into()))
    );
    let policy = &parsed.policies.as_ref().unwrap()[0];
    assert_eq!(
        policy.allow_deny,
        Some(RBACPolicyAllowdeny::Unknown("future-effect".into()))
    );
    assert_eq!(
        policy.tags.as_ref().unwrap().role_v2,
        Some(RBACPolicyTagsRolev2::Unknown("future-role".into()))
    );
    assert_eq!(serde_json::to_value(parsed).unwrap(), wire);
}

#[test]
fn organization_compliance_fields_and_pci_patch() {
    let org: Organization = serde_json::from_value(serde_json::json!({
        "hipaaContractStatus": "signed",
        "isPciEnabled": true
    }))
    .unwrap();
    assert_eq!(org.hipaa_contract_status.as_deref(), Some("signed"));
    assert_eq!(org.is_pci_enabled, Some(true));

    let patch = OrganizationPatchRequest {
        is_pci_enabled: Some(true),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&patch).unwrap(),
        serde_json::json!({"isPciEnabled": true})
    );
    assert_eq!(
        serde_json::to_value(OrganizationPatchRequest::default()).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn deserialize_organization_hipaa_enabled() {
    let org: Organization =
        serde_json::from_value(serde_json::json!({"isHipaaEnabled": true})).unwrap();
    assert_eq!(org.is_hipaa_enabled, Some(true));
    assert_eq!(
        serde_json::to_value(&org).unwrap(),
        serde_json::json!({"isHipaaEnabled": true})
    );
}

#[test]
fn warehouse_models_round_trip_and_tolerate_missing_and_null_fields() {
    let wire = serde_json::json!({
        "id": "a1b2c3d4-e5f6-7890-abcd-ef1234567890",
        "name": "analytics-wh",
        "provider": "aws",
        "region": "us-east-1",
        "createdAt": "2026-03-14T09:21:00Z",
        "settings": {
            "releaseChannel": "default"
        },
        "services": [
            {
                "id": "b1b2c3d4-e5f6-7890-abcd-ef1234567890",
                "name": "primary-svc",
                "isPrimary": true,
                "isReadonly": false,
                "state": "running"
            },
            {
                "id": "c1b2c3d4-e5f6-7890-abcd-ef1234567890",
                "name": "reader-svc",
                "isPrimary": false,
                "isReadonly": true,
                "state": "idle"
            }
        ]
    });
    let warehouse: Warehouse = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(
        warehouse.id,
        Some("a1b2c3d4-e5f6-7890-abcd-ef1234567890".parse().unwrap())
    );
    assert_eq!(warehouse.name.as_deref(), Some("analytics-wh"));
    assert_eq!(warehouse.provider.as_deref(), Some("aws"));
    assert_eq!(warehouse.region.as_deref(), Some("us-east-1"));
    assert_eq!(
        warehouse.created_at,
        Some("2026-03-14T09:21:00Z".parse().unwrap())
    );
    assert_eq!(
        warehouse
            .settings
            .as_ref()
            .and_then(|s| s.release_channel.as_deref()),
        Some("default")
    );
    let services = warehouse.services.as_ref().unwrap();
    assert_eq!(services.len(), 2);
    assert_eq!(services[0].name.as_deref(), Some("primary-svc"));
    assert_eq!(services[0].is_primary, Some(true));
    assert_eq!(services[0].is_readonly, Some(false));
    assert_eq!(services[0].state.as_deref(), Some("running"));
    assert_eq!(services[1].is_primary, Some(false));
    assert_eq!(services[1].is_readonly, Some(true));
    assert_eq!(services[1].state.as_deref(), Some("idle"));
    assert_eq!(serde_json::to_value(&warehouse).unwrap(), wire);

    let missing_wh: Warehouse = serde_json::from_str("{}").unwrap();
    assert_eq!(missing_wh, Warehouse::default());
    assert_eq!(
        serde_json::to_value(&missing_wh).unwrap(),
        serde_json::json!({})
    );
    let null_wh: Warehouse = serde_json::from_value(serde_json::json!({
        "id": null,
        "name": null,
        "provider": null,
        "region": null,
        "createdAt": null,
        "settings": null,
        "services": null,
        "futureField": 1
    }))
    .unwrap();
    assert_eq!(null_wh, Warehouse::default());
    assert_eq!(
        serde_json::to_value(&null_wh).unwrap(),
        serde_json::json!({})
    );

    let missing_svc: WarehouseService = serde_json::from_str("{}").unwrap();
    assert_eq!(missing_svc, WarehouseService::default());
    let null_svc: WarehouseService = serde_json::from_value(serde_json::json!({
        "id": null,
        "name": null,
        "isPrimary": null,
        "isReadonly": null,
        "state": null,
        "futureField": true
    }))
    .unwrap();
    assert_eq!(null_svc, WarehouseService::default());
    assert_eq!(
        serde_json::to_value(&null_svc).unwrap(),
        serde_json::json!({})
    );

    let missing_settings: WarehouseSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(missing_settings, WarehouseSettings::default());
    let null_settings: WarehouseSettings = serde_json::from_value(serde_json::json!({
        "releaseChannel": null,
        "futureField": "ignored"
    }))
    .unwrap();
    assert_eq!(null_settings, WarehouseSettings::default());
    assert_eq!(
        serde_json::to_value(&null_settings).unwrap(),
        serde_json::json!({})
    );
}
