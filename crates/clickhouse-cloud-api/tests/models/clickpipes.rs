use clickhouse_cloud_api::models::*;

#[test]
fn clickpipe_new_request_fields_preserve_omission_and_wire_names() {
    let mut request = ClickPipePostRequest {
        destination: ClickPipeMutateDestination {
            columns: None,
            database: String::new(),
            managed_table: None,
            roles: None,
            table: None,
            table_definition: None,
        },
        field_mappings: None,
        name: String::new(),
        scaling: None,
        settings: None,
        source: ClickPipePostSource::default(),
        start_paused: None,
    };
    assert!(
        serde_json::to_value(&request)
            .unwrap()
            .get("startPaused")
            .is_none()
    );
    request.start_paused = Some(true);
    assert_eq!(serde_json::to_value(&request).unwrap()["startPaused"], true);

    let mut table = ClickPipeDestinationTableDefinition {
        engine: ClickPipeDestinationTableEngine {
            column_ids: Vec::new(),
            r#type: ClickPipeDestinationTableEngineType::default(),
            version_column_id: None,
        },
        partition_by: String::new(),
        primary_key: String::new(),
        sorting_key: Vec::new(),
        ttl: String::new(),
    };
    assert!(serde_json::to_value(&table).unwrap().get("ttl").is_none());
    table.ttl = "event_time + INTERVAL 30 DAY".to_string();
    let serialized = serde_json::to_value(&table).unwrap();
    assert_eq!(serialized["ttl"], table.ttl);

    let mut settings = ClickPipeMongoDBPipeSettings {
        initial_load_parallelism: None,
        delete_on_merge: None,
        pull_batch_size: None,
        replication_mode: ClickPipeMongoDBPipeSettingsReplicationmode::default(),
        snapshot_num_rows_per_partition: None,
        snapshot_number_of_parallel_tables: None,
        sync_interval_seconds: None,
        use_json_native_format: None,
    };
    assert!(
        serde_json::to_value(&settings)
            .unwrap()
            .get("initialLoadParallelism")
            .is_none()
    );
    settings.initial_load_parallelism = Some(4);
    let serialized = serde_json::to_value(&settings).unwrap();
    assert_eq!(serialized["initialLoadParallelism"], 4);
    assert_eq!(
        serde_json::from_value::<ClickPipeMongoDBPipeSettings>(serialized).unwrap(),
        settings
    );
}

#[test]
fn clickpipe_new_response_fields_tolerate_missing_and_null() {
    for value in [serde_json::json!({}), serde_json::json!({"ttl": null})] {
        let response: ClickPipeDestinationTableDefinitionResponse =
            serde_json::from_value(value).unwrap();
        assert_eq!(response.ttl, None);
        assert_eq!(
            serde_json::to_value(response).unwrap(),
            serde_json::json!({})
        );
    }
    for value in [
        serde_json::json!({}),
        serde_json::json!({"initialLoadParallelism": null}),
    ] {
        let response: ClickPipeMongoDBPipeSettingsResponse = serde_json::from_value(value).unwrap();
        assert_eq!(response.initial_load_parallelism, None);
        assert_eq!(
            serde_json::to_value(response).unwrap(),
            serde_json::json!({})
        );
    }
    let table: ClickPipeDestinationTableDefinitionResponse =
        serde_json::from_value(serde_json::json!({"ttl": "event_time + INTERVAL 30 DAY"})).unwrap();
    assert_eq!(table.ttl.as_deref(), Some("event_time + INTERVAL 30 DAY"));
    let settings: ClickPipeMongoDBPipeSettingsResponse =
        serde_json::from_value(serde_json::json!({"initialLoadParallelism": 4})).unwrap();
    assert_eq!(settings.initial_load_parallelism, Some(4));
}

#[test]
fn deserialize_clickpipe() {
    let json = r#"{
        "id": "11111111-1111-1111-1111-111111111111",
        "serviceId": "22222222-2222-2222-2222-222222222222",
        "name": "my-pipe",
        "state": "Running",
        "createdAt": "2024-06-01T00:00:00Z",
        "updatedAt": "2024-06-01T01:00:00Z"
    }"#;
    let pipe: ClickPipe = serde_json::from_str(json).unwrap();
    assert_eq!(pipe.name.as_deref(), Some("my-pipe"));
    assert_eq!(pipe.state, Some(ClickPipeState::Running));
}

#[test]
fn deserialize_clickpipe_settings() {
    let json = r#"{
        "streaming_max_insert_wait_ms": 5000,
        "object_storage_concurrency": null,
        "clickhouse_max_threads": 4,
        "kafka_read_committed": true
    }"#;
    let settings: ClickPipeSettings = serde_json::from_str(json).unwrap();
    assert_eq!(settings.streaming_max_insert_wait_ms, Some(5000));
    assert_eq!(settings.object_storage_concurrency, None);
    assert_eq!(settings.clickhouse_max_threads, Some(4));
    assert_eq!(settings.kafka_read_committed, Some(true));
}

#[test]
fn clickpipe_state_all_variants() {
    let states = [
        "Unknown",
        "Provisioning",
        "Running",
        "Stopping",
        "Stopped",
        "Failed",
        "Completed",
        "InternalError",
        "Setup",
        "Snapshot",
        "Paused",
        "Pausing",
        "Modifying",
        "Resync",
        "Degraded",
    ];
    for s in states {
        let parsed: ClickPipeState = serde_json::from_str(&format!(r#""{s}""#)).unwrap();
        let serialized = serde_json::to_string(&parsed).unwrap();
        assert_eq!(serialized, format!(r#""{s}""#));
    }
}

#[test]
fn postgres_table_mapping_table_engines_round_trip_and_match_values() {
    // The CLI validates `--table-mapping-json` `tableEngine` against `VALUES`.
    assert_eq!(
        ClickPipePostgresPipeTableMappingTableengine::VALUES,
        &["MergeTree", "ReplacingMergeTree", "Null"]
    );
    for value in ClickPipePostgresPipeTableMappingTableengine::VALUES {
        let parsed: ClickPipePostgresPipeTableMappingTableengine =
            serde_json::from_str(&format!(r#""{value}""#)).unwrap();
        assert!(
            !matches!(
                parsed,
                ClickPipePostgresPipeTableMappingTableengine::Unknown(_)
            ),
            "{value} fell through to the catch-all"
        );
        assert_eq!(parsed.to_string(), *value);
        assert_eq!(
            serde_json::to_string(&parsed).unwrap(),
            format!(r#""{value}""#)
        );
    }
}

#[test]
fn database_table_mapping_table_engines_round_trip_and_match_values() {
    macro_rules! assert_values {
        ($engine:ty) => {{
            assert_eq!(
                <$engine>::VALUES,
                &["MergeTree", "ReplacingMergeTree", "Null"]
            );
            for value in <$engine>::VALUES {
                let parsed: $engine = serde_json::from_str(&format!(r#""{value}""#)).unwrap();
                assert_eq!(parsed.to_string(), *value);
                assert_eq!(
                    serde_json::to_string(&parsed).unwrap(),
                    format!(r#""{value}""#)
                );
            }
        }};
    }

    assert_values!(ClickPipeMySQLPipeTableMappingTableengine);
    assert_values!(ClickPipeMongoDBPipeTableMappingTableengine);
    assert_values!(ClickPipeBigQueryPipeTableMappingTableengine);
}

#[test]
fn serialize_clickpipe_state_patch_request() {
    let req = ClickPipeStatePatchRequest {
        command: Some(ClickPipeStatePatchRequestCommand::Start),
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["command"], "start");

    let stop = ClickPipeStatePatchRequest {
        command: Some(ClickPipeStatePatchRequestCommand::Stop),
    };
    let json = serde_json::to_value(&stop).unwrap();
    assert_eq!(json["command"], "stop");
}

#[test]
fn serialize_clickpipes_cdc_scaling_patch_request() {
    let req = ClickPipesCdcScalingPatchRequest {
        replica_cpu_millicores: Some(4000),
        replica_memory_gb: Some(16.0),
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["replicaCpuMillicores"], 4000);
    assert_eq!(json["replicaMemoryGb"], 16.0);
}

#[test]
fn serialize_clickpipe_patch_request() {
    let req = ClickPipePatchRequest {
        name: Some("renamed-pipe".to_string()),
        ..Default::default()
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["name"], "renamed-pipe");
    assert!(json.get("source").is_none());
    assert!(json.get("destination").is_none());
}

#[test]
fn serialize_create_reverse_private_endpoint() {
    let req = CreateReversePrivateEndpoint {
        description: "Test RPE".to_string(),
        custom_private_dns_mappings: None,
        gcp_service_attachment: None,
        msk_authentication: None,
        msk_cluster_arn: None,
        r#type: CreateReversePrivateEndpointType::VPC_ENDPOINT_SERVICE,
        vpc_endpoint_service_name: None,
        vpc_resource_configuration_id: None,
        vpc_resource_share_arn: None,
    };
    let json = serde_json::to_value(&req).unwrap();
    assert_eq!(json["description"], "Test RPE");
}

#[test]
fn serialize_clickpipe_object_storage_ingestion_controls() {
    let source = ClickPipePostObjectStorageSource {
        url: "https://bucket.s3.amazonaws.com/events/*.json".to_string(),
        skip_initial_load: Some(true),
        start_after: Some("events/2026-06-01/".to_string()),
        access_key: None,
        authentication: None,
        azure_container_name: None,
        compression: None,
        connection_string: None,
        delimiter: None,
        format: ClickPipePostObjectStorageSourceFormat::JSONEachRow,
        iam_role: None,
        is_continuous: None,
        path: None,
        queue_url: None,
        service_account_key: None,
        skip_first_lines: None,
        r#type: ClickPipePostObjectStorageSourceType::S3,
    };
    let json = serde_json::to_value(&source).unwrap();
    assert_eq!(json["skipInitialLoad"], true);
    assert_eq!(json["startAfter"], "events/2026-06-01/");

    let json = serde_json::to_value(ClickPipePostObjectStorageSource {
        access_key: None,
        authentication: None,
        azure_container_name: None,
        compression: None,
        connection_string: None,
        delimiter: None,
        format: ClickPipePostObjectStorageSourceFormat::JSONEachRow,
        iam_role: None,
        is_continuous: None,
        path: None,
        queue_url: None,
        service_account_key: None,
        skip_first_lines: None,
        skip_initial_load: None,
        start_after: None,
        r#type: ClickPipePostObjectStorageSourceType::S3,
        url: String::new(),
    })
    .unwrap();
    assert!(json.get("skipInitialLoad").is_none());
    assert!(json.get("startAfter").is_none());
}

#[test]
fn serialize_clickpipe_mutate_postgres_source_omits_absent_credentials() {
    let iam_role = ClickPipeMutatePostgresSource {
        mutual_tls: None,
        authentication: ClickPipeMutatePostgresSourceAuthentication::IAM_ROLE,
        credentials: None,
        iam_role: Some("arn:aws:iam::123456789012:role/clickpipe".to_string()),
        host: "postgres.example".to_string(),
        port: 5432,
        database: "source-db".to_string(),
        ca_certificate: None,
        disable_tls: false,
        settings: ClickPipePostgresPipeSettings {
            allow_nullable_columns: false,
            delete_on_merge: false,
            enable_failover_slots: false,
            initial_load_parallelism: None,
            publication_name: None,
            pull_batch_size: None,
            replication_mode: ClickPipePostgresPipeSettingsReplicationmode::default(),
            replication_slot_name: None,
            snapshot_num_rows_per_partition: None,
            snapshot_number_of_parallel_tables: None,
            sync_interval_seconds: None,
            use_json_native_format: None,
        },
        skip_cert_verification: false,
        table_mappings: Vec::new(),
        tls_host: None,
        r#type: None,
    };
    let json = serde_json::to_value(&iam_role).unwrap();
    assert!(
        json.get("credentials").is_none(),
        "credentials must be omitted, got {json}"
    );
    assert_eq!(json["iamRole"], "arn:aws:iam::123456789012:role/clickpipe");
    assert_eq!(json["authentication"], "IAM_ROLE");

    let basic = ClickPipeMutatePostgresSource {
        authentication: ClickPipeMutatePostgresSourceAuthentication::Basic,
        credentials: Some(PLAIN {
            username: "user".to_string(),
            password: "secret".to_string(),
        }),
        ..iam_role.clone()
    };
    let json = serde_json::to_value(&basic).unwrap();
    assert_eq!(json["credentials"]["username"], "user");
    assert_eq!(json["credentials"]["password"], "secret");
}

#[test]
fn postgres_source_mutual_tls_status_tolerates_dropped_and_null_fields() {
    let configured: ClickPipePostgresSource =
        serde_json::from_value(serde_json::json!({"mutualTls": {"configured": true}})).unwrap();
    assert_eq!(
        configured.mutual_tls,
        Some(ClickPipePostgresMutualTLSStatus {
            configured: Some(true)
        })
    );
    for value in [
        serde_json::json!({}),
        serde_json::json!({"mutualTls": null}),
    ] {
        let source: ClickPipePostgresSource = serde_json::from_value(value).unwrap();
        assert_eq!(source.mutual_tls, None);
    }
    let status: ClickPipePostgresMutualTLSStatus =
        serde_json::from_value(serde_json::json!({"configured": null})).unwrap();
    assert_eq!(status, ClickPipePostgresMutualTLSStatus::default());
    assert_eq!(serde_json::to_value(status).unwrap(), serde_json::json!({}));
}

#[test]
fn postgres_mutual_tls_request_requires_certificate_and_private_key() {
    let mutual_tls = ClickPipePostgresMutualTLS {
        certificate: "CERT".to_string(),
        private_key: "KEY".to_string(),
    };
    assert_eq!(
        serde_json::to_value(&mutual_tls).unwrap(),
        serde_json::json!({"certificate": "CERT", "privateKey": "KEY"})
    );
    for missing in [
        serde_json::json!({"certificate": "CERT"}),
        serde_json::json!({"privateKey": "KEY"}),
    ] {
        assert!(serde_json::from_value::<ClickPipePostgresMutualTLS>(missing).is_err());
    }
}

#[test]
fn patch_postgres_source_mutual_tls_omits_sets_or_clears() {
    let mutual_tls = ClickPipePostgresMutualTLS {
        certificate: "CERT".to_string(),
        private_key: "KEY".to_string(),
    };
    let unchanged = ClickPipePatchPostgresSource::default();
    assert!(
        serde_json::to_value(&unchanged)
            .unwrap()
            .get("mutualTls")
            .is_none()
    );

    let set = ClickPipePatchPostgresSource {
        mutual_tls: Some(Some(mutual_tls)),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&set).unwrap()["mutualTls"],
        serde_json::json!({"certificate": "CERT", "privateKey": "KEY"})
    );

    let cleared = ClickPipePatchPostgresSource {
        mutual_tls: Some(None),
        disable_tls: Some(true),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&cleared).unwrap(),
        serde_json::json!({"mutualTls": null, "disableTls": true})
    );
}

#[test]
fn patch_postgres_source_deserializes_omitted_null_and_set_mutual_tls() {
    let omitted: ClickPipePatchPostgresSource =
        serde_json::from_value(serde_json::json!({"host": "pg.example", "newField": 1})).unwrap();
    assert_eq!(omitted.mutual_tls, None);
    assert_eq!(omitted.host.as_deref(), Some("pg.example"));

    let cleared: ClickPipePatchPostgresSource =
        serde_json::from_value(serde_json::json!({"mutualTls": null, "port": null})).unwrap();
    assert_eq!(cleared.mutual_tls, Some(None));
    assert_eq!(cleared.port, None);
    assert_eq!(
        serde_json::to_value(&cleared).unwrap(),
        serde_json::json!({"mutualTls": null})
    );

    let set: ClickPipePatchPostgresSource = serde_json::from_value(serde_json::json!({
        "mutualTls": {"certificate": "CERT", "privateKey": "KEY"},
    }))
    .unwrap();
    assert_eq!(
        set.mutual_tls,
        Some(Some(ClickPipePostgresMutualTLS {
            certificate: "CERT".to_string(),
            private_key: "KEY".to_string(),
        }))
    );

    assert!(
        serde_json::from_value::<ClickPipePatchPostgresSource>(serde_json::json!({
            "mutualTls": {"certificate": "CERT"},
        }))
        .is_err()
    );
}

#[test]
fn patch_postgres_source_reports_unknown_keys_at_every_level() {
    let body = serde_json::json!({
        "hots": "typo",
        "credentials": {"username": "u", "password": "p", "extra": 1},
        "mutualTls": {"certificate": "CERT", "privateKey": "KEY", "passphrase": "x"},
    });
    let mut ignored = Vec::new();
    let source: ClickPipePatchPostgresSource =
        serde_ignored::deserialize(body, |path| ignored.push(path.to_string())).unwrap();
    ignored.sort();
    assert_eq!(
        ignored,
        ["credentials.?.extra", "hots", "mutualTls.?.passphrase"]
    );
    assert!(matches!(source.mutual_tls, Some(Some(_))));
    assert_eq!(source.credentials.unwrap().username, "u");
}

#[test]
fn mongodb_sources_carry_documentdb_iam_authentication() {
    let response: ClickPipeMongoDBSource = serde_json::from_value(serde_json::json!({
        "type": "documentdb",
        "authentication": "IAM_ROLE",
        "iamRole": "arn:aws:iam::123456789012:role/docdb",
        "uri": "mongodb://docdb.example/db",
    }))
    .unwrap();
    assert_eq!(response.r#type.as_deref(), Some("documentdb"));
    assert_eq!(response.authentication.as_deref(), Some("IAM_ROLE"));
    assert_eq!(
        response.iam_role.as_deref(),
        Some("arn:aws:iam::123456789012:role/docdb")
    );
    let dropped: ClickPipeMongoDBSource = serde_json::from_value(serde_json::json!({
        "type": null,
        "authentication": null,
        "iamRole": null,
    }))
    .unwrap();
    assert_eq!(dropped, ClickPipeMongoDBSource::default());

    let mut create = ClickPipeMutateMongoDBSource {
        authentication: None,
        ca_certificate: None,
        credentials: None,
        disable_tls: None,
        iam_role: None,
        read_preference: ClickPipeMutateMongoDBSourceReadpreference::Primary,
        settings: ClickPipeMongoDBPipeSettings {
            delete_on_merge: None,
            initial_load_parallelism: None,
            pull_batch_size: None,
            replication_mode: ClickPipeMongoDBPipeSettingsReplicationmode::default(),
            snapshot_num_rows_per_partition: None,
            snapshot_number_of_parallel_tables: None,
            sync_interval_seconds: None,
            use_json_native_format: None,
        },
        skip_cert_verification: None,
        table_mappings: Vec::new(),
        tls_host: None,
        r#type: None,
        uri: "mongodb://docdb.example/db".to_string(),
    };
    let wire = serde_json::to_value(&create).unwrap();
    for absent in ["authentication", "iamRole", "type"] {
        assert!(wire.get(absent).is_none(), "{absent} must be omitted");
    }
    create.authentication = Some("IAM_ROLE".to_string());
    create.iam_role = Some("arn:aws:iam::123456789012:role/docdb".to_string());
    create.r#type = Some("documentdb".to_string());
    let wire = serde_json::to_value(&create).unwrap();
    assert_eq!(wire["authentication"], "IAM_ROLE");
    assert_eq!(wire["iamRole"], "arn:aws:iam::123456789012:role/docdb");
    assert_eq!(wire["type"], "documentdb");

    let patch = ClickPipePatchMongoDBSource {
        authentication: Some("IAM_ROLE".to_string()),
        iam_role: Some("arn:aws:iam::123456789012:role/docdb".to_string()),
        ..Default::default()
    };
    let wire = serde_json::to_value(&patch).unwrap();
    assert_eq!(wire["authentication"], "IAM_ROLE");
    assert_eq!(wire["iamRole"], "arn:aws:iam::123456789012:role/docdb");
}

#[test]
fn clickpipe_ignores_extra_fields() {
    let json = r#"{"name":"pipe","state":"Running","newFeatureFlag":true}"#;
    let pipe: ClickPipe = serde_json::from_str(json).unwrap();
    assert_eq!(pipe.name.as_deref(), Some("pipe"));
    assert_eq!(pipe.state, Some(ClickPipeState::Running));
}

#[test]
fn clickpipe_minimal_response() {
    let pipe: ClickPipe = serde_json::from_str("{}").unwrap();
    assert_eq!(pipe, ClickPipe::default());
    assert_eq!(pipe.id, None);
    assert_eq!(pipe.name, None);
    assert_eq!(pipe.state, None);
}

#[test]
fn schema_discovery_response_tolerates_dropped_and_null_meta() {
    let dropped: ClickPipeSchemaDiscoveryResponse = serde_json::from_str("{}").unwrap();
    let nulled: ClickPipeSchemaDiscoveryResponse =
        serde_json::from_str(r#"{"fields":null,"meta":null}"#).unwrap();

    assert_eq!(dropped, ClickPipeSchemaDiscoveryResponse::default());
    assert_eq!(nulled, ClickPipeSchemaDiscoveryResponse::default());
    assert_eq!(serde_json::to_value(nulled).unwrap(), serde_json::json!({}));
}

#[test]
fn reverse_private_endpoint_dns_targets_and_mappings_tolerate_dropped_and_null_fields() {
    assert_eq!(
        serde_json::from_str::<ReversePrivateEndpointDnsTarget>("{}").unwrap(),
        ReversePrivateEndpointDnsTarget::default()
    );
    assert_eq!(
        serde_json::from_str::<ReversePrivateEndpointDnsTarget>(
            r#"{"id":null,"kind":null,"internalDnsName":null}"#
        )
        .unwrap(),
        ReversePrivateEndpointDnsTarget::default()
    );
    assert_eq!(
        serde_json::from_str::<ReversePrivateEndpointPrivateDnsMapping>("{}").unwrap(),
        ReversePrivateEndpointPrivateDnsMapping::default()
    );
    assert_eq!(
        serde_json::from_str::<ReversePrivateEndpointPrivateDnsMapping>(
            r#"{"privateDnsName":null,"internalDnsName":null}"#
        )
        .unwrap(),
        ReversePrivateEndpointPrivateDnsMapping::default()
    );
    assert_eq!(
        serde_json::from_str::<CustomPrivateDnsMappingResponse>(
            r#"{"privateDnsName":null,"targetId":null}"#
        )
        .unwrap(),
        CustomPrivateDnsMappingResponse::default()
    );

    let rpe: ReversePrivateEndpoint = serde_json::from_str(
        r#"{
            "customPrivateDnsMappings":[{"privateDnsName":"db.example.com","targetId":"rcfg-1"}],
            "dnsTargets":[{"id":"rcfg-1","kind":"RESOURCE_CONFIGURATION","internalDnsName":"a.on.aws"},
                          {"id":"use1-az1","kind":"AVAILABILITY_ZONE"},
                          {"id":"rcfg-2","kind":"FUTURE_KIND"}],
            "privateDnsMappings":[{"privateDnsName":"my.example.com","internalDnsName":"b.on.aws"}]
        }"#,
    )
    .unwrap();
    assert_eq!(
        rpe.custom_private_dns_mappings.unwrap()[0]
            .target_id
            .as_deref(),
        Some("rcfg-1")
    );
    assert_eq!(
        rpe.dns_targets,
        Some(vec![
            ReversePrivateEndpointDnsTarget {
                id: Some("rcfg-1".to_string()),
                internal_dns_name: Some("a.on.aws".to_string()),
                kind: Some(ReversePrivateEndpointDnsTargetKind::RESOURCE_CONFIGURATION),
            },
            ReversePrivateEndpointDnsTarget {
                id: Some("use1-az1".to_string()),
                internal_dns_name: None,
                kind: Some(ReversePrivateEndpointDnsTargetKind::AVAILABILITY_ZONE),
            },
            ReversePrivateEndpointDnsTarget {
                id: Some("rcfg-2".to_string()),
                internal_dns_name: None,
                kind: Some(ReversePrivateEndpointDnsTargetKind::Unknown(
                    "FUTURE_KIND".to_string()
                )),
            },
        ])
    );
    assert_eq!(
        rpe.private_dns_mappings,
        Some(vec![ReversePrivateEndpointPrivateDnsMapping {
            private_dns_name: Some("my.example.com".to_string()),
            internal_dns_name: Some("b.on.aws".to_string()),
        }])
    );
}

#[test]
fn reverse_private_endpoint_omits_absent_fields_when_serialized() {
    let rpe = ReversePrivateEndpoint {
        description: Some("MSK endpoint".to_string()),
        custom_private_dns_mappings: Some(vec![CustomPrivateDnsMappingResponse {
            private_dns_name: None,
            target_id: None,
        }]),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&rpe).unwrap(),
        serde_json::json!({
            "description": "MSK endpoint",
            "customPrivateDnsMappings": [{}],
        })
    );
}

#[test]
fn reverse_private_endpoint_request_rejects_a_missing_required_field() {
    assert!(serde_json::from_str::<CreateReversePrivateEndpoint>("{}").is_err());
    let body = CreateReversePrivateEndpoint {
        description: "New RPE".to_string(),
        r#type: CreateReversePrivateEndpointType::MSK_MULTI_VPC,
        custom_private_dns_mappings: None,
        gcp_service_attachment: None,
        msk_authentication: None,
        msk_cluster_arn: None,
        vpc_endpoint_service_name: None,
        vpc_resource_configuration_id: None,
        vpc_resource_share_arn: None,
    };
    assert_eq!(
        serde_json::to_value(&body).unwrap(),
        serde_json::json!({ "description": "New RPE", "type": "MSK_MULTI_VPC" })
    );
}

#[test]
fn deserialize_reverse_private_endpoint() {
    let json = r#"{
        "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
        "description": "MSK endpoint",
        "status": "available"
    }"#;
    let rpe: ReversePrivateEndpoint = serde_json::from_str(json).unwrap();
    assert_eq!(rpe.description.as_deref(), Some("MSK endpoint"));
    assert_eq!(
        rpe.status,
        Some(ReversePrivateEndpointStatus::Other("available".to_string()))
    );
}

#[test]
fn deserialize_clickpipe_kafka_source() {
    let json = r#"{
        "brokers": "broker1:9092,broker2:9092",
        "topics": "my-topic",
        "groupId": "my-group",
        "securityProtocol": "SASL_SSL"
    }"#;
    let src: ClickPipeKafkaSource = serde_json::from_str(json).unwrap();
    assert_eq!(src.brokers.as_deref(), Some("broker1:9092,broker2:9092"));
    assert_eq!(src.topics.as_deref(), Some("my-topic"));
}

#[test]
fn deserialize_clickpipe_destination() {
    let json = r#"{
        "database": "default",
        "table": "events",
        "managedTable": true,
        "columns": [
            {"name": "id", "type": "UInt64"},
            {"name": "ts", "type": "DateTime"}
        ]
    }"#;
    let dest: ClickPipeDestination = serde_json::from_str(json).unwrap();
    assert_eq!(dest.database.as_deref(), Some("default"));
    assert_eq!(dest.table.as_deref(), Some("events"));
    let columns = dest.columns.expect("columns should populate");
    assert_eq!(columns.len(), 2);
    assert_eq!(columns[0].name.as_deref(), Some("id"));
}

#[test]
fn deserialize_clickpipe_pubsub_source() {
    let json = r#"{
        "topic": "projects/p/topics/t",
        "projectId": "my-project",
        "authentication": "SERVICE_ACCOUNT",
        "format": "JSONEachRow",
        "seekType": "latest",
        "ackDeadline": 60,
        "enableOrdering": true,
        "filter": "attribute.foo = \"bar\""
    }"#;
    let src: ClickPipePubSubSource = serde_json::from_str(json).unwrap();
    assert_eq!(src.topic.as_deref(), Some("projects/p/topics/t"));
    assert_eq!(src.project_id.as_deref(), Some("my-project"));
    assert_eq!(
        src.authentication,
        Some(ClickPipePubSubSourceAuthentication::ServiceAccount)
    );
    assert_eq!(src.format, Some(ClickPipePubSubSourceFormat::JSONEachRow));
    assert_eq!(src.seek_type, Some(ClickPipePubSubSourceSeektype::Latest));
    assert_eq!(src.ack_deadline, Some(60));
    assert_eq!(src.enable_ordering, Some(true));
}

#[test]
fn deserialize_clickpipe_post_pubsub_source_required_fields() {
    let json = r#"{
        "topic": "projects/p/topics/t",
        "projectId": "my-project",
        "authentication": "SERVICE_ACCOUNT",
        "format": "JSONEachRow",
        "seekType": "earliest",
        "serviceAccountKey": {
            "serviceAccountFile": "/path/to/key.json"
        }
    }"#;
    let src: ClickPipePostPubSubSource = serde_json::from_str(json).unwrap();
    let ClickPipePostPubSubSource::ClickPipePostPubSubServiceAccountSource(src) = src else {
        panic!("expected service-account source")
    };
    assert_eq!(src.topic, "projects/p/topics/t");
    assert_eq!(src.seek_type, ClickPipePostPubSubSourceSeektype::Earliest);
    assert_eq!(
        src.service_account_key.service_account_file,
        "/path/to/key.json"
    );
}

#[test]
fn serialize_clickpipe_patch_pubsub_source_omits_absent_credentials() {
    let empty = serde_json::to_value(ClickPipePatchPubSubSource::default()).unwrap();
    assert_eq!(empty, serde_json::json!({}));

    let ack_deadline_only = serde_json::to_value(ClickPipePatchPubSubSource {
        ack_deadline: Some(30),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(ack_deadline_only, serde_json::json!({"ackDeadline": 30}));
}

#[test]
fn deserialize_clickpipe_source_with_pubsub() {
    let json = r#"{
        "pubsub": {
            "topic": "projects/p/topics/t",
            "projectId": "p",
            "authentication": "SERVICE_ACCOUNT",
            "format": "JSONEachRow",
            "seekType": "latest"
        }
    }"#;
    let src: ClickPipeSource = serde_json::from_str(json).unwrap();
    let pubsub = src.pubsub.expect("pubsub field should populate");
    assert_eq!(pubsub.topic.as_deref(), Some("projects/p/topics/t"));
    assert_eq!(
        pubsub.format,
        Some(ClickPipePubSubSourceFormat::JSONEachRow)
    );
}

#[test]
fn click_pipe_schema_discovery_response_round_trip() {
    let json = r#"{
        "fields": [
            {"name": "user_id", "type": "Int64", "optional": false},
            {"name": "event", "type": "String", "optional": true}
        ]
    }"#;
    let resp: ClickPipeSchemaDiscoveryResponse = serde_json::from_str(json).unwrap();
    let fields = resp.fields.clone().expect("fields should populate");
    assert_eq!(fields.len(), 2);
    assert_eq!(fields[0].name.as_deref(), Some("user_id"));
    assert_eq!(fields[0].r#type.as_deref(), Some("Int64"));
    assert_eq!(fields[0].optional, Some(false));
    assert_eq!(fields[1].optional, Some(true));

    let v = serde_json::to_value(&resp).unwrap();
    assert_eq!(v["fields"][0]["name"], "user_id");
    assert_eq!(v["fields"][0]["type"], "Int64");
    assert_eq!(v["fields"][1]["optional"], true);
}

#[test]
fn click_pipe_schema_discovery_request_kafka_source() {
    let req = ClickPipeSchemaDiscoveryRequest {
        source: ClickPipeSchemaDiscoverySource {
            kafka: Some(ClickPipePostKafkaSource {
                protobuf_schema: None,
                authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
                brokers: String::new(),
                ca_certificate: None,
                consumer_group: None,
                credentials: None,
                exactly_once: None,
                format: ClickPipePostKafkaSourceFormat::JSONEachRow,
                iam_role: None,
                offset: None,
                reverse_private_endpoint_ids: None,
                schema_registry: None,
                topics: String::new(),
                tombstone_mode: None,
                r#type: ClickPipePostKafkaSourceType::Kafka,
            }),
            kinesis: None,
            object_storage: None,
            pubsub: None,
        },
    };
    let v = serde_json::to_value(&req).unwrap();
    assert!(v["source"]["kafka"].is_object());
    assert!(v["source"].get("kinesis").is_none());
    assert!(v["source"].get("objectStorage").is_none());
    assert!(v["source"].get("pubsub").is_none());
}

#[test]
fn click_pipe_post_kafka_source_requires_authentication() {
    let wire = serde_json::json!({
        "type": "kafka", "format": "JSONEachRow", "brokers": "broker1:9092",
        "topics": "events", "authentication": "PLAIN",
        "credentials": {"username": "u", "password": "p"}
    });
    let parsed: ClickPipePostKafkaSource = serde_json::from_value(wire.clone()).unwrap();
    assert_eq!(
        parsed.authentication,
        ClickPipePostKafkaSourceAuthentication::PLAIN
    );
    assert_eq!(serde_json::to_value(&parsed).unwrap(), wire);
    for field in ["type", "format", "brokers", "topics", "authentication"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<ClickPipePostKafkaSource>(missing).is_err(),
            "missing {field} must be rejected"
        );
        let mut null = wire.clone();
        null[field] = serde_json::Value::Null;
        assert!(
            serde_json::from_value::<ClickPipePostKafkaSource>(null).is_err(),
            "null {field} must be rejected"
        );
    }
}

#[test]
fn click_pipe_create_and_patch_settings_use_the_put_request_shape() {
    let settings = ClickPipeSettingsPutRequest {
        object_storage_max_file_count: Some(200),
        ..Default::default()
    };
    let create = ClickPipePostRequest {
        destination: ClickPipeMutateDestination {
            columns: None,
            database: "db".to_string(),
            managed_table: None,
            roles: None,
            table: None,
            table_definition: None,
        },
        field_mappings: None,
        name: "pipe".to_string(),
        scaling: None,
        settings: Some(settings.clone()),
        source: ClickPipePostSource::default(),
        start_paused: None,
    };
    let patch = ClickPipePatchRequest {
        settings: Some(settings),
        ..Default::default()
    };
    for wire in [
        serde_json::to_value(&create).unwrap(),
        serde_json::to_value(&patch).unwrap(),
    ] {
        assert_eq!(
            wire["settings"],
            serde_json::json!({ "object_storage_max_file_count": 200 })
        );
    }
}

// `kafka_read_committed` is Kafka-only, so non-Kafka PUTs must omit it entirely.
#[test]
fn click_pipe_settings_put_request_omits_absent_kafka_read_committed() {
    let non_kafka = ClickPipeSettingsPutRequest {
        object_storage_max_file_count: Some(200),
        kafka_read_committed: None,
        ..Default::default()
    };
    let v = serde_json::to_value(&non_kafka).unwrap();
    assert!(
        v.get("kafka_read_committed").is_none(),
        "absent kafka_read_committed must be omitted, got {v}"
    );
    assert_eq!(
        v,
        serde_json::json!({ "object_storage_max_file_count": 200 })
    );

    let kafka = ClickPipeSettingsPutRequest {
        streaming_max_insert_wait_ms: Some(1000),
        kafka_read_committed: Some(true),
        ..Default::default()
    };
    let v = serde_json::to_value(&kafka).unwrap();
    assert_eq!(v["kafka_read_committed"], true);
    assert_eq!(v["streaming_max_insert_wait_ms"], 1000);
}

#[test]
fn click_pipe_schema_discovery_request_supports_new_sources() {
    let object_storage = ClickPipeSchemaDiscoveryRequest {
        source: ClickPipeSchemaDiscoverySource {
            object_storage: Some(ClickPipePostObjectStorageSource {
                access_key: None,
                authentication: None,
                azure_container_name: None,
                compression: None,
                connection_string: None,
                delimiter: None,
                format: ClickPipePostObjectStorageSourceFormat::JSONEachRow,
                iam_role: None,
                is_continuous: None,
                path: None,
                queue_url: None,
                service_account_key: None,
                skip_first_lines: None,
                skip_initial_load: None,
                start_after: None,
                r#type: ClickPipePostObjectStorageSourceType::S3,
                url: String::new(),
            }),
            kafka: None,
            kinesis: None,
            pubsub: None,
        },
    };
    let pubsub = ClickPipeSchemaDiscoveryRequest {
        source: ClickPipeSchemaDiscoverySource {
            pubsub: Some(
                ClickPipePostPubSubSource::ClickPipePostPubSubServiceAccountSource(
                    ClickPipePostPubSubServiceAccountSource {
                        format: ClickPipePostPubSubSourceFormat::JSONEachRow,
                        project_id: String::new(),
                        topic: String::new(),
                        authentication: ClickPipePostPubSubSourceAuthentication::ServiceAccount,
                        seek_type: ClickPipePostPubSubSourceSeektype::Latest,
                        seek_timestamp: None,
                        filter: None,
                        enable_ordering: None,
                        exactly_once: None,
                        ack_deadline: None,
                        service_account_key: ServiceAccount {
                            service_account_file: String::new(),
                        },
                    },
                ),
            ),
            kafka: None,
            kinesis: None,
            object_storage: None,
        },
    };

    assert!(serde_json::to_value(object_storage).unwrap()["source"]["objectStorage"].is_object());
    assert!(serde_json::to_value(pubsub).unwrap()["source"]["pubsub"].is_object());
}

#[test]
fn click_pipe_schema_discovery_request_default_omits_sources() {
    let v = serde_json::to_value(ClickPipeSchemaDiscoveryRequest {
        source: ClickPipeSchemaDiscoverySource::default(),
    })
    .unwrap();
    assert!(v["source"].get("kafka").is_none());
    assert!(v["source"].get("kinesis").is_none());
}

#[test]
fn click_pipe_schema_discovery_field_virtual_flags() {
    let json = r#"{"name": "_topic", "type": "String", "optional": false,
        "isVirtual": true, "isVirtualDisabledDefault": false}"#;
    let field: ClickPipeSchemaDiscoveryField = serde_json::from_str(json).unwrap();
    assert_eq!(field.is_virtual, Some(true));
    assert_eq!(field.is_virtual_disabled_default, Some(false));
    let v = serde_json::to_value(&field).unwrap();
    assert_eq!(v["isVirtual"], true);
    assert_eq!(v["isVirtualDisabledDefault"], false);

    let dropped: ClickPipeSchemaDiscoveryField =
        serde_json::from_str(r#"{"name": "user_id"}"#).unwrap();
    let nulled: ClickPipeSchemaDiscoveryField = serde_json::from_str(
        r#"{"name": "user_id", "isVirtual": null, "isVirtualDisabledDefault": null}"#,
    )
    .unwrap();
    for field in [dropped, nulled] {
        assert_eq!(field.is_virtual, None);
        assert_eq!(field.is_virtual_disabled_default, None);
        let v = serde_json::to_value(&field).unwrap();
        assert!(v.get("isVirtual").is_none());
        assert!(v.get("isVirtualDisabledDefault").is_none());
    }
}

#[test]
fn click_pipe_schema_discovery_field_nullable_optional() {
    let json = r#"{"name": "col", "type": "Nullable(String)", "optional": null}"#;
    let field: ClickPipeSchemaDiscoveryField = serde_json::from_str(json).unwrap();
    assert_eq!(field.optional, None);
    let v = serde_json::to_value(&field).unwrap();
    assert!(v.get("optional").is_none());
}

#[test]
fn mysql_source_server_id_optional() {
    let json = r#"{"host": "h", "port": 3306, "settings": {"replicationMode": "gtid"}, "tableMappings": [], "serverId": 4242}"#;
    let src: ClickPipeMySQLSource = serde_json::from_str(json).unwrap();
    assert_eq!(src.server_id, Some(4242));

    let json = r#"{"host": "h", "port": 3306, "settings": {"replicationMode": "gtid"}, "tableMappings": []}"#;
    let src: ClickPipeMySQLSource = serde_json::from_str(json).unwrap();
    assert_eq!(src.server_id, None);

    let v = serde_json::to_value(ClickPipeMySQLSource {
        server_id: Some(99),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(v["serverId"], 99);
    let v = serde_json::to_value(ClickPipeMySQLSource::default()).unwrap();
    assert!(v.get("serverId").is_none());
}

#[test]
fn mysql_patch_source_server_id_nullable() {
    let json = r#"{"serverId": null}"#;
    let src: ClickPipePatchMySQLSource = serde_json::from_str(json).unwrap();
    assert_eq!(src.server_id, None);

    let json = r#"{"serverId": 100}"#;
    let src: ClickPipePatchMySQLSource = serde_json::from_str(json).unwrap();
    assert_eq!(src.server_id, Some(100));
}

#[test]
fn mysql_mutate_source_skip_binlog_retention_check_serialization() {
    let mut source = ClickPipeMutateMySQLSource {
        authentication: None,
        ca_certificate: None,
        credentials: None,
        disable_tls: None,
        host: "mysql.example".to_string(),
        iam_role: None,
        port: 3306,
        server_id: None,
        settings: ClickPipeMySQLPipeSettings {
            allow_nullable_columns: None,
            delete_on_merge: None,
            initial_load_parallelism: None,
            pull_batch_size: None,
            replication_mechanism: None,
            replication_mode: ClickPipeMySQLPipeSettingsReplicationmode::Cdc,
            snapshot_num_rows_per_partition: None,
            snapshot_number_of_parallel_tables: None,
            sync_interval_seconds: None,
            use_compression: None,
            use_json_native_format: None,
        },
        skip_binlog_retention_check: None,
        skip_cert_verification: None,
        table_mappings: Vec::new(),
        tls_host: None,
        r#type: None,
    };

    let serialized = serde_json::to_value(&source).unwrap();
    assert!(serialized.get("skipBinlogRetentionCheck").is_none());

    source.skip_binlog_retention_check = Some(true);
    let serialized = serde_json::to_value(&source).unwrap();
    assert_eq!(serialized["skipBinlogRetentionCheck"], true);

    source.skip_binlog_retention_check = Some(false);
    let serialized = serde_json::to_value(&source).unwrap();
    assert_eq!(serialized["skipBinlogRetentionCheck"], false);
}

#[test]
fn mysql_source_skip_binlog_retention_check_deserialization_and_serialization() {
    for (json, expected) in [
        (r#"{"skipBinlogRetentionCheck": true}"#, Some(true)),
        (r#"{"skipBinlogRetentionCheck": false}"#, Some(false)),
        (r#"{"skipBinlogRetentionCheck": null}"#, None),
        (r#"{}"#, None),
    ] {
        let src: ClickPipeMySQLSource = serde_json::from_str(json).unwrap();
        assert_eq!(src.skip_binlog_retention_check, expected, "json={json}");
    }

    let serialized = serde_json::to_value(ClickPipeMySQLSource::default()).unwrap();
    assert!(serialized.get("skipBinlogRetentionCheck").is_none());

    let serialized = serde_json::to_value(ClickPipeMySQLSource {
        skip_binlog_retention_check: Some(true),
        ..Default::default()
    })
    .unwrap();
    assert_eq!(serialized["skipBinlogRetentionCheck"], true);
}

#[test]
fn mysql_patch_source_skip_binlog_retention_check_round_trip() {
    let serialized = serde_json::to_value(ClickPipePatchMySQLSource::default()).unwrap();
    assert!(serialized.get("skipBinlogRetentionCheck").is_none());

    for value in [true, false] {
        let patch = ClickPipePatchMySQLSource {
            skip_binlog_retention_check: Some(value),
            ..Default::default()
        };
        let serialized = serde_json::to_value(&patch).unwrap();
        assert_eq!(serialized["skipBinlogRetentionCheck"], value);
    }

    for (json, expected) in [
        (r#"{}"#, None),
        (r#"{"skipBinlogRetentionCheck": null}"#, None),
        (r#"{"skipBinlogRetentionCheck": true}"#, Some(true)),
        (r#"{"skipBinlogRetentionCheck": false}"#, Some(false)),
    ] {
        let patch: ClickPipePatchMySQLSource = serde_json::from_str(json).unwrap();
        assert_eq!(patch.skip_binlog_retention_check, expected, "json={json}");
    }
}

#[test]
fn clickpipe_postgres_table_mapping_partition_by_expr_round_trip() {
    let mapping = ClickPipePostgresPipeTableMapping {
        partition_by_expr: "toYYYYMM(created_at)".to_string(),
        excluded_columns: Vec::new(),
        partition_key: String::new(),
        sorting_keys: Vec::new(),
        source_schema_name: String::new(),
        source_table: String::new(),
        table_engine: ClickPipePostgresPipeTableMappingTableengine::default(),
        target_table: String::new(),
        use_custom_sorting_key: false,
    };
    let v = serde_json::to_value(&mapping).unwrap();
    assert_eq!(v["partitionByExpr"], "toYYYYMM(created_at)");

    let mapping: ClickPipePostgresPipeTableMappingResponse =
        serde_json::from_str(r#"{"partitionByExpr": "toYYYYMM(created_at)"}"#).unwrap();
    assert_eq!(
        mapping.partition_by_expr.as_deref(),
        Some("toYYYYMM(created_at)")
    );
    let mapping: ClickPipePostgresPipeTableMappingResponse =
        serde_json::from_str(r#"{"partitionByExpr": null}"#).unwrap();
    assert_eq!(mapping.partition_by_expr, None);
    let mapping: ClickPipePostgresPipeTableMappingResponse = serde_json::from_str("{}").unwrap();
    assert_eq!(mapping.partition_by_expr, None);
}

#[test]
fn clickpipe_response_tolerates_dropped_and_null_fields() {
    let dropped: ClickPipe = serde_json::from_str("{}").unwrap();
    let nulled: ClickPipe = serde_json::from_str(
        r#"{"id":null,"serviceId":null,"name":null,"state":null,"createdAt":null,
            "updatedAt":null,"scaling":null,"settings":null,"source":null,
            "destination":null,"fieldMappings":null}"#,
    )
    .unwrap();
    assert_eq!(dropped, ClickPipe::default());
    assert_eq!(nulled, ClickPipe::default());
    assert_eq!(nulled.field_mappings, None);

    let nested: ClickPipe = serde_json::from_str(
        r#"{"source":{"postgres":{"host":"pg.example","settings":null,
            "tableMappings":null}},
            "destination":{"columns":null,"tableDefinition":{"engine":null,
            "sortingKey":null}},
            "scaling":{},"settings":{}}"#,
    )
    .unwrap();
    let postgres = nested
        .source
        .and_then(|source| source.postgres)
        .expect("postgres source should populate");
    assert_eq!(postgres.host.as_deref(), Some("pg.example"));
    assert_eq!(postgres.settings, None);
    assert_eq!(postgres.table_mappings, None);
    let destination = nested.destination.expect("destination should populate");
    assert_eq!(destination.columns, None);
    assert_eq!(
        destination.table_definition,
        Some(ClickPipeDestinationTableDefinitionResponse::default())
    );
    assert_eq!(nested.scaling, Some(ClickPipeScalingResponse::default()));
    assert_eq!(nested.settings, Some(ClickPipeSettingsResponse::default()));
}

#[test]
fn clickpipe_response_omits_absent_fields_when_serialized() {
    let pipe = ClickPipe {
        name: Some("my-pipe".to_string()),
        scaling: Some(ClickPipeScalingResponse {
            replicas: Some(2),
            ..Default::default()
        }),
        field_mappings: Some(vec![ClickPipeFieldMappingResponse {
            source_field: Some("id".to_string()),
            destination_field: None,
        }]),
        destination: Some(ClickPipeDestination {
            table: Some("events".to_string()),
            table_definition: Some(ClickPipeDestinationTableDefinitionResponse {
                engine: Some(ClickPipeDestinationTableEngineResponse {
                    r#type: Some(ClickPipeDestinationTableEngineType::MergeTree),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&pipe).unwrap(),
        serde_json::json!({
            "name": "my-pipe",
            "scaling": { "replicas": 2 },
            "fieldMappings": [{ "sourceField": "id" }],
            "destination": {
                "table": "events",
                "tableDefinition": { "engine": { "type": "MergeTree" } },
            },
        })
    );
}

#[test]
fn shared_clickpipe_nested_types_stay_strict_on_the_request_side() {
    let mapping = ClickPipeFieldMapping {
        source_field: "id".to_string(),
        destination_field: "row_id".to_string(),
    };
    assert_eq!(
        serde_json::to_value(&mapping).unwrap(),
        serde_json::json!({ "sourceField": "id", "destinationField": "row_id" })
    );
    assert!(serde_json::from_str::<ClickPipeFieldMapping>("{}").is_err());
    assert!(serde_json::from_str::<ClickPipeDestinationColumn>("{}").is_err());
    assert!(serde_json::from_str::<ClickPipeScaling>("{}").is_err());
    assert!(serde_json::from_str::<ClickPipePostgresPipeTableMapping>("{}").is_err());
    assert_eq!(
        serde_json::from_str::<ClickPipeFieldMappingResponse>("{}").unwrap(),
        ClickPipeFieldMappingResponse::default()
    );
    assert_eq!(
        serde_json::from_str::<ClickPipeDestinationColumnResponse>("{}").unwrap(),
        ClickPipeDestinationColumnResponse::default()
    );
    assert_eq!(
        serde_json::from_str::<ClickPipeScalingResponse>("{}").unwrap(),
        ClickPipeScalingResponse::default()
    );
    assert_eq!(
        serde_json::from_str::<ClickPipePostgresPipeTableMappingResponse>("{}").unwrap(),
        ClickPipePostgresPipeTableMappingResponse::default()
    );
    assert_eq!(
        serde_json::from_str::<ClickPipeSettings>("{}").unwrap(),
        ClickPipeSettings::default()
    );
    assert_eq!(
        serde_json::from_str::<ClickPipePostSource>("{}").unwrap(),
        ClickPipePostSource::default()
    );
    assert_eq!(
        serde_json::from_str::<ClickPipeSettingsPutRequest>("{}").unwrap(),
        ClickPipeSettingsPutRequest::default()
    );
    assert_eq!(
        serde_json::from_str::<ClickPipeSettingsResponse>("{}").unwrap(),
        ClickPipeSettingsResponse::default()
    );
}

#[test]
fn clickpipe_create_optional_controls_omit_absence_and_preserve_false() {
    let source = ClickPipePostSource::default();
    let settings = ClickPipeSettings::default();
    assert_eq!(
        serde_json::to_value(&source).unwrap(),
        serde_json::json!({})
    );
    assert_eq!(
        serde_json::to_value(&settings).unwrap(),
        serde_json::json!({})
    );

    let source = ClickPipePostSource {
        validate_samples: Some(false),
        ..Default::default()
    };
    let settings = ClickPipeSettings {
        kafka_read_committed: Some(false),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&source).unwrap(),
        serde_json::json!({ "validateSamples": false })
    );
    assert_eq!(
        serde_json::to_value(&settings).unwrap(),
        serde_json::json!({ "kafka_read_committed": false })
    );
}

#[test]
fn clickpipe_patch_remove_table_mapping_partition_by_expr_round_trip() {
    let json = r#"{"partitionByExpr": "toDate(ts)"}"#;
    let mapping: ClickPipePatchPostgresPipeRemoveTableMapping = serde_json::from_str(json).unwrap();
    assert_eq!(mapping.partition_by_expr.as_deref(), Some("toDate(ts)"));
    let v = serde_json::to_value(&mapping).unwrap();
    assert_eq!(v["partitionByExpr"], "toDate(ts)");

    let v = serde_json::to_value(ClickPipePatchPostgresPipeRemoveTableMapping::default()).unwrap();
    assert!(v.get("partitionByExpr").is_none());
}

#[test]
fn reverse_private_endpoint_create_enums_round_trip_and_match_values() {
    // The CLI validates `reverse-private-endpoint create` flags against `VALUES`.
    assert_eq!(
        CreateReversePrivateEndpointType::VALUES,
        &[
            "VPC_ENDPOINT_SERVICE",
            "VPC_RESOURCE",
            "MSK_MULTI_VPC",
            "GCP_PSC_SERVICE_ATTACHMENT",
        ]
    );
    for value in CreateReversePrivateEndpointType::VALUES {
        let parsed: CreateReversePrivateEndpointType =
            serde_json::from_str(&format!(r#""{value}""#)).unwrap();
        assert!(
            !matches!(parsed, CreateReversePrivateEndpointType::Unknown(_)),
            "{value} fell through to the catch-all"
        );
        assert_eq!(parsed.to_string(), *value);
        assert_eq!(
            serde_json::to_string(&parsed).unwrap(),
            format!(r#""{value}""#)
        );
    }

    assert_eq!(
        CreateReversePrivateEndpointMskauthentication::VALUES,
        &["SASL_IAM", "SASL_SCRAM"]
    );
    for value in CreateReversePrivateEndpointMskauthentication::VALUES {
        let parsed: CreateReversePrivateEndpointMskauthentication =
            serde_json::from_str(&format!(r#""{value}""#)).unwrap();
        assert!(
            !matches!(
                parsed,
                CreateReversePrivateEndpointMskauthentication::Unknown(_)
            ),
            "{value} fell through to the catch-all"
        );
        assert_eq!(parsed.to_string(), *value);
        assert_eq!(
            serde_json::to_string(&parsed).unwrap(),
            format!(r#""{value}""#)
        );
    }
}

#[test]
fn reverse_private_endpoint_tolerates_missing_and_null_fields() {
    let sparse: ReversePrivateEndpoint = serde_json::from_str(r#"{"description":"warehouse"}"#)
        .expect("a response with one key must deserialize");
    assert_eq!(sparse.description.as_deref(), Some("warehouse"));
    assert_eq!(sparse.dns_names, None);
    assert_eq!(sparse.status, None);
    assert_eq!(sparse.id, None);

    let explicit_nulls: ReversePrivateEndpoint = serde_json::from_str(
        r#"{"description":null,"dnsNames":null,"status":null,"id":null,"type":null}"#,
    )
    .expect("explicit nulls must deserialize");
    assert_eq!(explicit_nulls, ReversePrivateEndpoint::default());
    assert_eq!(
        serde_json::to_string(&explicit_nulls).unwrap(),
        "{}",
        "absent fields must be omitted, never serialized as null"
    );
}

#[test]
fn clickpipes_workload_identity_sources_round_trip_without_credentials() {
    let bigquery = serde_json::json!({
        "authentication": "SERVICE_ACCOUNT_WORKLOAD_IDENTITY", "projectId": "project",
        "snapshotStagingPath": "gs://bucket/staging", "settings": {"replicationMode": "snapshot"},
        "tableMappings": [{"sourceDatasetName": "dataset", "sourceTable": "source", "targetTable": "target"}]
    });
    let parsed: ClickPipeMutateBigQuerySource = serde_json::from_value(bigquery.clone()).unwrap();
    assert!(matches!(
        parsed,
        ClickPipeMutateBigQuerySource::ClickPipePostBigQueryWorkloadIdentitySource(_)
    ));
    assert_eq!(serde_json::to_value(parsed).unwrap(), bigquery);
    let pubsub = serde_json::json!({
        "authentication": "SERVICE_ACCOUNT_WORKLOAD_IDENTITY", "projectId": "project",
        "topic": "topic", "format": "JSONEachRow", "seekType": "earliest"
    });
    let parsed: ClickPipePostPubSubSource = serde_json::from_value(pubsub.clone()).unwrap();
    assert!(matches!(
        parsed,
        ClickPipePostPubSubSource::ClickPipePostPubSubWorkloadIdentitySource(_)
    ));
    assert_eq!(serde_json::to_value(parsed).unwrap(), pubsub);
    assert!(
        serde_json::from_value::<ClickPipePostBigQueryWorkloadIdentitySource>(
            serde_json::json!({})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<ClickPipePostPubSubWorkloadIdentitySource>(serde_json::json!({}))
            .is_err()
    );
    assert!(
        serde_json::from_value::<ClickPipePostBigQueryServiceAccountSource>(serde_json::json!({}))
            .is_err()
    );
    assert!(
        serde_json::from_value::<ClickPipePostPubSubServiceAccountSource>(serde_json::json!({}))
            .is_err()
    );
}

#[test]
fn bigquery_service_account_allows_omitted_authentication() {
    let json = serde_json::json!({
        "snapshotStagingPath": "gs://bucket/staging", "settings": {"replicationMode": "snapshot"},
        "tableMappings": [], "credentials": {"serviceAccountFile": "encoded-key"}
    });
    let parsed: ClickPipeMutateBigQuerySource = serde_json::from_value(json.clone()).unwrap();
    assert!(matches!(
        parsed,
        ClickPipeMutateBigQuerySource::ClickPipePostBigQueryServiceAccountSource(_)
    ));
    assert_eq!(serde_json::to_value(parsed).unwrap(), json);
}

#[test]
fn kafka_post_source_credentials_and_endpoints_are_optional() {
    let absent = ClickPipePostKafkaSource {
        protobuf_schema: None,
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        format: ClickPipePostKafkaSourceFormat::JSONEachRow,
        iam_role: None,
        offset: None,
        reverse_private_endpoint_ids: None,
        schema_registry: None,
        topics: String::new(),
        tombstone_mode: None,
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    assert_eq!(absent.credentials, None);
    assert_eq!(absent.reverse_private_endpoint_ids, None);
    let wire = serde_json::to_value(&absent).unwrap();
    assert!(wire.get("credentials").is_none(), "got {wire}");
    assert!(
        wire.get("reversePrivateEndpointIds").is_none(),
        "got {wire}"
    );

    let explicit = ClickPipePostKafkaSource {
        authentication: ClickPipePostKafkaSourceAuthentication::IAM_ROLE,
        credentials: Some(serde_json::Value::Null),
        reverse_private_endpoint_ids: Some(vec![]),
        protobuf_schema: None,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        exactly_once: None,
        format: ClickPipePostKafkaSourceFormat::JSONEachRow,
        iam_role: None,
        offset: None,
        schema_registry: None,
        topics: String::new(),
        tombstone_mode: None,
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    let wire = serde_json::to_value(&explicit).unwrap();
    assert_eq!(wire.get("credentials"), Some(&serde_json::Value::Null));
    assert_eq!(wire["reversePrivateEndpointIds"], serde_json::json!([]));

    let endpoints = ClickPipePostKafkaSource {
        reverse_private_endpoint_ids: Some(vec!["rpe-1".to_string()]),
        protobuf_schema: None,
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        format: ClickPipePostKafkaSourceFormat::JSONEachRow,
        iam_role: None,
        offset: None,
        schema_registry: None,
        topics: String::new(),
        tombstone_mode: None,
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    let wire = serde_json::to_value(&endpoints).unwrap();
    assert_eq!(
        wire["reversePrivateEndpointIds"],
        serde_json::json!(["rpe-1"])
    );
}

#[test]
fn kafka_inline_protobuf_schema_and_schema_registry_are_independent_options() {
    let json_source = ClickPipePostKafkaSource {
        format: ClickPipePostKafkaSourceFormat::JSONEachRow,
        protobuf_schema: None,
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        iam_role: None,
        offset: None,
        reverse_private_endpoint_ids: None,
        schema_registry: None,
        topics: String::new(),
        tombstone_mode: None,
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    assert!(
        serde_json::to_value(json_source)
            .unwrap()
            .get("protobufSchema")
            .is_none()
    );
    let inline = ClickPipePostKafkaSource {
        format: ClickPipePostKafkaSourceFormat::Protobuf,
        protobuf_schema: Some("c3ludGF4".into()),
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        iam_role: None,
        offset: None,
        reverse_private_endpoint_ids: None,
        schema_registry: None,
        topics: String::new(),
        tombstone_mode: None,
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    let wire = serde_json::to_value(inline).unwrap();
    assert_eq!(wire["protobufSchema"], "c3ludGF4");
    assert!(wire.get("schemaRegistry").is_none());
    let registry = ClickPipePostKafkaSource {
        format: ClickPipePostKafkaSourceFormat::Protobuf,
        schema_registry: Some(
            ClickPipeMutateKafkaSchemaRegistry::ClickPipeMutateKafkaConfluentSchemaRegistry(
                ClickPipeMutateKafkaConfluentSchemaRegistry {
                    r#type: None,
                    authentication:
                        ClickPipeMutateKafkaConfluentSchemaRegistryAuthentication::PLAIN,
                    ca_certificate: None,
                    credentials: ClickPipeKafkaSchemaRegistryCredentials {
                        password: String::new(),
                        username: String::new(),
                    }
                    .into(),
                    url: String::new(),
                    token_url: None,
                    scope: None,
                    audience: None,
                },
            ),
        ),
        protobuf_schema: None,
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        iam_role: None,
        offset: None,
        reverse_private_endpoint_ids: None,
        topics: String::new(),
        tombstone_mode: None,
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    let wire = serde_json::to_value(registry).unwrap();
    assert!(wire.get("protobufSchema").is_none());
    assert!(wire.get("schemaRegistry").is_some());
}

#[test]
fn kafka_patch_source_preserves_partial_and_explicit_list_updates() {
    let partial: ClickPipePatchKafkaSource = serde_json::from_value(serde_json::json!({
        "caCertificate": "new-ca"
    }))
    .unwrap();
    assert!(partial.credentials.is_none());
    assert!(partial.reverse_private_endpoint_ids.is_none());
    assert_eq!(
        serde_json::to_value(partial).unwrap(),
        serde_json::json!({"caCertificate": "new-ca"})
    );

    let cleared: ClickPipePatchKafkaSource = serde_json::from_value(serde_json::json!({
        "reversePrivateEndpointIds": []
    }))
    .unwrap();
    assert_eq!(cleared.reverse_private_endpoint_ids, Some(vec![]));
    assert_eq!(
        serde_json::to_value(cleared).unwrap(),
        serde_json::json!({"reversePrivateEndpointIds": []})
    );

    let nulls: ClickPipePatchKafkaSource = serde_json::from_value(serde_json::json!({
        "credentials": null,
        "reversePrivateEndpointIds": null
    }))
    .unwrap();
    assert_eq!(nulls, ClickPipePatchKafkaSource::default());
    assert_eq!(serde_json::to_value(nulls).unwrap(), serde_json::json!({}));
}

#[test]
fn clickpipe_patch_nested_objects_preserve_omission_and_explicit_empty_values() {
    let partial = serde_json::json!({
        "source": {
            "postgres": {"host": "postgres.example.com"}
        }
    });
    let request: ClickPipePatchRequest = serde_json::from_value(partial.clone()).unwrap();
    assert_eq!(serde_json::to_value(request).unwrap(), partial);

    let explicit = serde_json::json!({
        "destination": {"columns": []},
        "source": {
            "postgres": {
                "tableMappingsToAdd": [],
                "tableMappingsToRemove": []
            },
            "validateSamples": false
        }
    });
    let request: ClickPipePatchRequest = serde_json::from_value(explicit.clone()).unwrap();
    assert_eq!(serde_json::to_value(request).unwrap(), explicit);

    let nulls: ClickPipePatchRequest = serde_json::from_value(serde_json::json!({
        "source": {
            "postgres": {
                "credentials": null,
                "settings": null,
                "tableMappingsToAdd": null,
                "tableMappingsToRemove": null
            },
            "validateSamples": null
        }
    }))
    .unwrap();
    assert_eq!(
        serde_json::to_value(nulls).unwrap(),
        serde_json::json!({"source": {"postgres": {}}})
    );
}

#[test]
fn kinesis_protobuf_schema_round_trips_and_other_formats_omit_it() {
    let json_source = ClickPipePostKinesisSource {
        access_key: None,
        authentication: ClickPipePostKinesisSourceAuthentication::IAM_ROLE,
        format: ClickPipePostKinesisSourceFormat::JSONEachRow,
        iam_role: None,
        iterator_type: ClickPipePostKinesisSourceIteratortype::TRIM_HORIZON,
        region: String::new(),
        schema_registry: None,
        stream_name: String::new(),
        timestamp: None,
        use_enhanced_fan_out: None,
        protobuf_schema: None,
    };
    let wire = serde_json::to_value(&json_source).unwrap();
    assert!(wire.get("protobufSchema").is_none());
    assert_eq!(
        serde_json::from_value::<ClickPipePostKinesisSource>(wire).unwrap(),
        json_source
    );

    let protobuf = ClickPipePostKinesisSource {
        format: ClickPipePostKinesisSourceFormat::Protobuf,
        protobuf_schema: Some("c3ludGF4".into()),
        access_key: None,
        authentication: ClickPipePostKinesisSourceAuthentication::IAM_ROLE,
        iam_role: None,
        iterator_type: ClickPipePostKinesisSourceIteratortype::TRIM_HORIZON,
        region: String::new(),
        schema_registry: None,
        stream_name: String::new(),
        timestamp: None,
        use_enhanced_fan_out: None,
    };
    let wire = serde_json::to_value(&protobuf).unwrap();
    assert_eq!(wire["format"], "Protobuf");
    assert_eq!(wire["protobufSchema"], "c3ludGF4");
    assert_eq!(
        serde_json::from_value::<ClickPipePostKinesisSource>(wire).unwrap(),
        protobuf
    );
    assert_eq!(protobuf.format.to_string(), "Protobuf");

    let response: ClickPipeKinesisSource =
        serde_json::from_value(serde_json::json!({"format": "Protobuf"})).unwrap();
    assert_eq!(
        response.format,
        Some(ClickPipeKinesisSourceFormat::Protobuf)
    );
    assert_eq!(response.format.unwrap().to_string(), "Protobuf");
    assert!(
        matches!(serde_json::from_str::<ClickPipeKinesisSourceFormat>("\"FutureFormat\"").unwrap(), ClickPipeKinesisSourceFormat::Unknown(value) if value == "FutureFormat")
    );
}

#[test]
fn kinesis_registry_request_is_strict_and_response_is_tolerant() {
    let full = serde_json::json!({
        "type": "glue", "glueRegion": "us-east-1", "glueRegistryName": "events"
    });
    let request: ClickPipeKinesisSchemaRegistry = serde_json::from_value(full.clone()).unwrap();
    assert_eq!(serde_json::to_value(request).unwrap(), full);
    for field in ["type", "glueRegion", "glueRegistryName"] {
        let mut missing = full.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClickPipeKinesisSchemaRegistry>(missing).is_err());
        let mut null = full.clone();
        null[field] = serde_json::Value::Null;
        assert!(serde_json::from_value::<ClickPipeKinesisSchemaRegistry>(null).is_err());
    }
    for wire in [
        serde_json::json!({}),
        serde_json::json!({
            "type": null, "glueRegion": null, "glueRegistryName": null, "glueRoleArn": null
        }),
    ] {
        let response: ClickPipeKinesisSchemaRegistryResponse =
            serde_json::from_value(wire).unwrap();
        assert_eq!(response, ClickPipeKinesisSchemaRegistryResponse::default());
        assert_eq!(
            serde_json::to_value(response).unwrap(),
            serde_json::json!({})
        );
    }
}

#[test]
fn kinesis_registry_conversion_reports_nested_missing_fields_and_preserves_unknown_type() {
    let response: ClickPipeKinesisSchemaRegistryResponse =
        serde_json::from_value(serde_json::json!({
            "type": "future", "glueRegion": "us-east-1", "glueRoleArn": "arn:aws:iam::123:role/Glue"
        }))
        .unwrap();
    let error = ClickPipeKinesisSchemaRegistry::try_from(response.clone()).unwrap_err();
    assert_eq!(error.fields(), &["glueRegistryName"]);
    let mut complete = response;
    complete.glue_registry_name = Some("events".into());
    let request = ClickPipeKinesisSchemaRegistry::try_from(complete).unwrap();
    assert_eq!(
        serde_json::to_value(request).unwrap(),
        serde_json::json!({
            "type": "future", "glueRegion": "us-east-1", "glueRegistryName": "events",
            "glueRoleArn": "arn:aws:iam::123:role/Glue"
        })
    );
    assert_eq!(
        ClickPipeKinesisSchemaRegistryType::Unknown("future".into()).to_string(),
        "future"
    );
}

#[test]
fn kafka_schema_registry_response_dispatches_legacy_confluent_and_glue() {
    // Legacy Confluent payloads omit `type` and still dispatch to Confluent.
    for wire in [
        serde_json::json!({
            "url": "https://registry.example", "authentication": "PLAIN",
            "caCertificate": "CA"
        }),
        serde_json::json!({
            "type": "confluent", "url": "https://registry.example",
            "authentication": "PLAIN", "caCertificate": "CA"
        }),
    ] {
        let registry: ClickPipeKafkaSchemaRegistry = serde_json::from_value(wire.clone()).unwrap();
        let ClickPipeKafkaSchemaRegistry::ClickPipeKafkaConfluentSchemaRegistry(confluent) =
            &registry
        else {
            panic!("expected Confluent, got {registry:?}");
        };
        assert_eq!(confluent.url.as_deref(), Some("https://registry.example"));
        assert_eq!(
            confluent.authentication,
            Some(ClickPipeKafkaConfluentSchemaRegistryAuthentication::PLAIN)
        );
        assert_eq!(confluent.ca_certificate.as_deref(), Some("CA"));
        assert_eq!(serde_json::to_value(&registry).unwrap(), wire);
    }

    let glue = serde_json::json!({
        "type": "glue", "glueRegion": "us-east-1", "glueRegistryName": "events",
        "glueRoleArn": "arn:aws:iam::123:role/Glue"
    });
    let registry: ClickPipeKafkaSchemaRegistry = serde_json::from_value(glue.clone()).unwrap();
    let ClickPipeKafkaSchemaRegistry::ClickPipeKafkaGlueSchemaRegistryResponse(response) =
        &registry
    else {
        panic!("expected Glue, got {registry:?}");
    };
    assert_eq!(
        response.r#type,
        Some(ClickPipeKafkaGlueSchemaRegistryType::Glue)
    );
    assert_eq!(response.glue_region.as_deref(), Some("us-east-1"));
    assert_eq!(response.glue_registry_name.as_deref(), Some("events"));
    assert_eq!(serde_json::to_value(&registry).unwrap(), glue);

    // Glue payloads missing `type` and unknown registry types stay `Unknown`
    // rather than matching Confluent.
    for wire in [
        serde_json::json!({"glueRegion": "us-east-1", "glueRegistryName": "events"}),
        serde_json::json!({"type": "future", "url": "https://registry.example"}),
    ] {
        let registry: ClickPipeKafkaSchemaRegistry = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(registry, ClickPipeKafkaSchemaRegistry::Unknown(wire));
    }

    let default = serde_json::to_value(ClickPipeKafkaSchemaRegistry::default()).unwrap();
    assert_eq!(default, serde_json::json!({}));
    assert_eq!(
        serde_json::from_value::<ClickPipeKafkaSchemaRegistry>(default).unwrap(),
        ClickPipeKafkaSchemaRegistry::default()
    );
}

#[test]
fn kafka_schema_registry_variants_tolerate_missing_and_null_fields() {
    for wire in [
        serde_json::json!({}),
        serde_json::json!({
            "type": null, "url": null, "authentication": null, "caCertificate": null
        }),
    ] {
        let confluent: ClickPipeKafkaConfluentSchemaRegistry =
            serde_json::from_value(wire).unwrap();
        assert_eq!(confluent, ClickPipeKafkaConfluentSchemaRegistry::default());
        assert_eq!(
            serde_json::to_value(confluent).unwrap(),
            serde_json::json!({})
        );
    }
    for wire in [
        serde_json::json!({}),
        serde_json::json!({
            "type": null, "glueRegion": null, "glueRegistryName": null, "glueRoleArn": null
        }),
    ] {
        let glue: ClickPipeKafkaGlueSchemaRegistryResponse = serde_json::from_value(wire).unwrap();
        assert_eq!(glue, ClickPipeKafkaGlueSchemaRegistryResponse::default());
        assert_eq!(serde_json::to_value(glue).unwrap(), serde_json::json!({}));
    }
}

#[test]
fn kafka_source_response_schema_registry_may_be_missing_or_null() {
    for wire in [
        serde_json::json!({"brokers": "broker:9092"}),
        serde_json::json!({"brokers": "broker:9092", "schemaRegistry": null}),
    ] {
        let source: ClickPipeKafkaSource = serde_json::from_value(wire).unwrap();
        assert_eq!(source.schema_registry, None);
        assert!(
            serde_json::to_value(source)
                .unwrap()
                .get("schemaRegistry")
                .is_none()
        );
    }
    let source: ClickPipeKafkaSource = serde_json::from_value(serde_json::json!({
        "schemaRegistry": {"type": "glue", "glueRegion": "eu-west-1", "glueRegistryName": "r"}
    }))
    .unwrap();
    assert!(matches!(
        source.schema_registry,
        Some(ClickPipeKafkaSchemaRegistry::ClickPipeKafkaGlueSchemaRegistryResponse(_))
    ));
}

#[test]
fn kafka_schema_registry_requests_serialize_each_variant_wire_shape() {
    let confluent: ClickPipeMutateKafkaSchemaRegistry =
        ClickPipeMutateKafkaConfluentSchemaRegistry {
            r#type: None,
            url: "https://registry.example".into(),
            authentication: ClickPipeMutateKafkaConfluentSchemaRegistryAuthentication::PLAIN,
            credentials: ClickPipeKafkaSchemaRegistryCredentials {
                username: "user".into(),
                password: "secret".into(),
            }
            .into(),
            ca_certificate: None,
            token_url: None,
            scope: None,
            audience: None,
        }
        .into();
    assert_eq!(
        serde_json::to_value(&confluent).unwrap(),
        serde_json::json!({
            "url": "https://registry.example", "authentication": "PLAIN",
            "credentials": {"username": "user", "password": "secret"}
        })
    );
    let ClickPipeMutateKafkaSchemaRegistry::ClickPipeMutateKafkaConfluentSchemaRegistry(
        mut explicit,
    ) = confluent
    else {
        unreachable!()
    };
    explicit.r#type = Some(ClickPipeMutateKafkaConfluentSchemaRegistryType::Confluent);
    explicit.ca_certificate = Some("CA".into());
    let explicit = ClickPipeMutateKafkaSchemaRegistry::from(explicit);
    let wire = serde_json::json!({
        "type": "confluent", "url": "https://registry.example", "authentication": "PLAIN",
        "credentials": {"username": "user", "password": "secret"}, "caCertificate": "CA"
    });
    assert_eq!(serde_json::to_value(&explicit).unwrap(), wire);
    assert_eq!(
        serde_json::from_value::<ClickPipeMutateKafkaSchemaRegistry>(wire).unwrap(),
        explicit
    );

    let glue: ClickPipeMutateKafkaSchemaRegistry = ClickPipeKafkaGlueSchemaRegistry {
        r#type: ClickPipeKafkaGlueSchemaRegistryType::Glue,
        glue_region: "us-east-1".into(),
        glue_registry_name: "events".into(),
        glue_role_arn: None,
    }
    .into();
    let wire = serde_json::json!({
        "type": "glue", "glueRegion": "us-east-1", "glueRegistryName": "events"
    });
    assert_eq!(serde_json::to_value(&glue).unwrap(), wire);
    assert_eq!(
        serde_json::from_value::<ClickPipeMutateKafkaSchemaRegistry>(wire).unwrap(),
        glue
    );
    let source = ClickPipePostKafkaSource {
        schema_registry: Some(glue),
        protobuf_schema: None,
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        format: ClickPipePostKafkaSourceFormat::JSONEachRow,
        iam_role: None,
        offset: None,
        reverse_private_endpoint_ids: None,
        topics: String::new(),
        tombstone_mode: None,
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    assert_eq!(
        serde_json::to_value(source).unwrap()["schemaRegistry"]["type"],
        "glue"
    );
}

#[test]
fn kafka_schema_registry_plain_credentials_keep_their_wire_shape() {
    let plain = ClickPipeKafkaSchemaRegistryCredentials {
        username: "user".into(),
        password: "secret".into(),
    };
    let before = serde_json::to_value(&plain).unwrap();
    let credentials = ClickPipeMutateKafkaConfluentSchemaRegistryCredentials::from(plain.clone());
    assert_eq!(serde_json::to_value(&credentials).unwrap(), before);
    assert_eq!(
        before,
        serde_json::json!({"username": "user", "password": "secret"})
    );
    assert_eq!(
        serde_json::from_value::<ClickPipeMutateKafkaConfluentSchemaRegistryCredentials>(before)
            .unwrap(),
        ClickPipeMutateKafkaConfluentSchemaRegistryCredentials::ClickPipeKafkaSchemaRegistryCredentials(
            plain
        )
    );
}

#[test]
fn kafka_schema_registry_client_credentials_serialize_with_oauth_fields() {
    let client = ClickPipeKafkaSchemaRegistryClientCredentials {
        client_id: "client".into(),
        client_secret: "secret".into(),
    };
    let wire = serde_json::json!({"clientId": "client", "clientSecret": "secret"});
    assert_eq!(serde_json::to_value(&client).unwrap(), wire);
    assert_eq!(
        serde_json::from_value::<ClickPipeKafkaSchemaRegistryClientCredentials>(wire.clone())
            .unwrap(),
        client
    );
    for field in ["clientId", "clientSecret"] {
        let mut missing = wire.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<ClickPipeKafkaSchemaRegistryClientCredentials>(missing)
                .is_err()
        );
    }
    let credentials = ClickPipeMutateKafkaConfluentSchemaRegistryCredentials::from(client.clone());
    assert_eq!(serde_json::to_value(&credentials).unwrap(), wire);
    assert_eq!(
        serde_json::from_value::<ClickPipeMutateKafkaConfluentSchemaRegistryCredentials>(wire)
            .unwrap(),
        credentials
    );
    assert!(
        serde_json::from_value::<ClickPipeMutateKafkaConfluentSchemaRegistryCredentials>(
            serde_json::json!({"clientId": "client"})
        )
        .is_err()
    );

    let registry: ClickPipeMutateKafkaSchemaRegistry =
        ClickPipeMutateKafkaConfluentSchemaRegistry {
            r#type: None,
            url: "https://registry.example".into(),
            authentication:
                ClickPipeMutateKafkaConfluentSchemaRegistryAuthentication::ClientCredentials,
            credentials: client.into(),
            ca_certificate: None,
            token_url: Some("https://auth.example/oauth2/token".into()),
            scope: Some("schema_registry read".into()),
            audience: Some("https://registry.example".into()),
        }
        .into();
    let wire = serde_json::json!({
        "url": "https://registry.example", "authentication": "CLIENT_CREDENTIALS",
        "credentials": {"clientId": "client", "clientSecret": "secret"},
        "tokenUrl": "https://auth.example/oauth2/token",
        "scope": "schema_registry read", "audience": "https://registry.example"
    });
    assert_eq!(serde_json::to_value(&registry).unwrap(), wire);
    assert_eq!(
        serde_json::from_value::<ClickPipeMutateKafkaSchemaRegistry>(wire).unwrap(),
        registry
    );
    assert_eq!(
        ClickPipeMutateKafkaConfluentSchemaRegistryAuthentication::ClientCredentials.to_string(),
        "CLIENT_CREDENTIALS"
    );
}

#[test]
fn kafka_confluent_schema_registry_response_reads_oauth_fields() {
    let wire = serde_json::json!({
        "type": "confluent", "url": "https://registry.example",
        "authentication": "CLIENT_CREDENTIALS",
        "tokenUrl": "https://auth.example/oauth2/token",
        "scope": "schema_registry", "audience": "https://registry.example"
    });
    let registry: ClickPipeKafkaSchemaRegistry = serde_json::from_value(wire.clone()).unwrap();
    let ClickPipeKafkaSchemaRegistry::ClickPipeKafkaConfluentSchemaRegistry(confluent) = &registry
    else {
        panic!("expected Confluent, got {registry:?}");
    };
    assert_eq!(
        confluent.authentication,
        Some(ClickPipeKafkaConfluentSchemaRegistryAuthentication::ClientCredentials)
    );
    assert_eq!(
        confluent.token_url.as_deref(),
        Some("https://auth.example/oauth2/token")
    );
    assert_eq!(confluent.scope.as_deref(), Some("schema_registry"));
    assert_eq!(
        confluent.audience.as_deref(),
        Some("https://registry.example")
    );
    assert_eq!(serde_json::to_value(&registry).unwrap(), wire);

    for value in [
        serde_json::json!({"url": "https://registry.example"}),
        serde_json::json!({
            "url": "https://registry.example", "tokenUrl": null, "scope": null, "audience": null
        }),
    ] {
        let confluent: ClickPipeKafkaConfluentSchemaRegistry =
            serde_json::from_value(value).unwrap();
        assert_eq!(confluent.token_url, None);
        assert_eq!(confluent.scope, None);
        assert_eq!(confluent.audience, None);
        assert_eq!(
            serde_json::to_value(&confluent).unwrap(),
            serde_json::json!({"url": "https://registry.example"})
        );
    }
}

#[test]
fn bigquery_parallelism_settings_are_integers_on_the_wire() {
    let mut settings = ClickPipeBigQueryPipeSettings {
        replication_mode: ClickPipeBigQueryPipeSettingsReplicationmode::Snapshot,
        allow_nullable_columns: None,
        initial_load_parallelism: Some(4),
        snapshot_num_rows_per_partition: None,
        snapshot_number_of_parallel_tables: Some(2),
        pull_window_size_seconds: None,
        query_cdc_pull_sync_parallelism: None,
        replication_method: None,
        sync_cron: None,
        sync_delay_seconds: None,
        sync_interval_seconds: None,
    };
    let wire = serde_json::to_value(&settings).unwrap();
    assert_eq!(
        wire,
        serde_json::json!({
            "replicationMode": "snapshot", "initialLoadParallelism": 4,
            "snapshotNumberOfParallelTables": 2
        })
    );
    assert!(wire["initialLoadParallelism"].is_i64());
    assert!(wire["snapshotNumberOfParallelTables"].is_i64());
    assert_eq!(
        serde_json::from_value::<ClickPipeBigQueryPipeSettings>(wire.clone()).unwrap(),
        settings
    );
    assert!(
        serde_json::from_value::<ClickPipeBigQueryPipeSettings>(serde_json::json!({
            "replicationMode": "snapshot", "initialLoadParallelism": 2.5
        }))
        .is_err()
    );

    let response: ClickPipeBigQueryPipeSettingsResponse = serde_json::from_value(wire).unwrap();
    assert_eq!(response.initial_load_parallelism, Some(4));
    assert_eq!(response.snapshot_number_of_parallel_tables, Some(2));
    let request = ClickPipeBigQueryPipeSettings::try_from(response).unwrap();
    assert_eq!(request, settings);

    settings.initial_load_parallelism = None;
    settings.snapshot_number_of_parallel_tables = None;
    assert_eq!(
        serde_json::to_value(&settings).unwrap(),
        serde_json::json!({"replicationMode": "snapshot"})
    );
}

#[test]
fn kafka_schema_registry_request_variants_are_strict() {
    let confluent = serde_json::json!({
        "url": "https://registry.example", "authentication": "PLAIN",
        "credentials": {"username": "user", "password": "secret"}
    });
    serde_json::from_value::<ClickPipeMutateKafkaConfluentSchemaRegistry>(confluent.clone())
        .unwrap();
    for field in ["url", "authentication", "credentials"] {
        let mut missing = confluent.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(
            serde_json::from_value::<ClickPipeMutateKafkaConfluentSchemaRegistry>(missing).is_err()
        );
    }
    let glue = serde_json::json!({
        "type": "glue", "glueRegion": "us-east-1", "glueRegistryName": "events"
    });
    for field in ["type", "glueRegion", "glueRegistryName"] {
        let mut missing = glue.clone();
        missing.as_object_mut().unwrap().remove(field);
        assert!(serde_json::from_value::<ClickPipeKafkaGlueSchemaRegistry>(missing).is_err());
        let mut null = glue.clone();
        null[field] = serde_json::Value::Null;
        assert!(serde_json::from_value::<ClickPipeKafkaGlueSchemaRegistry>(null).is_err());
    }
}

#[test]
fn kafka_glue_registry_conversion_reports_missing_fields() {
    let response: ClickPipeKafkaGlueSchemaRegistryResponse =
        serde_json::from_value(serde_json::json!({
            "glueRegion": "us-east-1", "glueRoleArn": "arn:aws:iam::123:role/Glue"
        }))
        .unwrap();
    let error = ClickPipeKafkaGlueSchemaRegistry::try_from(response.clone()).unwrap_err();
    assert_eq!(error.fields(), &["type", "glueRegistryName"]);
    let mut complete = response;
    complete.r#type = Some(ClickPipeKafkaGlueSchemaRegistryType::Glue);
    complete.glue_registry_name = Some("events".into());
    let request = ClickPipeKafkaGlueSchemaRegistry::try_from(complete).unwrap();
    assert_eq!(
        serde_json::to_value(request).unwrap(),
        serde_json::json!({
            "type": "glue", "glueRegion": "us-east-1", "glueRegistryName": "events",
            "glueRoleArn": "arn:aws:iam::123:role/Glue"
        })
    );
    assert_eq!(
        ClickPipeKafkaGlueSchemaRegistryType::Glue.to_string(),
        "glue"
    );
    assert_eq!(
        ClickPipeKafkaConfluentSchemaRegistryType::Confluent.to_string(),
        "confluent"
    );
}

#[test]
fn kafka_tombstone_mode_is_lossless_and_optional() {
    let request = ClickPipePostKafkaSource {
        protobuf_schema: None,
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        format: ClickPipePostKafkaSourceFormat::JSONEachRow,
        iam_role: None,
        offset: None,
        reverse_private_endpoint_ids: None,
        schema_registry: None,
        topics: String::new(),
        tombstone_mode: None,
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    assert!(
        serde_json::to_value(request)
            .unwrap()
            .get("tombstoneMode")
            .is_none()
    );
    let response: ClickPipeKafkaSource = serde_json::from_value(serde_json::json!({
        "tombstoneMode": "future"
    }))
    .unwrap();
    assert!(
        matches!(response.tombstone_mode, Some(ClickPipeKafkaSourceTombstonemode::Unknown(ref value)) if value == "future")
    );
    let request = ClickPipePostKafkaSource {
        tombstone_mode: Some(ClickPipePostKafkaSourceTombstonemode::Delete),
        protobuf_schema: None,
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        format: ClickPipePostKafkaSourceFormat::JSONEachRow,
        iam_role: None,
        offset: None,
        reverse_private_endpoint_ids: None,
        schema_registry: None,
        topics: String::new(),
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    assert_eq!(
        serde_json::to_value(request).unwrap()["tombstoneMode"],
        "delete"
    );
    assert_eq!(
        ClickPipePostKafkaSourceTombstonemode::Delete.to_string(),
        "delete"
    );
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"tombstoneMode": null}),
    ] {
        let response: ClickPipeKafkaSource = serde_json::from_value(wire).unwrap();
        assert_eq!(response.tombstone_mode, None);
        assert!(
            serde_json::to_value(response)
                .unwrap()
                .get("tombstoneMode")
                .is_none()
        );
    }
}

#[test]
fn kinesis_sources_omit_missing_or_null_registry() {
    let request = ClickPipePostKinesisSource {
        access_key: None,
        authentication: ClickPipePostKinesisSourceAuthentication::IAM_ROLE,
        format: ClickPipePostKinesisSourceFormat::JSONEachRow,
        iam_role: None,
        iterator_type: ClickPipePostKinesisSourceIteratortype::TRIM_HORIZON,
        region: String::new(),
        schema_registry: None,
        stream_name: String::new(),
        timestamp: None,
        use_enhanced_fan_out: None,
        protobuf_schema: None,
    };
    assert!(
        serde_json::to_value(request)
            .unwrap()
            .get("schemaRegistry")
            .is_none()
    );
    for wire in [
        serde_json::json!({}),
        serde_json::json!({"schemaRegistry": null}),
    ] {
        let response: ClickPipeKinesisSource = serde_json::from_value(wire).unwrap();
        assert_eq!(response.schema_registry, None);
        assert!(
            serde_json::to_value(response)
                .unwrap()
                .get("schemaRegistry")
                .is_none()
        );
    }
}

#[test]
fn kafka_tombstone_mode_soft_delete_round_trips() {
    let parsed: ClickPipeKafkaSourceTombstonemode =
        serde_json::from_str(r#""soft_delete""#).unwrap();
    assert_eq!(parsed, ClickPipeKafkaSourceTombstonemode::Soft_delete);
    assert_eq!(parsed.to_string(), "soft_delete");
    assert_eq!(serde_json::to_value(&parsed).unwrap(), "soft_delete");

    let parsed: ClickPipePostKafkaSourceTombstonemode =
        serde_json::from_str(r#""soft_delete""#).unwrap();
    assert_eq!(parsed, ClickPipePostKafkaSourceTombstonemode::Soft_delete);
    assert_eq!(parsed.to_string(), "soft_delete");
    let request = ClickPipePostKafkaSource {
        tombstone_mode: Some(ClickPipePostKafkaSourceTombstonemode::Soft_delete),
        protobuf_schema: None,
        authentication: ClickPipePostKafkaSourceAuthentication::PLAIN,
        brokers: String::new(),
        ca_certificate: None,
        consumer_group: None,
        credentials: None,
        exactly_once: None,
        format: ClickPipePostKafkaSourceFormat::JSONEachRow,
        iam_role: None,
        offset: None,
        reverse_private_endpoint_ids: None,
        schema_registry: None,
        topics: String::new(),
        r#type: ClickPipePostKafkaSourceType::Kafka,
    };
    assert_eq!(
        serde_json::to_value(request).unwrap()["tombstoneMode"],
        "soft_delete"
    );
}

#[test]
fn database_clickpipe_sources_accept_workload_identity_and_cloud_sql_mysql() {
    macro_rules! assert_round_trip {
        ($ty:ty, $variant:expr, $wire:literal) => {{
            let parsed: $ty = serde_json::from_str(concat!('"', $wire, '"')).unwrap();
            assert_eq!(parsed, $variant);
            assert_eq!(parsed.to_string(), $wire);
            assert_eq!(
                serde_json::to_string(&parsed).unwrap(),
                concat!('"', $wire, '"')
            );
        }};
    }

    assert_round_trip!(
        ClickPipeMutateMySQLSourceAuthentication,
        ClickPipeMutateMySQLSourceAuthentication::ServiceAccountWorkloadIdentity,
        "SERVICE_ACCOUNT_WORKLOAD_IDENTITY"
    );
    assert_round_trip!(
        ClickPipeMySQLSourceAuthentication,
        ClickPipeMySQLSourceAuthentication::ServiceAccountWorkloadIdentity,
        "SERVICE_ACCOUNT_WORKLOAD_IDENTITY"
    );
    assert_round_trip!(
        ClickPipePatchMySQLSourceAuthentication,
        ClickPipePatchMySQLSourceAuthentication::ServiceAccountWorkloadIdentity,
        "SERVICE_ACCOUNT_WORKLOAD_IDENTITY"
    );
    assert_round_trip!(
        ClickPipeMutatePostgresSourceAuthentication,
        ClickPipeMutatePostgresSourceAuthentication::ServiceAccountWorkloadIdentity,
        "SERVICE_ACCOUNT_WORKLOAD_IDENTITY"
    );
    assert_round_trip!(
        ClickPipePostgresSourceAuthentication,
        ClickPipePostgresSourceAuthentication::ServiceAccountWorkloadIdentity,
        "SERVICE_ACCOUNT_WORKLOAD_IDENTITY"
    );
    assert_round_trip!(
        ClickPipeMutateMySQLSourceType,
        ClickPipeMutateMySQLSourceType::Cloudsqlmysql,
        "cloudsqlmysql"
    );
    assert_round_trip!(
        ClickPipeMySQLSourceType,
        ClickPipeMySQLSourceType::Cloudsqlmysql,
        "cloudsqlmysql"
    );
    assert!(
        ClickPipeMutateMySQLSourceAuthentication::VALUES
            .contains(&"SERVICE_ACCOUNT_WORKLOAD_IDENTITY")
    );
    assert!(ClickPipeMutateMySQLSourceType::VALUES.contains(&"cloudsqlmysql"));
}

#[test]
fn mongodb_structured_ingestion_request_is_strict_and_omits_unset_fields() {
    let minimal = ClickPipeMongoDBPipeTableMapping {
        source_database_name: "mydb".to_string(),
        source_collection: "users".to_string(),
        target_table: "mydb_users".to_string(),
        structured_ingestion: Some(ClickPipeMongoDBStructuredIngestion {
            enabled: true,
            columns: None,
            drop_unexpected_values: None,
            excluded_columns: None,
            partition_by_expr: None,
            sorting_keys: None,
        }),
        mongo_config: None,
        table_engine: None,
    };
    assert_eq!(
        serde_json::to_value(&minimal).unwrap(),
        serde_json::json!({
            "sourceDatabaseName": "mydb",
            "sourceCollection": "users",
            "targetTable": "mydb_users",
            "structuredIngestion": { "enabled": true }
        })
    );

    let maximal: ClickPipeMongoDBStructuredIngestion = serde_json::from_value(serde_json::json!({
        "enabled": true,
        "dropUnexpectedValues": false,
        "columns": [{ "name": "amount", "type": "Float64" }],
        "excludedColumns": ["internal_notes"],
        "sortingKeys": ["_id", "created_at"],
        "partitionByExpr": "toYYYYMM(created_at)"
    }))
    .unwrap();
    assert_eq!(
        maximal.columns,
        Some(vec![ClickPipeMongoDBPipeColumn {
            name: "amount".to_string(),
            r#type: "Float64".to_string(),
        }])
    );
    assert_eq!(
        maximal.partition_by_expr.as_deref(),
        Some("toYYYYMM(created_at)")
    );

    assert!(serde_json::from_str::<ClickPipeMongoDBStructuredIngestion>("{}").is_err());
    assert!(serde_json::from_str::<ClickPipeMongoDBPipeColumn>(r#"{"name":"amount"}"#).is_err());
}

#[test]
fn mongodb_structured_ingestion_response_tolerates_absent_and_null_fields() {
    let mapping: ClickPipeMongoDBPipeTableMappingResponse = serde_json::from_str(
        r#"{"sourceDatabaseName":"mydb","structuredIngestion":{"enabled":null,"columns":[{"name":null}],"sortingKeys":null}}"#,
    )
    .unwrap();
    let ingestion = mapping.structured_ingestion.unwrap();
    assert_eq!(ingestion.enabled, None);
    assert_eq!(
        ingestion.columns,
        Some(vec![ClickPipeMongoDBPipeColumnResponse::default()])
    );
    assert_eq!(
        serde_json::from_str::<ClickPipeMongoDBStructuredIngestionResponse>("{}").unwrap(),
        ClickPipeMongoDBStructuredIngestionResponse::default()
    );
    assert_eq!(
        serde_json::to_value(ClickPipeMongoDBStructuredIngestionResponse::default()).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn mongodb_table_config_request_is_strict_and_round_trips() {
    let mapping = ClickPipeMongoDBPipeTableMapping {
        source_database_name: "mydb".to_string(),
        source_collection: "users".to_string(),
        target_table: "mydb_users".to_string(),
        mongo_config: Some(ClickPipeMongoDBTableConfig {
            persist_deleted_documents: true,
        }),
        structured_ingestion: None,
        table_engine: None,
    };
    let wire = serde_json::json!({
        "sourceDatabaseName": "mydb",
        "sourceCollection": "users",
        "targetTable": "mydb_users",
        "mongoConfig": { "persistDeletedDocuments": true }
    });
    assert_eq!(serde_json::to_value(&mapping).unwrap(), wire);
    assert_eq!(
        serde_json::from_value::<ClickPipeMongoDBPipeTableMapping>(wire).unwrap(),
        mapping
    );

    assert_eq!(
        serde_json::to_value(ClickPipeMongoDBTableConfig {
            persist_deleted_documents: false,
        })
        .unwrap(),
        serde_json::json!({ "persistDeletedDocuments": false })
    );
    assert!(serde_json::from_str::<ClickPipeMongoDBTableConfig>("{}").is_err());

    let unset = ClickPipeMongoDBPipeTableMapping {
        mongo_config: None,
        ..mapping
    };
    assert!(
        serde_json::to_value(&unset)
            .unwrap()
            .get("mongoConfig")
            .is_none()
    );
}

#[test]
fn mongodb_table_config_response_tolerates_absent_and_null_fields() {
    for raw in [
        r#"{"sourceDatabaseName":"mydb"}"#,
        r#"{"sourceDatabaseName":"mydb","mongoConfig":null}"#,
    ] {
        let mapping: ClickPipeMongoDBPipeTableMappingResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(mapping.mongo_config, None);
    }
    for raw in [
        r#"{"mongoConfig":{}}"#,
        r#"{"mongoConfig":{"persistDeletedDocuments":null}}"#,
    ] {
        let mapping: ClickPipeMongoDBPipeTableMappingResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(
            mapping.mongo_config,
            Some(ClickPipeMongoDBTableConfigResponse::default())
        );
    }
    let mapping: ClickPipeMongoDBPipeTableMappingResponse =
        serde_json::from_str(r#"{"mongoConfig":{"persistDeletedDocuments":false}}"#).unwrap();
    assert_eq!(
        mapping.mongo_config.unwrap().persist_deleted_documents,
        Some(false)
    );
    assert_eq!(
        serde_json::to_value(ClickPipeMongoDBTableConfigResponse::default()).unwrap(),
        serde_json::json!({})
    );
}

#[test]
fn bigquery_cdc_fields_round_trip_and_write_back() {
    let settings = serde_json::json!({
        "replicationMode": "cdc", "replicationMethod": "query_based",
        "syncIntervalSeconds": 60, "queryCdcPullSyncParallelism": 4,
        "syncDelaySeconds": 0, "pullWindowSizeSeconds": 86400
    });
    let response: ClickPipeBigQueryPipeSettingsResponse =
        serde_json::from_value(settings.clone()).unwrap();
    let request = ClickPipeBigQueryPipeSettings::try_from(response).unwrap();
    assert_eq!(request.replication_method.as_deref(), Some("query_based"));
    assert_eq!(request.sync_interval_seconds, Some(60));
    assert_eq!(request.query_cdc_pull_sync_parallelism, Some(4));
    assert_eq!(request.sync_delay_seconds, Some(0));
    assert_eq!(request.pull_window_size_seconds, Some(86400));
    assert_eq!(serde_json::to_value(&request).unwrap(), settings);
    assert_eq!(
        serde_json::from_value::<ClickPipeBigQueryPipeSettings>(settings).unwrap(),
        request
    );

    let mapping = serde_json::json!({
        "sourceDatasetName": "sales", "sourceTable": "orders", "targetTable": "orders_raw",
        "queryCdcWatermarkColumn": "updated_at", "eventsFunction": "future_function"
    });
    let response: ClickPipeBigQueryPipeTableMappingResponse =
        serde_json::from_value(mapping.clone()).unwrap();
    let request = ClickPipeBigQueryPipeTableMapping::try_from(response).unwrap();
    assert_eq!(
        request.query_cdc_watermark_column.as_deref(),
        Some("updated_at")
    );
    assert_eq!(request.events_function.as_deref(), Some("future_function"));
    assert_eq!(serde_json::to_value(request).unwrap(), mapping);
}

#[test]
fn bigquery_cdc_response_fields_tolerate_absence_and_null() {
    for value in [
        serde_json::json!({}),
        serde_json::json!({
            "replicationMode": null, "replicationMethod": null, "syncIntervalSeconds": null,
            "queryCdcPullSyncParallelism": null, "syncDelaySeconds": null, "pullWindowSizeSeconds": null
        }),
    ] {
        let response: ClickPipeBigQueryPipeSettingsResponse =
            serde_json::from_value(value).unwrap();
        assert_eq!(response, ClickPipeBigQueryPipeSettingsResponse::default());
        assert_eq!(
            serde_json::to_value(&response).unwrap(),
            serde_json::json!({})
        );
        assert_eq!(
            ClickPipeBigQueryPipeSettings::try_from(response)
                .unwrap_err()
                .fields(),
            &["replicationMode"]
        );
    }
    for value in [
        serde_json::json!({}),
        serde_json::json!({
            "eventsFunction": null, "queryCdcWatermarkColumn": null
        }),
    ] {
        let response: ClickPipeBigQueryPipeTableMappingResponse =
            serde_json::from_value(value).unwrap();
        assert_eq!(
            response,
            ClickPipeBigQueryPipeTableMappingResponse::default()
        );
        assert_eq!(
            serde_json::to_value(&response).unwrap(),
            serde_json::json!({})
        );
        assert_eq!(
            ClickPipeBigQueryPipeTableMapping::try_from(response)
                .unwrap_err()
                .fields(),
            &["sourceDatasetName", "sourceTable", "targetTable"]
        );
    }
    assert!(
        serde_json::from_value::<ClickPipeBigQueryPipeSettings>(serde_json::json!({})).is_err()
    );
    assert!(
        serde_json::from_value::<ClickPipeBigQueryPipeTableMapping>(serde_json::json!({})).is_err()
    );
}

#[test]
fn bigquery_sync_cron_round_trips_writes_back_and_tolerates_absence() {
    let settings = serde_json::json!({
        "replicationMode": "cdc", "replicationMethod": "query_based",
        "syncCron": "CRON_TZ=Europe/London 0 * * * *"
    });
    let response: ClickPipeBigQueryPipeSettingsResponse =
        serde_json::from_value(settings.clone()).unwrap();
    assert_eq!(
        response.sync_cron.as_deref(),
        Some("CRON_TZ=Europe/London 0 * * * *")
    );
    let request = ClickPipeBigQueryPipeSettings::try_from(response).unwrap();
    assert_eq!(
        request.sync_cron.as_deref(),
        Some("CRON_TZ=Europe/London 0 * * * *")
    );
    assert_eq!(request.sync_interval_seconds, None);
    assert_eq!(serde_json::to_value(&request).unwrap(), settings);

    let unset = ClickPipeBigQueryPipeSettings {
        replication_mode: ClickPipeBigQueryPipeSettingsReplicationmode::Snapshot,
        allow_nullable_columns: None,
        initial_load_parallelism: None,
        snapshot_num_rows_per_partition: None,
        snapshot_number_of_parallel_tables: None,
        pull_window_size_seconds: None,
        query_cdc_pull_sync_parallelism: None,
        replication_method: None,
        sync_cron: None,
        sync_delay_seconds: None,
        sync_interval_seconds: None,
    };
    assert_eq!(
        serde_json::to_value(&unset).unwrap(),
        serde_json::json!({"replicationMode": "snapshot"})
    );

    for value in [
        serde_json::json!({"replicationMode": "cdc"}),
        serde_json::json!({"replicationMode": "cdc", "syncCron": null}),
    ] {
        let response: ClickPipeBigQueryPipeSettingsResponse =
            serde_json::from_value(value).unwrap();
        assert_eq!(response.sync_cron, None);
        let request = ClickPipeBigQueryPipeSettings::try_from(response).unwrap();
        assert_eq!(request.sync_cron, None);
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({"replicationMode": "cdc"})
        );
    }
}

#[test]
fn bigquery_replication_modes_cover_cdc_and_preserve_future_values() {
    for (wire, expected) in [
        (
            "snapshot",
            ClickPipeBigQueryPipeSettingsReplicationmode::Snapshot,
        ),
        ("cdc", ClickPipeBigQueryPipeSettingsReplicationmode::Cdc),
        (
            "cdc_only",
            ClickPipeBigQueryPipeSettingsReplicationmode::CdcOnly,
        ),
        (
            "future",
            ClickPipeBigQueryPipeSettingsReplicationmode::Unknown("future".into()),
        ),
    ] {
        let parsed: ClickPipeBigQueryPipeSettingsReplicationmode =
            serde_json::from_value(serde_json::json!(wire)).unwrap();
        assert_eq!(parsed, expected);
        assert_eq!(parsed.to_string(), wire);
        assert_eq!(
            serde_json::to_value(parsed).unwrap(),
            serde_json::json!(wire)
        );
    }
    assert_eq!(
        ClickPipeBigQueryPipeSettingsReplicationmode::VALUES,
        &["snapshot", "cdc", "cdc_only"]
    );
}

// `object_storage_max_file_size` can exceed `i32::MAX` (up to 536_870_912_000).
#[test]
fn click_pipe_settings_object_storage_max_file_size_round_trips() {
    let put = ClickPipeSettingsPutRequest {
        object_storage_max_file_size: Some(536_870_912_000),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&put).unwrap(),
        serde_json::json!({ "object_storage_max_file_size": 536_870_912_000_i64 })
    );
    let create = ClickPipeSettings {
        object_storage_max_file_size: Some(1_048_576),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_value(&create).unwrap(),
        serde_json::json!({ "object_storage_max_file_size": 1_048_576 })
    );
    for empty in [
        serde_json::to_value(ClickPipeSettingsPutRequest::default()).unwrap(),
        serde_json::to_value(ClickPipeSettings::default()).unwrap(),
    ] {
        assert!(empty.get("object_storage_max_file_size").is_none());
    }

    let present: ClickPipeSettingsResponse =
        serde_json::from_str(r#"{"object_storage_max_file_size": 536870912000}"#).unwrap();
    assert_eq!(present.object_storage_max_file_size, Some(536_870_912_000));
    let missing: ClickPipeSettingsResponse = serde_json::from_str("{}").unwrap();
    let nulled: ClickPipeSettingsResponse =
        serde_json::from_str(r#"{"object_storage_max_file_size": null}"#).unwrap();
    assert_eq!(missing.object_storage_max_file_size, None);
    assert_eq!(nulled.object_storage_max_file_size, None);
}

#[test]
fn click_pipe_object_storage_skip_first_lines_round_trips() {
    let source = ClickPipePostObjectStorageSource {
        url: "https://bucket.s3.amazonaws.com/events/*.tsv".to_string(),
        format: ClickPipePostObjectStorageSourceFormat::TabSeparatedWithNames,
        skip_first_lines: Some(2),
        access_key: None,
        authentication: None,
        azure_container_name: None,
        compression: None,
        connection_string: None,
        delimiter: None,
        iam_role: None,
        is_continuous: None,
        path: None,
        queue_url: None,
        service_account_key: None,
        skip_initial_load: None,
        start_after: None,
        r#type: ClickPipePostObjectStorageSourceType::S3,
    };
    assert_eq!(serde_json::to_value(&source).unwrap()["skipFirstLines"], 2);
    let json = serde_json::to_value(ClickPipePostObjectStorageSource {
        access_key: None,
        authentication: None,
        azure_container_name: None,
        compression: None,
        connection_string: None,
        delimiter: None,
        format: ClickPipePostObjectStorageSourceFormat::JSONEachRow,
        iam_role: None,
        is_continuous: None,
        path: None,
        queue_url: None,
        service_account_key: None,
        skip_first_lines: None,
        skip_initial_load: None,
        start_after: None,
        r#type: ClickPipePostObjectStorageSourceType::S3,
        url: String::new(),
    })
    .unwrap();
    assert!(json.get("skipFirstLines").is_none());

    let present: ClickPipeObjectStorageSource =
        serde_json::from_str(r#"{"skipFirstLines": 1}"#).unwrap();
    assert_eq!(present.skip_first_lines, Some(1));
    let missing: ClickPipeObjectStorageSource = serde_json::from_str("{}").unwrap();
    let nulled: ClickPipeObjectStorageSource =
        serde_json::from_str(r#"{"skipFirstLines": null}"#).unwrap();
    assert_eq!(missing.skip_first_lines, None);
    assert_eq!(nulled.skip_first_lines, None);
}

#[test]
fn clickpipe_scaling_new_sends_each_argument_under_its_wire_name() {
    let scaling = ClickPipeScaling::new(2, 500, 1.5);
    assert_eq!(
        serde_json::to_value(&scaling).unwrap(),
        serde_json::json!({"replicas": 2, "replicaCpuMillicores": 500, "replicaMemoryGb": 1.5})
    );
}

#[test]
fn cdc_pipe_settings_send_use_json_native_format_only_when_set() {
    let postgres = ClickPipePostgresPipeSettings {
        allow_nullable_columns: false,
        delete_on_merge: false,
        enable_failover_slots: false,
        initial_load_parallelism: None,
        publication_name: None,
        pull_batch_size: None,
        replication_mode: ClickPipePostgresPipeSettingsReplicationmode::Cdc,
        replication_slot_name: None,
        snapshot_num_rows_per_partition: None,
        snapshot_number_of_parallel_tables: None,
        sync_interval_seconds: None,
        use_json_native_format: None,
    };
    let unset = serde_json::to_value(&postgres).unwrap();
    assert!(unset.get("useJsonNativeFormat").is_none());
    let set = serde_json::to_value(ClickPipePostgresPipeSettings {
        use_json_native_format: Some(true),
        ..postgres
    })
    .unwrap();
    assert_eq!(set["useJsonNativeFormat"], serde_json::json!(true));

    let mysql = ClickPipeMySQLPipeSettings {
        allow_nullable_columns: None,
        delete_on_merge: None,
        initial_load_parallelism: None,
        pull_batch_size: None,
        replication_mechanism: None,
        replication_mode: ClickPipeMySQLPipeSettingsReplicationmode::Cdc,
        snapshot_num_rows_per_partition: None,
        snapshot_number_of_parallel_tables: None,
        sync_interval_seconds: None,
        use_compression: None,
        use_json_native_format: Some(false),
    };
    assert_eq!(
        serde_json::to_value(&mysql).unwrap()["useJsonNativeFormat"],
        serde_json::json!(false)
    );
}

#[test]
fn cdc_pipe_settings_responses_read_use_json_native_format() {
    let postgres: ClickPipePostgresPipeSettingsResponse =
        serde_json::from_value(serde_json::json!({"useJsonNativeFormat": true})).unwrap();
    assert_eq!(postgres.use_json_native_format, Some(true));
    let mysql: ClickPipeMySQLPipeSettingsResponse =
        serde_json::from_value(serde_json::json!({"useJsonNativeFormat": null})).unwrap();
    assert_eq!(mysql.use_json_native_format, None);
}

#[test]
fn clickpipe_patch_sources_resync_and_postgres_auth() {
    let pg: ClickPipePatchPostgresSource = serde_json::from_value(serde_json::json!({
        "authentication": "IAM_ROLE",
        "iamRole": "arn:aws:iam::123456789012:role/pg-pipe",
        "tableMappingsToResync": [{
            "excludedColumns": [],
            "partitionByExpr": "",
            "partitionKey": "",
            "sortingKeys": ["id"],
            "sourceSchemaName": "public",
            "sourceTable": "orders",
            "targetTable": "orders",
            "tableEngine": "ReplacingMergeTree",
            "useCustomSortingKey": false
        }]
    }))
    .unwrap();
    assert_eq!(
        pg.authentication,
        Some(ClickPipePatchPostgresSourceAuthentication::IAM_ROLE)
    );
    assert_eq!(pg.authentication.as_ref().unwrap().to_string(), "IAM_ROLE");
    assert_eq!(
        pg.iam_role.as_deref(),
        Some("arn:aws:iam::123456789012:role/pg-pipe")
    );
    assert_eq!(pg.table_mappings_to_resync.as_ref().unwrap().len(), 1);
    assert_eq!(
        serde_json::to_value(ClickPipePatchPostgresSource::default()).unwrap(),
        serde_json::json!({})
    );

    let mysql: ClickPipePatchMySQLSource = serde_json::from_value(serde_json::json!({
        "tableMappingsToResync": [{
            "sourceSchemaName": "shop",
            "sourceTable": "items",
            "targetTable": "items"
        }]
    }))
    .unwrap();
    assert_eq!(mysql.table_mappings_to_resync.as_ref().unwrap().len(), 1);

    let mongo: ClickPipePatchMongoDBSource = serde_json::from_value(serde_json::json!({
        "tableMappingsToResync": [{
            "sourceDatabaseName": "mydb",
            "sourceCollection": "users",
            "targetTable": "mydb_users",
            "tableEngine": "ReplacingMergeTree",
            "structuredIngestion": {
                "enabled": true,
                "reinferColumns": true,
                "excludedColumns": ["internal_notes"]
            }
        }]
    }))
    .unwrap();
    let resync = &mongo.table_mappings_to_resync.as_ref().unwrap()[0];
    assert_eq!(resync.source_database_name, "mydb");
    assert_eq!(resync.source_collection, "users");
    assert_eq!(resync.target_table, "mydb_users");
    assert_eq!(
        resync.table_engine,
        Some(ClickPipeMongoDBPipeResyncTableMappingTableengine::ReplacingMergeTree)
    );
    let structured = resync.structured_ingestion.as_ref().unwrap();
    assert!(structured.enabled);
    assert_eq!(structured.reinfer_columns, Some(true));

    // Request strictness: missing required fields fail deserialization.
    assert!(
        serde_json::from_value::<ClickPipeMongoDBPipeResyncTableMapping>(
            serde_json::json!({"sourceDatabaseName": "mydb", "sourceCollection": "users"})
        )
        .is_err()
    );
    assert!(
        serde_json::from_value::<ClickPipeMongoDBResyncStructuredIngestion>(
            serde_json::json!({"reinferColumns": true})
        )
        .is_err()
    );

    // Object storage PUBLIC auth variant round-trips.
    let raw = r#""PUBLIC""#;
    let post: ClickPipePostObjectStorageSourceAuthentication = serde_json::from_str(raw).unwrap();
    assert_eq!(post, ClickPipePostObjectStorageSourceAuthentication::PUBLIC);
    assert_eq!(post.to_string(), "PUBLIC");
    let patch: ClickPipePatchObjectStorageSourceAuthentication = serde_json::from_str(raw).unwrap();
    assert_eq!(
        patch,
        ClickPipePatchObjectStorageSourceAuthentication::PUBLIC
    );
    let resp: ClickPipeObjectStorageSourceAuthentication = serde_json::from_str(raw).unwrap();
    assert_eq!(resp, ClickPipeObjectStorageSourceAuthentication::PUBLIC);
}
