//! `cloud postgres` (src/cloud/postgres/).

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;
use wiremock::matchers::{body_json, header, method, path, path_regex, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

#[tokio::test]
async fn postgres_metrics_sends_exact_query_supports_oauth_and_preserves_json() {
    let mock = MockServer::start().await;
    let postgres_id = "11111111-2222-3333-4444-555555555555";
    let result = serde_json::json!({
        "metrics": [{
            "key": "cpu",
            "name": "CPU usage",
            "description": "Average CPU usage",
            "unit": "percent",
            "series": [{
                "label": "primary",
                "dataPoints": [
                    { "timestamp": 1776337200, "value": 12.5 },
                    { "timestamp": 1776337260, "value": 13.25 }
                ]
            }]
        }, {
            "key": "replication-lag",
            "series": []
        }]
    });
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{postgres_id}/metrics"
        )))
        .and(query_param("from_date", "2026-04-16T11:00:00.000Z"))
        .and(query_param("to_date", "2026-04-16T12:00:00.000Z"))
        .and(query_param("bucket_size_seconds", "60"))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-postgres-metrics"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "--json",
            "postgres",
            "metrics",
            "--postgres",
            postgres_id,
            "--from-date",
            "2026-04-16T12:00:00+01:00",
            "--to-date",
            "2026-04-16T13:00:00+01:00",
            "--bucket-size-seconds",
            "60",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let query: Vec<_> = requests[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    assert_eq!(
        query,
        [
            (
                "from_date".to_string(),
                "2026-04-16T11:00:00.000Z".to_string()
            ),
            (
                "to_date".to_string(),
                "2026-04-16T12:00:00.000Z".to_string()
            ),
            ("bucket_size_seconds".to_string(), "60".to_string()),
        ]
    );
}

#[tokio::test]
async fn postgres_metrics_handler_rejects_a_reverse_range_before_any_request() {
    let mock = MockServer::start().await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "metrics",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--from-date",
            "2026-04-16T13:00:00Z",
            "--to-date",
            "2026-04-16T12:00:00Z",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn postgres_metrics_omits_bucket_and_renders_every_sparse_series_and_point() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/metrics",
        ))
        .and(query_param("from_date", "2026-04-16T12:00:00.000Z"))
        .and(query_param("to_date", "2026-04-16T13:00:00.000Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "metrics": [{
                    "key": "connections",
                    "name": "Open connections",
                    "description": "Connections by role",
                    "unit": "connections",
                    "series": [{
                        "label": "{role=\"primary\",zone=\"eu-west-1\"}",
                        "dataPoints": [
                            { "timestamp": 1776337200, "value": 4 },
                            { "timestamp": 1776337200 }
                        ]
                    }, {
                        "label": "custom label / tenant=a,b",
                        "dataPoints": []
                    }, {}]
                }, {
                    "key": "empty-series",
                    "series": []
                }, {
                    "key": "absent-series"
                }]
            },
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "postgres",
            "metrics",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--from-date",
            "2026-04-16T12:00:00Z",
            "--to-date",
            "2026-04-16T13:00:00Z",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "metrics:\n\
         \x20 - description: Connections by role\n\
         \x20   key: connections\n\
         \x20   name: Open connections\n\
         \x20   series:\n\
         \x20     - dataPoints:\n\
         \x20         1: 2026-04-16T11:00:00Z  4 connections\n\
         \x20         2: 2026-04-16T11:00:00Z  -\n\
         \x20       label: {role=\"primary\",zone=\"eu-west-1\"}\n\
         \x20     - dataPoints: []\n\
         \x20       label: custom label / tenant=a,b\n\
         \x20     - dataPoints: -\n\
         \x20   unit: connections\n\
         \x20 - key: empty-series\n\
         \x20   series: []\n\
         \x20 - key: absent-series\n\
         \x20   series: -\n"
    );
    let requests = mock.received_requests().await.unwrap();
    let query: Vec<_> = requests[0].url.query_pairs().collect();
    assert_eq!(query.len(), 2, "unexpected query parameters: {query:?}");
    assert!(
        query.iter().all(|(key, _)| key != "bucket_size_seconds"),
        "bucket size must be omitted when the flag is absent: {query:?}"
    );
}

fn invoke_postgres_logs(
    mock: &MockServer,
    home: &Path,
    json: bool,
    args: &[&str],
) -> std::process::Output {
    let mut command = Command::new(clickhousectl_binary());
    command.isolated_env();
    command
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .current_dir(home)
        .args(["cloud", "--url", &mock.uri()]);
    if json {
        command.arg("--json");
    }
    command
        .args([
            "postgres",
            "logs",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
        ])
        .args(args);
    command.output().expect("failed to spawn clickhousectl")
}

#[tokio::test]
async fn postgres_logs_routes_all_query_parameters_and_preserves_json_with_oauth() {
    let mock = MockServer::start().await;
    let result = serde_json::json!([
        {
            "timestamp": "2026-08-01T12:00:00Z",
            "severity": "LOG",
            "body": "{\"message\":\"checkpoint complete\",\"detail\":\"all buffers written\"}"
        },
        { "severity": "WARNING" }
    ]);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/logs",
        ))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-postgres-logs"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let output = invoke_postgres_logs(
        &mock,
        &home,
        true,
        &[
            "--from-date",
            "2026-08-01T00:00:00+01:00",
            "--to-date",
            "2026-08-02T00:00:00+01:00",
            "--body-contains",
            "checkpoint complete",
            "--severity",
            "LOG",
            "--sort-order",
            "asc",
            "--limit",
            "2000",
            "--offset",
            "0",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].body.is_empty(), "GET must not carry a body");
    let query: std::collections::BTreeMap<_, _> = requests[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    assert_eq!(
        query,
        std::collections::BTreeMap::from([
            (
                "body_contains".to_string(),
                "checkpoint complete".to_string()
            ),
            (
                "from_date".to_string(),
                "2026-08-01T00:00:00+01:00".to_string()
            ),
            ("limit".to_string(), "2000".to_string()),
            ("offset".to_string(), "0".to_string()),
            ("severity".to_string(), "LOG".to_string()),
            ("sort_order".to_string(), "asc".to_string()),
            (
                "to_date".to_string(),
                "2026-08-02T00:00:00+01:00".to_string()
            ),
        ])
    );
}

#[tokio::test]
async fn postgres_logs_minimal_query_and_sparse_human_output() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/logs"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [
                {
                    "timestamp": "2026-08-01T12:00:00Z",
                    "severity": "LOG",
                    "body": "{\"message\":\"checkpoint complete\",\"detail\":\"all buffers written\"}"
                },
                { "severity": "WARNING", "body": "recovery complete" },
                { "body": "{\"message\":42,\"detail\":\"kept\"}" },
                {}
            ],
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let home = tempfile::tempdir().unwrap();
    let output = invoke_postgres_logs(
        &mock,
        home.path(),
        false,
        &[
            "--from-date",
            "2026-08-01T00:00:00Z",
            "--to-date",
            "2026-08-02T00:00:00Z",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--api-key",
            "logs-key",
            "--api-secret",
            "logs-secret",
        ],
    );

    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    for heading in ["Timestamp", "Severity", "Message"] {
        assert!(stdout.contains(heading), "{heading} missing from: {stdout}");
    }
    assert!(stdout.contains("2026-08-01T12:00:00Z"), "{stdout}");
    assert!(stdout.contains("checkpoint complete"), "{stdout}");
    assert!(!stdout.contains("all buffers written"), "{stdout}");
    assert!(stdout.contains("recovery complete"), "{stdout}");
    assert!(
        stdout.contains(r#"{"message":42,"detail":"kept"}"#),
        "{stdout}"
    );
    let absent_row = stdout
        .lines()
        .rfind(|line| line.contains('|'))
        .expect("missing final table row");
    assert_eq!(absent_row.matches('-').count(), 3, "{absent_row}");
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url.query(),
        Some("from_date=2026-08-01T00%3A00%3A00Z&to_date=2026-08-02T00%3A00%3A00Z")
    );
}

#[tokio::test]
async fn postgres_slow_query_list_sends_exact_query_supports_oauth_and_preserves_json() {
    let mock = MockServer::start().await;
    let result = serde_json::json!([{
        "queryId": "query-1",
        "queryText": "SELECT * FROM events WHERE id = $1",
        "dbName": "app db",
        "dbUser": "reader+worker",
        "dbOperation": "SELECT",
        "app": "reporting/api",
        "callCount": 42,
        "errorCount": 1,
        "totalDurationUs": 950000.25,
        "avgDurationUs": 1190.8419405320817,
        "maxDurationUs": 81000.75,
        "p50DurationUs": 18000.25,
        "p95DurationUs": 70000.5,
        "p99DurationUs": 80000.125,
        "totalRows": 420,
        "totalSharedBlksRead": 12,
        "totalSharedBlksHit": 900,
        "totalCpuTimeUs": 700000,
        "totalWalBytes": 128
    }]);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/slowQueryPatterns",
        ))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-slow-query-list"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "--json",
            "postgres",
            "slow-queries",
            "list",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--from-date",
            "2026-04-16T12:00:00+01:00",
            "--to-date",
            "2026-04-16T13:00:00+01:00",
            "--db-name",
            "app db",
            "--db-user",
            "reader+worker",
            "--db-operation",
            "SELECT & EXPLAIN",
            "--app",
            "reporting/api",
            "--sort-by",
            "total_cpu_time",
            "--sort-order",
            "asc",
            "--limit",
            "500",
            "--offset",
            "0",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let query: Vec<_> = requests[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    assert_eq!(
        query,
        [
            (
                "from_date".to_string(),
                "2026-04-16T11:00:00.000Z".to_string()
            ),
            (
                "to_date".to_string(),
                "2026-04-16T12:00:00.000Z".to_string()
            ),
            ("db_name".to_string(), "app db".to_string()),
            ("db_user".to_string(), "reader+worker".to_string()),
            ("db_operation".to_string(), "SELECT & EXPLAIN".to_string()),
            ("app".to_string(), "reporting/api".to_string()),
            ("sort_by".to_string(), "total_cpu_time".to_string()),
            ("sort_order".to_string(), "asc".to_string()),
            ("limit".to_string(), "500".to_string()),
            ("offset".to_string(), "0".to_string()),
        ]
    );
}

#[tokio::test]
async fn postgres_slow_query_list_omits_filters_and_renders_sparse_human_output() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/slowQueryPatterns",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [
                {
                    "queryId": "query-1",
                    "queryText": "SELECT * FROM events WHERE id = $1",
                    "callCount": 2,
                    "avgDurationUs": 1190.8419405320817,
                    "totalDurationUs": 2381.6838810641634,
                    "p95DurationUs": 2000.25
                },
                {
                    "queryId": "query-2",
                    "totalDurationUs": 0.125
                }
            ],
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "postgres",
            "slow-queries",
            "list",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--from-date",
            "2026-04-16T12:00:00Z",
            "--to-date",
            "2026-04-16T13:00:00Z",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    for value in [
        "query-1",
        "SELECT * FROM events WHERE id = $1",
        "query-2",
        "0.125",
    ] {
        assert!(stdout.contains(value), "missing {value:?} from:\n{stdout}");
    }
    assert!(!stdout.contains("p95DurationUs"), "{stdout}");
    let requests = mock.received_requests().await.unwrap();
    let query: Vec<_> = requests[0].url.query_pairs().collect();
    assert_eq!(query.len(), 2, "unexpected query parameters: {query:?}");
}

#[tokio::test]
async fn postgres_blocking_query_list_sends_exact_query_supports_oauth_and_preserves_json() {
    let mock = MockServer::start().await;
    let result = serde_json::json!([{
        "blockedQueryId": "query-1",
        "blockedQuery": "UPDATE accounts SET balance = balance - $1 WHERE id = $2",
        "blockedMode": "ShareLock",
        "blockedPids": [4242, 4243],
        "blockedUsers": ["writer"],
        "blockedApps": ["billing"],
        "database": "app db",
        "blockingQueryId": "query-2",
        "blockingQuery": "UPDATE accounts SET balance = $1 WHERE id = $2",
        "blockingPids": [4100],
        "blockingUsers": ["writer"],
        "blockingApps": [],
        "blockingDatabase": "app db",
        "blockingInternal": false,
        "blockingPrepared": false,
        "blockingSeenWaiting": false,
        "latestBlockingState": "idle in transaction",
        "latestBlockingBackendType": "client backend",
        "latestBlockingXactSeconds": 31.25,
        "lockType": "transactionid",
        "longestWaitSeconds": 12.5,
        "samples": 7,
        "sessions": 2,
        "lastSeen": "2026-04-16T11:45:00Z"
    }]);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/blockingQueries",
        ))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-blocking-query-list"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "--json",
            "postgres",
            "blocking-queries",
            "list",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--from-date",
            "2026-04-16T12:00:00+01:00",
            "--to-date",
            "2026-04-16T13:00:00+01:00",
            "--db-name",
            "app db",
            "--db-user",
            "reader+worker",
            "--app",
            "",
            "--limit",
            "2000",
            "--offset",
            "0",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let query: Vec<_> = requests[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    assert_eq!(
        query,
        [
            (
                "from_date".to_string(),
                "2026-04-16T11:00:00.000Z".to_string()
            ),
            (
                "to_date".to_string(),
                "2026-04-16T12:00:00.000Z".to_string()
            ),
            ("db_name".to_string(), "app db".to_string()),
            ("db_user".to_string(), "reader+worker".to_string()),
            // An empty `--app` is sent, matching sessions with no app name.
            ("app".to_string(), String::new()),
            ("limit".to_string(), "2000".to_string()),
            ("offset".to_string(), "0".to_string()),
        ]
    );
}

#[tokio::test]
async fn postgres_blocking_query_list_resolves_name_omits_filters_and_renders_human_output() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"result": [{"id": POSTGRES_ID, "name": "analytics"}]}),
        ))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}/blockingQueries"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [
                {
                    "blockedQuery": "ALTER TABLE events ADD COLUMN x int",
                    "blockingQuery": "SELECT * FROM events",
                    "lockType": "relation",
                    "blockedMode": "AccessExclusiveLock",
                    "sessions": 1,
                    "samples": 4
                },
                { "blockingPrepared": true }
            ],
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "postgres",
            "blocking-queries",
            "list",
            "--postgres",
            "analytics",
            "--from-date",
            "2026-04-16T12:00:00Z",
            "--to-date",
            "2026-04-16T13:00:00Z",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    for value in [
        "ALTER TABLE events ADD COLUMN x int",
        "SELECT * FROM events",
        "relation (AccessExclusiveLock)",
    ] {
        assert!(stdout.contains(value), "missing {value:?} from:\n{stdout}");
    }
    assert!(!stdout.contains("samples"), "{stdout}");
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    let query: Vec<_> = requests[1].url.query_pairs().collect();
    assert_eq!(query.len(), 2, "unexpected query parameters: {query:?}");
}

#[tokio::test]
async fn postgres_slow_query_get_has_distinct_query_and_preserves_recent_executions() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "aggregate": {
            "queryId": "query-1",
            "queryText": "SELECT $1",
            "dbName": "app db",
            "dbUser": "reader+worker",
            "dbOperation": "SELECT & EXPLAIN",
            "app": "reporting/api",
            "callCount": 2,
            "avgDurationUs": 1190.8419405320817,
            "p50DurationUs": 1100.25,
            "p95DurationUs": 1800.5,
            "p99DurationUs": 1950.125
        },
        "recentExecutions": [{
            "queryId": "query-1",
            "queryText": "SELECT 42",
            "timestamp": "2026-04-16T12:30:00Z",
            "durationUs": 1234.56789,
            "rows": 1,
            "errMessage": "optional detail"
        }]
    });
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/slowQueryPatterns/query-1",
        ))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-slow-query-detail"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "--json",
            "postgres",
            "slow-queries",
            "get",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--query-id",
            "query-1",
            "--db-name",
            "app db",
            "--db-user",
            "reader+worker",
            "--db-operation",
            "SELECT & EXPLAIN",
            "--app",
            "reporting/api",
            "--timestamp",
            "2026-04-16T12:30:00+01:00",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
    let requests = mock.received_requests().await.unwrap();
    let query: Vec<_> = requests[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    assert_eq!(
        query,
        [
            ("db_name".to_string(), "app db".to_string()),
            ("db_user".to_string(), "reader+worker".to_string()),
            ("db_operation".to_string(), "SELECT & EXPLAIN".to_string()),
            ("app".to_string(), "reporting/api".to_string()),
            (
                "timestamp".to_string(),
                "2026-04-16T11:30:00.000Z".to_string()
            ),
        ]
    );
}

#[tokio::test]
async fn postgres_slow_query_get_resolves_name_omits_optional_query_and_renders_sparse_detail() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"result": [{"id": POSTGRES_ID, "name": "analytics"}]}),
        ))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}/slowQueryPatterns/query-1"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "aggregate": { "queryId": "query-1", "avgDurationUs": 1190.8419405320817, "p99DurationUs": 2000.25 },
                "recentExecutions": [{ "timestamp": "2026-04-16T12:30:00Z", "durationUs": 1234.56789, "rows": 1 }]
            },
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "postgres",
            "slow-queries",
            "get",
            "--postgres",
            "analytics",
            "--query-id",
            "query-1",
            "--db-name",
            "app",
            "--db-user",
            "reader",
            "--db-operation",
            "SELECT",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("avgDurationUs: 1190.8419405320817"),
        "{stdout}"
    );
    assert!(stdout.contains("p99DurationUs: 2000.25"), "{stdout}");
    assert!(stdout.contains("durationUs: 1234.56789"), "{stdout}");
    assert!(stdout.contains("rows: 1"), "{stdout}");
    for text in [
        "aggregate:",
        "queryId: query-1",
        "recentExecutions:",
        "timestamp: 2026-04-16T12:30:00Z",
    ] {
        assert!(stdout.contains(text), "missing {text:?} from:\n{stdout}");
    }
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    let query: Vec<_> = requests[1].url.query_pairs().collect();
    assert_eq!(query.len(), 3, "unexpected query parameters: {query:?}");
    assert!(
        query
            .iter()
            .all(|(key, _)| key != "app" && key != "timestamp"),
        "optional detail filters must be omitted: {query:?}"
    );
}

#[tokio::test]
async fn postgres_prometheus_service_uses_oauth_and_returns_a_json_string() {
    let mock = MockServer::start().await;
    let metrics = "# HELP pg_up Whether Postgres is available.\n# TYPE pg_up gauge\npg_up 1\n";
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/prometheus",
        ))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/plain; charset=UTF-8")
                .set_body_string(metrics),
        )
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "--json",
            "postgres",
            "prometheus",
            "service",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<String>(&output.stdout).unwrap(),
        metrics
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url.query(), None);
}

#[tokio::test]
async fn postgres_prometheus_org_preserves_raw_text_and_agent_mode_is_json() {
    let mock = MockServer::start().await;
    let metrics = "# TYPE pg_connections gauge\npg_connections{service=\"b0000000-0000-4000-8000-00000000a001\"} 4\n";
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/prometheus",
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/plain; charset=UTF-8")
                .set_body_string(metrics),
        )
        .expect(2)
        .mount(&mock)
        .await;

    let args = [
        "postgres",
        "prometheus",
        "org",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    assert_eq!(human.stdout, metrics.as_bytes());

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let agent = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("AI_AGENT", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(project.path())
        .args(["cloud", "--url", &mock.uri()])
        .args(args)
        .output()
        .unwrap();
    assert_success(&agent);
    assert_eq!(
        serde_json::from_slice::<String>(&agent.stdout).unwrap(),
        metrics
    );

    for request in mock.received_requests().await.unwrap() {
        assert_eq!(request.url.query(), None);
    }
}

#[tokio::test]
async fn postgres_delete_json_emits_the_resource_object_not_the_envelope() {
    let mock = MockServer::start().await;
    let postgres_id = "11111111-2222-3333-4444-555555555555";
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{postgres_id}"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "id": postgres_id,
                "name": "my-postgres",
                "state": "running",
            },
            "status": 200,
            "requestId": "stub-postgres-get",
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{postgres_id}"
        )))
        .respond_with(successful_delete_response("stub-postgres-delete"))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "delete",
            "--postgres",
            postgres_id,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    let stdout: Value = serde_json::from_str(String::from_utf8_lossy(&output.stdout).trim())
        .expect("stdout should be the resource object as JSON");
    assert_eq!(stdout["id"], postgres_id);
    assert_eq!(stdout["name"], "my-postgres");
    assert_eq!(stdout["state"], "running");
    assert_eq!(stdout["next"]["until_error_code"], "resource_not_found");
    assert!(
        stdout.get("status").is_none() && stdout.get("requestId").is_none(),
        "must not emit the raw API envelope, got: {stdout}"
    );
}

/// The API clears tags omitted from a PATCH, so non-tag updates echo the current snapshot.
#[tokio::test]
async fn postgres_update_preserves_tags_when_changing_other_fields() {
    let mock = MockServer::start().await;
    let postgres_id = "11111111-2222-3333-4444-555555555555";
    let postgres_path =
        format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{postgres_id}");
    let tags = serde_json::json!([
        {"key": "env", "value": "prod"},
        {"key": "owner", "value": "me"},
        {"key": "key-only"},
        {"key": "empty", "value": ""}
    ]);
    Mock::given(method("GET"))
        .and(path(&postgres_path))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": postgres_id, "tags": tags},
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(&postgres_path))
        .and(body_json(serde_json::json!({
            "name": "renamed-pg", "size": "c6gd.large", "haType": "async",
            "deletionProtection": false, "tags": tags
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": postgres_id, "tags": tags},
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "update",
            "--postgres",
            postgres_id,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--new-name",
            "renamed-pg",
            "--size",
            "c6gd.large",
            "--ha-type",
            "async",
            "--deletion-protection",
            "false",
        ],
    );
    assert_success(&output);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("GET".into(), postgres_path.clone()),
            ("PATCH".into(), postgres_path)
        ]
    );
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output["tags"], tags);
    // `haType` flips on acceptance, so an HA change gets no hint.
    assert_eq!(output.get("next"), None);
}

#[tokio::test]
async fn postgres_update_without_tag_flags_refuses_incomplete_or_failed_reads() {
    for response in [
        ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": {}})),
        ResponseTemplate::new(500).set_body_json(serde_json::json!({"error": "read failed"})),
    ] {
        let mock = MockServer::start().await;
        let postgres_id = "11111111-2222-3333-4444-555555555555";
        let postgres_path = format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{postgres_id}"
        );
        Mock::given(method("GET"))
            .and(path(&postgres_path))
            .respond_with(response)
            .expect(1)
            .mount(&mock)
            .await;
        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "postgres",
                "update",
                "--postgres",
                postgres_id,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
                "--new-name",
                "renamed",
            ],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert_eq!(
            received_request_shape(&mock).await,
            vec![("GET".into(), postgres_path)]
        );
    }
}

const POSTGRES_ID: &str = "11111111-2222-3333-4444-555555555555";

fn postgres_access_rules_response() -> Value {
    serde_json::json!([
        {"id": "rule-1", "source": "203.0.113.0/24", "portRange": "5432", "description": "office"},
        {"id": "rule-2", "source": "198.51.100.7/32", "portRange": "5432..6432"}
    ])
}

#[tokio::test]
async fn postgres_create_sends_access_rules_only_when_asked() {
    let base = serde_json::json!({
        "name": "pg1", "provider": "aws", "region": "us-east-1", "size": "c6gd.large"
    });
    let with_list = |list: Value| {
        let mut body = base.clone();
        body["ipAccessList"] = list;
        body
    };
    for (flags, expected) in [
        (
            vec!["--block-public-access"],
            with_list(serde_json::json!([])),
        ),
        (
            vec![
                "--ip-allow",
                "203.0.113.0/24:5432=office",
                "--ip-allow",
                "198.51.100.7:5432..6432",
                "--ip-allow",
                "192.0.2.1:6432=",
            ],
            with_list(serde_json::json!([
                {"source": "203.0.113.0/24", "portRange": "5432", "description": "office"},
                {"source": "198.51.100.7", "portRange": "5432..6432"},
                {"source": "192.0.2.1", "portRange": "6432", "description": ""}
            ])),
        ),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres",
            ))
            .and(body_json(expected.clone()))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {
                    "id": POSTGRES_ID,
                    "ipAccessList": postgres_access_rules_response(),
                },
            })))
            .expect(1)
            .mount(&mock)
            .await;
        let mut args = vec![
            "postgres",
            "create",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--name",
            "pg1",
            "--region",
            "us-east-1",
            "--size",
            "c6gd.large",
        ];
        args.extend(flags);
        let output = invoke_cli_with_cloud_credentials(&mock, &args);
        assert_success(&output);
        let output: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output["ipAccessList"], postgres_access_rules_response());
        assert_eq!(
            output["next"]["command"],
            format!(
                "clickhousectl cloud postgres get --postgres {POSTGRES_ID} --org a0000000-0000-4000-8000-000000000001 --json"
            )
        );
    }
}

#[tokio::test]
async fn postgres_update_sends_access_rule_patch() {
    let postgres_path =
        format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}");
    let tags = serde_json::json!([{"key": "env", "value": "prod"}]);
    for (flags, patch) in [(
        vec![
            "--add-ip-allow",
            "203.0.113.0/24:5432=office",
            "--remove-ip-allow",
            "rule-9",
            "--add-ip-allow",
            "203.0.113.0/24:6432",
            "--remove-ip-allow",
            "rule-8",
        ],
        serde_json::json!({
            "add": [
                {"source": "203.0.113.0/24", "portRange": "5432", "description": "office"},
                {"source": "203.0.113.0/24", "portRange": "6432"}
            ],
            "remove": [{"id": "rule-9"}, {"id": "rule-8"}]
        }),
    )] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(&postgres_path))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {"id": POSTGRES_ID, "tags": tags},
            })))
            .expect(1)
            .mount(&mock)
            .await;
        Mock::given(method("PATCH"))
            .and(path(&postgres_path))
            .and(body_json(
                serde_json::json!({"tags": tags, "ipAccessList": patch}),
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {
                    "id": POSTGRES_ID,
                    "tags": tags,
                    "ipAccessList": postgres_access_rules_response(),
                },
            })))
            .expect(1)
            .mount(&mock)
            .await;
        let mut args = vec![
            "postgres",
            "update",
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ];
        args.extend(flags);
        let output = invoke_cli_with_cloud_credentials(&mock, &args);
        assert_success(&output);
        let output: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output["ipAccessList"], postgres_access_rules_response());
    }
}

#[tokio::test]
async fn postgres_get_human_output_shows_access_rules_and_restore_point() {
    let mock = MockServer::start().await;
    mount_postgres_service_response(
        &mock,
        "GET",
        &format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}"),
        serde_json::json!({
            "id": POSTGRES_ID,
            "earliestRestoreTime": "2026-10-01T12:00:00Z",
            "ipAccessList": postgres_access_rules_response(),
        }),
    )
    .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "postgres",
            "get",
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("2026-10-01T12:00:00"), "{stdout}");
    for rule in postgres_access_rules_response().as_array().unwrap() {
        let line = stdout
            .lines()
            .find(|line| line.contains(rule["id"].as_str().unwrap()))
            .unwrap_or_else(|| panic!("missing {rule}: {stdout}"));
        for field in ["source", "portRange", "description"] {
            if let Some(value) = rule[field].as_str() {
                assert!(line.contains(value), "{field}: {line}");
            }
        }
    }
}

const RESTORE_SOURCE_ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

/// The allow-all rules the restore endpoint creates on every restored service.
fn postgres_restore_default_rules() -> Value {
    serde_json::json!([
        {"id": "default-5432", "source": "0.0.0.0/0", "portRange": "5432"},
        {"id": "default-6432", "source": "0.0.0.0/0", "portRange": "6432"}
    ])
}

fn postgres_restore_args(extra: &[&'static str]) -> Vec<&'static str> {
    let mut args = vec![
        "postgres",
        "restore",
        "--postgres",
        RESTORE_SOURCE_ID,
        "--name",
        "restored",
        "--restore-target",
        "2026-09-01T12:00:00Z",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    args.extend(extra);
    args
}

async fn mount_postgres_restore(mock: &MockServer, rules: Value) {
    Mock::given(method("POST"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{RESTORE_SOURCE_ID}/restoredService"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "id": POSTGRES_ID,
                "state": "creating",
                "tags": [{"key": "env", "value": "prod"}],
                "ipAccessList": rules,
            },
        })))
        .expect(1)
        .mount(mock)
        .await;
}

async fn mount_postgres_source(mock: &MockServer, service: Value, expected: u64) {
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{RESTORE_SOURCE_ID}"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": service,
        })))
        .expect(expected)
        .mount(mock)
        .await;
}

/// Expects the follow-up PATCH to echo the restored tags, which the API otherwise clears.
async fn mount_postgres_restored_patch(mock: &MockServer, patch: Value, applied: Value) {
    Mock::given(method("PATCH"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}"
        )))
        .and(body_json(serde_json::json!({
            "tags": [{"key": "env", "value": "prod"}],
            "ipAccessList": patch,
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": POSTGRES_ID, "ipAccessList": applied},
        })))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn postgres_restore_copies_the_source_access_rules() {
    let mock = MockServer::start().await;
    mount_postgres_source(
        &mock,
        serde_json::json!({"id": RESTORE_SOURCE_ID, "ipAccessList": postgres_access_rules_response()}),
        1,
    )
    .await;
    mount_postgres_restore(&mock, postgres_restore_default_rules()).await;
    let applied = serde_json::json!([
        {"id": "rule-11", "source": "203.0.113.0/24", "portRange": "5432", "description": "office"},
        {"id": "rule-12", "source": "198.51.100.7/32", "portRange": "5432..6432"}
    ]);
    mount_postgres_restored_patch(
        &mock,
        serde_json::json!({
            "add": [
                {"source": "203.0.113.0/24", "portRange": "5432", "description": "office"},
                {"source": "198.51.100.7/32", "portRange": "5432..6432"}
            ],
            "remove": [{"id": "default-5432"}, {"id": "default-6432"}]
        }),
        applied.clone(),
    )
    .await;

    let output = invoke_cli_with_cloud_credentials(&mock, &postgres_restore_args(&[]));
    assert_success(&output);
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output["ipAccessList"], applied);
    assert_eq!(
        output["next"]["command"],
        format!(
            "clickhousectl cloud postgres get --postgres {POSTGRES_ID} --org a0000000-0000-4000-8000-000000000001 --json"
        )
    );
    let source = format!(
        "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{RESTORE_SOURCE_ID}"
    );
    let restored =
        format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}");
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("GET".into(), source.clone()),
            ("POST".into(), format!("{source}/restoredService")),
            ("PATCH".into(), restored),
        ]
    );
}

#[tokio::test]
async fn postgres_restore_access_flags_replace_the_default_rules() {
    for (flags, add) in [
        (
            vec!["--ip-allow", "203.0.113.0/24:5432=office"],
            serde_json::json!([
                {"source": "203.0.113.0/24", "portRange": "5432", "description": "office"}
            ]),
        ),
        (vec!["--block-public-access"], serde_json::json!([])),
    ] {
        let mock = MockServer::start().await;
        mount_postgres_source(&mock, serde_json::json!({}), 0).await;
        mount_postgres_restore(&mock, postgres_restore_default_rules()).await;
        mount_postgres_restored_patch(
            &mock,
            serde_json::json!({
                "add": add,
                "remove": [{"id": "default-5432"}, {"id": "default-6432"}]
            }),
            serde_json::json!([]),
        )
        .await;

        let output = invoke_cli_with_cloud_credentials(&mock, &postgres_restore_args(&flags));
        assert_success(&output);
    }
}

#[tokio::test]
async fn postgres_restore_skips_the_patch_when_rules_already_match() {
    let mock = MockServer::start().await;
    mount_postgres_source(
        &mock,
        serde_json::json!({"ipAccessList": [
            {"id": "source-1", "source": "0.0.0.0/0", "portRange": "5432", "description": ""},
            {"id": "source-2", "source": "0.0.0.0/0", "portRange": "6432"}
        ]}),
        1,
    )
    .await;
    mount_postgres_restore(&mock, postgres_restore_default_rules()).await;

    let output = invoke_cli_with_cloud_credentials(&mock, &postgres_restore_args(&[]));
    assert_success(&output);
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output["ipAccessList"], postgres_restore_default_rules());
    assert_eq!(received_request_shape(&mock).await.len(), 2);
}

#[tokio::test]
async fn postgres_restore_refuses_a_source_without_complete_access_rules() {
    for source in [
        serde_json::json!({"id": RESTORE_SOURCE_ID}),
        serde_json::json!({"ipAccessList": [{"id": "rule-1", "portRange": "5432"}]}),
    ] {
        let mock = MockServer::start().await;
        mount_postgres_source(&mock, source, 1).await;

        let output = invoke_cli_with_cloud_credentials(&mock, &postgres_restore_args(&[]));
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains("--block-public-access"), "{stderr}");
        assert_eq!(received_request_shape(&mock).await.len(), 1);
    }
}

#[tokio::test]
async fn postgres_restore_rule_failure_names_the_restored_service() {
    let mock = MockServer::start().await;
    mount_postgres_restore(&mock, postgres_restore_default_rules()).await;
    Mock::given(method("PATCH"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}"
        )))
        .respond_with(ResponseTemplate::new(500).set_body_json(serde_json::json!({
            "status": 500,
            "error": "boom",
        })))
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &postgres_restore_args(&["--block-public-access"]),
    );
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(POSTGRES_ID), "{stderr}");
    assert!(stderr.contains("--remove-ip-allow"), "{stderr}");
}

#[tokio::test]
async fn postgres_restore_reads_rules_omitted_from_a_sparse_response() {
    let mock = MockServer::start().await;
    mount_postgres_service_response(
        &mock,
        "POST",
        &format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{RESTORE_SOURCE_ID}/restoredService"),
        serde_json::json!({"id": POSTGRES_ID}),
    )
    .await;
    mount_postgres_service_response(
        &mock,
        "GET",
        &format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}"),
        serde_json::json!({
            "id": POSTGRES_ID,
            "tags": [{"key": "env", "value": "prod"}],
            "ipAccessList": postgres_restore_default_rules(),
        }),
    )
    .await;
    mount_postgres_restored_patch(
        &mock,
        serde_json::json!({
            "add": [],
            "remove": [{"id": "default-5432"}, {"id": "default-6432"}]
        }),
        serde_json::json!([]),
    )
    .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &postgres_restore_args(&["--block-public-access"]),
    );
    assert_success(&output);
    let output: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output["ipAccessList"], serde_json::json!([]));
}

fn postgres_list_response() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "result": [
            {
                "id": "11111111-2222-3333-4444-555555555555",
                "name": "primary-pg",
                "state": "running",
                "region": "us-east-1",
                "provider": "aws",
                "isPrimary": true,
                "deletionProtection": true,
                "standbyCount": 1,
            },
            {
                "id": "66666666-7777-8888-9999-000000000000",
                "name": "replica-pg",
                "state": "restoring_backup",
                "region": "us-east-1",
                "provider": "aws",
                "isPrimary": false,
                "deletionProtection": false,
            },
            {
                // Absent `isPrimary`/`state`: must match no filter value.
                "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
                "name": "unknown-pg",
                "region": "us-east-1",
            },
        ],
        "status": 200,
        "requestId": "stub-postgres-list",
    }))
}

#[tokio::test]
async fn postgres_list_applies_supported_filters_client_side() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres",
        ))
        .respond_with(postgres_list_response())
        .mount(&mock)
        .await;

    let names = |filter: &str| -> Vec<String> {
        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "postgres",
                "list",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
                "--filter",
                filter,
            ],
        );
        assert_success(&output);
        let stdout: Value = serde_json::from_str(String::from_utf8_lossy(&output.stdout).trim())
            .expect("stdout should be a JSON array");
        stdout
            .as_array()
            .expect("array")
            .iter()
            .map(|item| item["name"].as_str().unwrap_or_default().to_string())
            .collect()
    };

    assert_eq!(names("isPrimary=false"), vec!["replica-pg".to_string()]);
    assert_eq!(
        names("state=restoring_backup"),
        vec!["replica-pg".to_string()]
    );
}

#[tokio::test]
async fn postgres_list_shows_provider_and_standbys_in_human_output_and_preserves_json() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres",
        ))
        .respond_with(postgres_list_response())
        .expect(2)
        .mount(&mock)
        .await;

    let human = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "postgres",
            "list",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&human);
    let human = String::from_utf8(human.stdout).expect("human output should be UTF-8");
    let row_cells = |name: &str| -> Vec<&str> {
        human
            .lines()
            .find(|line| line.contains(name))
            .unwrap_or_else(|| panic!("missing row for {name}:\n{human}"))
            .split('|')
            .map(str::trim)
            .filter(|cell| !cell.is_empty())
            .collect()
    };
    assert_eq!(
        row_cells("Name"),
        [
            "Name",
            "ID",
            "State",
            "Provider",
            "Region",
            "Size",
            "PG",
            "HA",
            "Standbys",
            "Primary",
            "Deletion protection"
        ]
    );
    assert_eq!(row_cells("primary-pg")[3], "aws");
    assert_eq!(row_cells("unknown-pg")[3], "-");
    assert_eq!(row_cells("primary-pg")[8], "1");
    assert_eq!(row_cells("unknown-pg")[8], "-");
    assert_eq!(row_cells("primary-pg")[10], "yes");
    assert_eq!(row_cells("replica-pg")[10], "no");
    assert_eq!(row_cells("unknown-pg")[10], "-");

    let json = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "list",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).expect("JSON output should be valid"),
        serde_json::json!([
            {
                "id": "11111111-2222-3333-4444-555555555555",
                "name": "primary-pg",
                "state": "running",
                "region": "us-east-1",
                "provider": "aws",
                "isPrimary": true,
                "deletionProtection": true,
                "standbyCount": 1,
            },
            {
                "id": "66666666-7777-8888-9999-000000000000",
                "name": "replica-pg",
                "state": "restoring_backup",
                "region": "us-east-1",
                "provider": "aws",
                "isPrimary": false,
                "deletionProtection": false,
            },
            {
                "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
                "name": "unknown-pg",
                "region": "us-east-1",
            },
        ])
    );
}

async fn mount_postgres_service_response(
    mock: &MockServer,
    method_name: &str,
    endpoint: &str,
    service: Value,
) {
    Mock::given(method(method_name))
        .and(path(endpoint))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": service,
            "status": 200,
            "requestId": "stub-postgres-connection",
        })))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn issue_836_postgres_get_human_guidance_handles_sparse_endpoint_fields() {
    let mock = MockServer::start().await;
    mount_postgres_service_response(
        &mock,
        "GET",
        &format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}"),
        serde_json::json!({"id": POSTGRES_ID}),
    )
    .await;

    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "postgres",
            "get",
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("host=<host-from-get>"), "{stdout}");
    assert!(stdout.contains("user=<username-from-get>"), "{stdout}");
    assert!(stdout.contains(POSTGRES_ID), "{stdout}");
    assert!(stdout.contains("certs get"), "{stdout}");
    assert!(!stdout.contains("password="), "{stdout}");
}

#[tokio::test]
async fn issue_836_postgres_get_json_keeps_the_api_shape_without_connection_defaults() {
    let mock = MockServer::start().await;
    let service = serde_json::json!({
        "id": POSTGRES_ID,
        "hostname": "example.pg.clickhouse.cloud",
        "username": "postgres"
    });
    mount_postgres_service_response(
        &mock,
        "GET",
        &format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}"),
        service.clone(),
    )
    .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "get",
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout: Value = serde_json::from_slice(&output.stdout).expect("valid JSON response");
    assert_eq!(stdout, service);
}

#[tokio::test]
async fn issue_836_replica_and_restore_human_outputs_point_sparse_results_to_get() {
    for (endpoint, mut args) in [
        (
            "readReplica",
            vec![
                "postgres",
                "read-replica",
                "create",
                "--postgres",
                "b0000000-0000-4000-8000-00000000a002",
                "--name",
                "replica",
            ],
        ),
        (
            "restoredService",
            vec![
                "postgres",
                "restore",
                "--postgres",
                "b0000000-0000-4000-8000-00000000a002",
                "--name",
                "restored",
                "--restore-target",
                "2026-09-01T12:00:00Z",
                "--block-public-access",
            ],
        ),
    ] {
        let mock = MockServer::start().await;
        mount_postgres_service_response(
            &mock,
            "POST",
            &format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a002/{endpoint}"),
            serde_json::json!({"id": POSTGRES_ID}),
        )
        .await;
        mount_sparse_restored_get(&mock, endpoint).await;
        args.extend(["--org", "a0000000-0000-4000-8000-000000000001"]);

        let output = invoke_cli_with_cloud_credentials_human(&mock, &args);
        assert_success(&output);
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(stdout.contains("host=<host-from-get>"), "{stdout}");
        assert!(stdout.contains("user=<username-from-get>"), "{stdout}");
        assert!(
            stdout.contains(&format!("postgres get --postgres {POSTGRES_ID}")),
            "{stdout}"
        );
        assert!(!stdout.contains("reset-password"), "{stdout}");

        if endpoint == "readReplica" {
            let service = serde_json::json!({"id": POSTGRES_ID});
            let json_mock = MockServer::start().await;
            mount_postgres_service_response(
                &json_mock,
                "POST",
                &format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a002/{endpoint}"),
                service.clone(),
            )
            .await;
            let output = invoke_cli_with_cloud_credentials(&json_mock, &args);
            assert_success(&output);
            let (response, next) = take_next(&output.stdout);
            assert_eq!(response, service);
            let next = next.expect("a new replica names its poll");
            assert_eq!(
                next["command"],
                format!(
                    "clickhousectl cloud postgres get --postgres {POSTGRES_ID} --org a0000000-0000-4000-8000-000000000001 --json"
                )
            );
            assert_eq!(next["field"], "state");
            assert_eq!(next["until"], serde_json::json!(["running"]));
        }
    }
}

/// Returns empty `ipAccessList` so the post-restore check matches `--block-public-access` without patching.
async fn mount_sparse_restored_get(mock: &MockServer, endpoint: &str) {
    if endpoint == "restoredService" {
        mount_postgres_service_response(
            mock,
            "GET",
            &format!(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}"
            ),
            serde_json::json!({"id": POSTGRES_ID, "tags": [], "ipAccessList": []}),
        )
        .await;
    }
}

fn postgres_role_service(ha_type: &str) -> serde_json::Value {
    serde_json::json!({
        "id": POSTGRES_ID,
        "name": "my-postgres",
        "state": "running",
        "haType": ha_type,
    })
}

async fn mount_postgres_state(mock: &MockServer, command: &str, service: serde_json::Value) {
    Mock::given(method("PATCH"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}/state"
        )))
        .and(header("authorization", BASIC_TEST_AUTH))
        .and(body_json(serde_json::json!({"command": command})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": service,
            "status": 200,
            "requestId": "stub-postgres-state",
        })))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn postgres_role_changes_issue_only_the_expected_state_patch() {
    for (command, ha_type) in [("promote", "async"), ("switchover", "sync")] {
        let mock = MockServer::start().await;
        let service = postgres_role_service(ha_type);
        mount_postgres_state(&mock, command, service.clone()).await;

        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "postgres",
                command,
                "--postgres",
                POSTGRES_ID,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
        );

        assert_success(&output);
        assert_eq!(
            received_request_shape(&mock).await,
            vec![(
                "PATCH".to_string(),
                format!(
                    "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}/state"
                )
            )],
            "{command} must issue only the state change"
        );
        let (stdout, next) = take_next(&output.stdout);
        assert_eq!(
            stdout, service,
            "{command} must preserve the response shape"
        );
        // Nothing `postgres get` returns confirms a switchover.
        match command {
            "promote" => {
                let next = next.expect("promote names its poll");
                assert_eq!(next["field"], "isPrimary");
                assert_eq!(next["until"], serde_json::json!([true]));
            }
            _ => assert_eq!(next, None, "{command}"),
        }
    }
}

fn spawn_postgres_switchover_human(mock: &MockServer, project_dir: &Path) -> std::process::Child {
    let mut command = Command::new(clickhousectl_binary());
    command.isolated_env();
    command
        .env("DO_NOT_TRACK", "1")
        .env("HOME", project_dir.join("home"))
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(project_dir)
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "postgres",
            "switchover",
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn clickhousectl")
}

#[tokio::test]
async fn postgres_switchover_human_output_survives_a_closed_stdout() {
    let mock = MockServer::start().await;
    mount_postgres_state(&mock, "switchover", postgres_role_service("sync")).await;

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("home")).unwrap();
    let mut child = spawn_postgres_switchover_human(&mock, dir.path());
    drop(child.stdout.take().expect("stdout was piped"));
    let status = child.wait().expect("failed to wait for clickhousectl");

    assert_eq!(
        status.code(),
        Some(0),
        "a closed stdout must not turn an accepted switchover into a panic"
    );
    let shape = received_request_shape(&mock).await;
    assert!(
        shape.contains(&(
            "PATCH".to_string(),
            format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}/state")
        )),
        "the switchover must still reach the API: {shape:?}"
    );
}

#[tokio::test]
async fn postgres_certs_reset_password_and_restart_reach_their_routes() {
    use std::os::unix::fs::PermissionsExt;
    let mock = MockServer::start().await;
    let service =
        format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}");
    let pem = "-----BEGIN CERTIFICATE-----\nMIIB\n-----END CERTIFICATE-----\n";
    Mock::given(method("GET"))
        .and(path(format!("{service}/caCertificates")))
        .respond_with(ResponseTemplate::new(200).set_body_string(pem))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(format!("{service}/password")))
        .and(body_json(
            serde_json::json!({"password": "Chosen-Pass-123"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {}, "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    mount_postgres_state(&mock, "restart", postgres_role_service("sync")).await;

    let directory = tempfile::tempdir().unwrap();
    let ca_path = directory.path().join("ca.pem");
    let ca = ca_path.to_str().unwrap();
    let id = POSTGRES_ID;
    let certs = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "certs",
            "get",
            "--postgres",
            id,
            "--output",
            ca,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&certs);
    assert_eq!(std::fs::read_to_string(&ca_path).unwrap(), pem);
    assert_eq!(
        std::fs::metadata(&ca_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&certs.stdout).unwrap(),
        serde_json::json!({"path": ca})
    );

    let reset = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "reset-password",
            "--postgres",
            id,
            "--password",
            "Chosen-Pass-123",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&reset);
    // The response omitted the password, so the one sent is reported.
    assert_eq!(
        serde_json::from_slice::<Value>(&reset.stdout).unwrap(),
        serde_json::json!({"password": "Chosen-Pass-123"})
    );

    let restart = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "restart",
            "--postgres",
            id,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&restart);
    assert_eq!(
        serde_json::from_slice::<Value>(&restart.stdout).unwrap(),
        postgres_role_service("sync")
    );
}

#[tokio::test]
async fn postgres_unknown_authority_error_preserves_api_detail_and_adds_ca_hint() {
    let mock = MockServer::start().await;
    let directory = tempfile::tempdir().unwrap();
    let ca_path = directory.path().join("private-ca.pem");
    let ca_path_display = ca_path.to_string_lossy().into_owned();
    let ca_contents = "certificate-body-must-not-appear";
    std::fs::write(&ca_path, ca_contents).unwrap();
    let password = "postgres-password-must-not-appear";
    let api_error = "BAD_REQUEST: failed to establish connection: tls: failed to verify \
                     certificate: x509: certificate signed by unknown authority";
    Mock::given(method("POST"))
        .and(path_regex(
            r"^/v1/organizations/[^/]+/services/[^/]+/clickpipes$",
        ))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": api_error,
        })))
        .mount(&mock)
        .await;

    let mut args = postgres_args_minimal();
    let password_index = args.iter().position(|arg| arg == "--password").unwrap();
    args[password_index + 1] = password.into();
    args.extend(["--ca-certificate".into(), ca_path_display.clone()]);
    let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = invoke_cli_with_cloud_credentials(&mock, &arg_refs);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(api_error), "{stderr}");
    assert!(stderr.contains("--ca-certificate <PATH>"), "{stderr}");
    for secret in [password, ca_contents, ca_path_display.as_str()] {
        assert!(
            !stderr.contains(secret),
            "secret leaked into error: {stderr}"
        );
    }
}

#[tokio::test]
async fn postgres_get_unknown_well_formed_id_reads_as_not_found() {
    let mock = MockServer::start().await;
    mount_invalid_id_400(
        &mock,
        format!("/v1/organizations/{LOOKUP_ORG_ID}/postgres/{UNKNOWN_UUID}"),
        "Postgres service",
        UNKNOWN_UUID,
    )
    .await;

    let output = invoke_cli_human(
        &mock,
        &[
            "postgres",
            "get",
            "--postgres",
            UNKNOWN_UUID,
            "--org",
            LOOKUP_ORG_ID,
        ],
    );

    assert_postgres_not_found_human(
        &output,
        &format!("BAD_REQUEST: Invalid Postgres service id string:\"{UNKNOWN_UUID}\""),
    );
}

fn assert_postgres_not_found_json(output: &std::process::Output, server_message: &str) {
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let error = cloud_runtime_error(output);
    assert_eq!(error["code"], "resource_not_found");
    assert_eq!(
        error["command"],
        format!("clickhousectl cloud postgres list --org {LOOKUP_ORG_ID}")
    );
    assert_postgres_not_found_message(error["message"].as_str().unwrap(), server_message);
}

#[tokio::test]
async fn postgres_update_of_a_missing_service_reads_as_not_found() {
    let server_message =
        format!("BAD_REQUEST: Invalid Postgres service id string:\"{UNKNOWN_UUID}\"");
    let args = [
        "postgres",
        "update",
        "--postgres",
        UNKNOWN_UUID,
        "--org",
        LOOKUP_ORG_ID,
        "--new-name",
        "renamed",
    ];
    let mock = MockServer::start().await;
    mount_invalid_id_400(
        &mock,
        unknown_postgres_path(""),
        "Postgres service",
        UNKNOWN_UUID,
    )
    .await;

    let output = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_postgres_not_found_json(&output, &server_message);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("GET".to_string(), unknown_postgres_path(""))]
    );
}

/// `--clear-tags` skips the pre-PATCH tag read, so a PATCH 400 is only refined
/// to not-found after a confirming GET also rejects the ID.
#[tokio::test]
async fn postgres_update_clear_tags_of_a_missing_service_reads_as_not_found() {
    let mock = MockServer::start().await;
    let server_message =
        format!("BAD_REQUEST: Invalid Postgres service id string:\"{UNKNOWN_UUID}\"");
    Mock::given(method("PATCH"))
        .and(path(unknown_postgres_path("")))
        .respond_with(invalid_id_400_response("Postgres service", UNKNOWN_UUID))
        .expect(1)
        .mount(&mock)
        .await;
    mount_invalid_id_400(
        &mock,
        unknown_postgres_path(""),
        "Postgres service",
        UNKNOWN_UUID,
    )
    .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "update",
            "--postgres",
            UNKNOWN_UUID,
            "--org",
            LOOKUP_ORG_ID,
            "--clear-tags",
        ],
    );

    assert_postgres_not_found_json(&output, &server_message);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("PATCH".to_string(), unknown_postgres_path("")),
            ("GET".to_string(), unknown_postgres_path("")),
        ]
    );
}

fn postgres_config_patch_args(setting: &'static str) -> [&'static str; 9] {
    [
        "postgres",
        "config",
        "patch",
        "--postgres",
        UNKNOWN_UUID,
        "--org",
        LOOKUP_ORG_ID,
        "--set",
        setting,
    ]
}

#[tokio::test]
async fn postgres_config_patch_of_a_missing_service_reads_as_not_found() {
    let server_message = "NOT_FOUND: Postgres service not found";
    let args = postgres_config_patch_args("max_connections=500");
    let mock = MockServer::start().await;
    for (http_method, route) in [
        ("PATCH", unknown_postgres_path("/config")),
        ("GET", unknown_postgres_path("")),
    ] {
        Mock::given(method(http_method))
            .and(path(route))
            .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
                "status": 404,
                "error": server_message,
            })))
            .expect(1)
            .mount(&mock)
            .await;
    }

    let output = invoke_cli_human(&mock, &args);
    assert_postgres_not_found_human(&output, server_message);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("PATCH".to_string(), unknown_postgres_path("/config")),
            ("GET".to_string(), unknown_postgres_path("")),
        ]
    );
}

#[tokio::test]
async fn postgres_config_patch_validation_400_keeps_the_servers_message() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(unknown_postgres_path("/config")))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": "BAD_REQUEST: max_connections must be at least 10",
        })))
        .expect(1)
        .mount(&mock)
        .await;
    mount_postgres_service_response(
        &mock,
        "GET",
        &unknown_postgres_path(""),
        serde_json::json!({
            "id": UNKNOWN_UUID,
            "name": "existing-pg",
            "state": "running",
            "region": "us-east-1",
            "provider": "aws",
            "isPrimary": true,
        }),
    )
    .await;

    let output =
        invoke_cli_with_cloud_credentials(&mock, &postgres_config_patch_args("max_connections=1"));

    assert_eq!(output.status.code(), Some(1));
    let error = cloud_runtime_error(&output);
    assert_eq!(
        error["message"],
        "BAD_REQUEST: max_connections must be at least 10"
    );
    assert_eq!(error["code"], "http_4xx");
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("PATCH".to_string(), unknown_postgres_path("/config")),
            ("GET".to_string(), unknown_postgres_path("")),
        ]
    );
}

#[tokio::test]
async fn postgres_config_patch_keeps_the_original_error_when_the_confirming_get_fails() {
    let args = postgres_config_patch_args("max_connections=1");
    for (patch_status, patch_message, get_status, get_message, json) in [
        (
            400,
            "BAD_REQUEST: max_connections must be at least 10",
            500,
            "INTERNAL_ERROR: confirming GET failed",
            true,
        ),
        (
            404,
            "NOT_FOUND: Postgres service not found",
            403,
            "FORBIDDEN: confirming GET not allowed",
            false,
        ),
    ] {
        let mock = MockServer::start().await;
        for (http_method, route, status, message) in [
            (
                "PATCH",
                unknown_postgres_path("/config"),
                patch_status,
                patch_message,
            ),
            ("GET", unknown_postgres_path(""), get_status, get_message),
        ] {
            Mock::given(method(http_method))
                .and(path(route))
                .respond_with(
                    ResponseTemplate::new(status)
                        .set_body_json(serde_json::json!({"status": status, "error": message})),
                )
                .expect(1)
                .mount(&mock)
                .await;
        }

        let case = format!("PATCH {patch_status}, GET {get_status}, json {json}");
        if json {
            let output = invoke_cli_with_cloud_credentials(&mock, &args);
            assert_eq!(output.status.code(), Some(1), "{case}");
            assert!(output.stdout.is_empty(), "{case}");
            let error = cloud_runtime_error(&output);
            assert_eq!(error["message"], patch_message, "{case}");
            assert_eq!(error["code"], "http_4xx", "{case}");
        } else {
            let output = invoke_cli_human(&mock, &args);
            assert_eq!(output.status.code(), Some(1), "{case}");
            assert!(output.stdout.is_empty(), "{case}");
            assert_eq!(
                String::from_utf8_lossy(&output.stderr),
                format!("Error: {patch_message}\n"),
                "{case}"
            );
        }
        assert_eq!(
            received_request_shape(&mock).await,
            vec![
                ("PATCH".to_string(), unknown_postgres_path("/config")),
                ("GET".to_string(), unknown_postgres_path("")),
            ],
            "{case}"
        );
    }
}

fn postgres_config_write_commands<'a>(
    pg_config_file: &'a str,
    pg_bouncer_file: &'a str,
    config_file: &'a str,
) -> Vec<(Vec<&'a str>, &'static str, &'static str)> {
    let files = [
        "--pg-config-file",
        pg_config_file,
        "--pg-bouncer-config-file",
        pg_bouncer_file,
        "--tag",
        "env=prod",
    ];
    let with_files = |args: &[&'a str]| -> Vec<&'a str> {
        let mut args = args.to_vec();
        args.extend(files);
        args
    };
    vec![
        (
            with_files(&[
                "postgres",
                "create",
                "--name",
                "pg-test",
                "--region",
                "us-east-1",
                "--size",
                "c6gd.large",
            ]),
            "POST",
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres",
        ),
        (
            with_files(&[
                "postgres",
                "read-replica",
                "create",
                "--postgres",
                "b0000000-0000-4000-8000-00000000a001",
                "--name",
                "replica-test",
            ]),
            "POST",
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/readReplica",
        ),
        (
            with_files(&[
                "postgres",
                "restore",
                "--postgres",
                "b0000000-0000-4000-8000-00000000a001",
                "--name",
                "restored-test",
                "--restore-target",
                "2026-08-01T00:00:00+01:00",
                "--block-public-access",
            ]),
            "POST",
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/restoredService",
        ),
        (
            vec![
                "postgres",
                "config",
                "patch",
                "--postgres",
                "b0000000-0000-4000-8000-00000000a001",
                "--file",
                config_file,
            ],
            "PATCH",
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/config",
        ),
        (
            vec![
                "postgres",
                "config",
                "replace",
                "--postgres",
                "b0000000-0000-4000-8000-00000000a001",
                "--file",
                config_file,
            ],
            "POST",
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/config",
        ),
    ]
}

fn invoke_pgbouncer_cli(mock: &MockServer, args: &[&str]) -> std::process::Output {
    let directory = tempfile::tempdir().unwrap();
    let mut command = Command::new(clickhousectl_binary());
    command.isolated_env();
    command
        .env("HOME", directory.path())
        .env("DO_NOT_TRACK", "1")
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(directory.path())
        .args(["cloud", "--url", &mock.uri(), "--json"])
        .args(args)
        .output()
        .expect("failed to spawn clickhousectl")
}

#[tokio::test]
async fn postgres_config_files_reach_every_write_path() {
    let directory = tempfile::tempdir().unwrap();
    let pg_config_file = directory.path().join("pg.json");
    let pg_bouncer_file = directory.path().join("pgbouncer.json");
    let config_file = directory.path().join("config.json");
    let pg_config = serde_json::json!({
        "max_connections": 0,
        "autovacuum_analyze_scale_factor": false,
        "default_transaction_isolation": "repeatable read",
        "wal_compression": "zstd",
        "bgwriter_delay": "200ms"
    });
    let parameters =
        serde_json::json!({"default_pool_size": "16", "future_parameter": "on", "empty": ""});
    let configuration = serde_json::json!({"pgConfig": pg_config, "pgBouncerConfig": parameters});
    std::fs::write(&pg_config_file, pg_config.to_string()).unwrap();
    std::fs::write(&pg_bouncer_file, parameters.to_string()).unwrap();
    std::fs::write(&config_file, configuration.to_string()).unwrap();
    let tags = serde_json::json!([{"key": "env", "value": "prod"}]);
    let with_config = |body: Value| {
        let mut body = body;
        body["tags"] = tags.clone();
        body["pgConfig"] = pg_config.clone();
        body["pgBouncerConfig"] = parameters.clone();
        body
    };

    for (mut args, verb, endpoint) in postgres_config_write_commands(
        pg_config_file.to_str().unwrap(),
        pg_bouncer_file.to_str().unwrap(),
        config_file.to_str().unwrap(),
    ) {
        let mock = MockServer::start().await;
        Mock::given(method(verb))
            .and(path(endpoint))
            .and(wiremock::matchers::basic_auth(
                "fake-key-for-tests",
                "fake-secret-for-tests",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": restored_service_response(endpoint, &configuration), "status": 200,
            })))
            .expect(1)
            .mount(&mock)
            .await;
        args.extend(["--org", "a0000000-0000-4000-8000-000000000001"]);
        let output = invoke_pgbouncer_cli(&mock, &args);
        assert_success(&output);
        let requests = mock.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1, "{args:?}");
        let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
        // Create omits `ipAccessList` (allow all); `[]` would block public access.
        let expected = match args[1] {
            "create" => with_config(serde_json::json!({
                "name": "pg-test", "provider": "aws", "region": "us-east-1", "size": "c6gd.large"
            })),
            "read-replica" => with_config(serde_json::json!({"name": "replica-test"})),
            "restore" => with_config(serde_json::json!({
                "name": "restored-test", "restoreTarget": "2026-07-31T23:00:00Z"
            })),
            _ => configuration.clone(),
        };
        assert_eq!(body, expected, "{args:?}");
        if endpoint.ends_with("/config") {
            let output: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(output["pgBouncerConfig"], parameters);
        }
    }
}

#[tokio::test]
async fn postgres_config_file_can_be_read_from_stdin() {
    let configuration = serde_json::json!({
        "pgConfig": {"max_connections": 500},
        "pgBouncerConfig": {"default_pool_size": "16"}
    });
    for (command, verb) in [("patch", "PATCH"), ("replace", "POST")] {
        let mock = MockServer::start().await;
        Mock::given(method(verb))
            .and(path(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/config",
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": configuration, "status": 200,
            })))
            .expect(1)
            .mount(&mock)
            .await;
        let args = [
            "postgres",
            "config",
            command,
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--file",
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ];
        let output =
            invoke_cli_with_cloud_credentials_and_stdin(&mock, &args, &configuration.to_string());
        assert_success(&output);
        let requests = mock.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1, "{command}");
        let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
        assert_eq!(body, configuration, "{command}");
    }
}

#[tokio::test]
async fn postgres_config_get_honors_human_explicit_json_and_agent_output() {
    let mock = MockServer::start().await;
    let config = serde_json::json!({
        "pgConfig": {"work_mem": "64MB", "max_connections": 500},
        "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}
    });
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/config",
        ))
        .and(header(
            "authorization",
            "Basic ZmFrZS1rZXktZm9yLXRlc3RzOmZha2Utc2VjcmV0LWZvci10ZXN0cw==",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": config
        })))
        .expect(3)
        .mount(&mock)
        .await;

    let args = [
        "postgres",
        "config",
        "get",
        "--postgres",
        "b0000000-0000-4000-8000-00000000a001",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    assert!(serde_json::from_slice::<Value>(&human.stdout).is_err());
    let human = String::from_utf8(human.stdout).unwrap();
    for line in [
        "pgConfig:",
        "  work_mem: 64MB",
        "  max_connections: 500",
        "pgBouncerConfig:",
        "  default_pool_size: 16",
        "  future_parameter: on",
    ] {
        assert!(human.lines().any(|actual| actual == line), "{human}");
    }

    let explicit = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&explicit);
    assert_eq!(
        serde_json::from_slice::<Value>(&explicit.stdout).unwrap(),
        config
    );

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let agent = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("AI_AGENT", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(project.path())
        .args(["cloud", "--url", &mock.uri()])
        .args(args)
        .output()
        .unwrap();
    assert_success(&agent);
    assert_eq!(
        serde_json::from_slice::<Value>(&agent.stdout).unwrap(),
        config
    );
    for request in mock.received_requests().await.unwrap() {
        assert_eq!(request.url.query(), None);
        assert!(request.body.is_empty());
    }
}

#[tokio::test]
async fn pg_config_set_preserves_false_zero_and_valid_enums() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/config",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"pgConfig": {}, "pgBouncerConfig": {}},
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_pgbouncer_cli(
        &mock,
        &[
            "postgres",
            "config",
            "patch",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--set",
            "max_connections=0",
            "--set",
            "autovacuum_analyze_scale_factor=false",
            "--set",
            "wal_compression=zstd",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let requests = mock.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "pgConfig": {
                "max_connections": 0,
                "autovacuum_analyze_scale_factor": false,
                "wal_compression": "zstd"
            },
            "pgBouncerConfig": {}
        })
    );
}

#[tokio::test]
async fn postgres_update_clear_tags_sends_an_empty_array_without_a_get() {
    let mock = MockServer::start().await;
    let postgres_path =
        format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}");
    Mock::given(method("PATCH"))
        .and(path(postgres_path.clone()))
        .and(body_json(serde_json::json!({"tags": []})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": POSTGRES_ID, "name": "pg-clear-tags"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "update",
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--clear-tags",
        ],
    );

    assert_success(&output);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("PATCH".to_string(), postgres_path)],
        "clearing a complete list must not fetch the current service"
    );
}

#[tokio::test]
async fn postgres_update_tag_diff_refuses_a_sparse_get_without_writing() {
    let mock = MockServer::start().await;
    let postgres_path =
        format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}");
    Mock::given(method("GET"))
        .and(path(postgres_path.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": POSTGRES_ID, "name": "pg-sparse"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(postgres_path.clone()))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "update",
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--add-tag",
            "env=prod",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("GET".to_string(), postgres_path)]
    );
}

#[tokio::test]
async fn postgres_update_clear_tags_propagates_api_errors_without_retrying() {
    let mock = MockServer::start().await;
    let postgres_path =
        format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}");
    Mock::given(method("PATCH"))
        .and(path(postgres_path.clone()))
        .and(body_json(serde_json::json!({"tags": []})))
        .respond_with(ResponseTemplate::new(500).set_body_json(serde_json::json!({
            "error": "update failed",
            "status": 500,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "update",
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--clear-tags",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("PATCH".to_string(), postgres_path)]
    );
}

// Postgres uses the OAuth-only non-OpenAPI Query API, without native clients.
const POSTGRES_QUERY_ROWS: &str = "[\"answer\",\"answer\",\"nullable\"]\n[\"Int32\",\"String\",\"String\"]\n[42,\"hello\\tworld\\nnext\",null]\n";

fn postgres_query_command(root: &Path, control: &MockServer, query_host: &str) -> Command {
    let cloud_dir = root.join("home/.clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &control.uri());
    let mut command = Command::new(clickhousectl_binary());
    command
        .isolated_env()
        .env("HOME", root.join("home"))
        .env("DO_NOT_TRACK", "1")
        .env("CLICKHOUSE_CLOUD_QUERY_HOST", query_host)
        .current_dir(root)
        .args(["cloud", "--url", &control.uri(), "postgres", "query"])
        .stdin(Stdio::null());
    command
}

async fn mount_postgres_query(query: &MockServer, response: ResponseTemplate) {
    Mock::given(method("POST"))
        .and(path(format!("/service/{POSTGRES_ID}/runPostgres")))
        .and(query_param("orgId", "a0000000-0000-4000-8000-000000000001"))
        .and(query_param("format", "JSONCompactEachRowWithNamesAndTypes"))
        .and(header("authorization", "Bearer test-bearer-token"))
        .and(header("x-service-type", "postgres"))
        .and(header("content-type", "application/json"))
        .respond_with(response)
        .expect(1)
        .mount(query)
        .await;
}

#[tokio::test]
async fn postgres_query_streams_compact_json_in_explicit_and_agent_modes() {
    for mode in ["json", "agent"] {
        let control = MockServer::start().await;
        let query = MockServer::start().await;
        mount_postgres_query(
            &query,
            ResponseTemplate::new(200).set_body_string(POSTGRES_QUERY_ROWS),
        )
        .await;
        let root = tempfile::tempdir().unwrap();
        let mut command = postgres_query_command(root.path(), &control, &query.uri());
        command.args([
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--query",
            "SELECT 42",
        ]);
        if mode == "json" {
            command.arg("--json");
        } else {
            command.env("CLAUDECODE", "1");
        }
        let output = command.output().unwrap();
        assert_success(&output);
        assert_eq!(output.stdout, POSTGRES_QUERY_ROWS.as_bytes());
        let requests = query.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            serde_json::from_slice::<Value>(&requests[0].body).unwrap(),
            serde_json::json!({"sql": "SELECT 42"})
        );
        assert!(!requests[0].headers.contains_key("auth-provider"));
        assert!(!requests[0].headers.contains_key("wake-service"));
        assert!(control.received_requests().await.unwrap().is_empty());
        assert!(
            !root.path().join(".clickhouse").exists(),
            "no client downloads or service query keys"
        );
    }
}

#[tokio::test]
async fn postgres_query_human_output_preserves_duplicate_columns_and_escapes_cells() {
    let control = MockServer::start().await;
    let query = MockServer::start().await;
    mount_postgres_query(
        &query,
        ResponseTemplate::new(200).set_body_string(POSTGRES_QUERY_ROWS),
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let output = postgres_query_command(root.path(), &control, &query.uri())
        .args([
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--query",
            "SELECT 42",
        ])
        .output()
        .unwrap();
    assert_success(&output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 2, "{stdout}");
    assert_eq!(lines[0], "answer\tanswer\tnullable");
    assert_eq!(
        lines[1].split('\t').count(),
        3,
        "escaped data cannot introduce columns"
    );
    assert!(lines[1].contains("hello\\tworld\\nnext"));
}

#[tokio::test]
async fn postgres_query_resolves_name_and_sends_database_and_script_unchanged() {
    let control = MockServer::start().await;
    let query = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres",
        ))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"result": [{"id": POSTGRES_ID, "name": "reporting"}]}),
        ))
        .expect(1)
        .mount(&control)
        .await;
    mount_postgres_query(
        &query,
        ResponseTemplate::new(200).set_body_string(POSTGRES_QUERY_ROWS),
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let sql = "SELECT 1;\nSELECT current_database();\n";
    std::fs::write(root.path().join("queries.sql"), sql).unwrap();
    let output = postgres_query_command(root.path(), &control, &query.uri())
        .args([
            "--postgres",
            "reporting",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--database",
            "analytics",
            "--queries-file",
            "queries.sql",
            "--json",
        ])
        .output()
        .unwrap();
    assert_success(&output);
    let requests = query.received_requests().await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&requests[0].body).unwrap(),
        serde_json::json!({"sql": sql, "database": "analytics"})
    );
    assert_eq!(control.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn postgres_query_accepts_default_and_explicit_stdin_and_ignores_it_with_inline_sql() {
    for source in ["implicit", "file-dash", "inline"] {
        let control = MockServer::start().await;
        let query = MockServer::start().await;
        mount_postgres_query(
            &query,
            ResponseTemplate::new(200).set_body_string(POSTGRES_QUERY_ROWS),
        )
        .await;
        let root = tempfile::tempdir().unwrap();
        let mut command = postgres_query_command(root.path(), &control, &query.uri());
        command.args([
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--json",
        ]);
        match source {
            "file-dash" => {
                command.args(["--queries-file", "-"]);
            }
            "inline" => {
                command.args(["--query", "SELECT 2"]);
            }
            _ => {}
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(b"SELECT 1\n").unwrap();
        // Keep stdin open with --query: the binary must not wait for EOF.
        if source != "inline" {
            drop(stdin);
        }
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            if std::time::Instant::now() >= deadline {
                child.kill().unwrap();
                panic!("Postgres query waited for unused stdin or failed to complete");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let output = child.wait_with_output().unwrap();
        assert_success(&output);
        let requests = query.received_requests().await.unwrap();
        let expected = if source == "inline" {
            "SELECT 2"
        } else {
            "SELECT 1\n"
        };
        assert_eq!(
            serde_json::from_slice::<Value>(&requests[0].body).unwrap()["sql"],
            expected
        );
    }
}

#[tokio::test]
async fn postgres_query_rejects_api_keys_even_with_saved_oauth_before_input_or_http() {
    let control = MockServer::start().await;
    let query = MockServer::start().await;
    let root = tempfile::tempdir().unwrap();
    let output = postgres_query_command(root.path(), &control, &query.uri())
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret")
        .args([
            "--postgres",
            "reporting",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--queries-file",
            "does-not-exist.sql",
            "--json",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(4));
    let error = cloud_runtime_error(&output);
    assert_eq!(error["code"], "auth_required");
    assert!(error["message"].as_str().unwrap().contains("OAuth"));
    assert!(query.received_requests().await.unwrap().is_empty());
    assert!(control.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn postgres_query_preserves_structured_failures_without_retries_or_provisioning() {
    for (status, body, exit, code) in [
        (
            400,
            r#"{"error":{"code":"POSTGRES_ERROR","details":"permission denied for relation private_table"}}"#,
            1,
            "sql_error",
        ),
        (401, r#"{"error":"Unauthorized"}"#, 4, "auth_required"),
        (403, r#"{"error":"Forbidden"}"#, 1, "http_4xx"),
        (404, "route missing", 1, "http_4xx"),
        (429, "rate limited", 1, "rate_limited"),
        (500, r#"{"error":"Timeout error."}"#, 1, "timeout"),
        (502, "upstream unavailable", 1, "http_5xx"),
    ] {
        let control = MockServer::start().await;
        let query = MockServer::start().await;
        mount_postgres_query(&query, ResponseTemplate::new(status).set_body_string(body)).await;
        let root = tempfile::tempdir().unwrap();
        let output = postgres_query_command(root.path(), &control, &query.uri())
            .args([
                "--postgres",
                POSTGRES_ID,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
                "--query",
                "SELECT 1",
                "--json",
            ])
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(exit),
            "status {status}: {output:?}"
        );
        assert!(output.stdout.is_empty());
        let error = cloud_runtime_error(&output);
        assert_eq!(error["code"], code, "status {status}: {error}");
        assert_eq!(query.received_requests().await.unwrap().len(), 1);
        assert!(control.received_requests().await.unwrap().is_empty());
    }
}

#[tokio::test]
async fn postgres_query_decodes_gzip_with_the_cli_http_client() {
    let control = MockServer::start().await;
    let query = MockServer::start().await;
    // The upstream Postgres runner always gzips its compact JSON stream.
    let compressed: Vec<u8> = vec![
        31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 139, 86, 74, 204, 43, 46, 79, 45, 82, 138, 229, 138, 86,
        242, 204, 43, 49, 54, 2, 177, 76, 140, 98, 185, 0, 244, 250, 162, 112, 26, 0, 0, 0,
    ];
    mount_postgres_query(
        &query,
        ResponseTemplate::new(200)
            .insert_header("content-encoding", "gzip")
            .set_body_bytes(compressed),
    )
    .await;
    let root = tempfile::tempdir().unwrap();
    let output = postgres_query_command(root.path(), &control, &query.uri())
        .args([
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--query",
            "SELECT 42",
            "--json",
        ])
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(output.stdout, b"[\"answer\"]\n[\"Int32\"]\n[42]\n");
}

#[tokio::test]
async fn postgres_query_reports_truncated_stream_as_failure() {
    use std::io::{BufRead, Read};
    let control = MockServer::start().await;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let server = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(std::time::Duration::from_secs(10)))
            .unwrap();
        let mut reader = std::io::BufReader::new(socket.try_clone().unwrap());
        let mut content_length = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" {
                break;
            }
            if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                content_length = value.trim().parse::<usize>().unwrap();
            }
        }
        let mut body = vec![0; content_length];
        reader.read_exact(&mut body).unwrap();
        socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 200\r\nConnection: close\r\n\r\n[\"answer\"]\n").unwrap();
    });
    let root = tempfile::tempdir().unwrap();
    let output = postgres_query_command(root.path(), &control, &url)
        .args([
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--query",
            "SELECT 42",
            "--json",
        ])
        .output()
        .unwrap();
    // Assert before joining: a child that never reached the query host leaves
    // the fake server blocked in accept(), so joining first would hang.
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "transport");
    assert!(control.received_requests().await.unwrap().is_empty());
    // A transport failure that never reached the host (a refused connection,
    // say) passes the asserts above; the child has exited, so wait boundedly.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !server.is_finished() {
        assert!(
            std::time::Instant::now() < deadline,
            "the child never reached the query host"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    server.join().unwrap();
}

#[tokio::test]
async fn postgres_query_closed_stdout_keeps_successful_query_successful() {
    let control = MockServer::start().await;
    let query = MockServer::start().await;
    let body = format!("[\"answer\"]\n[\"Int32\"]\n{}", "[42]\n".repeat(100_000));
    mount_postgres_query(&query, ResponseTemplate::new(200).set_body_string(body)).await;
    let root = tempfile::tempdir().unwrap();
    let mut child = postgres_query_command(root.path(), &control, &query.uri())
        .args([
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--query",
            "SELECT 42",
            "--json",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert_success(&output);
}

const POSTGRES_BACKUPS_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/backups";

fn postgres_backup_page(result: Value, next_cursor: Option<&str>) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "status": 200,
        "requestId": "postgres-backup-list",
        "result": result,
        "limit": 2,
        "totalCount": 3,
        "nextCursor": next_cursor
    }))
}

#[tokio::test]
async fn postgres_backup_list_sends_pagination_and_renders_json_and_table() {
    let server = MockServer::start().await;
    let backups = serde_json::json!([
        {
            "key": "basebackups_005/000000010000000000000002_backup_stop_sentinel.json",
            "lastModified": "2026-03-31T18:17:37Z"
        },
        {}
    ]);
    Mock::given(method("GET"))
        .and(path(POSTGRES_BACKUPS_PATH))
        .and(wiremock::matchers::basic_auth("drift-key", "drift-secret"))
        .and(query_param("cursor", "page /+?"))
        .and(query_param("limit", "2"))
        .respond_with(postgres_backup_page(backups.clone(), Some("next /+?")))
        .with_priority(1)
        .expect(2)
        .mount(&server)
        .await;
    let project = tempfile::tempdir().unwrap();
    let args = [
        "postgres",
        "backup",
        "list",
        "--postgres",
        "b0000000-0000-4000-8000-00000000a001",
        "--cursor",
        "page /+?",
        "--limit",
        "2",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];

    let json = invoke_cloud_as(&server, project.path(), false, true, &args);
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        serde_json::json!({
            "result": backups,
            "limit": 2,
            "totalCount": 3,
            "nextCursor": "next /+?"
        })
    );

    let human = invoke_cloud_as(&server, project.path(), false, false, &args);
    assert_success(&human);
    let stdout = String::from_utf8_lossy(&human.stdout);
    for expected in [
        "Key",
        "Last modified",
        "basebackups_005/000000010000000000000002_backup_stop_sentinel.json",
        "2026-03-31T18:17:37Z",
        "Next cursor: next /+?",
    ] {
        assert!(stdout.contains(expected), "missing {expected}: {stdout}");
    }
}

const PG_PRIVATE_ENDPOINT_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/privateEndpoint";

fn private_endpoint_envelope(result: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "status": 200, "requestId": "stub-pg-private-endpoint", "result": result
    }))
}

fn approved_endpoint() -> Value {
    serde_json::json!({
        "state": "available",
        "endpointServiceName": "com.amazonaws.vpce.us-east-1.vpce-svc-0123456789abcdef0",
        "supportedRegions": ["us-west-2"],
        "allowedVpcEndpoints": [
            {"vpcEndpointId": "vpce-0123456789abcdef0", "description": "prod"}
        ]
    })
}

#[tokio::test]
async fn postgres_private_endpoint_create_sends_regions() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(PG_PRIVATE_ENDPOINT_PATH))
        .and(body_json(
            serde_json::json!({"supportedRegions": ["us-west-2"]}),
        ))
        .respond_with(private_endpoint_envelope(
            serde_json::json!({"state": "creating"}),
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "private-endpoint",
            "create",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--supported-region",
            "us-west-2",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let endpoint: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(endpoint["state"], "creating");
}

/// Each region's approval list is replaced in full on PATCH, so update reads
/// current approvals first and omits unchanged regions.
#[tokio::test]
async fn postgres_private_endpoint_update_merges_into_the_current_approvals() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PG_PRIVATE_ENDPOINT_PATH))
        .respond_with(private_endpoint_envelope(approved_endpoint()))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(PG_PRIVATE_ENDPOINT_PATH))
        .and(body_json(serde_json::json!({
            "allowedVpcEndpoints": [
                {"vpcEndpointId": "vpce-0123456789abcdef0", "description": "prod"},
                {"vpcEndpointId": "vpce-0123456789abcdef1", "description": "staging"}
            ]
        })))
        .respond_with(private_endpoint_envelope(approved_endpoint()))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "private-endpoint",
            "update",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--add-vpc-endpoint",
            "vpce-0123456789abcdef1=staging",
            "--remove-vpc-endpoint",
            "vpce-00000000000000000",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("vpce-00000000000000000"), "{stderr}");
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("GET".to_string(), PG_PRIVATE_ENDPOINT_PATH.to_string()),
            ("PATCH".to_string(), PG_PRIVATE_ENDPOINT_PATH.to_string()),
        ]
    );
}

#[tokio::test]
async fn postgres_private_endpoint_delete_prints_the_deleted_endpoint() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PG_PRIVATE_ENDPOINT_PATH))
        .respond_with(private_endpoint_envelope(approved_endpoint()))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(PG_PRIVATE_ENDPOINT_PATH))
        .respond_with(successful_delete_response(
            "stub-pg-private-endpoint-delete",
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "private-endpoint",
            "delete",
            "--postgres",
            "b0000000-0000-4000-8000-00000000a001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let endpoint: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        endpoint["endpointServiceName"],
        "com.amazonaws.vpce.us-east-1.vpce-svc-0123456789abcdef0"
    );
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("GET".to_string(), PG_PRIVATE_ENDPOINT_PATH.to_string()),
            ("DELETE".to_string(), PG_PRIVATE_ENDPOINT_PATH.to_string()),
        ]
    );
}

// --- `cloud use --postgres` pins (#1510) ---

#[tokio::test]
async fn a_pinned_postgres_service_feeds_reads_but_never_a_delete() {
    const ORG: &str = "a0000000-0000-4000-8000-000000000001";
    const PINNED: &str = "b0000000-0000-4000-8000-00000000b001";
    const FLAGGED: &str = "b0000000-0000-4000-8000-00000000b002";
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": ORG, "name": "acme"}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{ORG}/postgres")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": PINNED, "name": "app-db"}]
        })))
        .mount(&mock)
        .await;
    for id in [PINNED, FLAGGED] {
        Mock::given(method("GET"))
            .and(path(format!("/v1/organizations/{ORG}/postgres/{id}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {"id": id, "name": "app-db"}
            })))
            .expect(1)
            .mount(&mock)
            .await;
    }
    let project = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
            .args(args)
            .output()
            .unwrap()
    };

    assert_success(&run(&["use", "--org", "acme", "--postgres", "app-db"]));

    // A read without --postgres uses the pinned ID and says so on stderr.
    let pinned = run(&["postgres", "get"]);
    assert_success(&pinned);
    let shown: Value = serde_json::from_slice(&pinned.stdout).unwrap();
    assert_eq!(shown["id"], PINNED);
    let stderr = String::from_utf8_lossy(&pinned.stderr);
    assert!(stderr.contains(PINNED), "{stderr}");
    assert!(stderr.contains("context.json"), "{stderr}");

    // An explicit flag wins over the pin.
    let flagged = run(&["postgres", "get", "--postgres", FLAGGED]);
    assert_success(&flagged);
    let shown: Value = serde_json::from_slice(&flagged.stdout).unwrap();
    assert_eq!(shown["id"], FLAGGED);

    // A destructive command ignores the pin and requires the flag.
    let deleted = run(&["postgres", "delete"]);
    assert_eq!(deleted.status.code(), Some(2));
    assert!(deleted.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&deleted.stderr);
    assert!(stderr.contains("--postgres"), "{stderr}");
    let requests = mock.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|request| request.method == wiremock::http::Method::GET),
        "{requests:?}"
    );
}

// `--wait` on the Postgres commands. The classifier, deadline, timeout and
// `operation_failed` paths are covered in `src/cloud/wait.rs` and
// `tests/cloud/services.rs`; these cover what is Postgres-specific.

const PG_WAIT_ORG: &str = "a0000000-0000-4000-8000-000000000001";

fn pg_wait_path(suffix: &str) -> String {
    format!("/v1/organizations/{PG_WAIT_ORG}/postgres/{POSTGRES_ID}{suffix}")
}

fn pg_result(result: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "result": result,
        "status": 200,
        "requestId": "stub-postgres",
    }))
}

/// Answers GET `path` with `responses` in order, repeating the last.
async fn mount_pg_reads(mock: &MockServer, at: String, responses: Vec<ResponseTemplate>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let index = AtomicUsize::new(0);
    Mock::given(method("GET"))
        .and(path(at))
        .respond_with(move |_: &wiremock::Request| {
            let at = index.fetch_add(1, Ordering::SeqCst);
            responses[at.min(responses.len() - 1)].clone()
        })
        .mount(mock)
        .await;
}

/// Runs `cloud <args> --org <ORG>` with 50 ms polls (JSON mode unless `human`).
fn invoke_pg_wait(mock: &MockServer, args: &[&str], human: bool) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let url = mock.uri();
    let mut argv = vec!["cloud", "--url", &url];
    if !human {
        argv.push("--json");
    }
    argv.extend(args);
    argv.extend(["--org", PG_WAIT_ORG]);
    Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", dir.path())
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .env("CHCTL_WAIT_POLL_INTERVAL_MS", "50")
        .current_dir(dir.path())
        .args(argv)
        .output()
        .expect("failed to run clickhousectl")
}

const PG_CREATE_WAIT: [&str; 10] = [
    "postgres",
    "create",
    "--name",
    "pg1",
    "--region",
    "us-east-1",
    "--size",
    "c6gd.large",
    "--wait",
    "--block-public-access",
];

async fn mount_pg_create(mock: &MockServer) {
    Mock::given(method("POST"))
        .and(path(format!("/v1/organizations/{PG_WAIT_ORG}/postgres")))
        .respond_with(pg_result(serde_json::json!({
            "id": POSTGRES_ID,
            "name": "pg1",
            "state": "creating",
            "username": "postgres",
            "password": "one-time-secret",
        })))
        .expect(1)
        .mount(mock)
        .await;
    mount_pg_reads(
        mock,
        pg_wait_path(""),
        vec![
            pg_result(serde_json::json!({"id": POSTGRES_ID, "name": "pg1", "state": "creating"})),
            pg_result(serde_json::json!({"id": POSTGRES_ID, "name": "pg1", "state": "running"})),
        ],
    )
    .await;
}

#[tokio::test]
async fn postgres_create_wait_follows_the_new_service_and_keeps_the_one_time_password() {
    // JSON: one object when the wait ends, the password beside the final service.
    let mock = MockServer::start().await;
    mount_pg_create(&mock).await;
    let output = invoke_pg_wait(&mock, &PG_CREATE_WAIT, false);
    assert_success(&output);
    let (svc, next) = take_next(&output.stdout);
    assert_eq!(svc["state"], "running", "the final polled service");
    assert_eq!(svc["password"], "one-time-secret");
    assert!(next.is_none());
    let (events, error) = wait_events_and_error(&output.stderr);
    assert!(error.is_none());
    assert_eq!(events[0]["event"], "wait_start");
    assert_eq!(events[0]["resource"], "postgres");
    assert_eq!(events[0]["id"], POSTGRES_ID);
    assert_eq!(events[0]["operation"], "create");
    assert_eq!(events.last().unwrap()["state"], "running");

    // Human: the password is on stdout ahead of the wait's final line.
    let mock = MockServer::start().await;
    mount_pg_create(&mock).await;
    let output = invoke_pg_wait(&mock, &PG_CREATE_WAIT, true);
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let password = stdout.find("one-time-secret").expect("the password");
    let running = stdout.rfind("running").expect("the final state");
    assert!(password < running, "{stdout}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(POSTGRES_ID), "{stderr}");
}

#[tokio::test]
async fn postgres_delete_wait_finishes_when_the_service_is_gone() {
    let mock = MockServer::start().await;
    mount_pg_reads(
        &mock,
        pg_wait_path(""),
        vec![
            pg_result(serde_json::json!({"id": POSTGRES_ID, "name": "pg1", "state": "running"})),
            pg_result(serde_json::json!({"id": POSTGRES_ID, "name": "pg1", "state": "deleting"})),
            ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({"status": 404, "error": "NOT_FOUND"})),
        ],
    )
    .await;
    Mock::given(method("DELETE"))
        .and(path(pg_wait_path("")))
        .respond_with(successful_delete_response("stub-postgres-delete"))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_pg_wait(
        &mock,
        &["postgres", "delete", "--postgres", POSTGRES_ID, "--wait"],
        false,
    );
    assert_success(&output);
    let (svc, next) = take_next(&output.stdout);
    assert_eq!(
        svc["state"], "running",
        "the service read before the delete"
    );
    assert!(next.is_none());
    let (events, error) = wait_events_and_error(&output.stderr);
    assert!(error.is_none());
    assert_eq!(events[0]["operation"], "delete");
    assert_eq!(
        events[0]["next"]["until_error_code"], "resource_not_found",
        "{events:?}"
    );
    // `deleting` is pending here, not a failure.
    assert_eq!(events.last().unwrap()["state"], "deleting");
}

#[tokio::test]
async fn postgres_update_wait_polls_until_the_requested_size_and_skips_other_updates() {
    let mock = MockServer::start().await;
    let service = |size: &str| serde_json::json!({"id": POSTGRES_ID, "name": "pg1", "size": size, "tags": []});
    // The tag-preserving read, then the resize's probes.
    mount_pg_reads(
        &mock,
        pg_wait_path(""),
        vec![
            pg_result(service("c6gd.large")),
            pg_result(service("c6gd.large")),
            pg_result(service("c6gd.xlarge")),
        ],
    )
    .await;
    Mock::given(method("PATCH"))
        .and(path(pg_wait_path("")))
        .respond_with(pg_result(service("c6gd.large")))
        .expect(2)
        .mount(&mock)
        .await;

    let update = ["postgres", "update", "--postgres", POSTGRES_ID, "--wait"];
    let output = invoke_pg_wait(
        &mock,
        &[&update[..], &["--size", "c6gd.xlarge"]].concat(),
        false,
    );
    assert_success(&output);
    let (svc, next) = take_next(&output.stdout);
    assert_eq!(svc["size"], "c6gd.xlarge", "the final polled service");
    assert!(next.is_none());
    let (events, _) = wait_events_and_error(&output.stderr);
    assert_eq!(events[0]["operation"], "update");
    assert_eq!(
        events[0]["next"]["until"],
        serde_json::json!(["c6gd.xlarge"])
    );

    // A rename applies at once: --wait has nothing to wait for.
    let output = invoke_pg_wait(
        &mock,
        &[&update[..], &["--new-name", "pg2"]].concat(),
        false,
    );
    assert_success(&output);
    let (_, next) = take_next(&output.stdout);
    assert!(next.is_none());
    assert!(output.stderr.is_empty(), "{output:?}");
}

#[tokio::test]
async fn postgres_private_endpoint_create_wait_polls_the_endpoint_until_available() {
    let mock = MockServer::start().await;
    let endpoint = |state: &str| pg_result(serde_json::json!({"state": state}));
    Mock::given(method("POST"))
        .and(path(pg_wait_path("/privateEndpoint")))
        .respond_with(endpoint("creating"))
        .expect(1)
        .mount(&mock)
        .await;
    mount_pg_reads(
        &mock,
        pg_wait_path("/privateEndpoint"),
        vec![endpoint("creating"), endpoint("available")],
    )
    .await;

    let output = invoke_pg_wait(
        &mock,
        &[
            "postgres",
            "private-endpoint",
            "create",
            "--postgres",
            POSTGRES_ID,
            "--wait",
        ],
        false,
    );
    assert_success(&output);
    let (endpoint, next) = take_next(&output.stdout);
    assert_eq!(endpoint["state"], "available");
    assert!(next.is_none());
    let (events, _) = wait_events_and_error(&output.stderr);
    assert_eq!(events[0]["operation"], "private-endpoint create");
    assert_eq!(
        events[0]["next"]["command"],
        format!(
            "clickhousectl cloud postgres private-endpoint get --postgres {POSTGRES_ID} --org {PG_WAIT_ORG} --json"
        )
    );
}

const PG_DATA_API_ORG: &str = "a0000000-0000-4000-8000-000000000001";
const PG_DATA_API_SERVICE: &str = "b0000000-0000-4000-8000-00000000a001";
const PG_DATA_API_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001/dataApi";
const PG_DATA_API_SERVICE_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/b0000000-0000-4000-8000-00000000a001";

fn data_api_envelope(result: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "status": 200, "requestId": "stub-pg-data-api", "result": result
    }))
}

fn ready_data_api() -> Value {
    serde_json::json!({
        "state": "ready",
        "database": "app",
        "url": "https://pg1a2b3c4d.dataapi.c0.us-west-2.aws.pg.clickhouse.cloud/app/rest/v1",
        "keysUrl": "https://auth.example.com/.well-known/jwks.json",
        "issuer": "https://auth.example.com/",
        "audience": "my-app",
        "roleClaim": ".role",
        "createdAt": "2026-11-23T10:00:00Z"
    })
}

#[tokio::test]
async fn postgres_data_api_get_prints_resource_and_disambiguates_404() {
    // 1. Happy path (JSON + human).
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PG_DATA_API_PATH))
        .respond_with(data_api_envelope(ready_data_api()))
        .expect(2)
        .mount(&mock)
        .await;

    let json_output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "data-api",
            "get",
            "--postgres",
            PG_DATA_API_SERVICE,
            "--org",
            PG_DATA_API_ORG,
        ],
    );
    assert_success(&json_output);
    let data_api: Value = serde_json::from_slice(&json_output.stdout).unwrap();
    assert_eq!(data_api["state"], "ready");
    assert_eq!(data_api["database"], "app");
    assert_eq!(
        data_api["url"],
        "https://pg1a2b3c4d.dataapi.c0.us-west-2.aws.pg.clickhouse.cloud/app/rest/v1"
    );

    let human_output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "postgres",
            "data-api",
            "get",
            "--postgres",
            PG_DATA_API_SERVICE,
            "--org",
            PG_DATA_API_ORG,
        ],
    );
    assert_success(&human_output);
    let stdout = String::from_utf8_lossy(&human_output.stdout);
    for expected in [
        "ready",
        "app",
        "https://pg1a2b3c4d.dataapi.c0.us-west-2.aws.pg.clickhouse.cloud/app/rest/v1",
        "https://auth.example.com/.well-known/jwks.json",
        "https://auth.example.com/",
        "my-app",
        ".role",
        "2026-11-23T10:00:00Z",
    ] {
        assert!(
            stdout.contains(expected),
            "{expected} missing from:\n{stdout}"
        );
    }

    // 2. 404 when Data API is off (service exists) preserves API error as http_4xx.
    let off_mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PG_DATA_API_PATH))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "Data API is not enabled for this Postgres service",
            "requestId": "stub-pg-data-api-off"
        })))
        .expect(1)
        .mount(&off_mock)
        .await;
    Mock::given(method("GET"))
        .and(path(PG_DATA_API_SERVICE_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "result": {"id": PG_DATA_API_SERVICE, "name": "app-db"}
        })))
        .expect(1)
        .mount(&off_mock)
        .await;

    let off_output = invoke_cli_with_cloud_credentials(
        &off_mock,
        &[
            "postgres",
            "data-api",
            "get",
            "--postgres",
            PG_DATA_API_SERVICE,
            "--org",
            PG_DATA_API_ORG,
        ],
    );
    assert_eq!(off_output.status.code(), Some(1));
    assert!(off_output.stdout.is_empty());
    let off_error = cloud_runtime_error(&off_output);
    assert_eq!(off_error["code"], "http_4xx");
    assert!(
        off_error["message"]
            .as_str()
            .unwrap()
            .contains("Data API is not enabled"),
        "{off_error}"
    );

    // 3. 404 when the Postgres service itself is missing maps to resource_not_found.
    let missing_mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PG_DATA_API_PATH))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "Postgres service not found",
            "requestId": "stub-pg-missing"
        })))
        .expect(1)
        .mount(&missing_mock)
        .await;
    Mock::given(method("GET"))
        .and(path(PG_DATA_API_SERVICE_PATH))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "Postgres service not found",
            "requestId": "stub-pg-missing-confirm"
        })))
        .expect(1)
        .mount(&missing_mock)
        .await;

    let missing_output = invoke_cli_with_cloud_credentials(
        &missing_mock,
        &[
            "postgres",
            "data-api",
            "get",
            "--postgres",
            PG_DATA_API_SERVICE,
            "--org",
            PG_DATA_API_ORG,
        ],
    );
    assert_eq!(missing_output.status.code(), Some(1));
    assert!(missing_output.stdout.is_empty());
    let missing_error = cloud_runtime_error(&missing_output);
    assert_eq!(missing_error["code"], "resource_not_found");
    assert_eq!(
        missing_error["command"],
        format!("clickhousectl cloud postgres list --org {PG_DATA_API_ORG}")
    );
}

#[tokio::test]
async fn postgres_data_api_create_sends_body_emits_next_and_surfaces_409_conflict() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(PG_DATA_API_PATH))
        .and(body_json(serde_json::json!({
            "database": "app",
            "keysUrl": "https://auth.example.com/.well-known/jwks.json",
            "issuer": "https://auth.example.com/",
            "audience": "my-app",
            "roleClaim": ".custom_role"
        })))
        .respond_with(data_api_envelope(serde_json::json!({
            "state": "provisioning",
            "database": "app",
            "keysUrl": "https://auth.example.com/.well-known/jwks.json",
            "issuer": "https://auth.example.com/",
            "audience": "my-app",
            "roleClaim": ".custom_role"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "data-api",
            "create",
            "--postgres",
            PG_DATA_API_SERVICE,
            "--database",
            "app",
            "--keys-url",
            "https://auth.example.com/.well-known/jwks.json",
            "--issuer",
            "https://auth.example.com/",
            "--audience",
            "my-app",
            "--role-claim",
            ".custom_role",
            "--org",
            PG_DATA_API_ORG,
        ],
    );
    assert_success(&output);
    let (data_api, next) = take_next(&output.stdout);
    assert_eq!(data_api["state"], "provisioning");
    assert_eq!(data_api["database"], "app");
    let next = next.expect("provisioning create should include next");
    assert_eq!(
        next["command"],
        format!(
            "clickhousectl cloud postgres data-api get --postgres {PG_DATA_API_SERVICE} --org {PG_DATA_API_ORG} --json"
        )
    );
    assert_eq!(next["field"], "state");
    assert_eq!(next["until"], serde_json::json!(["ready"]));
    assert_eq!(next["fail_on"], serde_json::json!(["failed", "deleting"]));
    assert_eq!(next["interval_seconds"], 15);

    // 409 conflict surfaces as http_4xx without hiding the server reason.
    let conflict_mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(PG_DATA_API_PATH))
        .respond_with(ResponseTemplate::new(409).set_body_json(serde_json::json!({
            "status": 409,
            "error": "role authenticator has conflicting privileges",
            "requestId": "stub-pg-data-api-conflict"
        })))
        .expect(1)
        .mount(&conflict_mock)
        .await;

    let conflict_output = invoke_cli_with_cloud_credentials(
        &conflict_mock,
        &[
            "postgres",
            "data-api",
            "create",
            "--postgres",
            PG_DATA_API_SERVICE,
            "--database",
            "app",
            "--keys-url",
            "https://auth.example.com/.well-known/jwks.json",
            "--issuer",
            "https://auth.example.com/",
            "--org",
            PG_DATA_API_ORG,
        ],
    );
    assert_eq!(conflict_output.status.code(), Some(1));
    assert!(conflict_output.stdout.is_empty());
    let conflict_error = cloud_runtime_error(&conflict_output);
    assert_eq!(conflict_error["code"], "http_4xx");
    assert!(
        conflict_error["message"]
            .as_str()
            .unwrap()
            .contains("conflicting privileges"),
        "{conflict_error}"
    );
}

#[tokio::test]
async fn postgres_data_api_create_wait_polls_until_ready() {
    let mock = MockServer::start().await;
    let api_state = |state: &str| {
        pg_result(serde_json::json!({
            "state": state,
            "database": "app",
            "keysUrl": "https://auth.example.com/.well-known/jwks.json",
            "issuer": "https://auth.example.com/"
        }))
    };
    Mock::given(method("POST"))
        .and(path(pg_wait_path("/dataApi")))
        .respond_with(api_state("provisioning"))
        .expect(1)
        .mount(&mock)
        .await;
    mount_pg_reads(
        &mock,
        pg_wait_path("/dataApi"),
        vec![api_state("provisioning"), api_state("ready")],
    )
    .await;

    let output = invoke_pg_wait(
        &mock,
        &[
            "postgres",
            "data-api",
            "create",
            "--postgres",
            POSTGRES_ID,
            "--database",
            "app",
            "--keys-url",
            "https://auth.example.com/.well-known/jwks.json",
            "--issuer",
            "https://auth.example.com/",
            "--wait",
        ],
        false,
    );
    assert_success(&output);
    let (data_api, next) = take_next(&output.stdout);
    assert_eq!(data_api["state"], "ready");
    assert!(next.is_none());
    let (events, _) = wait_events_and_error(&output.stderr);
    assert_eq!(events[0]["operation"], "data-api create");
    assert_eq!(
        events[0]["next"]["command"],
        format!(
            "clickhousectl cloud postgres data-api get --postgres {POSTGRES_ID} --org {PG_WAIT_ORG} --json"
        )
    );
}

#[tokio::test]
async fn postgres_data_api_update_sends_patch_and_clears_audience_with_empty_string() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(PG_DATA_API_PATH))
        .and(body_json(serde_json::json!({
            "audience": ""
        })))
        .respond_with(data_api_envelope(serde_json::json!({
            "state": "provisioning",
            "database": "app",
            "keysUrl": "https://auth.example.com/.well-known/jwks.json",
            "issuer": "https://auth.example.com/",
            "roleClaim": ".role"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "data-api",
            "update",
            "--postgres",
            PG_DATA_API_SERVICE,
            "--audience",
            "",
            "--org",
            PG_DATA_API_ORG,
        ],
    );
    assert_success(&output);
    let data_api: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data_api["state"], "provisioning");
    assert!(data_api.get("audience").is_none());
    assert_eq!(
        received_request_shape(&mock).await,
        vec![("PATCH".to_string(), PG_DATA_API_PATH.to_string())]
    );
}

#[tokio::test]
async fn postgres_data_api_delete_prints_the_deleted_data_api() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(PG_DATA_API_PATH))
        .respond_with(data_api_envelope(ready_data_api()))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(PG_DATA_API_PATH))
        .respond_with(successful_delete_response("stub-pg-data-api-delete"))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "postgres",
            "data-api",
            "delete",
            "--postgres",
            PG_DATA_API_SERVICE,
            "--org",
            PG_DATA_API_ORG,
        ],
    );
    assert_success(&output);
    let data_api: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(data_api["database"], "app");
    assert_eq!(
        data_api["url"],
        "https://pg1a2b3c4d.dataapi.c0.us-west-2.aws.pg.clickhouse.cloud/app/rest/v1"
    );
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("GET".to_string(), PG_DATA_API_PATH.to_string()),
            ("DELETE".to_string(), PG_DATA_API_PATH.to_string()),
        ]
    );
}

#[tokio::test]
async fn postgres_jwt_provider_commands_send_exact_requests_and_print_json() {
    let mock = MockServer::start().await;
    let providers = format!(
        "/v1/organizations/a0000000-0000-4000-8000-000000000001/postgres/{POSTGRES_ID}/jwtProviders"
    );
    let provider_id = "c0000000-0000-4000-8000-000000000001";
    let item = format!("{providers}/{provider_id}");
    let provider = serde_json::json!({
        "id": provider_id,
        "issuer": "https://auth.example.com/",
        "audience": POSTGRES_ID,
        "jwksUrl": "https://auth.example.com/jwks.json",
        "subjects": {"user-1": "app_reader"},
        "createdAt": "2026-12-01T00:00:00Z"
    });
    Mock::given(method("POST"))
        .and(path(&providers))
        .and(body_json(serde_json::json!({
            "issuer": "https://auth.example.com/",
            "audience": POSTGRES_ID,
            "jwksUrl": "https://auth.example.com/jwks.json",
            "subjects": {"user-1": "app_reader"}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": provider, "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&providers))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [provider, {"id": "c0000000-0000-4000-8000-000000000002"}],
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&item))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": provider, "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    // --clear-subjects sends an explicit null; the unchanged JWKS URL is omitted.
    Mock::given(method("PATCH"))
        .and(path(&item))
        .and(body_json(
            serde_json::json!({"audience": "pg-audience", "subjects": null}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": provider_id, "audience": "pg-audience"}, "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(&item))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200, "requestId": "stub-pg-jwt-delete"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let run = |args: &[&str]| {
        let mut full = vec!["postgres", "jwt-provider"];
        full.extend(args);
        full.extend([
            "--postgres",
            POSTGRES_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ]);
        let output = invoke_cli_with_cloud_credentials(&mock, &full);
        assert_success(&output);
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };

    assert_eq!(
        run(&[
            "create",
            "--issuer",
            "https://auth.example.com/",
            "--audience",
            POSTGRES_ID,
            "--jwks-url",
            "https://auth.example.com/jwks.json",
            "--subject",
            "user-1=app_reader",
        ]),
        provider
    );
    assert_eq!(
        run(&["list"]),
        serde_json::json!([provider, {"id": "c0000000-0000-4000-8000-000000000002"}])
    );
    assert_eq!(run(&["get", "--jwt-provider-id", provider_id]), provider);
    assert_eq!(
        run(&[
            "update",
            "--jwt-provider-id",
            provider_id,
            "--audience",
            "pg-audience",
            "--clear-subjects",
        ]),
        serde_json::json!({"id": provider_id, "audience": "pg-audience"})
    );
    assert_eq!(
        run(&["delete", "--jwt-provider-id", provider_id]),
        serde_json::json!({"status": 200, "requestId": "stub-pg-jwt-delete"})
    );
}
