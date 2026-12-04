//! `cloud clickpipe` (src/cloud/clickpipes/, src/cloud/clickpipe_endpoints.rs).

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;
use wiremock::matchers::{body_json, header, method, path, path_regex};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

async fn start_mock_clickpipes_api() -> MockServer {
    let mock = MockServer::start().await;

    let stub_pipe = serde_json::json!({
        "result": {
            "id": "00000000-0000-0000-0000-000000000000",
            "name": "stub",
            "state": "Stopped",
            "scaling": { "replicas": 1 },
            "source": {},
            "destination": { "database": "default" },
            "metrics": {},
        },
        "status": 200,
        "requestId": "stub-request-id"
    });

    Mock::given(method("POST"))
        .and(path_regex(
            r"^/v1/organizations/[^/]+/services/[^/]+/clickpipes$",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(stub_pipe))
        .mount(&mock)
        .await;

    mock
}

fn kafka_args_minimal() -> Vec<&'static str> {
    vec![
        "clickpipe",
        "create",
        "kafka",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "t",
        "--brokers",
        "broker:9092",
        "--topics",
        "topic",
        "--format",
        "JSONEachRow",
        "--database",
        "default",
        "--table",
        "events",
        "--column",
        "id:Int64",
        "--kafka-type",
        "kafka",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
        "--auth",
        "PLAIN",
        "--username",
        "u",
        "--password",
        "p",
    ]
}

fn append_initial_scaling_and_validation(args: &mut Vec<String>) {
    args.extend([
        "--replicas".into(),
        "2".into(),
        "--cpu-millicores".into(),
        "500".into(),
        "--memory-gb".into(),
        "2".into(),
    ]);
    append_sample_validation(args);
}

fn append_sample_validation(args: &mut Vec<String>) {
    args.extend(["--validate-samples".into(), "true".into()]);
}

fn append_streaming_create_controls(args: &mut Vec<String>, table_definition_file: &str) {
    append_initial_scaling_and_validation(args);
    args.extend([
        "--start-paused".into(),
        "--field-mapping".into(),
        r#"{"sourceField":"source:a=b","destinationField":"destination:x=y"}"#.into(),
        "--clickhouse-max-threads".into(),
        "0".into(),
        "--clickhouse-parallel-view-processing".into(),
        "false".into(),
        "--role".into(),
        "analytics_reader".into(),
        "--managed-table".into(),
        "false".into(),
        "--table-definition-file".into(),
        table_definition_file.into(),
    ]);
}

#[tokio::test]
async fn cross_source_create_controls_reach_all_eight_request_shapes() {
    let directory = tempfile::tempdir().unwrap();
    let service_account = directory.path().join("service-account.json");
    std::fs::write(&service_account, "{}").unwrap();
    let service_account = service_account.to_str().unwrap();
    let table_definition = directory.path().join("table-definition.json");
    std::fs::write(
        &table_definition,
        serde_json::json!({
            "engine": {
                "columnIds": ["amount"],
                "type": "SummingMergeTree",
                "versionColumnId": null
            },
            "partitionBy": "toYYYYMM(created_at)",
            "primaryKey": "event_id",
            "sortingKey": ["event_id", "created_at"]
        })
        .to_string(),
    )
    .unwrap();
    let table_definition = table_definition.to_str().unwrap();

    let mut object_storage = [
        "clickpipe",
        "create",
        "object-storage",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "object-pipe",
        "--source-url",
        "https://example.test/events.json",
        "--format",
        "JSONEachRow",
        "--database",
        "default",
        "--table",
        "events",
        "--column",
        "id:Int64",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
    ]
    .map(str::to_string)
    .to_vec();
    append_streaming_create_controls(&mut object_storage, table_definition);
    object_storage.extend([
        "--object-storage-concurrency".into(),
        "1".into(),
        "--object-storage-polling-interval-ms".into(),
        "100".into(),
        "--object-storage-max-insert-bytes".into(),
        "524288000".into(),
        "--object-storage-max-file-count".into(),
        "1".into(),
        "--object-storage-use-cluster-function".into(),
        "false".into(),
    ]);

    let mut kafka = kafka_args_minimal()
        .into_iter()
        .map(str::to_string)
        .collect::<Vec<_>>();
    append_streaming_create_controls(&mut kafka, table_definition);
    kafka.extend([
        "--streaming-max-insert-wait-ms".into(),
        "500".into(),
        "--kafka-read-committed".into(),
        "false".into(),
        "--exactly-once".into(),
        "true".into(),
    ]);

    let mut kinesis = [
        "clickpipe",
        "create",
        "kinesis",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "kinesis-pipe",
        "--stream-name",
        "events",
        "--region",
        "us-east-1",
        "--format",
        "JSONEachRow",
        "--iam-role",
        "arn:aws:iam::123456789012:role/clickpipe",
        "--database",
        "default",
        "--table",
        "events",
        "--column",
        "id:Int64",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
    ]
    .map(str::to_string)
    .to_vec();
    append_streaming_create_controls(&mut kinesis, table_definition);
    kinesis.extend(["--streaming-max-insert-wait-ms".into(), "500".into()]);

    let mut postgres = postgres_args_minimal();
    append_sample_validation(&mut postgres);
    let mut mysql = mysql_args_minimal();
    append_sample_validation(&mut mysql);

    let mut mongodb = [
        "clickpipe",
        "create",
        "mongodb",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "mongo-pipe",
        "--uri",
        "mongodb://mongo.example/source",
        "--username",
        "u",
        "--password",
        "p",
        "--table-mapping",
        "source.events:events",
        "--destination-database",
        "default",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
    ]
    .map(str::to_string)
    .to_vec();
    append_sample_validation(&mut mongodb);

    let mut bigquery = [
        "clickpipe",
        "create",
        "bigquery",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "bigquery-pipe",
        "--service-account-file",
        service_account,
        "--staging-path",
        "gs://bucket/staging",
        "--table-mapping",
        "source.events:events",
        "--destination-database",
        "default",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
    ]
    .map(str::to_string)
    .to_vec();
    append_sample_validation(&mut bigquery);

    let mut pubsub = pubsub_create_args(service_account);
    append_streaming_create_controls(&mut pubsub, table_definition);
    pubsub.extend(["--streaming-max-insert-wait-ms".into(), "500".into()]);

    for (source, args, has_streaming_controls) in [
        ("objectStorage", object_storage, true),
        ("kafka", kafka, true),
        ("kinesis", kinesis, true),
        ("postgres", postgres, false),
        ("mysql", mysql, false),
        ("mongodb", mongodb, false),
        ("bigquery", bigquery, false),
        ("pubsub", pubsub, true),
    ] {
        let mock = start_mock_clickpipes_api().await;
        let body = invoke_cli_capture_body(&mock, &as_str_args(&args)).await;
        assert_eq!(body["source"]["validateSamples"], true, "{source}");
        assert!(body["source"][source].is_object(), "{source}: {body}");
        if has_streaming_controls {
            assert_eq!(body["startPaused"], true, "{source}");
            assert_eq!(
                body["scaling"],
                serde_json::json!({
                    "replicas": 2,
                    "replicaCpuMillicores": 500,
                    "replicaMemoryGb": 2.0,
                }),
                "{source}"
            );
            assert_eq!(
                body["fieldMappings"],
                serde_json::json!([{
                    "sourceField": "source:a=b",
                    "destinationField": "destination:x=y",
                }]),
                "{source}"
            );
            assert_eq!(body["settings"]["clickhouse_max_threads"], 0, "{source}");
            assert_eq!(
                body["settings"]["clickhouse_parallel_view_processing"], false,
                "{source}"
            );
            assert_eq!(
                body["destination"]["roles"],
                serde_json::json!(["analytics_reader"]),
                "{source}"
            );
            assert_eq!(body["destination"]["managedTable"], false, "{source}");
            assert_eq!(
                body["destination"]["tableDefinition"],
                serde_json::json!({
                    "engine": {"columnIds": ["amount"], "type": "SummingMergeTree"},
                    "partitionBy": "toYYYYMM(created_at)",
                    "primaryKey": "event_id",
                    "sortingKey": ["event_id", "created_at"]
                }),
                "{source}"
            );
            if source == "kafka" {
                assert_eq!(body["settings"]["kafka_read_committed"], false, "{source}");
                assert_eq!(body["source"]["kafka"]["exactlyOnce"], true);
            } else {
                assert!(
                    body["settings"].get("kafka_read_committed").is_none(),
                    "{source}: {body}"
                );
            }
            if source == "objectStorage" {
                assert_eq!(body["settings"]["object_storage_concurrency"], 1);
                assert_eq!(
                    body["settings"]["object_storage_use_cluster_function"],
                    false
                );
                assert!(
                    body["settings"]
                        .get("streaming_max_insert_wait_ms")
                        .is_none(),
                    "{body}"
                );
            } else {
                assert_eq!(body["settings"]["streaming_max_insert_wait_ms"], 500);
            }
        } else {
            assert!(body.get("startPaused").is_none(), "{source}");
            assert!(body.get("scaling").is_none(), "{source}: {body}");
            assert!(body.get("fieldMappings").is_none(), "{source}: {body}");
            assert!(body.get("settings").is_none(), "{source}: {body}");
        }
    }
}

/// Asserts exact wire JSON for each minimal create so omitted flags stay absent
/// rather than serializing stray defaults (`""`, `[]`, `0`).
#[tokio::test]
async fn create_minimal_invocations_send_exact_request_bodies() {
    let directory = tempfile::tempdir().unwrap();
    let bigquery_key = directory.path().join("bigquery-key.json");
    std::fs::write(&bigquery_key, "{}").unwrap();
    let pubsub_key = write_service_account_key(directory.path());
    let owned = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
    let streaming_destination = |column: &str| {
        serde_json::json!({
            "columns": [{"name": column, "type": "Int64"}],
            "database": "default",
            "managedTable": true,
            "table": "events",
            "tableDefinition": {"engine": {"type": "MergeTree"}},
        })
    };
    let cases: Vec<(Vec<String>, Value)> = vec![
        (
            owned(&[
                "clickpipe",
                "create",
                "object-storage",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--name",
                "object-pipe",
                "--source-url",
                "https://bucket.example/events/*.json",
                "--format",
                "JSONEachRow",
                "--database",
                "default",
                "--table",
                "events",
                "--column",
                "id:Int64",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
            ]),
            serde_json::json!({
                "name": "object-pipe",
                "destination": streaming_destination("id"),
                "source": {"objectStorage": {
                    "compression": "auto",
                    "format": "JSONEachRow",
                    "type": "s3",
                    "url": "https://bucket.example/events/*.json",
                }},
            }),
        ),
        (
            owned(&kafka_args_minimal()),
            serde_json::json!({
                "name": "t",
                "destination": streaming_destination("id"),
                "source": {"kafka": {
                    "authentication": "PLAIN",
                    "brokers": "broker:9092",
                    "credentials": {"password": "p", "username": "u"},
                    "format": "JSONEachRow",
                    "offset": {"strategy": "from_beginning"},
                    "reversePrivateEndpointIds": [],
                    "topics": "topic",
                    "type": "kafka",
                }},
            }),
        ),
        (
            owned(&[
                "clickpipe",
                "create",
                "kinesis",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--name",
                "kinesis-pipe",
                "--stream-name",
                "events",
                "--region",
                "us-east-1",
                "--format",
                "JSONEachRow",
                "--database",
                "default",
                "--table",
                "events",
                "--column",
                "id:Int64",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
            ]),
            serde_json::json!({
                "name": "kinesis-pipe",
                "destination": streaming_destination("id"),
                "source": {"kinesis": {
                    "authentication": "IAM_ROLE",
                    "format": "JSONEachRow",
                    "iteratorType": "TRIM_HORIZON",
                    "region": "us-east-1",
                    "streamName": "events",
                }},
            }),
        ),
        (
            postgres_args_minimal(),
            serde_json::json!({
                "name": "t",
                "destination": {"database": "default"},
                "source": {"postgres": {
                    "authentication": "basic",
                    "credentials": {"password": "p", "username": "u"},
                    "database": "test",
                    "disableTls": false,
                    "host": "pg",
                    "port": 5432,
                    // `cdc` creates publication and slot server-side, so neither name is sent.
                    "settings": {
                        "allowNullableColumns": false,
                        "deleteOnMerge": false,
                        "enableFailoverSlots": false,
                        "replicationMode": "cdc",
                    },
                    "skipCertVerification": false,
                    "tableMappings": [{
                        "excludedColumns": [],
                        "partitionByExpr": "",
                        "partitionKey": "",
                        "sortingKeys": [],
                        "sourceSchemaName": "public",
                        "sourceTable": "t",
                        "tableEngine": "ReplacingMergeTree",
                        "targetTable": "t",
                        "useCustomSortingKey": false,
                    }],
                    "type": "postgres",
                }},
            }),
        ),
        (
            mysql_args_minimal(),
            serde_json::json!({
                "name": "t",
                "destination": {"database": "default"},
                "source": {"mysql": {
                    "authentication": "basic",
                    "credentials": {"password": "p", "username": "u"},
                    "host": "mysql",
                    "port": 3306,
                    "settings": {"replicationMechanism": "GTID", "replicationMode": "cdc"},
                    "tableMappings": [{
                        "sourceSchemaName": "mydb",
                        "sourceTable": "t",
                        "targetTable": "t",
                    }],
                    "type": "mysql",
                }},
            }),
        ),
        (
            owned(&[
                "clickpipe",
                "create",
                "mongodb",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--name",
                "mongo-pipe",
                "--uri",
                "mongodb://mongo.example:27017",
                "--username",
                "u",
                "--password",
                "p",
                "--table-mapping",
                "source.events:events",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
            ]),
            serde_json::json!({
                "name": "mongo-pipe",
                "destination": {"database": "default"},
                "source": {"mongodb": {
                    "credentials": {"password": "p", "username": "u"},
                    "readPreference": "secondaryPreferred",
                    "settings": {"replicationMode": "cdc"},
                    "tableMappings": [{
                        "sourceCollection": "events",
                        "sourceDatabaseName": "source",
                        "targetTable": "events",
                    }],
                    "uri": "mongodb://mongo.example:27017",
                }},
            }),
        ),
        (
            owned(&[
                "clickpipe",
                "create",
                "bigquery",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--name",
                "bigquery-pipe",
                "--service-account-file",
                bigquery_key.to_str().unwrap(),
                "--staging-path",
                "gs://bucket/staging",
                "--table-mapping",
                "dataset.events:events",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
            ]),
            serde_json::json!({
                "name": "bigquery-pipe",
                "destination": {"database": "default"},
                "source": {"bigquery": {
                    // The key file's contents, base64-encoded; never its path.
                    "credentials": {"serviceAccountFile": "e30="},
                    "settings": {"replicationMode": "snapshot"},
                    "snapshotStagingPath": "gs://bucket/staging",
                    "tableMappings": [{
                        "sourceDatasetName": "dataset",
                        "sourceTable": "events",
                        "targetTable": "events",
                    }],
                }},
            }),
        ),
        (
            pubsub_create_args(pubsub_key.to_str().unwrap()),
            serde_json::json!({
                "name": "pubsub-pipe",
                "destination": streaming_destination("event_id"),
                "source": {"pubsub": {
                    "authentication": "SERVICE_ACCOUNT",
                    "format": "JSONEachRow",
                    "projectId": "my-gcp-project",
                    "seekType": "earliest",
                    "serviceAccountKey": {"serviceAccountFile": encoded_service_account_key()},
                    "topic": "events",
                }},
            }),
        ),
    ];

    for (args, expected) in cases {
        let mock = start_mock_clickpipes_api().await;
        let body = invoke_cli_capture_body(&mock, &as_str_args(&args)).await;
        assert_eq!(body, expected, "clickpipe create {}", args[2]);
    }
}

#[tokio::test]
async fn create_kafka_sends_oauth_schema_registry_credentials() {
    let mut args = kafka_args_minimal();
    let format = args
        .iter()
        .position(|value| *value == "JSONEachRow")
        .expect("minimal Kafka args contain a format");
    args[format] = "AvroConfluent";
    args.extend([
        "--schema-registry-url",
        "https://registry.example",
        "--schema-registry-client-id",
        "registry-client",
        "--schema-registry-client-secret",
        "registry-secret",
        "--schema-registry-token-url",
        "https://idp.example/oauth2/token",
        "--schema-registry-scope",
        "registry.read",
        "--schema-registry-audience",
        "registry-api",
    ]);
    let mock = start_mock_clickpipes_api().await;
    let body = invoke_cli_capture_body(&mock, &args).await;
    assert_eq!(
        body["source"]["kafka"]["schemaRegistry"],
        serde_json::json!({
            "url": "https://registry.example",
            "authentication": "CLIENT_CREDENTIALS",
            "credentials": {
                "clientId": "registry-client",
                "clientSecret": "registry-secret",
            },
            "tokenUrl": "https://idp.example/oauth2/token",
            "scope": "registry.read",
            "audience": "registry-api",
        })
    );
}

fn kinesis_auth_args<'a>(operation: &'a str, flags: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "clickpipe",
        operation,
        "kinesis",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
        "--stream-name",
        "stream",
        "--region",
        "us-east-1",
        "--format",
        "JSONEachRow",
    ];
    if operation == "create" {
        args.extend([
            "--name",
            "pipe",
            "--database",
            "default",
            "--table",
            "events",
            "--column",
            "id:Int64",
        ]);
    }
    args.extend(flags);
    args
}

#[tokio::test]
async fn kinesis_auth_conflicts_are_secret_free_usage_errors_before_credentials_or_http() {
    let mock = MockServer::start().await;
    let home = tempfile::tempdir().unwrap();
    let flags = [
        "--iam-role",
        "private-role-arn",
        "--access-key-id",
        "private-access-id",
        "--secret-key",
        "private-secret-key",
    ];
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .isolated_home(home.path())
        .env("DO_NOT_TRACK", "1")
        .current_dir(home.path())
        .args(["cloud", "--url", &mock.uri(), "--json"])
        .args(kinesis_auth_args("create", &flags))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--iam-role"), "{stderr}");
    for value in [
        "private-role-arn",
        "private-access-id",
        "private-secret-key",
    ] {
        assert!(!stderr.contains(value), "credential leaked: {stderr}");
        assert!(!String::from_utf8_lossy(&output.stdout).contains(value));
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn columns_from_file_errors_win_over_missing_credentials() {
    let mock = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let malformed = dir.path().join("malformed.json");
    std::fs::write(&malformed, "not json").unwrap();
    let duplicate = dir.path().join("duplicate.json");
    std::fs::write(
        &duplicate,
        serde_json::json!({"fields": [{"name": "id", "type": "UInt64"}]}).to_string(),
    )
    .unwrap();
    let missing = dir.path().join("missing.json");
    let run = |columns_from: &Path, json: bool| {
        let project = tempfile::tempdir().unwrap();
        let mut command = Command::new(clickhousectl_binary());
        command
            .isolated_env()
            .env("DO_NOT_TRACK", "1")
            .isolated_home(project.path())
            .current_dir(project.path())
            .args(["cloud", "--url", &mock.uri()])
            .args(kinesis_auth_args(
                "create",
                &["--columns-from", columns_from.to_str().unwrap()],
            ))
            .stdin(Stdio::null());
        if json {
            command.arg("--json");
        }
        command.output().unwrap()
    };

    for json in [false, true] {
        for (file, names) in [
            (&malformed, vec!["--columns-from"]),
            (&duplicate, vec!["--column", "id", "--columns-from"]),
        ] {
            let output = run(file, json);
            assert_eq!(output.status.code(), Some(2), "json={json}: {output:?}");
            assert!(output.stdout.is_empty());
            let stderr = String::from_utf8_lossy(&output.stderr);
            for name in names {
                assert!(stderr.contains(name), "{name}: {stderr}");
            }
            assert!(serde_json::from_slice::<Value>(&output.stderr).is_err());
        }
    }

    let output = run(&missing, true);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    let error = cloud_runtime_error(&output);
    assert_eq!(error["code"], "io");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("--columns-from")
    );
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn kinesis_destination_table_definition_can_be_read_from_stdin() {
    let mock = start_mock_clickpipes_api().await;
    let args = [
        "clickpipe",
        "create",
        "kinesis",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "kinesis-pipe",
        "--stream-name",
        "events",
        "--region",
        "eu-west-1",
        "--format",
        "JSONEachRow",
        "--database",
        "analytics",
        "--table",
        "events",
        "--column",
        "event_id:Int64",
        "--table-definition-file",
        "-",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
    ];
    let definition = serde_json::json!({
        "engine": {
            "columnIds": [],
            "type": "ReplacingMergeTree",
            "versionColumnId": "version"
        },
        "partitionBy": "toYYYYMM(created_at)",
        "primaryKey": "event_id",
        "sortingKey": ["event_id"]
    });

    let body =
        invoke_cli_capture_body_with_stdin(&mock, &args, definition.to_string().as_bytes()).await;

    assert_eq!(body["destination"]["managedTable"], true);
    assert_eq!(
        body["destination"]["tableDefinition"],
        serde_json::json!({
            "engine": {
                "type": "ReplacingMergeTree",
                "versionColumnId": "version"
            },
            "partitionBy": "toYYYYMM(created_at)",
            "primaryKey": "event_id",
            "sortingKey": ["event_id"]
        })
    );
}

#[tokio::test]
async fn object_storage_create_reads_columns_from_schema_discovery_on_stdin() {
    let mock = start_mock_clickpipes_api().await;
    let args = [
        "clickpipe",
        "create",
        "object-storage",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "s3-pipe",
        "--source-url",
        "https://bucket.example/events/*.json",
        "--format",
        "JSONEachRow",
        "--database",
        "analytics",
        "--table",
        "events",
        "--columns-from",
        "-",
        "--column",
        "ingested_at:DateTime",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
    ];
    // The shape `clickpipe schema-discover object-storage --json` prints.
    let discovery = serde_json::json!({
        "fields": [
            {"name": "id", "type": "Int64", "optional": false,
             "isVirtual": false, "isVirtualDisabledDefault": false},
            {"name": "_path", "type": "LowCardinality(String)", "optional": false,
             "isVirtual": true, "isVirtualDisabledDefault": false},
            {"name": "_raw", "type": "String", "optional": false,
             "isVirtual": true, "isVirtualDisabledDefault": true}
        ],
        "meta": {}
    });

    let body =
        invoke_cli_capture_body_with_stdin(&mock, &args, discovery.to_string().as_bytes()).await;

    assert_eq!(
        body["destination"]["columns"],
        serde_json::json!([
            {"name": "id", "type": "Int64"},
            {"name": "_path", "type": "LowCardinality(String)"},
            {"name": "ingested_at", "type": "DateTime"}
        ])
    );
}

fn mysql_args_minimal() -> Vec<String> {
    [
        "clickpipe",
        "create",
        "mysql",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "t",
        "--host",
        "mysql",
        "--port",
        "3306",
        "--table-mapping",
        "mydb.t:t",
        "--replication-mode",
        "cdc",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
        "--username",
        "u",
        "--password",
        "p",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

#[tokio::test]
async fn clickpipe_lifecycle_human_output_acknowledges_the_immediate_state() {
    for (command, clickpipe_id, name, state, expected) in [
        (
            "start",
            "e0000000-0000-4000-8000-000000000001",
            Some("batch-pipe"),
            Some("Stopped"),
            "ClickPipe batch-pipe start request accepted (returned state: Stopped)\n",
        ),
        (
            "stop",
            "e0000000-0000-4000-8000-000000000002",
            Some("cdc-pipe"),
            Some("Pausing"),
            "ClickPipe cdc-pipe stop request accepted (returned state: Pausing)\n",
        ),
        (
            "resync",
            "e0000000-0000-4000-8000-000000000003",
            None,
            None,
            "ClickPipe e0000000-0000-4000-8000-000000000003 resync request accepted (returned state: -)\n",
        ),
    ] {
        let mock = MockServer::start().await;
        let mut result = serde_json::Map::new();
        if let Some(name) = name {
            result.insert("name".into(), serde_json::json!(name));
        }
        if let Some(state) = state {
            result.insert("state".into(), serde_json::json!(state));
        }
        Mock::given(method("PATCH"))
            .and(path(format!(
                "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/{clickpipe_id}/state"
            )))
            .and(body_json(serde_json::json!({"command": command})))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": result,
                "status": 200,
                "requestId": "stub-clickpipe-state-change",
            })))
            .expect(1)
            .mount(&mock)
            .await;

        let output = invoke_cli_with_cloud_credentials_human(
            &mock,
            &[
                "clickpipe",
                command,
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--clickpipe",
                clickpipe_id,
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
            ],
        );

        assert_success(&output);
        assert!(output.stderr.is_empty());
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    }
}

#[tokio::test]
async fn clickpipe_lifecycle_preserves_the_json_response_and_names_the_poll() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "id": "00000000-0000-0000-0000-000000000842",
        "name": "batch-pipe",
        "state": "Stopped",
    });
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/e0000000-0000-4000-8000-000000000001/state",
        ))
        .and(body_json(serde_json::json!({"command": "start"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-clickpipe-state-change-json",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "start",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000001",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );

    assert_success(&output);
    assert!(output.stderr.is_empty());
    let (response, next) = take_next(&output.stdout);
    assert_eq!(response, result);
    let next = next.expect("an accepted state change names its poll");
    assert_eq!(
        next["command"],
        "clickhousectl cloud clickpipe get --clickhouse d0000000-0000-4000-8000-00000000000d --clickpipe e0000000-0000-4000-8000-000000000001 --org c0000000-0000-4000-8000-00000000000c --json"
    );
    assert_eq!(next["field"], "state");
    assert_eq!(
        next["until"],
        serde_json::json!(["Running", "Snapshot", "Completed"])
    );
    assert_eq!(
        next["fail_on"],
        serde_json::json!(["Failed", "InternalError"])
    );
}

/// The API silently drops `start` while `Pausing`, so the CLI fails with a poll command instead of exiting 0.
#[tokio::test]
async fn clickpipe_start_on_a_pausing_pipe_fails_with_the_poll_command() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/e0000000-0000-4000-8000-000000000004/state",
        ))
        .and(body_json(serde_json::json!({"command": "start"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"name": "cdc-pipe", "state": "Pausing"},
            "status": 200,
            "requestId": "stub-clickpipe-start-pausing",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "start",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000004",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error: Value = serde_json::from_slice(&output.stderr).expect("JSON error envelope");
    assert_eq!(error["error"]["code"], "clickpipe_still_pausing");
    assert_eq!(
        error["error"]["command"],
        "clickhousectl cloud clickpipe get --clickhouse d0000000-0000-4000-8000-00000000000d --clickpipe e0000000-0000-4000-8000-000000000004 --org c0000000-0000-4000-8000-00000000000c"
    );
}

async fn mount_clickpipe_state_returning_paused(mock: &MockServer, command: &str) {
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/e0000000-0000-4000-8000-000000000004/state",
        ))
        .and(body_json(serde_json::json!({"command": command})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"name": "cdc-pipe", "state": "Paused"},
            "status": 200,
            "requestId": "stub-clickpipe-state-paused",
        })))
        .expect(1)
        .mount(mock)
        .await;
}

/// The API also drops `start` when it returns `Paused` right after a stop, so the CLI fails with a rerun command.
#[tokio::test]
async fn clickpipe_start_answered_with_paused_fails_with_the_start_to_rerun() {
    let mock = MockServer::start().await;
    mount_clickpipe_state_returning_paused(&mock, "start").await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "start",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000004",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error: Value = serde_json::from_slice(&output.stderr).expect("JSON error envelope");
    assert_eq!(error["error"]["code"], "clickpipe_start_not_applied");
    assert_eq!(
        error["error"]["command"],
        "clickhousectl cloud clickpipe start --clickhouse d0000000-0000-4000-8000-00000000000d --clickpipe e0000000-0000-4000-8000-000000000004 --org c0000000-0000-4000-8000-00000000000c"
    );
}

#[tokio::test]
async fn clickpipe_start_answered_with_completed_fails_with_nothing_to_retry() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/e0000000-0000-4000-8000-000000000005/state",
        ))
        .and(body_json(serde_json::json!({"command": "start"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"name": "s3-pipe", "state": "Completed"},
            "status": 200,
            "requestId": "stub-clickpipe-start-completed",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "start",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000005",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error: Value = serde_json::from_slice(&output.stderr).expect("JSON error envelope");
    assert_eq!(error["error"]["code"], "clickpipe_start_no_effect");
    assert!(error["error"].get("command").is_none());
}

#[tokio::test]
async fn clickpipe_resync_answered_with_paused_still_succeeds() {
    let mock = MockServer::start().await;
    mount_clickpipe_state_returning_paused(&mock, "resync").await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "resync",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000004",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );

    assert_success(&output);
    assert!(output.stderr.is_empty());
    let (response, next) = take_next(&output.stdout);
    assert_eq!(response["state"], "Paused");
    let next = next.expect("an applied resync names its poll");
    assert_eq!(
        next["until"],
        serde_json::json!(["Running", "Snapshot", "Completed"])
    );
}

// The API rejects `kafka_read_committed` on non-Kafka pipes, so `settings update` GETs the
// pipe first and only reads back / re-sends Kafka-only settings when the source is Kafka.

const CLICKPIPE_PATH: &str = "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/e0000000-0000-4000-8000-000000000006";
const CLICKPIPE_SETTINGS_PATH: &str = "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/e0000000-0000-4000-8000-000000000006/settings";

async fn mount_clickpipe_get(mock: &MockServer, source: Value) {
    let stub_pipe = serde_json::json!({
        "result": {
            "id": "00000000-0000-0000-0000-0000000000aa",
            "name": "test-pipe",
            "state": "Running",
            "source": source,
        },
        "status": 200,
        "requestId": "stub-clickpipe-get",
    });
    Mock::given(method("GET"))
        .and(path(CLICKPIPE_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(stub_pipe))
        .mount(mock)
        .await;
}

#[tokio::test]
async fn clickpipe_get_renders_schema_registries_and_keeps_json_verbatim() {
    let cases = [
        (
            serde_json::json!({
                "type": "glue",
                "glueRegion": "us-east-1",
                "glueRegistryName": "my-registry",
                "glueRoleArn": "arn:aws:iam::123456789012:role/Glue"
            }),
            &[
                "type: glue",
                "glueRegion: us-east-1",
                "glueRegistryName: my-registry",
                "glueRoleArn: arn:aws:iam::123456789012:role/Glue",
            ][..],
        ),
        (
            serde_json::json!({
                "type": "confluent",
                "url": "https://registry.example",
                "authentication": "CLIENT_CREDENTIALS",
                "tokenUrl": "https://idp.example/oauth2/token",
                "scope": "registry.read registry.write",
                "audience": "registry-api"
            }),
            &[
                "authentication: CLIENT_CREDENTIALS",
                "tokenUrl: https://idp.example/oauth2/token",
                "scope: registry.read registry.write",
                "audience: registry-api",
            ][..],
        ),
    ];
    for (registry, lines) in cases {
        let source = serde_json::json!({
            "kafka": {
                "type": "msk",
                "format": "Avro",
                "brokers": "broker:9098",
                "topics": "events",
                "authentication": "IAM_ROLE",
                "iamRole": "arn:aws:iam::123456789012:role/Source",
                "schemaRegistry": registry
            }
        });
        let mock = MockServer::start().await;
        mount_clickpipe_get(&mock, source.clone()).await;
        let args = [
            "clickpipe",
            "get",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000006",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ];

        let output = invoke_cli_with_cloud_credentials(&mock, &args);
        assert_success(&output);
        let json: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(json["source"], source);

        let output = invoke_cli_with_cloud_credentials_human(&mock, &args);
        assert_success(&output);
        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in lines {
            assert!(stdout.contains(line), "{line}\n{stdout}");
        }
    }
}

async fn mount_clickpipe_settings_put(mock: &MockServer, result: Value) {
    let updated_settings = serde_json::json!({
        "result": result,
        "status": 200,
        "requestId": "stub-settings-update",
    });
    Mock::given(method("PUT"))
        .and(path(CLICKPIPE_SETTINGS_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(updated_settings))
        .mount(mock)
        .await;
}

async fn recorded_request_shape(mock: &MockServer) -> Vec<(String, String)> {
    mock.received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| {
            (
                request.method.as_str().to_string(),
                request.url.path().to_string(),
            )
        })
        .collect()
}

async fn recorded_put_body(mock: &MockServer) -> Value {
    let requests = mock.received_requests().await.unwrap();
    let put = requests
        .iter()
        .find(|request| request.method == wiremock::http::Method::PUT)
        .expect("no settings PUT request recorded by mock");
    serde_json::from_slice::<Value>(&put.body).unwrap()
}

#[tokio::test]
async fn clickpipe_settings_update_omits_kafka_only_settings_for_non_kafka_pipes() {
    for source in [
        serde_json::json!({ "objectStorage": { "type": "s3", "format": "JSONEachRow" } }),
        serde_json::json!({ "kinesis": { "stream": "events" } }),
        // A response that drops `source` entirely is treated as non-Kafka.
        serde_json::json!({}),
    ] {
        let mock = MockServer::start().await;
        mount_clickpipe_get(&mock, source.clone()).await;
        mount_clickpipe_settings_put(
            &mock,
            serde_json::json!({ "object_storage_max_file_count": 200 }),
        )
        .await;

        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "clickpipe",
                "settings",
                "update",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--clickpipe",
                "e0000000-0000-4000-8000-000000000006",
                "--object-storage-max-file-count",
                "200",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
            ],
        );
        assert_success(&output);
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap(),
            serde_json::json!({ "object_storage_max_file_count": 200 })
        );

        assert_eq!(
            recorded_request_shape(&mock).await,
            vec![
                ("GET".to_string(), CLICKPIPE_PATH.to_string()),
                ("PUT".to_string(), CLICKPIPE_SETTINGS_PATH.to_string()),
            ],
            "unexpected requests for source {source}"
        );
        assert_eq!(
            recorded_put_body(&mock).await,
            serde_json::json!({ "object_storage_max_file_count": 200 }),
            "kafka-only settings leaked for source {source}"
        );
    }
}

#[tokio::test]
async fn clickpipe_settings_update_preserves_kafka_read_committed() {
    for (current_settings, expected) in [
        (serde_json::json!({ "kafka_read_committed": true }), true),
        (serde_json::json!({ "kafka_read_committed": false }), false),
    ] {
        let mock = MockServer::start().await;
        mount_clickpipe_get(
            &mock,
            serde_json::json!({ "kafka": { "type": "kafka", "brokers": "b:9092" } }),
        )
        .await;
        let current_settings = serde_json::json!({
            "result": current_settings,
            "status": 200,
            "requestId": "stub-settings-get",
        });
        Mock::given(method("GET"))
            .and(path(CLICKPIPE_SETTINGS_PATH))
            .respond_with(ResponseTemplate::new(200).set_body_json(current_settings))
            .mount(&mock)
            .await;
        mount_clickpipe_settings_put(
            &mock,
            serde_json::json!({
                "streaming_max_insert_wait_ms": 1000,
                "kafka_read_committed": expected,
            }),
        )
        .await;

        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "clickpipe",
                "settings",
                "update",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--clickpipe",
                "e0000000-0000-4000-8000-000000000006",
                "--streaming-max-insert-wait-ms",
                "1000",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
            ],
        );
        assert_success(&output);

        assert_eq!(
            recorded_request_shape(&mock).await,
            vec![
                ("GET".to_string(), CLICKPIPE_PATH.to_string()),
                ("GET".to_string(), CLICKPIPE_SETTINGS_PATH.to_string()),
                ("PUT".to_string(), CLICKPIPE_SETTINGS_PATH.to_string()),
            ]
        );
        assert_eq!(
            recorded_put_body(&mock).await,
            serde_json::json!({
                "streaming_max_insert_wait_ms": 1000,
                "kafka_read_committed": expected,
            })
        );
    }
}

#[tokio::test]
async fn clickpipe_settings_update_can_explicitly_set_kafka_read_committed() {
    for requested in [true, false] {
        let mock = MockServer::start().await;
        mount_clickpipe_get(&mock, serde_json::json!({ "kafka": { "type": "kafka" } })).await;
        let expected = serde_json::json!({ "kafka_read_committed": requested });
        mount_clickpipe_settings_put(&mock, expected.clone()).await;
        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "clickpipe",
                "settings",
                "update",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--clickpipe",
                "e0000000-0000-4000-8000-000000000006",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
                "--kafka-read-committed",
                &requested.to_string(),
            ],
        );
        assert_success(&output);
        assert_eq!(recorded_put_body(&mock).await, expected);
        assert_eq!(
            recorded_request_shape(&mock).await,
            vec![
                ("GET".into(), CLICKPIPE_PATH.into()),
                ("PUT".into(), CLICKPIPE_SETTINGS_PATH.into()),
            ]
        );
    }
}

#[tokio::test]
async fn clickpipe_settings_update_refuses_kafka_setting_for_other_or_unknown_sources() {
    for source in [
        serde_json::json!({ "objectStorage": { "type": "s3" } }),
        serde_json::json!({ "kinesis": {} }),
        serde_json::json!({ "pubsub": {} }),
        serde_json::json!({}),
    ] {
        let mock = MockServer::start().await;
        mount_clickpipe_get(&mock, source).await;
        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "clickpipe",
                "settings",
                "update",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--clickpipe",
                "e0000000-0000-4000-8000-000000000006",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
                "--kafka-read-committed",
                "false",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("--kafka-read-committed"), "{stderr}");
        assert!(!stderr.contains("kafka_read_committed"), "{stderr}");
        assert!(output.stdout.is_empty());
        assert_eq!(
            recorded_request_shape(&mock).await,
            vec![("GET".into(), CLICKPIPE_PATH.into())]
        );
    }
}

#[tokio::test]
async fn clickpipe_settings_update_never_guesses_an_absent_kafka_setting() {
    for current in [
        serde_json::json!({}),
        serde_json::json!({"kafka_read_committed": null}),
    ] {
        let mock = MockServer::start().await;
        mount_clickpipe_get(&mock, serde_json::json!({ "kafka": {} })).await;
        Mock::given(method("GET"))
            .and(path(CLICKPIPE_SETTINGS_PATH))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": current})),
            )
            .mount(&mock)
            .await;
        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "clickpipe",
                "settings",
                "update",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--clickpipe",
                "e0000000-0000-4000-8000-000000000006",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
                "--streaming-max-insert-wait-ms",
                "1000",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("kafka_read_committed"), "{stderr}");
        assert!(stderr.contains("--kafka-read-committed"), "{stderr}");
        assert!(output.stdout.is_empty());
        assert_eq!(
            recorded_request_shape(&mock).await,
            vec![
                ("GET".into(), CLICKPIPE_PATH.into()),
                ("GET".into(), CLICKPIPE_SETTINGS_PATH.into()),
            ]
        );
    }
}

#[tokio::test]
async fn clickpipe_settings_update_stops_when_the_preservation_read_fails() {
    let mock = MockServer::start().await;
    mount_clickpipe_get(&mock, serde_json::json!({ "kafka": {} })).await;
    Mock::given(method("GET"))
        .and(path(CLICKPIPE_SETTINGS_PATH))
        .respond_with(
            ResponseTemplate::new(503).set_body_json(serde_json::json!({"error": "unavailable"})),
        )
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "settings",
            "update",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000006",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
            "--streaming-max-insert-wait-ms",
            "1000",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        recorded_request_shape(&mock).await,
        vec![
            ("GET".into(), CLICKPIPE_PATH.into()),
            ("GET".into(), CLICKPIPE_SETTINGS_PATH.into()),
        ]
    );
}

// Ingestion settings endpoints exist only for streaming and object-storage pipes; for CDC
// pipes the CLI classifies the source first to avoid a misleading API `NOT_FOUND`.

/// Stubs the settings GET (also mounted in CDC refusal tests so regressions aren't masked by 404).
async fn mount_clickpipe_settings_get(mock: &MockServer) {
    let settings = serde_json::json!({
        "result": { "streaming_max_insert_wait_ms": 1000 },
        "status": 200,
        "requestId": "stub-settings-get",
    });
    Mock::given(method("GET"))
        .and(path(CLICKPIPE_SETTINGS_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(settings))
        .mount(mock)
        .await;
}

#[tokio::test]
async fn clickpipe_settings_get_refuses_database_pipes_before_calling_the_endpoint() {
    let mock = MockServer::start().await;
    mount_clickpipe_get(
        &mock,
        serde_json::json!({ "postgres": { "host": "db.example.com" } }),
    )
    .await;
    mount_clickpipe_settings_get(&mock).await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "settings",
            "get",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000006",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    let error = cloud_runtime_error(&output);
    assert_eq!(error["code"], "other");
    let message = error["message"].as_str().unwrap();
    for identifier in [
        "e0000000-0000-4000-8000-000000000006",
        "Postgres",
        "`clickhousectl cloud clickpipe get --clickhouse d0000000-0000-4000-8000-00000000000d --clickpipe e0000000-0000-4000-8000-000000000006`",
    ] {
        assert!(message.contains(identifier), "{identifier}: {message}");
    }
    assert!(output.stdout.is_empty(), "a refusal must print no settings");
    assert_eq!(
        recorded_request_shape(&mock).await,
        vec![("GET".to_string(), CLICKPIPE_PATH.to_string())],
    );
}

#[tokio::test]
async fn clickpipe_settings_update_refuses_database_pipes_before_calling_the_endpoint() {
    let mock = MockServer::start().await;
    mount_clickpipe_get(
        &mock,
        serde_json::json!({ "postgres": { "host": "db.example.com" } }),
    )
    .await;
    mount_clickpipe_settings_get(&mock).await;
    mount_clickpipe_settings_put(&mock, serde_json::json!({})).await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "settings",
            "update",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000006",
            "--streaming-max-insert-wait-ms",
            "1000",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("e0000000-0000-4000-8000-000000000006"),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        recorded_request_shape(&mock).await,
        vec![("GET".to_string(), CLICKPIPE_PATH.to_string())],
    );
}

#[tokio::test]
async fn clickpipe_settings_get_reads_settings_for_pipes_that_have_them() {
    for source in [
        serde_json::json!({ "kafka": { "type": "kafka", "brokers": "b:9092" } }),
        serde_json::json!({ "kinesis": { "stream": "events" } }),
        serde_json::json!({ "objectStorage": { "type": "s3", "format": "JSONEachRow" } }),
        // An unclassifiable pipe proceeds: the API stays the authority.
        serde_json::json!({}),
    ] {
        let mock = MockServer::start().await;
        mount_clickpipe_get(&mock, source.clone()).await;
        mount_clickpipe_settings_get(&mock).await;

        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "clickpipe",
                "settings",
                "get",
                "--clickhouse",
                "d0000000-0000-4000-8000-00000000000d",
                "--clickpipe",
                "e0000000-0000-4000-8000-000000000006",
                "--org",
                "c0000000-0000-4000-8000-00000000000c",
            ],
        );
        assert_success(&output);

        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap(),
            serde_json::json!({ "streaming_max_insert_wait_ms": 1000 }),
            "unexpected output for source {source}"
        );
        assert_eq!(
            recorded_request_shape(&mock).await,
            vec![
                ("GET".to_string(), CLICKPIPE_PATH.to_string()),
                ("GET".to_string(), CLICKPIPE_SETTINGS_PATH.to_string()),
            ],
            "unexpected requests for source {source}"
        );
    }
}

async fn start_mock_schema_discovery_api() -> MockServer {
    let mock = MockServer::start().await;
    let stub_response = serde_json::json!({
        "result": {
            "fields": [
                { "name": "id", "type": "Int64", "optional": false },
                { "name": "event", "type": "String", "optional": true },
            ],
        },
        "status": 200,
        "requestId": "stub-schema-discovery",
    });
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/schemaDiscovery",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(stub_response))
        .expect(1)
        .mount(&mock)
        .await;
    mock
}

#[tokio::test]
async fn schema_discover_kinesis_posts_source_body() {
    let mock = start_mock_schema_discovery_api().await;
    let body = invoke_cli_capture_body(
        &mock,
        &[
            "clickpipe",
            "schema-discover",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
            "kinesis",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--stream-name",
            "mystream",
            "--region",
            "us-east-1",
            "--format",
            "JSONEachRow",
        ],
    )
    .await;
    let kinesis = &body["source"]["kinesis"];
    assert_eq!(kinesis["streamName"], "mystream");
    assert_eq!(kinesis["region"], "us-east-1");
    assert_eq!(kinesis["format"], "JSONEachRow");
    assert!(
        body["source"].get("kafka").is_none(),
        "kafka leaked into kinesis schema-discovery body: {}",
        body["source"],
    );
}

#[tokio::test]
async fn schema_discover_kafka_posts_the_source_without_create_only_fields() {
    let mock = start_mock_schema_discovery_api().await;
    let body = invoke_cli_capture_body(
        &mock,
        &[
            "clickpipe",
            "schema-discover",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
            "kafka",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--brokers",
            "broker:9092",
            "--topics",
            "topic",
            "--format",
            "JSONEachRow",
            "--iam-role",
            "arn:role",
        ],
    )
    .await;
    assert_eq!(
        body,
        serde_json::json!({"source": {"kafka": {
            "authentication": "IAM_ROLE",
            "brokers": "broker:9092",
            "credentials": null,
            "iamRole": "arn:role",
            "format": "JSONEachRow",
            "offset": {"strategy": "from_beginning"},
            "reversePrivateEndpointIds": [],
            "topics": "topic",
            "type": "kafka",
        }}})
    );
}

const PUBSUB_SERVICE_ACCOUNT_KEY: &str =
    r#"{"type":"service_account","private_key":"FAKE_PRIVATE_KEY"}"#;

fn encoded_service_account_key() -> String {
    base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        PUBSUB_SERVICE_ACCOUNT_KEY.as_bytes(),
    )
}

fn write_service_account_key(dir: &Path) -> PathBuf {
    let path = dir.join("sa-key.json");
    std::fs::File::create(&path)
        .expect("create service account key file")
        .write_all(PUBSUB_SERVICE_ACCOUNT_KEY.as_bytes())
        .expect("write service account key file");
    path
}

fn pubsub_create_args(service_account_file: &str) -> Vec<String> {
    [
        "clickpipe",
        "create",
        "pubsub",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--name",
        "pubsub-pipe",
        "--topic",
        "events",
        "--project-id",
        "my-gcp-project",
        "--format",
        "JSONEachRow",
        "--seek-type",
        "earliest",
        "--service-account-file",
        service_account_file,
        "--database",
        "default",
        "--table",
        "events",
        "--column",
        "event_id:Int64",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
    ]
    .iter()
    .map(|arg| arg.to_string())
    .collect()
}

fn as_str_args(args: &[String]) -> Vec<&str> {
    args.iter().map(|arg| arg.as_str()).collect()
}

fn invoke_cli_with_piped_stdin(
    mock: &MockServer,
    cli_args: &[String],
    stdin_data: &str,
) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let mut args = vec![
        "cloud".to_string(),
        "--url".to_string(),
        mock.uri(),
        "--json".to_string(),
    ];
    args.extend_from_slice(cli_args);
    let mut child = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .isolated_home(&home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(dir.path())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn clickhousectl");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(stdin_data.as_bytes())
        .expect("write service account key to stdin");
    child
        .wait_with_output()
        .expect("failed to wait for clickhousectl")
}

async fn recorded_post_body(mock: &MockServer) -> Value {
    let requests = mock
        .received_requests()
        .await
        .expect("mock requests log unavailable");
    let post = requests
        .iter()
        .find(|request| request.method == wiremock::http::Method::POST)
        .expect("no POST request recorded by mock");
    serde_json::from_slice(&post.body).expect("POST body wasn't valid JSON")
}

#[tokio::test]
async fn pubsub_service_account_key_can_be_read_from_stdin() {
    let mock = start_mock_clickpipes_api().await;
    let args = pubsub_create_args("-");

    let output = invoke_cli_with_piped_stdin(&mock, &args, PUBSUB_SERVICE_ACCOUNT_KEY);
    assert_success(&output);

    let body = recorded_post_body(&mock).await;
    assert_eq!(
        body["source"]["pubsub"]["serviceAccountKey"]["serviceAccountFile"],
        Value::String(encoded_service_account_key()),
    );
}

#[tokio::test]
async fn pubsub_service_account_key_never_reaches_output_on_an_api_error() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path_regex(
            r"^/v1/organizations/[^/]+/services/[^/]+/clickpipes$",
        ))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "error": "pubsub source is not enabled for this organization",
            "status": 400,
            "requestId": "stub-request-id",
        })))
        .mount(&mock)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let key_path = write_service_account_key(dir.path());
    let args = pubsub_create_args(key_path.to_str().expect("utf-8 temp path"));

    let output = invoke_cli_with_cloud_credentials(&mock, &as_str_args(&args));

    assert_eq!(
        output.status.code(),
        Some(1),
        "a rejected create must fail: {}",
        String::from_utf8_lossy(&output.stdout),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stderr.contains("not enabled for this organization"),
        "the API error should still be reported: {stderr}",
    );
    for secret in [
        PUBSUB_SERVICE_ACCOUNT_KEY,
        "FAKE_PRIVATE_KEY",
        &encoded_service_account_key(),
    ] {
        assert!(
            !stderr.contains(secret),
            "the service account key leaked into stderr: {stderr}",
        );
        assert!(
            !stdout.contains(secret),
            "the service account key leaked into stdout: {stdout}",
        );
    }
}

async fn mount_clickpipe_context(mock: &MockServer, result: Value) {
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/c0000000-0000-4000-8000-00000000000c/services/d0000000-0000-4000-8000-00000000000d/clickpipes/context",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-clickpipes-context",
        })))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn clickpipe_context_get_renders_json_and_human_output() {
    let mock = MockServer::start().await;
    mount_clickpipe_context(
        &mock,
        serde_json::json!({
            "gcpWorkloadIdentity": {
                "supported": true,
                "ready": true,
                "principal": "clickpipes@project.iam.gserviceaccount.com",
            }
        }),
    )
    .await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "context",
            "get",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );
    assert_success(&output);
    let output_json: Value = serde_json::from_slice(&output.stdout).expect("JSON output");
    assert_eq!(
        output_json["gcpWorkloadIdentity"]["principal"],
        "clickpipes@project.iam.gserviceaccount.com"
    );

    let human = MockServer::start().await;
    mount_clickpipe_context(
        &human,
        serde_json::json!({
            "gcpWorkloadIdentity": {
                "supported": true,
                "ready": true,
                "principal": "clickpipes@project.iam.gserviceaccount.com",
            }
        }),
    )
    .await;
    let output = invoke_cli_human(
        &human,
        &[
            "clickpipe",
            "context",
            "get",
            "--clickhouse",
            "d0000000-0000-4000-8000-00000000000d",
            "--org",
            "c0000000-0000-4000-8000-00000000000c",
        ],
    );
    assert_success(&output);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "gcpWorkloadIdentity:\n  supported: true\n  ready: true\n  principal: clickpipes@project.iam.gserviceaccount.com\n"
    );
}

#[tokio::test]
async fn clickpipe_scale_sends_exactly_the_requested_targets() {
    for (flags, body) in [
        (vec!["--replicas", "4"], serde_json::json!({"replicas": 4})),
        (
            vec![
                "--replicas",
                "1",
                "--cpu-millicores",
                "125",
                "--memory-gb",
                "0.5",
            ],
            serde_json::json!({
                "replicas": 1, "replicaCpuMillicores": 125, "replicaMemoryGb": 0.5
            }),
        ),
        (
            vec![
                "--replicas",
                "40",
                "--cpu-millicores",
                "2000",
                "--memory-gb",
                "8",
            ],
            serde_json::json!({
                "replicas": 40, "replicaCpuMillicores": 2000, "replicaMemoryGb": 8.0
            }),
        ),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("PATCH"))
            .and(path(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickpipes/e0000000-0000-4000-8000-000000000007/scaling",
            ))
            .and(body_json(&body))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {"id": "11111111-2222-3333-4444-555555555555", "scaling": body},
                "status": 200,
                "requestId": "stub-clickpipe-scale",
            })))
            .expect(1)
            .mount(&mock)
            .await;
        let mut args = vec![
            "clickpipe",
            "scale",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000007",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ];
        args.extend(flags);
        let output = invoke_cli_with_cloud_credentials(&mock, &args);
        assert_success(&output);
    }
}

#[tokio::test]
async fn clickpipe_cdc_scaling_get_supports_oauth_and_preserves_sparse_json() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(CDC_SCALING_PATH))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(cdc_scaling_envelope(serde_json::json!({
            "replicaCpuMillicores": 2000,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let mut command = Command::new(clickhousectl_binary());
    command.isolated_env();
    let output = command
        .env("DO_NOT_TRACK", "1")
        .isolated_home(home)
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "--json",
            "clickpipe",
            "cdc-scaling",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .expect("failed to run CDC scaling get with OAuth");

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::json!({ "replicaCpuMillicores": 2000 })
    );
}

#[tokio::test]
async fn clickpipe_cdc_scaling_update_patches_the_built_body() {
    let mock = MockServer::start().await;
    let scaling = serde_json::json!({ "replicaCpuMillicores": 1000, "replicaMemoryGb": 4.0 });
    Mock::given(method("PATCH"))
        .and(path(CDC_SCALING_PATH))
        .and(body_json(scaling.clone()))
        .respond_with(cdc_scaling_envelope(scaling.clone()))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "cdc-scaling",
            "update",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--cpu-millicores",
            "1000",
            "--memory-gb",
            "4",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    let (response, next) = take_next(&output.stdout);
    assert_eq!(response, scaling);
    let next = next.expect("a scaling change names its poll");
    assert_eq!(
        next["command"],
        "clickhousectl cloud clickpipe cdc-scaling get --clickhouse b0000000-0000-4000-8000-00000000000b --org a0000000-0000-4000-8000-000000000001 --json"
    );
    assert_eq!(next["field"], "replicaCpuMillicores");
    assert_eq!(next["until"], serde_json::json!([1000]));
}

const RPE_COLLECTION_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickpipesReversePrivateEndpoints";
const RPE_ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

fn reverse_private_endpoint_path() -> String {
    format!("{RPE_COLLECTION_PATH}/{RPE_ID}")
}

fn reverse_private_endpoint_json() -> serde_json::Value {
    serde_json::json!({
        "id": RPE_ID,
        "serviceId": "11111111-2222-3333-4444-555555555555",
        "type": "VPC_ENDPOINT_SERVICE",
        "description": "warehouse",
        "status": "PendingAcceptance",
        "endpointId": "vpce-12345678901234567",
        "dnsNames": ["vpce-1-abc.vpce.amazonaws.com"],
        "vpcEndpointServiceName": "com.amazonaws.vpce.us-east-1.vpce-svc-1",
    })
}

fn reverse_private_endpoint_envelope(result: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "result": result,
        "status": 200,
        "requestId": "stub-reverse-private-endpoint",
    }))
}

#[tokio::test]
async fn reverse_private_endpoint_list_returns_the_resource_array() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(RPE_COLLECTION_PATH))
        .respond_with(reverse_private_endpoint_envelope(serde_json::json!([
            reverse_private_endpoint_json()
        ])))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "reverse-private-endpoint",
            "list",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    let stdout: Value = serde_json::from_str(String::from_utf8_lossy(&output.stdout).trim())
        .expect("stdout should be the resource array as JSON");
    assert_eq!(stdout, serde_json::json!([reverse_private_endpoint_json()]));
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("GET".to_string(), RPE_COLLECTION_PATH.to_string())]
    );
}

#[tokio::test]
async fn reverse_private_endpoint_list_table_renders_absent_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(RPE_COLLECTION_PATH))
        .respond_with(reverse_private_endpoint_envelope(serde_json::json!([
            { "id": RPE_ID }
        ])))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_human(
        &mock,
        &[
            "clickpipe",
            "reverse-private-endpoint",
            "list",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("| ID"), "{stdout}");
    assert!(stdout.contains("DNS Names"), "{stdout}");
    assert!(stdout.contains(RPE_ID), "{stdout}");
    // Type, Description, Status, DNS Names and DNS Targets are all absent here.
    assert_eq!(stdout.matches(" - ").count(), 5, "{stdout}");
}

#[tokio::test]
async fn reverse_private_endpoint_get_reads_the_single_endpoint() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(reverse_private_endpoint_path()))
        .respond_with(reverse_private_endpoint_envelope(
            reverse_private_endpoint_json(),
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "reverse-private-endpoint",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--endpoint-id",
            RPE_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    let stdout: Value = serde_json::from_str(String::from_utf8_lossy(&output.stdout).trim())
        .expect("stdout should be the resource object as JSON");
    assert_eq!(stdout["endpointId"], "vpce-12345678901234567");
    assert_eq!(stdout["dnsNames"][0], "vpce-1-abc.vpce.amazonaws.com");
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("GET".to_string(), reverse_private_endpoint_path())]
    );
}

#[tokio::test]
async fn reverse_private_endpoint_create_posts_the_built_body() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(RPE_COLLECTION_PATH))
        .respond_with(reverse_private_endpoint_envelope(
            reverse_private_endpoint_json(),
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "reverse-private-endpoint",
            "create",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--description",
            "warehouse",
            "--type",
            "VPC_ENDPOINT_SERVICE",
            "--vpc-endpoint-service-name",
            "com.amazonaws.vpce.us-east-1.vpce-svc-1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("POST".to_string(), RPE_COLLECTION_PATH.to_string())],
    );
    let (_, next) = take_next(&output.stdout);
    let next = next.expect("a created endpoint names its poll");
    assert_eq!(
        next["command"],
        format!(
            "clickhousectl cloud clickpipe reverse-private-endpoint get --clickhouse b0000000-0000-4000-8000-00000000000b --endpoint-id {RPE_ID} --org \
             a0000000-0000-4000-8000-000000000001 --json"
        )
    );
    assert_eq!(next["until"], serde_json::json!(["Ready"]));
    let requests = mock.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "description": "warehouse",
            "type": "VPC_ENDPOINT_SERVICE",
            "vpcEndpointServiceName": "com.amazonaws.vpce.us-east-1.vpce-svc-1",
        })
    );
}

#[tokio::test]
async fn reverse_private_endpoint_create_prints_the_status_to_wait_for() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(RPE_COLLECTION_PATH))
        .respond_with(reverse_private_endpoint_envelope(
            reverse_private_endpoint_json(),
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_human(
        &mock,
        &[
            "clickpipe",
            "reverse-private-endpoint",
            "create",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--description",
            "warehouse",
            "--type",
            "VPC_ENDPOINT_SERVICE",
            "--vpc-endpoint-service-name",
            "com.amazonaws.vpce.us-east-1.vpce-svc-1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(RPE_ID), "{stdout}");
    assert!(stdout.contains("Status: PendingAcceptance"), "{stdout}");
    assert!(
        stdout.contains("DNS names: vpce-1-abc.vpce.amazonaws.com"),
        "{stdout}"
    );
}

#[tokio::test]
async fn reverse_private_endpoint_update_patches_the_full_mapping_list() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(reverse_private_endpoint_path()))
        .respond_with(reverse_private_endpoint_envelope(
            reverse_private_endpoint_json(),
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "reverse-private-endpoint",
            "update",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--endpoint-id",
            RPE_ID,
            "--custom-private-dns-mapping",
            "db.example.com",
            "--custom-private-dns-mapping",
            "*.example.com=rcfg-2",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("PATCH".to_string(), reverse_private_endpoint_path())]
    );
    let requests = mock.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "customPrivateDnsMappings": [
                { "privateDnsName": "db.example.com" },
                { "privateDnsName": "*.example.com", "targetId": "rcfg-2" },
            ],
        })
    );
}

#[tokio::test]
async fn reverse_private_endpoint_delete_confirms_the_removal() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(reverse_private_endpoint_path()))
        .respond_with(successful_delete_response("stub-rpe-delete"))
        .expect(2)
        .mount(&mock)
        .await;

    let args = [
        "clickpipe",
        "reverse-private-endpoint",
        "delete",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--endpoint-id",
        RPE_ID,
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];

    let human = invoke_cli_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8_lossy(&human.stdout);
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    assert!(stdout.contains(RPE_ID), "{stdout}");

    let json = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&json);
    let stdout: Value = serde_json::from_str(String::from_utf8_lossy(&json.stdout).trim())
        .expect("stdout should be JSON");
    assert_eq!(stdout, serde_json::json!({ "deleted": RPE_ID }));

    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("DELETE".to_string(), reverse_private_endpoint_path()),
            ("DELETE".to_string(), reverse_private_endpoint_path()),
        ]
    );
}

const CLICKPIPE_UPDATE_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickpipes/e0000000-0000-4000-8000-000000000007";

async fn mount_clickpipe_update(mock: &MockServer, patch: Value) {
    Mock::given(method("PATCH"))
        .and(path(CLICKPIPE_UPDATE_PATH))
        .and(body_json(patch))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "id": "00000000-0000-0000-0000-000000000001",
                "name": "updated"
            },
            "status": 200,
            "requestId": "stub-clickpipe-update"
        })))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn clickpipe_update_reads_stdin_and_preserves_explicit_empty_values() {
    let mock = MockServer::start().await;
    let patch = serde_json::json!({"fieldMappings": []});
    mount_clickpipe_update(&mock, patch.clone()).await;
    let output = invoke_cli_with_cloud_credentials_and_stdin(
        &mock,
        &[
            "clickpipe",
            "update",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--clickpipe",
            "e0000000-0000-4000-8000-000000000007",
            "--file",
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        &patch.to_string(),
    );
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::json!({
            "id": "00000000-0000-0000-0000-000000000001",
            "name": "updated"
        })
    );
}

#[tokio::test]
async fn clickpipe_list_renders_source_destination_table_and_preserves_json() {
    let mock = MockServer::start().await;
    let sources = [
        ("objectStorage", "Object storage"),
        ("kafka", "Kafka"),
        ("kinesis", "Kinesis"),
        ("pubsub", "Pub/Sub"),
        ("postgres", "Postgres"),
        ("mysql", "MySQL"),
        ("mongodb", "MongoDB"),
        ("bigquery", "BigQuery"),
    ];
    let mut pipes: Vec<Value> = sources
        .iter()
        .enumerate()
        .map(|(index, (source, _))| {
            serde_json::json!({
                "id": format!("00000000-0000-0000-0000-{index:012}"),
                "name": format!("pipe-{index}"),
                "source": { *source: {} },
                "destination": { "database": "analytics", "table": format!("events_{index}") },
                "state": "Running"
            })
        })
        .collect();
    pipes.extend([
        serde_json::json!({}),
        serde_json::json!({"source": {}, "destination": {}}),
        serde_json::json!({"destination": {"database": "database_only"}, "state": "FutureState"}),
        serde_json::json!({"destination": {"table": "table_only"}}),
    ]);
    let result = serde_json::json!(pipes);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickpipes",
        ))
        .and(header(
            "authorization",
            "Basic ZmFrZS1rZXktZm9yLXRlc3RzOmZha2Utc2VjcmV0LWZvci10ZXN0cw==",
        ))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": result})),
        )
        .expect(2)
        .mount(&mock)
        .await;
    let args = [
        "clickpipe",
        "list",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8(human.stdout).unwrap();
    let rows: Vec<Vec<&str>> = stdout
        .lines()
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    assert_eq!(rows.len(), pipes.len() + 2, "{stdout}");
    assert_eq!(rows[0], ["Name", "ID", "Source", "Destination", "State"]);
    for (index, (_, label)) in sources.iter().enumerate() {
        assert_eq!(
            rows[index + 2],
            [
                format!("pipe-{index}"),
                format!("00000000-0000-0000-0000-{index:012}"),
                label.to_string(),
                format!("analytics.events_{index}"),
                "Running".to_string(),
            ],
            "{stdout}"
        );
    }
    assert_eq!(rows[10], ["-", "-", "-", "-", "-"]);
    assert_eq!(rows[11], ["-", "-", "-", "-", "-"]);
    assert_eq!(rows[12], ["-", "-", "-", "database_only", "FutureState"]);
    assert_eq!(rows[13], ["-", "-", "-", "table_only", "-"]);

    let explicit = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&explicit);
    assert_eq!(
        serde_json::from_slice::<Value>(&explicit.stdout).unwrap(),
        result
    );
    for request in mock.received_requests().await.unwrap() {
        assert_eq!(request.url.query(), None);
        assert!(request.body.is_empty());
    }
}

#[tokio::test]
async fn clickpipe_list_and_name_lookup_read_every_page() {
    const CLICKPIPES_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickpipes";
    const SECOND_ID: &str = "00000000-0000-0000-0000-0000000000c2";
    let mock = MockServer::start().await;
    let first = serde_json::json!({"id": "00000000-0000-0000-0000-0000000000c1", "name": "first"});
    let second = serde_json::json!({"id": SECOND_ID, "name": "target"});
    mount_cursor_page(
        &mock,
        CLICKPIPES_PATH,
        None,
        serde_json::json!({"result": [first], "nextCursor": "pipe page /+?", "limit": 1}),
        3,
    )
    .await;
    mount_cursor_page(
        &mock,
        CLICKPIPES_PATH,
        Some("pipe page /+?"),
        serde_json::json!({"result": [second], "nextCursor": null}),
        3,
    )
    .await;
    Mock::given(method("GET"))
        .and(path(format!("{CLICKPIPES_PATH}/{SECOND_ID}")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": second})),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let args = [
        "clickpipe",
        "list",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    let json = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        serde_json::json!([first, second])
    );
    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8(human.stdout).unwrap();
    for id in ["00000000-0000-0000-0000-0000000000c1", SECOND_ID] {
        assert!(stdout.contains(id), "{stdout}");
    }

    let lookup = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickpipe",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--clickpipe",
            "target",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&lookup);
    assert_eq!(
        serde_json::from_slice::<Value>(&lookup.stdout).unwrap(),
        second
    );
}

async fn invoke_clickpipe_delete(result: Value, json: bool) -> std::process::Output {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(CLICKPIPE_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-clickpipe-delete",
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let args = [
        "clickpipe",
        "delete",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--clickpipe",
        "e0000000-0000-4000-8000-000000000006",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
    ];
    let output = if json {
        invoke_cli_with_cloud_credentials(&mock, &args)
    } else {
        invoke_cli_human(&mock, &args)
    };
    assert_success(&output);
    assert_eq!(
        recorded_request_shape(&mock).await,
        [("DELETE".to_string(), CLICKPIPE_PATH.to_string())],
    );
    output
}

#[tokio::test]
async fn clickpipe_delete_prints_the_returned_name_or_the_requested_id() {
    for (result, json, expected) in [
        (
            serde_json::json!({"name": "events-pipe"}),
            false,
            "ClickPipe events-pipe deleted\n",
        ),
        (
            serde_json::json!({}),
            false,
            "ClickPipe e0000000-0000-4000-8000-000000000006 deleted\n",
        ),
        (
            serde_json::json!({"name": ""}),
            false,
            "ClickPipe e0000000-0000-4000-8000-000000000006 deleted\n",
        ),
        (
            serde_json::json!({"name": "events-pipe"}),
            true,
            "{\"deleted\":\"e0000000-0000-4000-8000-000000000006\"}\n",
        ),
    ] {
        let output = invoke_clickpipe_delete(result.clone(), json).await;
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            expected,
            "{result} json={json}"
        );
    }
}

fn kinesis_protobuf_args<'a>(
    operation: &'a str,
    format: &'a str,
    schema: Option<&'a str>,
) -> Vec<&'a str> {
    let mut args = kinesis_auth_args(operation, &[]);
    let format_index = args.iter().position(|arg| *arg == "--format").unwrap() + 1;
    args[format_index] = format;
    if let Some(schema) = schema {
        args.extend(["--protobuf-schema-file", schema]);
    }
    args
}

#[tokio::test]
async fn kinesis_protobuf_empty_stdin_is_a_usage_error_and_missing_file_stays_io() {
    let mock = MockServer::start().await;
    let args = kinesis_protobuf_args("create", "Protobuf", Some("-"));
    for json in [false, true] {
        let project = tempfile::tempdir().unwrap();
        let mut command = Command::new(clickhousectl_binary());
        command
            .isolated_env()
            .env("DO_NOT_TRACK", "1")
            .isolated_home(project.path())
            .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
            .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
            .current_dir(project.path())
            .args(["cloud", "--url", &mock.uri()])
            .args(&args)
            .stdin(Stdio::null());
        if json {
            command.arg("--json");
        }
        let output = command.output().unwrap();
        assert_eq!(output.status.code(), Some(2), "json={json}: {output:?}");
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            stderr.contains("Protobuf") && stderr.contains("stdin"),
            "{stderr}"
        );
        assert!(serde_json::from_slice::<Value>(&output.stderr).is_err());
    }
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &kinesis_protobuf_args("create", "Protobuf", Some("/missing/schema.proto")),
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(cloud_runtime_error(&output)["code"], "io");
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn kinesis_protobuf_schema_can_be_read_from_stdin() {
    let raw = "syntax = \"proto3\"; message Event {}";
    let mock = start_mock_clickpipes_api().await;
    let args = [
        "clickpipe",
        "create",
        "kinesis",
        "--clickhouse",
        "d0000000-0000-4000-8000-00000000000d",
        "--org",
        "c0000000-0000-4000-8000-00000000000c",
        "--stream-name",
        "events",
        "--region",
        "us-east-1",
        "--format",
        "Protobuf",
        "--protobuf-schema-file",
        "-",
        "--name",
        "pipe",
        "--database",
        "default",
        "--table",
        "events",
        "--column",
        "id:Int64",
    ];
    let body = invoke_cli_capture_body_with_stdin(&mock, &args, raw.as_bytes()).await;
    assert_eq!(
        body["source"]["kinesis"]["protobufSchema"],
        "c3ludGF4ID0gInByb3RvMyI7IG1lc3NhZ2UgRXZlbnQge30="
    );
}

/// `--clickhouse` falls back to the `cloud use` pin and an explicit flag wins;
/// a `--clickpipe` ID is used as is, so no ClickPipe list is read.
#[tokio::test]
async fn clickpipe_commands_use_the_service_pin_unless_clickhouse_is_passed() {
    const ORG: &str = "a0000000-0000-4000-8000-000000000001";
    const PINNED: &str = "b0000000-0000-4000-8000-00000000000b";
    const FLAGGED: &str = "b0000000-0000-4000-8000-0000000000bb";
    const PIPE: &str = "e0000000-0000-4000-8000-000000000001";
    let mock = MockServer::start().await;
    for service in [PINNED, FLAGGED] {
        let pipes = format!("/v1/organizations/{ORG}/services/{service}/clickpipes");
        Mock::given(method("GET"))
            .and(path(format!("{pipes}/{PIPE}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"result": {"id": PIPE, "name": service}})),
            )
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("GET"))
            .and(path(pipes))
            .respond_with(ResponseTemplate::new(500))
            .expect(0)
            .mount(&mock)
            .await;
    }
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join(".clickhouse")).unwrap();
    std::fs::write(
        project.path().join(".clickhouse/context.json"),
        serde_json::json!({
            "version": 1,
            "api_url": format!("{}/v1", mock.uri()),
            "org": {"id": ORG},
            "clickhouse": {"id": PINNED},
        })
        .to_string(),
    )
    .unwrap();
    let run = |extra: &[&str]| {
        cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
            .args(["clickpipe", "get", "--clickpipe", PIPE])
            .args(extra)
            .output()
            .unwrap()
    };

    let pinned = run(&[]);
    assert_success(&pinned);
    let shown: Value = serde_json::from_slice(&pinned.stdout).unwrap();
    assert_eq!(shown["name"], PINNED);
    assert!(
        String::from_utf8_lossy(&pinned.stderr).contains(PINNED),
        "{}",
        String::from_utf8_lossy(&pinned.stderr)
    );

    let flagged = run(&["--clickhouse", FLAGGED]);
    assert_success(&flagged);
    let shown: Value = serde_json::from_slice(&flagged.stdout).unwrap();
    assert_eq!(shown["name"], FLAGGED);
    assert!(
        !String::from_utf8_lossy(&flagged.stderr).contains(PINNED),
        "{}",
        String::from_utf8_lossy(&flagged.stderr)
    );
}

// `--wait`. The classifier, deadline, timeout and `operation_failed` paths are
// covered once in `src/cloud/wait.rs` and `tests/cloud/services.rs`; these cover
// the ClickPipes wiring and what is specific to ClickPipes.

const WAIT_ORG: &str = "a0000000-0000-4000-8000-000000000001";
const WAIT_SERVICE: &str = "b0000000-0000-4000-8000-00000000000b";
const WAIT_PIPE: &str = "e0000000-0000-4000-8000-000000000009";

fn wait_pipe_path() -> String {
    format!("/v1/organizations/{WAIT_ORG}/services/{WAIT_SERVICE}/clickpipes/{WAIT_PIPE}")
}

fn pipe_in(state: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "result": {"id": WAIT_PIPE, "name": "events", "state": state},
        "status": 200,
        "requestId": "stub-clickpipe",
    }))
}

/// Answers GET `read_path` with `responses` in order, repeating the last.
async fn mount_reads(mock: &MockServer, read_path: String, responses: Vec<ResponseTemplate>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let index = AtomicUsize::new(0);
    Mock::given(method("GET"))
        .and(path(read_path))
        .respond_with(move |_: &wiremock::Request| {
            let at = index.fetch_add(1, Ordering::SeqCst);
            responses[at.min(responses.len() - 1)].clone()
        })
        .mount(mock)
        .await;
}

async fn reads_of(mock: &MockServer, read_path: &str) -> usize {
    mock.received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.method.as_str() == "GET" && request.url.path() == read_path)
        .count()
}

/// `cloud --json <args> --org <WAIT_ORG>` with 20 ms polls.
fn invoke_wait(mock: &MockServer, args: &[&str]) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let url = mock.uri();
    let mut argv = vec!["cloud", "--url", &url, "--json"];
    argv.extend(args);
    argv.extend(["--org", WAIT_ORG]);
    Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .isolated_home(dir.path())
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .env("CHCTL_WAIT_POLL_INTERVAL_MS", "20")
        .current_dir(dir.path())
        .args(argv)
        .output()
        .expect("failed to run clickhousectl")
}

fn wait_create_kafka<'a>(extra: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec![
        "clickpipe",
        "create",
        "kafka",
        "--clickhouse",
        WAIT_SERVICE,
        "--name",
        "events",
        "--brokers",
        "broker:9092",
        "--topics",
        "topic",
        "--format",
        "JSONEachRow",
        "--database",
        "default",
        "--table",
        "events",
        "--column",
        "id:Int64",
        "--kafka-type",
        "kafka",
        "--auth",
        "PLAIN",
        "--username",
        "u",
        "--password",
        "p",
    ];
    args.extend(extra);
    args
}

#[tokio::test]
async fn clickpipe_create_names_its_poll_and_wait_follows_it_to_running() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!(
            "/v1/organizations/{WAIT_ORG}/services/{WAIT_SERVICE}/clickpipes"
        )))
        .respond_with(pipe_in("Provisioning"))
        .expect(2)
        .mount(&mock)
        .await;
    mount_reads(
        &mock,
        wait_pipe_path(),
        vec![pipe_in("Provisioning"), pipe_in("Running")],
    )
    .await;

    // Without --wait: the created pipe, and `next` naming the poll.
    let output = invoke_wait(&mock, &wait_create_kafka(&[]));
    assert_success(&output);
    let (pipe, next) = take_next(&output.stdout);
    assert_eq!(pipe["state"], "Provisioning");
    let next = next.expect("a created pipe names its poll");
    assert_eq!(
        next["command"],
        format!(
            "clickhousectl cloud clickpipe get --clickhouse {WAIT_SERVICE} --clickpipe {WAIT_PIPE} --org {WAIT_ORG} --json"
        )
    );
    assert_eq!(reads_of(&mock, &wait_pipe_path()).await, 0);

    // With --wait: the pipe as the last probe read it, and no `next`.
    let output = invoke_wait(&mock, &wait_create_kafka(&["--wait"]));
    assert_success(&output);
    let (pipe, next) = take_next(&output.stdout);
    assert_eq!(pipe["state"], "Running");
    assert!(next.is_none(), "a finished wait has nothing to poll");
    let (events, error) = wait_events_and_error(&output.stderr);
    assert!(error.is_none());
    assert_eq!(events[0]["event"], "wait_start");
    assert_eq!(events[0]["resource"], "clickpipe");
    assert_eq!(events[0]["operation"], "create");
    assert_eq!(events[0]["id"], WAIT_PIPE);
    assert_eq!(events.last().unwrap()["state"], "Running");
    assert_eq!(reads_of(&mock, &wait_pipe_path()).await, 2);
}

/// A resync is accepted while the pipe still reads `Running`, so the wait
/// must see it leave `Running` before a `Running` counts.
#[tokio::test]
async fn clickpipe_resync_wait_does_not_finish_on_the_first_running_probe() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(format!("{}/state", wait_pipe_path())))
        .and(body_json(serde_json::json!({"command": "resync"})))
        .respond_with(pipe_in("Running"))
        .expect(1)
        .mount(&mock)
        .await;
    mount_reads(
        &mock,
        wait_pipe_path(),
        vec![pipe_in("Running"), pipe_in("Resync"), pipe_in("Running")],
    )
    .await;

    let output = invoke_wait(
        &mock,
        &[
            "clickpipe",
            "resync",
            "--clickhouse",
            WAIT_SERVICE,
            "--clickpipe",
            WAIT_PIPE,
            "--wait",
        ],
    );
    assert_success(&output);
    let (pipe, next) = take_next(&output.stdout);
    assert_eq!(pipe["state"], "Running");
    assert!(next.is_none());
    assert_eq!(
        reads_of(&mock, &wait_pipe_path()).await,
        3,
        "the first Running probe is not the resync's"
    );
    let (events, _) = wait_events_and_error(&output.stderr);
    let states: Vec<&Value> = events
        .iter()
        .filter(|event| event["event"] == "wait_state")
        .map(|event| &event["state"])
        .collect();
    assert_eq!(states, ["Running", "Resync", "Running"], "{events:?}");
}

/// `PendingAcceptance` waits on the owner of the source account: the wait
/// keeps going and its progress says so.
#[tokio::test]
async fn reverse_private_endpoint_create_wait_notes_pending_acceptance() {
    let endpoint = |status: &str| {
        let mut endpoint = reverse_private_endpoint_json();
        endpoint["status"] = serde_json::json!(status);
        reverse_private_endpoint_envelope(endpoint)
    };
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(RPE_COLLECTION_PATH))
        .respond_with(endpoint("Provisioning"))
        .expect(1)
        .mount(&mock)
        .await;
    mount_reads(
        &mock,
        reverse_private_endpoint_path(),
        vec![endpoint("PendingAcceptance"), endpoint("Ready")],
    )
    .await;

    let output = invoke_wait(
        &mock,
        &[
            "clickpipe",
            "reverse-private-endpoint",
            "create",
            "--clickhouse",
            WAIT_SERVICE,
            "--description",
            "warehouse",
            "--type",
            "VPC_ENDPOINT_SERVICE",
            "--vpc-endpoint-service-name",
            "com.amazonaws.vpce.us-east-1.vpce-svc-1",
            "--wait",
        ],
    );
    assert_success(&output);
    let (endpoint, next) = take_next(&output.stdout);
    assert_eq!(endpoint["status"], "Ready");
    assert!(next.is_none());
    let (events, _) = wait_events_and_error(&output.stderr);
    let pending = events
        .iter()
        .find(|event| event["state"] == "PendingAcceptance")
        .expect("a PendingAcceptance event");
    assert!(
        pending["note"]
            .as_str()
            .is_some_and(|note| !note.is_empty()),
        "{pending}"
    );
    let ready = events
        .iter()
        .find(|event| event["state"] == "Ready")
        .unwrap();
    assert!(ready.get("note").is_none(), "{ready}");
}

/// The PATCH answers with the old allocation, so the wait polls `get` until
/// the requested CPU shows.
#[tokio::test]
async fn clickpipe_cdc_scaling_update_wait_polls_until_the_requested_cpu_shows() {
    let mock = MockServer::start().await;
    let old = serde_json::json!({ "replicaCpuMillicores": 1000, "replicaMemoryGb": 4.0 });
    let new = serde_json::json!({ "replicaCpuMillicores": 2000, "replicaMemoryGb": 8.0 });
    Mock::given(method("PATCH"))
        .and(path(CDC_SCALING_PATH))
        .and(body_json(new.clone()))
        .respond_with(cdc_scaling_envelope(old.clone()))
        .expect(1)
        .mount(&mock)
        .await;
    mount_reads(
        &mock,
        CDC_SCALING_PATH.to_string(),
        vec![cdc_scaling_envelope(old), cdc_scaling_envelope(new.clone())],
    )
    .await;

    let output = invoke_wait(
        &mock,
        &[
            "clickpipe",
            "cdc-scaling",
            "update",
            "--clickhouse",
            WAIT_SERVICE,
            "--cpu-millicores",
            "2000",
            "--memory-gb",
            "8",
            "--wait",
        ],
    );
    assert_success(&output);
    let (scaling, next) = take_next(&output.stdout);
    assert_eq!(scaling, new);
    assert!(next.is_none());
    assert_eq!(reads_of(&mock, CDC_SCALING_PATH).await, 2);
}
