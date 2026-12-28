use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::config::{config_source_label, deserialize_strict_config, read_config_value};
use crate::cloud::output::print_human;
use crate::cloud::shared::resolve_org_id;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KafkaPatchCredentialKind {
    Plain,
    IamUser,
    AzureEventHub,
    MutualTls,
}

fn parse_kafka_patch_credentials(
    credentials: &serde_json::Value,
    source: &str,
) -> CloudResult<KafkaPatchCredentialKind> {
    use clickhouse_cloud_api::models::{AzureEventHub, MskIamUser, MutualTLS, PLAIN};

    let variants = [
        (
            KafkaPatchCredentialKind::Plain,
            deserialize_strict_config::<PLAIN>(credentials.clone(), source).is_ok(),
        ),
        (
            KafkaPatchCredentialKind::IamUser,
            deserialize_strict_config::<MskIamUser>(credentials.clone(), source).is_ok(),
        ),
        (
            KafkaPatchCredentialKind::AzureEventHub,
            deserialize_strict_config::<AzureEventHub>(credentials.clone(), source).is_ok(),
        ),
        (
            KafkaPatchCredentialKind::MutualTls,
            deserialize_strict_config::<MutualTLS>(credentials.clone(), source).is_ok(),
        ),
    ];
    let mut matches = variants
        .into_iter()
        .filter_map(|(kind, matched)| matched.then_some(kind));
    match (matches.next(), matches.next()) {
        (Some(kind), None) => Ok(kind),
        _ => Err(CloudError::usage(format!(
            "invalid request body in config {source}: `source.kafka.credentials` must be exactly one supported credential object"
        ))),
    }
}

fn invalid_kafka_patch_auth(config_source: &str, message: &str) -> CloudError {
    CloudError::usage(format!(
        "invalid request body in config {config_source}: {message}"
    ))
}

fn require_patch_object_fields(
    value: &serde_json::Value,
    path: &str,
    fields: &[&str],
    config_source: &str,
) -> CloudResult<()> {
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    let missing = fields
        .iter()
        .filter(|field| !object.contains_key(**field))
        .copied()
        .collect::<Vec<_>>();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: `{path}` is missing required field{} {}",
            if missing.len() == 1 { "" } else { "s" },
            missing
                .iter()
                .map(|field| format!("`{field}`"))
                .collect::<Vec<_>>()
                .join(", ")
        )))
    }
}

fn validate_clickpipe_patch_required_fields(
    value: &serde_json::Value,
    config_source: &str,
) -> CloudResult<()> {
    let Some(source) = value.get("source").and_then(serde_json::Value::as_object) else {
        return Ok(());
    };

    if source.contains_key("bigquery") {
        return Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: `source.bigquery` cannot be updated by the ClickPipes API"
        )));
    }

    if let Some(mysql) = source.get("mysql") {
        require_patch_object_fields(mysql, "source.mysql", &["host", "port"], config_source)?;
        if let Some(mappings) = mysql
            .get("tableMappingsToRemove")
            .and_then(serde_json::Value::as_array)
        {
            for mapping in mappings {
                require_patch_object_fields(
                    mapping,
                    "source.mysql.tableMappingsToRemove[]",
                    &["sourceSchemaName", "sourceTable", "targetTable"],
                    config_source,
                )?;
            }
        }
    }

    if let Some(mongodb) = source.get("mongodb") {
        require_patch_object_fields(
            mongodb,
            "source.mongodb",
            &["uri", "readPreference"],
            config_source,
        )?;
        if let Some(mappings) = mongodb
            .get("tableMappingsToRemove")
            .and_then(serde_json::Value::as_array)
        {
            for mapping in mappings {
                require_patch_object_fields(
                    mapping,
                    "source.mongodb.tableMappingsToRemove[]",
                    &["sourceDatabaseName", "sourceCollection", "targetTable"],
                    config_source,
                )?;
            }
        }
    }

    if let Some(pubsub) = source.get("pubsub") {
        require_patch_object_fields(pubsub, "source.pubsub", &["authentication"], config_source)?;
    }

    Ok(())
}

fn validate_clickpipe_patch_source(
    patch: &clickhouse_cloud_api::models::ClickPipePatchSource,
    config_source: &str,
) -> CloudResult<()> {
    use clickhouse_cloud_api::models::{
        ClickPipeMongoDBPipeResyncTableMappingTableengine as MongoResyncEngine,
        ClickPipeMongoDBPipeTableMappingTableengine as MongoAddEngine,
        ClickPipeMySQLPipeTableMappingTableengine as MySqlAddEngine,
        ClickPipePatchKafkaSourceAuthentication as KafkaAuth,
        ClickPipePatchKinesisSourceAuthentication as KinesisAuth,
        ClickPipePatchMongoDBPipeRemoveTableMappingTableengine as MongoRemoveEngine,
        ClickPipePatchMongoDBSourceReadpreference as MongoReadPreference,
        ClickPipePatchMySQLPipeRemoveTableMappingTableengine as MySqlRemoveEngine,
        ClickPipePatchMySQLSourceAuthentication as MySqlAuth,
        ClickPipePatchObjectStorageSourceAuthentication as ObjectStorageAuth,
        ClickPipePatchPostgresPipeRemoveTableMappingTableengine as PostgresRemoveEngine,
        ClickPipePatchPostgresSourceAuthentication as PostgresAuth,
        ClickPipePatchPubSubSourceAuthentication as PubSubAuth,
        ClickPipePostgresPipeTableMappingTableengine as PostgresAddEngine,
    };

    let selected_sources = [
        patch.kafka.is_some(),
        patch.kinesis.is_some(),
        patch.object_storage.is_some(),
        patch.pubsub.is_some(),
        patch.postgres.is_some(),
        patch.mysql.is_some(),
        patch.mongodb.is_some(),
    ]
    .into_iter()
    .filter(|selected| *selected)
    .count();
    if selected_sources > 1 {
        return Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: `source` can update at most one provider"
        )));
    }

    if let Some(source) = &patch.kafka {
        if let Some(KafkaAuth::Unknown(value)) = &source.authentication {
            return Err(CloudError::usage(format!(
                "invalid request body in config {config_source}: unknown `source.kafka.authentication` value `{value}`"
            )));
        }
        let credentials = source
            .credentials
            .as_ref()
            .map(|credentials| parse_kafka_patch_credentials(credentials, config_source))
            .transpose()?;
        match source.authentication.as_ref() {
            None => {}
            Some(KafkaAuth::PLAIN) => {
                if credentials.is_some_and(|kind| {
                    !matches!(
                        kind,
                        KafkaPatchCredentialKind::Plain | KafkaPatchCredentialKind::AzureEventHub
                    )
                }) || source.iam_role.is_some()
                {
                    return Err(invalid_kafka_patch_auth(
                        config_source,
                        "PLAIN authentication accepts only username/password or Event Hubs credentials",
                    ));
                }
            }
            Some(KafkaAuth::SCRAM_SHA_256 | KafkaAuth::SCRAM_SHA_512) => {
                if credentials.is_some_and(|kind| kind != KafkaPatchCredentialKind::Plain)
                    || source.iam_role.is_some()
                {
                    return Err(invalid_kafka_patch_auth(
                        config_source,
                        "SCRAM authentication accepts only username/password credentials",
                    ));
                }
            }
            Some(KafkaAuth::IAM_USER) => {
                if credentials.is_some_and(|kind| kind != KafkaPatchCredentialKind::IamUser)
                    || source.iam_role.is_some()
                {
                    return Err(invalid_kafka_patch_auth(
                        config_source,
                        "IAM_USER authentication accepts only access-key credentials",
                    ));
                }
            }
            Some(KafkaAuth::IAM_ROLE) => {
                if source.iam_role.is_none() || credentials.is_some() {
                    return Err(invalid_kafka_patch_auth(
                        config_source,
                        "IAM_ROLE authentication requires `iamRole` and no `credentials`",
                    ));
                }
            }
            Some(KafkaAuth::MUTUAL_TLS) => {
                if credentials.is_some_and(|kind| kind != KafkaPatchCredentialKind::MutualTls)
                    || source.iam_role.is_some()
                {
                    return Err(invalid_kafka_patch_auth(
                        config_source,
                        "MUTUAL_TLS authentication accepts only certificate/private-key credentials",
                    ));
                }
            }
            Some(KafkaAuth::ServiceAccountWorkloadIdentity) => {
                if source.iam_role.is_some() || credentials.is_some() {
                    return Err(invalid_kafka_patch_auth(
                        config_source,
                        "SERVICE_ACCOUNT_WORKLOAD_IDENTITY accepts neither `iamRole` nor `credentials`",
                    ));
                }
            }
            Some(KafkaAuth::Unknown(_)) => unreachable!("unknown authentication rejected above"),
        }
    }

    if let Some(source) = &patch.kinesis
        && let Some(KinesisAuth::Unknown(value)) = &source.authentication
    {
        return Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: unknown `source.kinesis.authentication` value `{value}`"
        )));
    }

    if let Some(source) = &patch.object_storage
        && let Some(ObjectStorageAuth::Unknown(value)) = &source.authentication
    {
        return Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: unknown `source.objectStorage.authentication` value `{value}`"
        )));
    }

    if let Some(source) = &patch.pubsub
        && let Some(PubSubAuth::Unknown(value)) = &source.authentication
    {
        return Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: unknown `source.pubsub.authentication` value `{value}`"
        )));
    }

    if let Some(source) = &patch.postgres {
        validate_clickpipe_patch_port(source.port, "source.postgres.port", config_source)?;
        match source.authentication.as_ref() {
            None => {}
            Some(PostgresAuth::Basic) => {
                if source.iam_role.is_some() {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: `source.postgres.authentication` value `basic` cannot be combined with `source.postgres.iamRole`"
                    )));
                }
                if source
                    .credentials
                    .as_ref()
                    .is_none_or(|credentials| credentials.password.is_empty())
                {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: `source.postgres.authentication` value `basic` requires `source.postgres.credentials` with a non-empty `password`"
                    )));
                }
            }
            Some(PostgresAuth::IAM_ROLE) => {
                if source
                    .iam_role
                    .as_deref()
                    .is_none_or(|role| role.trim().is_empty())
                    || source.credentials.is_some()
                {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: `source.postgres.authentication` value `IAM_ROLE` requires non-empty `source.postgres.iamRole` and no `source.postgres.credentials`"
                    )));
                }
            }
            Some(PostgresAuth::ServiceAccountWorkloadIdentity) => {
                if source.iam_role.is_some()
                    || source
                        .credentials
                        .as_ref()
                        .is_some_and(|credentials| !credentials.password.is_empty())
                {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: `source.postgres.authentication` value `SERVICE_ACCOUNT_WORKLOAD_IDENTITY` cannot be combined with `source.postgres.iamRole` or a `source.postgres.credentials.password`"
                    )));
                }
            }
            Some(PostgresAuth::Unknown(value)) => {
                return Err(CloudError::usage(format!(
                    "invalid request body in config {config_source}: unknown `source.postgres.authentication` value `{value}`"
                )));
            }
        }
        if let Some(mappings) = &source.table_mappings_to_add {
            for mapping in mappings {
                if let PostgresAddEngine::Unknown(value) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.postgres.tableMappingsToAdd[].tableEngine` value `{value}`"
                    )));
                }
            }
        }
        if let Some(mappings) = &source.table_mappings_to_remove {
            for mapping in mappings {
                if let Some(PostgresRemoveEngine::Unknown(value)) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.postgres.tableMappingsToRemove[].tableEngine` value `{value}`"
                    )));
                }
            }
        }
        if let Some(mappings) = &source.table_mappings_to_resync {
            for mapping in mappings {
                if let PostgresAddEngine::Unknown(value) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.postgres.tableMappingsToResync[].tableEngine` value `{value}`"
                    )));
                }
            }
        }
    }

    if let Some(source) = &patch.mysql {
        validate_clickpipe_patch_port(source.port, "source.mysql.port", config_source)?;
        if let Some(MySqlAuth::Unknown(value)) = &source.authentication {
            return Err(CloudError::usage(format!(
                "invalid request body in config {config_source}: unknown `source.mysql.authentication` value `{value}`"
            )));
        }
        if let Some(mappings) = &source.table_mappings_to_add {
            for mapping in mappings {
                if let Some(MySqlAddEngine::Unknown(value)) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.mysql.tableMappingsToAdd[].tableEngine` value `{value}`"
                    )));
                }
            }
        }
        if let Some(mappings) = &source.table_mappings_to_remove {
            for mapping in mappings {
                if let Some(MySqlRemoveEngine::Unknown(value)) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.mysql.tableMappingsToRemove[].tableEngine` value `{value}`"
                    )));
                }
            }
        }
        if let Some(mappings) = &source.table_mappings_to_resync {
            for mapping in mappings {
                if let Some(MySqlAddEngine::Unknown(value)) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.mysql.tableMappingsToResync[].tableEngine` value `{value}`"
                    )));
                }
            }
        }
    }

    if let Some(source) = &patch.mongodb {
        if let Some(MongoReadPreference::Unknown(value)) = &source.read_preference {
            return Err(CloudError::usage(format!(
                "invalid request body in config {config_source}: unknown `source.mongodb.readPreference` value `{value}`"
            )));
        }
        // The library types MongoDB `authentication` as a string; the spec allows
        // `basic` and `IAM_ROLE` (DocumentDB only).
        match source.authentication.as_deref() {
            None => {}
            Some("basic") => {
                if source.iam_role.is_some() {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: `source.mongodb.authentication` value `basic` cannot be combined with `source.mongodb.iamRole`"
                    )));
                }
                if source
                    .credentials
                    .as_ref()
                    .is_none_or(|credentials| credentials.password.is_empty())
                {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: `source.mongodb.authentication` value `basic` requires `source.mongodb.credentials` with a non-empty `password`"
                    )));
                }
            }
            Some("IAM_ROLE") => {
                if source.iam_role.as_deref().is_none_or(str::is_empty)
                    || source.credentials.is_some()
                {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: `source.mongodb.authentication` value `IAM_ROLE` requires non-empty `source.mongodb.iamRole` and no `source.mongodb.credentials`"
                    )));
                }
            }
            Some(value) => {
                return Err(CloudError::usage(format!(
                    "invalid request body in config {config_source}: unknown `source.mongodb.authentication` value `{value}`"
                )));
            }
        }
        if let Some(mappings) = &source.table_mappings_to_add {
            for mapping in mappings {
                if let Some(MongoAddEngine::Unknown(value)) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.mongodb.tableMappingsToAdd[].tableEngine` value `{value}`"
                    )));
                }
            }
        }
        if let Some(mappings) = &source.table_mappings_to_remove {
            for mapping in mappings {
                if let Some(MongoRemoveEngine::Unknown(value)) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.mongodb.tableMappingsToRemove[].tableEngine` value `{value}`"
                    )));
                }
            }
        }
        if let Some(mappings) = &source.table_mappings_to_resync {
            for mapping in mappings {
                if let Some(MongoResyncEngine::Unknown(value)) = &mapping.table_engine {
                    return Err(CloudError::usage(format!(
                        "invalid request body in config {config_source}: unknown `source.mongodb.tableMappingsToResync[].tableEngine` value `{value}`"
                    )));
                }
                if let Some(structured) = &mapping.structured_ingestion {
                    if structured.reinfer_columns == Some(true) && structured.columns.is_some() {
                        return Err(CloudError::usage(format!(
                            "invalid request body in config {config_source}: `source.mongodb.tableMappingsToResync[].structuredIngestion.reinferColumns` cannot be set together with `columns`"
                        )));
                    }
                    if structured.enabled
                        && structured.columns.is_none()
                        && structured.reinfer_columns != Some(true)
                    {
                        return Err(CloudError::usage(format!(
                            "invalid request body in config {config_source}: `source.mongodb.tableMappingsToResync[].structuredIngestion` with `enabled: true` requires `columns` or `reinferColumns: true`"
                        )));
                    }
                }
            }
        }
    }

    Ok(())
}

fn validate_clickpipe_patch_port(
    port: Option<i64>,
    path: &str,
    config_source: &str,
) -> CloudResult<()> {
    if port.is_some_and(|port| !(1..=u16::MAX.into()).contains(&port)) {
        return Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: `{path}` must be in the range 1..=65535"
        )));
    }
    Ok(())
}

fn build_clickpipe_update_request(
    value: serde_json::Value,
    config_source: &str,
) -> CloudResult<clickhouse_cloud_api::models::ClickPipePatchRequest> {
    validate_clickpipe_patch_required_fields(&value, config_source)?;
    let request: clickhouse_cloud_api::models::ClickPipePatchRequest =
        deserialize_strict_config(value, config_source)?;
    if let Some(source) = &request.source {
        validate_clickpipe_patch_source(source, config_source)?;
    }

    // The PATCH endpoint ignores root `settings` (failing on a settings-only body
    // and silently dropping them on a mixed body), while source-level `settings`
    // (Postgres, MySQL, MongoDB) are applied.
    if request.settings.is_some() {
        return Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: root `settings` cannot be \
             changed by `clickpipe update`; use `clickpipe settings update` instead"
        )));
    }

    if request.name.is_none()
        && request.source.is_none()
        && request.destination.is_none()
        && request.field_mappings.is_none()
    {
        return Err(CloudError::usage(format!(
            "invalid request body in config {config_source}: at least one PATCH field is required"
        )));
    }

    Ok(request)
}

pub(super) async fn clickpipe_update(
    client: &CloudClient,
    service_id: &str,
    clickpipe_id: &str,
    config_file: &str,
    json: bool,
) -> CloudResult<()> {
    let config_source = config_source_label(config_file);
    let request = build_clickpipe_update_request(read_config_value(config_file)?, config_source)?;
    let org_id = resolve_org_id(client).await?;
    let clickpipe = client
        .update_clickpipe(&org_id, service_id, clickpipe_id, &request)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&clickpipe)?);
    } else {
        print_human(&clickpipe)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::clickpipes::cli::ClickPipeCommands;
    use crate::cloud::clickpipes::test_support::{assert_names, assert_rejected, parse_clickpipe};

    #[test]
    fn primary_json_file_argument_contract() {
        crate::cloud::config::assert_primary_json_input(
            &[
                "cloud",
                "clickpipe",
                "update",
                "--clickhouse",
                "svc-1",
                "--clickpipe",
                "pipe-1",
            ],
            "config_file",
            &["config-file"],
        );
    }

    #[test]
    fn clickpipe_update_parses_file_and_stdin_paths() {
        for config_file in ["patch.json", "-"] {
            let ClickPipeCommands::Update {
                target,
                config_file: parsed_file,
            } = parse_clickpipe(&[
                "update",
                "--clickhouse",
                "svc-1",
                "--clickpipe",
                "pipe-1",
                "--file",
                config_file,
                "--org",
                "org-1",
            ])
            else {
                panic!("expected clickpipe update");
            };
            assert_eq!(target.service.clickhouse.as_deref(), Some("svc-1"));
            assert_eq!(target.clickpipe, "pipe-1");
            assert_eq!(parsed_file, config_file);
        }
        assert_rejected(&["update", "--clickhouse", "svc-1", "--clickpipe", "pipe-1"]);
    }

    #[test]
    fn clickpipe_update_builder_preserves_minimal_and_full_patch_shapes() {
        let minimal = serde_json::json!({"name": ""});
        let request = build_clickpipe_update_request(minimal.clone(), "test").unwrap();
        assert_eq!(serde_json::to_value(request).unwrap(), minimal);

        let full = serde_json::json!({
            "name": "renamed",
            "destination": {
                "columns": [
                    {"name": "id", "type": "UInt64"},
                    {"name": "payload", "type": "String"}
                ]
            },
            "fieldMappings": [
                {"sourceField": "event_id", "destinationField": "id"}
            ],
            "source": {
                "mysql": {
                    "authentication": "basic",
                    "credentials": {"username": "rotated", "password": "secret"},
                    "host": "mysql.example.com",
                    "port": 3306,
                    "tlsHost": "mysql-tls.example.com",
                    "caCertificate": "certificate",
                    "disableTls": false,
                    "skipBinlogRetentionCheck": true,
                    "skipCertVerification": false,
                    "serverId": 0,
                    "settings": {
                        "syncIntervalSeconds": 0,
                        "pullBatchSize": 0,
                        "useCompression": false
                    },
                    "tableMappingsToAdd": [{
                        "sourceSchemaName": "sales",
                        "sourceTable": "orders",
                        "targetTable": "orders_v2",
                        "excludedColumns": [],
                        "useCustomSortingKey": false,
                        "sortingKeys": [],
                        "tableEngine": "ReplacingMergeTree",
                        "partitionKey": "id",
                        "partitionByExpr": "toYYYYMM(created_at)"
                    }],
                    "tableMappingsToRemove": [{
                        "sourceSchemaName": "sales",
                        "sourceTable": "old_orders",
                        "targetTable": "old_orders",
                        "tableEngine": "MergeTree",
                        "partitionKey": "id",
                        "partitionByExpr": "toYYYYMM(created_at)"
                    }]
                },
                "validateSamples": false
            }
        });
        let request = build_clickpipe_update_request(full.clone(), "test").unwrap();
        assert_eq!(serde_json::to_value(request).unwrap(), full);

        for partial in [
            serde_json::json!({"source": {"kafka": {"caCertificate": "new-ca"}}}),
            serde_json::json!({"source": {"kafka": {
                "authentication": "IAM_ROLE",
                "iamRole": "arn:aws:iam::123456789012:role/clickpipe"
            }}}),
            serde_json::json!({"source": {"kafka": {
                "authentication": "SERVICE_ACCOUNT_WORKLOAD_IDENTITY"
            }}}),
            serde_json::json!({"source": {"postgres": {
                "host": "postgres.example.com"
            }}}),
        ] {
            let request = build_clickpipe_update_request(partial.clone(), "test").unwrap();
            assert_eq!(
                serde_json::to_value(request).unwrap(),
                partial,
                "omitted PATCH fields must remain absent"
            );
        }

        for value in [true, false] {
            let patch = serde_json::json!({"source": {"mysql": {
                "host": "mysql.example.com",
                "port": 3306,
                "skipBinlogRetentionCheck": value
            }}});
            let request = build_clickpipe_update_request(patch.clone(), "test").unwrap();
            assert_eq!(
                request
                    .source
                    .as_ref()
                    .and_then(|source| source.mysql.as_ref())
                    .and_then(|mysql| mysql.skip_binlog_retention_check),
                Some(value)
            );
            assert_eq!(serde_json::to_value(request).unwrap(), patch);
        }

        let null_retention = serde_json::json!({"source": {"mysql": {
            "host": "mysql.example.com",
            "port": 3306,
            "skipBinlogRetentionCheck": null
        }}});
        let request = build_clickpipe_update_request(null_retention, "test").unwrap();
        assert_eq!(
            request
                .source
                .as_ref()
                .and_then(|source| source.mysql.as_ref())
                .and_then(|mysql| mysql.skip_binlog_retention_check),
            None
        );
        let serialized = serde_json::to_value(request).unwrap();
        assert!(
            serialized["source"]["mysql"]
                .get("skipBinlogRetentionCheck")
                .is_none()
        );
    }

    #[test]
    fn clickpipe_update_builder_round_trips_every_source_variant() {
        for patch in [
            serde_json::json!({
                "source": {
                    "kafka": {
                        "authentication": "MUTUAL_TLS",
                        "caCertificate": "ca",
                        "credentials": {"certificate": "cert", "privateKey": "key"},
                        "reversePrivateEndpointIds": []
                    },
                    "validateSamples": false
                }
            }),
            serde_json::json!({"source": {
                "kinesis": {
                    "authentication": "IAM_USER",
                    "accessKey": {"accessKeyId": "key-id", "secretKey": "secret"}
                },
                "validateSamples": true
            }}),
            serde_json::json!({"source": {
                "objectStorage": {
                    "authentication": "SERVICE_ACCOUNT",
                    "serviceAccountKey": "base64-key"
                },
                "validateSamples": false
            }}),
            serde_json::json!({"source": {
                "objectStorage": {
                    "authentication": "IAM_USER",
                    "accessKey": {"accessKeyId": "key-id", "secretKey": "secret"}
                }
            }}),
            serde_json::json!({"source": {
                "objectStorage": {
                    "authentication": "IAM_ROLE",
                    "iamRole": "arn:aws:iam::123456789012:role/clickpipe"
                }
            }}),
            serde_json::json!({"source": {
                "objectStorage": {
                    "authentication": "CONNECTION_STRING",
                    "connectionString": "DefaultEndpointsProtocol=https;AccountName=account"
                }
            }}),
            serde_json::json!({"source": {
                "pubsub": {
                    "authentication": "SERVICE_ACCOUNT",
                    "ackDeadline": 10,
                    "serviceAccountKey": {"serviceAccountFile": "base64-key"}
                },
                "validateSamples": true
            }}),
            serde_json::json!({"source": {
                "postgres": {
                    "credentials": {"username": "rotated", "password": "secret"},
                    "host": "postgres.example.com",
                    "port": 5432,
                    "database": "source_db",
                    "disableTls": false,
                    "skipCertVerification": false,
                    "settings": {"syncIntervalSeconds": 0, "pullBatchSize": 0},
                    "tableMappingsToAdd": [{
                        "sourceSchemaName": "public",
                        "sourceTable": "events",
                        "targetTable": "events",
                        "excludedColumns": [],
                        "useCustomSortingKey": false,
                        "sortingKeys": [],
                        "tableEngine": "ReplacingMergeTree",
                        "partitionKey": "id",
                        "partitionByExpr": "toYYYYMM(ts)"
                    }],
                    "tableMappingsToRemove": [{
                        "sourceSchemaName": "public",
                        "sourceTable": "old_events",
                        "targetTable": "old_events"
                    }]
                },
                "validateSamples": false
            }}),
            serde_json::json!({"source": {
                "mongodb": {
                    "credentials": {"username": "rotated", "password": "secret"},
                    "uri": "mongodb+srv://mongo.example/source",
                    "readPreference": "secondaryPreferred",
                    "disableTls": false,
                    "skipCertVerification": false,
                    "settings": {"syncIntervalSeconds": 0, "pullBatchSize": 0},
                    "tableMappingsToAdd": [],
                    "tableMappingsToRemove": [{
                        "sourceDatabaseName": "source",
                        "sourceCollection": "old_events",
                        "targetTable": "old_events",
                        "tableEngine": "Null"
                    }]
                },
                "validateSamples": false
            }}),
        ] {
            let request = build_clickpipe_update_request(patch.clone(), "test").unwrap();
            assert_eq!(serde_json::to_value(request).unwrap(), patch);
        }
    }

    #[test]
    fn clickpipe_update_builder_validates_typed_database_source_ports() {
        for provider in ["mysql", "postgres"] {
            for port in [1, 65535] {
                let patch = serde_json::json!({"source": {
                    (provider): {"host": "db.example.com", "port": port}
                }});
                let request = build_clickpipe_update_request(patch.clone(), "test").unwrap();
                assert_eq!(serde_json::to_value(request).unwrap(), patch);
            }

            for port in [-1, 0, 65536] {
                let patch = serde_json::json!({"source": {
                    (provider): {"host": "db.example.com", "port": port}
                }});
                let error = build_clickpipe_update_request(patch, "patch.json").unwrap_err();
                assert_names(
                    &error.message,
                    &[
                        "patch.json",
                        &format!("`source.{provider}.port`"),
                        "1..=65535",
                    ],
                );
            }
        }

        let omitted = serde_json::json!({"source": {
            "postgres": {"host": "db.example.com"}
        }});
        let request = build_clickpipe_update_request(omitted.clone(), "test").unwrap();
        assert_eq!(serde_json::to_value(request).unwrap(), omitted);
    }

    #[test]
    fn clickpipe_update_builder_reports_bigquery_as_an_unsupported_source() {
        let error = build_clickpipe_update_request(
            serde_json::json!({"source": {
                "bigquery": {},
                "validateSamples": false
            }}),
            "test",
        )
        .unwrap_err();
        assert_names(&error.message, &["`source.bigquery`"]);
        assert!(!error.message.contains(".?."), "{error}");
        // Pre-deserialization specifically rejects `source.bigquery` while
        // leaving other unknown source keys to serde.
        assert!(
            validate_clickpipe_patch_required_fields(
                &serde_json::json!({"source": {"bigquery": {}}}),
                "test"
            )
            .is_err()
        );
        assert!(
            validate_clickpipe_patch_required_fields(
                &serde_json::json!({"source": {"warehouse": {}}}),
                "test"
            )
            .is_ok()
        );

        let unknown = build_clickpipe_update_request(
            serde_json::json!({"source": {"kafka": {"unknownOption": true}}}),
            crate::cloud::config::config_source_label("-"),
        )
        .unwrap_err();
        assert_names(
            &unknown.message,
            &[
                crate::cloud::config::config_source_label("-"),
                "`source.kafka.unknownOption`",
            ],
        );
        assert!(!unknown.message.contains(".?"), "{unknown}");
    }

    #[test]
    fn clickpipe_update_builder_rejects_noop_unknowns_and_invalid_sources() {
        for invalid in [
            serde_json::json!({}),
            serde_json::json!({"bigquery": {}}),
            serde_json::json!({"destination": {}}),
            serde_json::json!({"fieldMappings": [{"sourceFiled": "id", "destinationField": "id"}]}),
            serde_json::json!({"source": {
                "kinesis": {"authentication": "FUTURE_AUTH"},
                "validateSamples": false
            }}),
            serde_json::json!({"source": {
                "mongodb": {
                    "uri": "mongodb://example/db",
                    "readPreference": "futurePreference"
                },
                "validateSamples": false
            }}),
            serde_json::json!({"source": {
                "kafka": {
                    "credentials": {"username": "user", "password": "pw", "extra": true},
                    "reversePrivateEndpointIds": []
                },
                "validateSamples": false
            }}),
            serde_json::json!({"source": {"kafka": {
                "authentication": "PLAIN",
                "credentials": {"accessKeyId": "key", "secretKey": "secret"}
            }}}),
            serde_json::json!({"source": {"kafka": {
                "authentication": "IAM_ROLE",
                "iamRole": "arn:aws:iam::123456789012:role/clickpipe",
                "credentials": {"username": "user", "password": "secret"}
            }}}),
            serde_json::json!({"source": {"kafka": {
                "authentication": "IAM_ROLE"
            }}}),
            serde_json::json!({"source": {"kafka": {
                "authentication": "SERVICE_ACCOUNT_WORKLOAD_IDENTITY",
                "credentials": {"username": "user", "password": "secret"}
            }}}),
            serde_json::json!({"source": {"mysql": {
                "settings": {"syncIntervalSeconds": 5}
            }}}),
            serde_json::json!({"source": {"mongodb": {
                "settings": {"syncIntervalSeconds": 5}
            }}}),
            serde_json::json!({"source": {"pubsub": {
                "ackDeadline": 10
            }}}),
            serde_json::json!({"source": {
                "kinesis": {},
                "objectStorage": {},
                "validateSamples": false
            }}),
            serde_json::json!({"destination": {"colums": []}}),
            serde_json::json!({"source": {
                "kafka": {
                    "credentials": {"username": "user", "password": "pw", "token": "bad"},
                    "reversePrivateEndpointIds": []
                },
                "validateSamples": false
            }}),
            serde_json::json!({"source": {
                "mysql": {"host": "db", "port": 3306, "authentication": "future"},
                "validateSamples": false
            }}),
        ] {
            let error = build_clickpipe_update_request(invalid.clone(), "patch.json")
                .expect_err(&format!("accepted invalid patch: {invalid}"));
            assert!(error.message.contains("patch.json"), "{invalid}: {error}");
        }
    }

    #[test]
    fn clickpipe_update_builder_rejects_root_settings() {
        for patch in [
            serde_json::json!({"settings": {"streaming_max_insert_wait_ms": 0}}),
            serde_json::json!({
                "name": "renamed",
                "settings": {"object_storage_max_insert_bytes": 10_737_418_240_i64}
            }),
            serde_json::json!({"settings": {}}),
        ] {
            let error = build_clickpipe_update_request(patch.clone(), "patch.json")
                .expect_err(&format!("accepted root settings: {patch}"));
            assert_eq!(
                error.kind,
                crate::cloud::client::CloudErrorKind::Usage,
                "{patch}"
            );
            assert_names(
                &error.message,
                &["patch.json", "`settings`", "clickpipe settings update"],
            );
        }

        let request = build_clickpipe_update_request(
            serde_json::json!({"name": "renamed", "settings": null}),
            "test",
        )
        .unwrap();
        assert!(request.settings.is_none());

        let source_settings = serde_json::json!({"source": {"postgres": {
            "host": "postgres.example.com",
            "settings": {"syncIntervalSeconds": 30}
        }}});
        let request = build_clickpipe_update_request(source_settings.clone(), "test").unwrap();
        assert_eq!(serde_json::to_value(request).unwrap(), source_settings);
    }

    #[test]
    fn clickpipe_update_validates_public_auth_postgres_auth_and_resync_engines() {
        let public_patch = build_clickpipe_update_request(
            serde_json::json!({"source": {"objectStorage": {"authentication": "PUBLIC"}}}),
            "test",
        )
        .unwrap();
        assert_eq!(
            public_patch
                .source
                .unwrap()
                .object_storage
                .unwrap()
                .authentication,
            Some(clickhouse_cloud_api::models::ClickPipePatchObjectStorageSourceAuthentication::PUBLIC)
        );

        let pg_patch = build_clickpipe_update_request(
            serde_json::json!({
                "source": {
                    "postgres": {
                        "authentication": "IAM_ROLE",
                        "iamRole": "arn:aws:iam::123456789012:role/pg",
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
                    }
                }
            }),
            "test",
        )
        .unwrap();
        assert_eq!(
            pg_patch
                .source
                .unwrap()
                .postgres
                .unwrap()
                .table_mappings_to_resync
                .unwrap()
                .len(),
            1
        );

        for invalid in [
            serde_json::json!({"source": {"postgres": {"authentication": "BOGUS"}}}),
            serde_json::json!({
                "source": {
                    "mysql": {
                        "host": "db.example.com",
                        "port": 3306,
                        "tableMappingsToResync": [{
                            "sourceSchemaName": "shop",
                            "sourceTable": "items",
                            "targetTable": "items",
                            "tableEngine": "BogusEngine"
                        }]
                    }
                }
            }),
            serde_json::json!({
                "source": {
                    "mongodb": {
                        "uri": "mongodb://db.example.com:27017",
                        "readPreference": "primary",
                        "tableMappingsToResync": [{
                            "sourceDatabaseName": "mydb",
                            "sourceCollection": "users",
                            "targetTable": "users",
                            "tableEngine": "BogusEngine"
                        }]
                    }
                }
            }),
        ] {
            let err = build_clickpipe_update_request(invalid, "test").unwrap_err();
            assert_eq!(err.kind, crate::cloud::client::CloudErrorKind::Usage);
        }
    }

    #[test]
    fn clickpipe_update_validates_postgres_authentication_cross_fields() {
        for valid in [
            // Omitted authentication leaves auth unchanged (e.g. rotating iamRole alone).
            serde_json::json!({"source": {"postgres": {
                "iamRole": "arn:aws:iam::123456789012:role/pg-rotated"
            }}}),
            serde_json::json!({"source": {"postgres": {
                "authentication": "basic",
                "credentials": {"username": "pg_user", "password": "secret"}
            }}}),
            serde_json::json!({"source": {"postgres": {
                "authentication": "IAM_ROLE",
                "iamRole": "arn:aws:iam::123456789012:role/pg"
            }}}),
            serde_json::json!({"source": {"postgres": {
                "authentication": "SERVICE_ACCOUNT_WORKLOAD_IDENTITY"
            }}}),
            serde_json::json!({"source": {"postgres": {
                "authentication": "SERVICE_ACCOUNT_WORKLOAD_IDENTITY",
                "credentials": {"username": "cloudsql-iam-user", "password": ""}
            }}}),
        ] {
            let request = build_clickpipe_update_request(valid.clone(), "patch.json")
                .unwrap_or_else(|err| panic!("rejected valid postgres patch {valid}: {err}"));
            assert_eq!(serde_json::to_value(request).unwrap(), valid);
        }

        for (invalid, expected_names) in [
            (
                serde_json::json!({"source": {"postgres": {
                    "authentication": "basic",
                    "iamRole": "arn:aws:iam::123456789012:role/pg",
                    "credentials": {"username": "pg_user", "password": "secret"}
                }}}),
                &[
                    "patch.json",
                    "`source.postgres.authentication`",
                    "`basic`",
                    "`source.postgres.iamRole`",
                ][..],
            ),
            (
                serde_json::json!({"source": {"postgres": {
                    "authentication": "basic"
                }}}),
                &[
                    "patch.json",
                    "`source.postgres.authentication`",
                    "`basic`",
                    "`source.postgres.credentials`",
                    "`password`",
                ][..],
            ),
            (
                serde_json::json!({"source": {"postgres": {
                    "authentication": "basic",
                    "credentials": {"username": "pg_user", "password": ""}
                }}}),
                &[
                    "patch.json",
                    "`source.postgres.authentication`",
                    "`basic`",
                    "`source.postgres.credentials`",
                    "`password`",
                ][..],
            ),
            (
                serde_json::json!({"source": {"postgres": {
                    "authentication": "IAM_ROLE"
                }}}),
                &[
                    "patch.json",
                    "`source.postgres.authentication`",
                    "`IAM_ROLE`",
                    "`source.postgres.iamRole`",
                ][..],
            ),
            (
                serde_json::json!({"source": {"postgres": {
                    "authentication": "IAM_ROLE",
                    "iamRole": "   "
                }}}),
                &[
                    "patch.json",
                    "`source.postgres.authentication`",
                    "`IAM_ROLE`",
                    "`source.postgres.iamRole`",
                ][..],
            ),
            (
                serde_json::json!({"source": {"postgres": {
                    "authentication": "IAM_ROLE",
                    "iamRole": "arn:aws:iam::123456789012:role/pg",
                    "credentials": {"username": "pg_user", "password": "secret"}
                }}}),
                &[
                    "patch.json",
                    "`source.postgres.authentication`",
                    "`IAM_ROLE`",
                    "`source.postgres.credentials`",
                ][..],
            ),
            (
                serde_json::json!({"source": {"postgres": {
                    "authentication": "SERVICE_ACCOUNT_WORKLOAD_IDENTITY",
                    "iamRole": "arn:aws:iam::123456789012:role/pg"
                }}}),
                &[
                    "patch.json",
                    "`source.postgres.authentication`",
                    "`SERVICE_ACCOUNT_WORKLOAD_IDENTITY`",
                    "`source.postgres.iamRole`",
                ][..],
            ),
            (
                serde_json::json!({"source": {"postgres": {
                    "authentication": "SERVICE_ACCOUNT_WORKLOAD_IDENTITY",
                    "credentials": {"username": "cloudsql-iam-user", "password": "secret"}
                }}}),
                &[
                    "patch.json",
                    "`source.postgres.authentication`",
                    "`SERVICE_ACCOUNT_WORKLOAD_IDENTITY`",
                    "`source.postgres.credentials.password`",
                ][..],
            ),
        ] {
            let err = build_clickpipe_update_request(invalid.clone(), "patch.json")
                .expect_err(&format!("accepted invalid postgres auth patch: {invalid}"));
            assert_eq!(err.kind, crate::cloud::client::CloudErrorKind::Usage);
            assert_names(&err.message, expected_names);
        }
    }

    #[test]
    fn clickpipe_update_validates_mongodb_resync_structured_ingestion() {
        let mongo_patch = |structured_ingestion: serde_json::Value| {
            serde_json::json!({
                "source": {
                    "mongodb": {
                        "uri": "mongodb://db.example.com:27017",
                        "readPreference": "primary",
                        "tableMappingsToResync": [{
                            "sourceDatabaseName": "mydb",
                            "sourceCollection": "users",
                            "targetTable": "users",
                            "structuredIngestion": structured_ingestion
                        }]
                    }
                }
            })
        };

        for valid in [
            serde_json::json!({"enabled": false}),
            serde_json::json!({"enabled": false, "reinferColumns": false}),
            serde_json::json!({"enabled": true, "reinferColumns": true}),
            serde_json::json!({"enabled": true, "columns": [{"name": "amount", "type": "Float64"}]}),
            serde_json::json!({"enabled": true, "columns": [{"name": "amount", "type": "Float64"}], "reinferColumns": false}),
            serde_json::json!({"enabled": true, "columns": []}),
        ] {
            let patch = mongo_patch(valid);
            let request = build_clickpipe_update_request(patch.clone(), "patch.json")
                .unwrap_or_else(|err| panic!("rejected valid mongodb resync patch {patch}: {err}"));
            assert_eq!(serde_json::to_value(request).unwrap(), patch);
        }

        for (invalid, expected_names) in [
            (
                serde_json::json!({"enabled": true}),
                &[
                    "patch.json",
                    "`source.mongodb.tableMappingsToResync[].structuredIngestion`",
                    "`columns`",
                    "`reinferColumns: true`",
                ][..],
            ),
            (
                serde_json::json!({"enabled": true, "reinferColumns": false}),
                &[
                    "patch.json",
                    "`source.mongodb.tableMappingsToResync[].structuredIngestion`",
                    "`columns`",
                    "`reinferColumns: true`",
                ][..],
            ),
            (
                serde_json::json!({
                    "enabled": true,
                    "reinferColumns": true,
                    "columns": [{"name": "amount", "type": "Float64"}]
                }),
                &[
                    "patch.json",
                    "`source.mongodb.tableMappingsToResync[].structuredIngestion.reinferColumns`",
                    "`columns`",
                ][..],
            ),
            (
                serde_json::json!({
                    "enabled": false,
                    "reinferColumns": true,
                    "columns": []
                }),
                &[
                    "patch.json",
                    "`source.mongodb.tableMappingsToResync[].structuredIngestion.reinferColumns`",
                    "`columns`",
                ][..],
            ),
        ] {
            let patch = mongo_patch(invalid);
            let err = build_clickpipe_update_request(patch.clone(), "patch.json")
                .expect_err(&format!("accepted invalid mongodb resync patch: {patch}"));
            assert_eq!(err.kind, crate::cloud::client::CloudErrorKind::Usage);
            assert_names(&err.message, expected_names);
        }
    }

    #[test]
    fn clickpipe_update_postgres_mutual_tls_sets_and_removes_the_client_certificate() {
        let set = serde_json::json!({"source": {"postgres": {
            "mutualTls": {"certificate": "CLIENT_CERT", "privateKey": "CLIENT_KEY"}
        }}});
        let request = build_clickpipe_update_request(set.clone(), "test").unwrap();
        assert_eq!(serde_json::to_value(request).unwrap(), set);

        let remove = serde_json::json!({"source": {"postgres": {"mutualTls": null}}});
        let request = build_clickpipe_update_request(remove.clone(), "test").unwrap();
        let postgres = request.source.as_ref().unwrap().postgres.as_ref().unwrap();
        assert_eq!(postgres.mutual_tls, Some(None));
        assert_eq!(serde_json::to_value(request).unwrap(), remove);

        for incomplete in [
            serde_json::json!({"certificate": "CLIENT_CERT"}),
            serde_json::json!({"privateKey": "CLIENT_KEY"}),
            serde_json::json!({"certificate": "C", "privateKey": "K", "passphrase": "P"}),
        ] {
            let patch = serde_json::json!({"source": {"postgres": {"mutualTls": incomplete}}});
            let error = build_clickpipe_update_request(patch, "test").unwrap_err();
            assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
        }
    }

    #[test]
    fn clickpipe_update_validates_mongodb_authentication_cross_fields() {
        let mongodb = |fields: serde_json::Value| {
            let mut source = serde_json::json!({
                "uri": "mongodb://docdb.example:27017",
                "readPreference": "secondaryPreferred"
            });
            source
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            serde_json::json!({"source": {"mongodb": source}})
        };
        for valid in [
            mongodb(serde_json::json!({
                "authentication": "IAM_ROLE",
                "iamRole": "arn:aws:iam::123456789012:role/documentdb"
            })),
            mongodb(serde_json::json!({
                "iamRole": "arn:aws:iam::123456789012:role/rotated"
            })),
            mongodb(serde_json::json!({
                "authentication": "basic",
                "credentials": {"username": "user", "password": "secret"}
            })),
        ] {
            let request = build_clickpipe_update_request(valid.clone(), "test")
                .unwrap_or_else(|err| panic!("rejected valid mongodb patch {valid}: {err}"));
            assert_eq!(serde_json::to_value(request).unwrap(), valid);
        }

        for (invalid, names) in [
            (
                mongodb(serde_json::json!({"authentication": "IAM_ROLE"})),
                &[
                    "`source.mongodb.authentication`",
                    "`source.mongodb.iamRole`",
                ][..],
            ),
            (
                mongodb(serde_json::json!({
                    "authentication": "IAM_ROLE",
                    "iamRole": "arn:aws:iam::123456789012:role/documentdb",
                    "credentials": {"username": "user", "password": "secret"}
                })),
                &[
                    "`source.mongodb.authentication`",
                    "`source.mongodb.credentials`",
                ],
            ),
            (
                mongodb(serde_json::json!({"authentication": "basic"})),
                &[
                    "`source.mongodb.authentication`",
                    "`source.mongodb.credentials`",
                ],
            ),
            (
                mongodb(serde_json::json!({
                    "authentication": "basic",
                    "iamRole": "arn:aws:iam::123456789012:role/documentdb",
                    "credentials": {"username": "user", "password": "secret"}
                })),
                &[
                    "`source.mongodb.authentication`",
                    "`source.mongodb.iamRole`",
                ],
            ),
            (
                mongodb(serde_json::json!({"authentication": "SCRAM"})),
                &["`source.mongodb.authentication`", "`SCRAM`"],
            ),
        ] {
            let error = build_clickpipe_update_request(invalid, "test").unwrap_err();
            assert_eq!(error.kind, crate::cloud::client::CloudErrorKind::Usage);
            assert_names(&error.message, names);
        }
    }
}
