//! `cloud clickhouse`, except `query` and `client` (src/cloud/services/).

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;
use wiremock::matchers::{
    body_json, body_partial_json, header, method, path, path_regex, query_param,
};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

const SERVICE_PROFILES_PATH: &str =
    "/v1/organizations/a0000000-0000-4000-8000-000000000001/serviceProfiles";
const SCALING_SCHEDULE_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/scalingSchedule";

fn invoke_service_wake(mock: &MockServer, json: bool) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let url = mock.uri();
    let mut args = vec![
        "cloud",
        "--url",
        &url,
        "clickhouse",
        "wake",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    if json {
        args.push("--json");
    }
    let mut command = Command::new(clickhousectl_binary());
    command.isolated_env();
    command
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "wake-test-key")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "wake-test-secret")
        .current_dir(dir.path())
        .args(args)
        .output()
        .expect("failed to run service wake")
}

#[tokio::test]
async fn service_wake_sends_awake_with_basic_auth_and_prints_json() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/state"))
        .and(wiremock::matchers::basic_auth(
            "wake-test-key",
            "wake-test-secret",
        ))
        .and(body_json(serde_json::json!({"command": "awake"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "11111111-2222-3333-4444-555555555555", "name": "demo", "state": "awaking"},
            "status": 200,
            "requestId": "stub-service-wake",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_service_wake(&mock, true);
    assert_success(&output);
    assert!(output.stderr.is_empty());
    let service: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(service["name"], "demo");
    assert_eq!(service["state"], "awaking");
    assert_eq!(
        service["next"]["command"],
        "clickhousectl cloud clickhouse get --clickhouse b0000000-0000-4000-8000-00000000000b --org a0000000-0000-4000-8000-000000000001 --json"
    );
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn service_wake_handles_a_sparse_response_in_human_output() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/state",
        ))
        .and(body_json(serde_json::json!({"command": "awake"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {}, "status": 200, "requestId": "stub-service-wake",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_service_wake(&mock, false);
    assert_success(&output);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "Service - waking (state: -)\n"
    );
}

#[tokio::test]
async fn service_start_and_stop_human_output_reports_acceptance_and_returned_state() {
    for (command, request_command, returned_state) in
        [("start", "start", Some("starting")), ("stop", "stop", None)]
    {
        let mock = MockServer::start().await;
        let mut result = serde_json::json!({"name": "demo"});
        if let Some(state) = returned_state {
            result["state"] = serde_json::json!(state);
        }
        Mock::given(method("PATCH"))
            .and(path(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/state",
            ))
            .and(body_json(serde_json::json!({"command": request_command})))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": result,
                "status": 200,
                "requestId": "stub-service-state-change",
            })))
            .expect(1)
            .mount(&mock)
            .await;

        let output = invoke_cli_with_cloud_credentials_human(
            &mock,
            &[
                "clickhouse",
                command,
                "--clickhouse",
                "b0000000-0000-4000-8000-00000000000b",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
        );

        assert_success(&output);
        assert!(output.stderr.is_empty());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert_eq!(stdout.lines().count(), 1, "{stdout}");
        for identifier in ["demo", command, returned_state.unwrap_or("-")] {
            assert!(stdout.contains(identifier), "{identifier}: {stdout}");
        }
    }
}

#[tokio::test]
async fn service_scale_sends_the_builder_body_to_the_replica_scaling_route() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "name": "demo",
        "autoscalingMode": "vertical",
        "minReplicaMemoryGb": 8.0,
        "maxReplicaMemoryGb": 32.0,
        "numReplicas": 3,
    });
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/replicaScaling",
        ))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result, "status": 200, "requestId": "stub-service-scale",
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "scale",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--autoscaling-mode",
            "vertical",
            "--min-replica-memory-gb",
            "8",
            "--max-replica-memory-gb",
            "32",
            "--num-replicas",
            "3",
            "--idle-scaling",
            "false",
            "--idle-timeout-minutes",
            "15",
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
    assert_eq!(
        requests[0].body_json::<Value>().unwrap(),
        serde_json::json!({
            "autoscalingMode": "vertical",
            "minReplicaMemoryGb": 8.0,
            "maxReplicaMemoryGb": 32.0,
            "numReplicas": 3,
            "idleScaling": false,
            "idleTimeoutMinutes": 15.0,
        })
    );
}

#[tokio::test]
async fn service_start_and_stop_preserve_json_responses_and_name_the_poll() {
    for (command, returned_state, until) in [
        ("start", "running", serde_json::json!(["running", "idle"])),
        ("stop", "stopped", serde_json::json!(["stopped", "idle"])),
    ] {
        let mock = MockServer::start().await;
        let result = serde_json::json!({"name": "demo", "state": returned_state});
        Mock::given(method("PATCH"))
            .and(path(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/state",
            ))
            .and(body_json(serde_json::json!({"command": command})))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": result,
                "status": 200,
                "requestId": "stub-service-state-change-json",
            })))
            .expect(1)
            .mount(&mock)
            .await;

        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "clickhouse",
                command,
                "--clickhouse",
                "b0000000-0000-4000-8000-00000000000b",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
        );

        assert_success(&output);
        assert!(output.stderr.is_empty());
        let (response, next) = take_next(&output.stdout);
        assert_eq!(response, result);
        let next = next.expect("an accepted state change names its poll");
        assert_eq!(
            next["command"],
            "clickhousectl cloud clickhouse get --clickhouse b0000000-0000-4000-8000-00000000000b --org a0000000-0000-4000-8000-000000000001 --json"
        );
        assert_eq!(next["field"], "state");
        assert_eq!(next["until"], until, "{command}");
    }
}

#[tokio::test]
async fn scaling_schedule_get_uses_oauth_and_preserves_the_full_response() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "activeEntryId": "11111111-2222-3333-4444-555555555555",
        "baseConfig": {
            "autoscalingMode": "vertical",
            "minReplicaMemoryGb": 8.0,
            "maxReplicaMemoryGb": 32.0,
            "minReplicas": 1,
            "maxReplicas": 1,
            "idleScaling": true,
            "idleTimeoutMinutes": 10
        },
        "entries": [{
            "id": "11111111-2222-3333-4444-555555555555",
            "name": "weekday traffic",
            "weekdays": [1, 2, 3, 4, 5],
            "startHourUtc": 8,
            "endHourUtc": 20,
            "autoscalingMode": "horizontal",
            "minReplicaMemoryGb": 16.0,
            "maxReplicaMemoryGb": 16.0,
            "minReplicas": 2,
            "maxReplicas": 8,
            "idleScaling": false,
            "idleTimeoutMinutes": 0,
            "isActiveNow": true
        }]
    });
    Mock::given(method("GET"))
        .and(path(SCALING_SCHEDULE_PATH))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-scaling-schedule-get"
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
            "clickhouse",
            "scaling-schedule",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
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
    assert!(requests[0].url.query().is_none());
}

#[tokio::test]
async fn scaling_schedule_set_reads_stdin_and_sends_the_exact_complete_body() {
    let mock = MockServer::start().await;
    let request = serde_json::json!({
        "entries": [
            {
                "name": "minimal",
                "weekdays": [0],
                "startHourUtc": 0,
                "endHourUtc": 24
            },
            {
                "name": "horizontal",
                "weekdays": [1, 2, 3, 4, 5],
                "startHourUtc": 8,
                "endHourUtc": 20,
                "autoscalingMode": "horizontal",
                "idleScaling": false,
                "idleTimeoutMinutes": 0,
                "minReplicaMemoryGb": 16.0,
                "maxReplicaMemoryGb": 16.0,
                "minReplicas": 2,
                "maxReplicas": 8
            }
        ]
    });
    let response = serde_json::json!({"entries": [{"name": "minimal"}], "baseConfig": {}});
    Mock::given(method("POST"))
        .and(path(SCALING_SCHEDULE_PATH))
        .and(wiremock::matchers::basic_auth(
            "schedule-test-key",
            "schedule-test-secret",
        ))
        .and(body_json(request.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": response,
            "status": 200,
            "requestId": "stub-scaling-schedule-set"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let mut child = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "schedule-test-key")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "schedule-test-secret")
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "--json",
            "clickhouse",
            "scaling-schedule",
            "set",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--file",
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(serde_json::to_string(&request).unwrap().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        response
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].url.query().is_none());
}

#[tokio::test]
async fn scaling_schedule_delete_uses_the_exact_route_and_preserves_metadata() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(SCALING_SCHEDULE_PATH))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "stub-scaling-schedule-delete"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "scaling-schedule",
            "delete",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::json!({"status": 200, "requestId": "stub-scaling-schedule-delete"})
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].url.query().is_none());
}

#[tokio::test]
async fn service_delete_conflict_suggests_force_without_inspecting_prose() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b",
        ))
        .respond_with(ResponseTemplate::new(409).set_body_json(serde_json::json!({
            "status": 409,
            "error": "opaque conflict response"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "delete",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    let error = cloud_runtime_error(&output);
    assert_eq!(error["code"], "http_4xx");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("--force"), "{message}");
    assert!(
        message.contains("`clickhousectl cloud clickhouse stop --clickhouse b0000000-0000-4000-8000-00000000000b`"),
        "{message}"
    );
    assert!(message.ends_with("opaque conflict response"), "{message}");
}

async fn mount_protected_service_get(mock: &MockServer, state: &str) {
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "id": TEST_SERVICE_ID,
                "name": "demo",
                "state": state,
                "deletionProtection": true,
            },
            "status": 200,
            "requestId": "stub-service-get",
        })))
        .expect(1)
        .mount(mock)
        .await;
}

fn assert_deletion_protected(output: &std::process::Output) {
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let error = cloud_runtime_error(output);
    assert_eq!(error["code"], "deletion_protected");
    let command = shlex::split(error["command"].as_str().unwrap()).unwrap();
    assert_eq!(
        command,
        [
            "clickhousectl",
            "cloud",
            "clickhouse",
            "update",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--deletion-protection",
            "false",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ]
    );
}

#[tokio::test]
async fn forced_service_delete_refuses_a_protected_service_without_stopping_it() {
    let mock = MockServer::start().await;
    mount_protected_service_get(&mock, "running").await;

    let dir = tempfile::tempdir().unwrap();
    let output = invoke_service_delete(&mock, dir.path(), true);
    assert_deletion_protected(&output);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![(
            "GET".to_string(),
            format!(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
            )
        )]
    );
}

#[tokio::test]
async fn service_delete_conflict_on_a_protected_service_reports_deletion_protection() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(ResponseTemplate::new(409).set_body_json(serde_json::json!({
            "status": 409,
            "error": "opaque conflict response"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    mount_protected_service_get(&mock, "stopped").await;

    let dir = tempfile::tempdir().unwrap();
    let output = invoke_service_delete(&mock, dir.path(), false);
    assert_deletion_protected(&output);
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            (
                "DELETE".to_string(),
                format!(
                    "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
                )
            ),
            (
                "GET".to_string(),
                format!(
                    "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
                )
            ),
        ]
    );
}

const DELETE_TEST_API_KEY_ID: &str = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";

fn write_service_query_key(root: &Path, organization_id: Option<&str>, api_key_id: Option<&str>) {
    let credentials_dir = root.join(".clickhouse");
    std::fs::create_dir_all(&credentials_dir).unwrap();
    let mut key = serde_json::json!({
        "key_id": "query-key-id",
        "key_secret": "query-key-secret",
        "endpoint_id": "endpoint-id",
        "service_name": "demo",
        "created_at": "2026-05-11T12:00:00Z",
    });
    if let Some(api_key_id) = api_key_id {
        key["api_key_id"] = Value::String(api_key_id.to_string());
    }
    if let Some(organization_id) = organization_id {
        key["organization_id"] = Value::String(organization_id.to_string());
    }
    std::fs::write(
        credentials_dir.join("credentials.json"),
        serde_json::to_vec(&serde_json::json!({
            "service_query_keys": { TEST_SERVICE_ID: key },
        }))
        .unwrap(),
    )
    .unwrap();
}

fn spawn_service_delete(
    mock: &MockServer,
    project_dir: &Path,
    force: bool,
    stdout: Stdio,
    stderr: Stdio,
) -> std::process::Child {
    spawn_service_delete_with_env(mock, project_dir, force, stdout, stderr, &[])
}

fn spawn_service_delete_with_env(
    mock: &MockServer,
    project_dir: &Path,
    force: bool,
    stdout: Stdio,
    stderr: Stdio,
    env: &[(&str, &str)],
) -> std::process::Child {
    let url = mock.uri();
    let mut args = vec![
        "cloud",
        "--url",
        &url,
        "--json",
        "clickhouse",
        "delete",
        "--clickhouse",
        TEST_SERVICE_ID,
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    if force {
        args.push("--force");
    }
    Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", project_dir.join("home"))
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        // A forced delete of a running service polls the stop; keep the
        // test from waiting out the shipped 5 s interval.
        .env("CHCTL_WAIT_POLL_INTERVAL_MS", "100")
        .envs(env.iter().copied())
        .current_dir(project_dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(stdout)
        .stderr(stderr)
        .spawn()
        .expect("failed to spawn clickhousectl")
}

fn invoke_service_delete(
    mock: &MockServer,
    project_dir: &Path,
    force: bool,
) -> std::process::Output {
    spawn_service_delete(mock, project_dir, force, Stdio::piped(), Stdio::piped())
        .wait_with_output()
        .expect("failed to run clickhousectl")
}

#[tokio::test]
async fn service_delete_drops_a_stored_query_key_record_and_names_the_key_it_leaves() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(successful_delete_response("stub-service-delete"))
        .expect(1)
        .mount(&mock)
        .await;

    let dir = tempfile::tempdir().unwrap();
    write_service_query_key(
        dir.path(),
        Some("a0000000-0000-4000-8000-000000000001"),
        Some(DELETE_TEST_API_KEY_ID),
    );
    let output = invoke_service_delete(&mock, dir.path(), false);
    assert_success(&output);
    serde_json::from_slice::<Value>(&output.stdout).expect("stdout stays one JSON value");
    assert_eq!(
        received_request_shape(&mock).await,
        [(
            "DELETE".to_string(),
            format!(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
            )
        )]
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!(
            "clickhousectl cloud key delete --key {DELETE_TEST_API_KEY_ID} --org a0000000-0000-4000-8000-000000000001"
        )),
        "{stderr}"
    );
    assert!(!stderr.contains("query-key-secret"), "{stderr}");

    let stored: Value = serde_json::from_slice(
        &std::fs::read(dir.path().join(".clickhouse/credentials.json")).unwrap(),
    )
    .unwrap();
    assert!(stored.get("service_query_keys").is_none(), "{stored}");
}

#[tokio::test]
async fn service_delete_without_a_stored_query_key_only_deletes_the_service() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(successful_delete_response("stub-service-delete"))
        .expect(1)
        .mount(&mock)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let output = invoke_service_delete(&mock, dir.path(), false);
    assert_success(&output);
    let (_, next) = take_next(&output.stdout);
    let next = next.expect("an accepted delete names its poll");
    assert_eq!(
        next["command"],
        format!(
            "clickhousectl cloud clickhouse get --clickhouse {TEST_SERVICE_ID} --org a0000000-0000-4000-8000-000000000001 --json"
        )
    );
    assert_eq!(next["until_error_code"], "resource_not_found");

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, wiremock::http::Method::DELETE);
    assert_eq!(
        requests[0].url.path(),
        format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )
    );
    assert!(requests[0].body.is_empty());
}

#[tokio::test]
async fn forced_service_delete_surfaces_not_found_for_an_absent_service() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "NOT_FOUND",
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "NOT_FOUND",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let dir = tempfile::tempdir().unwrap();
    write_service_query_key(
        dir.path(),
        Some("a0000000-0000-4000-8000-000000000001"),
        Some(DELETE_TEST_API_KEY_ID),
    );
    let output = invoke_service_delete(&mock, dir.path(), true);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let error = cloud_runtime_error(&output);
    assert!(
        error["message"].as_str().unwrap().contains(TEST_SERVICE_ID),
        "{error}"
    );
    assert_eq!(error["code"], "resource_not_found");

    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            (
                "GET".to_string(),
                format!(
                    "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
                )
            ),
            (
                "DELETE".to_string(),
                format!(
                    "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
                )
            ),
        ]
    );

    let stored: Value = serde_json::from_slice(
        &std::fs::read(dir.path().join(".clickhouse/credentials.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        stored["service_query_keys"][TEST_SERVICE_ID]["api_key_id"],
        DELETE_TEST_API_KEY_ID
    );
}

/// First state answers the pre-stop check; remaining states answer poll-loop GETs.
async fn mount_forced_delete_stop_sequence(mock: &MockServer, states: &'static [&'static str]) {
    mount_forced_stop_sequence(mock, states).await;
    mount_forced_delete_call(mock, 1).await;
}

async fn mount_forced_stop_sequence(mock: &MockServer, states: &'static [&'static str]) {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let request_index = Arc::new(AtomicUsize::new(0));
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(move |_: &wiremock::Request| {
            let index = request_index.fetch_add(1, Ordering::SeqCst);
            let state = states[index.min(states.len() - 1)];
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {
                    "id": TEST_SERVICE_ID,
                    "name": "demo",
                    "state": state,
                },
                "status": 200,
                "requestId": format!("stub-service-get-{index}"),
            }))
        })
        .expect(states.len() as u64)
        .mount(mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}/state"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "id": TEST_SERVICE_ID,
                "name": "demo",
                "state": "stopping",
            },
            "status": 200,
            "requestId": "stub-service-stop",
        })))
        .expect(1)
        .mount(mock)
        .await;
}

async fn mount_forced_delete_call(mock: &MockServer, expected: u64) {
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(successful_delete_response("stub-service-delete"))
        .expect(expected)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn forced_service_delete_reports_only_poll_state_transitions_when_redirected() {
    let mock = MockServer::start().await;
    mount_forced_delete_stop_sequence(&mock, &["running", "stopping", "stopping", "stopped"]).await;

    let dir = tempfile::tempdir().unwrap();
    let output = invoke_service_delete(&mock, dir.path(), true);
    assert_success(&output);
    let (events, error) = wait_events_and_error(&output.stderr);
    assert!(error.is_none());
    let (start, polls) = events.split_first().expect("a wait_start event on stderr");
    assert_eq!(start["event"], "wait_start");
    assert_eq!(start["id"], TEST_SERVICE_ID);
    assert_eq!(start["operation"], "stop");
    let states: Vec<&Value> = polls.iter().map(|event| &event["state"]).collect();
    assert_eq!(states, ["stopping", "stopped"], "{events:?}");
}

#[tokio::test]
async fn forced_service_delete_waits_out_a_rate_limited_stop_probe() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let mock = MockServer::start().await;
    // The pre-stop read, a rate-limited first probe, then the stopped service.
    let request_index = Arc::new(AtomicUsize::new(0));
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(move |_: &wiremock::Request| {
            let index = request_index.fetch_add(1, Ordering::SeqCst);
            let service = |state: &str| {
                ResponseTemplate::new(200).set_body_json(serde_json::json!({
                    "result": {"id": TEST_SERVICE_ID, "name": "demo", "state": state},
                    "status": 200,
                    "requestId": format!("stub-service-get-{index}"),
                }))
            };
            match index {
                0 => service("running"),
                1 => ResponseTemplate::new(429)
                    .insert_header("Retry-After", "1")
                    .set_body_json(serde_json::json!({
                        "status": 429,
                        "error": "TOO_MANY_REQUESTS",
                    })),
                _ => service("stopped"),
            }
        })
        .expect(3)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}/state"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": TEST_SERVICE_ID, "name": "demo", "state": "stopping"},
            "status": 200,
            "requestId": "stub-service-stop",
        })))
        .expect(1)
        .mount(&mock)
        .await;
    mount_forced_delete_call(&mock, 1).await;

    let dir = tempfile::tempdir().unwrap();
    let started = std::time::Instant::now();
    let output = invoke_service_delete(&mock, dir.path(), true);
    assert_success(&output);
    assert!(
        started.elapsed() >= std::time::Duration::from_secs(1),
        "the probe after the 429 waits for Retry-After"
    );
    serde_json::from_slice::<Value>(&output.stdout).expect("stdout stays one JSON value");
    let shape = received_request_shape(&mock).await;
    assert_eq!(
        shape.last().map(|(method, _)| method.as_str()),
        Some("DELETE"),
        "{shape:?}"
    );
}

#[tokio::test]
async fn forced_service_delete_survives_a_closed_stderr_while_stopping() {
    let mock = MockServer::start().await;
    mount_forced_delete_stop_sequence(&mock, &["running", "stopping", "stopped"]).await;

    let dir = tempfile::tempdir().unwrap();
    let mut child = spawn_service_delete(&mock, dir.path(), true, Stdio::null(), Stdio::piped());
    // Closing the read end while polling triggers `EPIPE` on stderr writes
    // (Rust ignores `SIGPIPE`), exercising `BrokenPipe` handling.
    drop(child.stderr.take().expect("stderr was piped"));
    let status = child.wait().expect("failed to wait for clickhousectl");

    assert_eq!(
        status.code(),
        Some(0),
        "a closed stderr must not turn a completed forced delete into a panic"
    );
    let shape = received_request_shape(&mock).await;
    assert_eq!(
        shape.last(),
        Some(&(
            "DELETE".to_string(),
            format!(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
            )
        )),
        "unexpected request sequence: {shape:?}"
    );
}

#[tokio::test]
async fn forced_service_delete_fails_when_the_service_leaves_the_stop_path() {
    let mock = MockServer::start().await;
    mount_forced_stop_sequence(&mock, &["running", "stopping", "softdeleted"]).await;
    mount_forced_delete_call(&mock, 0).await;

    let dir = tempfile::tempdir().unwrap();
    let output = invoke_service_delete(&mock, dir.path(), true);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    // Progress events precede the error object.
    let (_, error) = wait_events_and_error(&output.stderr);
    let error = error.expect("a JSON error after the progress events");
    assert_eq!(error["code"], "other", "{error}");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("softdeleted"), "{message}");
}

#[tokio::test]
async fn forced_service_delete_times_out_waiting_for_the_stop() {
    let mock = MockServer::start().await;
    mount_forced_stop_sequence(&mock, &["running", "stopping"]).await;
    mount_forced_delete_call(&mock, 0).await;

    let dir = tempfile::tempdir().unwrap();
    let output = spawn_service_delete_with_env(
        &mock,
        dir.path(),
        true,
        Stdio::piped(),
        Stdio::piped(),
        &[("CHCTL_WAIT_TIMEOUT_MS", "0")],
    )
    .wait_with_output()
    .expect("failed to run clickhousectl");
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    // Progress events precede the error object.
    let (_, error) = wait_events_and_error(&output.stderr);
    let error = error.expect("a JSON error after the progress events");
    assert_eq!(error["code"], "timeout", "{error}");
    let message = error["message"].as_str().unwrap();
    assert!(message.contains("stopping"), "{message}");
    assert!(
        message.contains(&format!(
            "cloud clickhouse get --clickhouse {TEST_SERVICE_ID}"
        )),
        "{message}"
    );
}

#[tokio::test]
async fn service_delete_survives_a_closed_stdout() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(successful_delete_response("stub-service-delete"))
        .expect(1)
        .mount(&mock)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let mut child = spawn_service_delete(&mock, dir.path(), false, Stdio::piped(), Stdio::piped());
    drop(child.stdout.take().expect("stdout was piped"));
    let status = child.wait().expect("failed to wait for clickhousectl");

    assert_eq!(
        status.code(),
        Some(0),
        "a closed stdout must not turn a completed deletion into a panic"
    );
    assert_eq!(
        received_request_shape(&mock).await,
        vec![(
            "DELETE".to_string(),
            format!(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
            )
        )]
    );
}

#[tokio::test]
async fn service_delete_failure_preserves_the_query_key_without_cleanup() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(ResponseTemplate::new(500).set_body_json(serde_json::json!({
            "status": 500,
            "error": "service delete failed",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let dir = tempfile::tempdir().unwrap();
    write_service_query_key(
        dir.path(),
        Some("a0000000-0000-4000-8000-000000000001"),
        Some(DELETE_TEST_API_KEY_ID),
    );
    let output = invoke_service_delete(&mock, dir.path(), false);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        cloud_runtime_error(&output)["message"],
        "service delete failed"
    );
    assert_eq!(cloud_runtime_error(&output)["code"], "http_5xx");

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url.path(),
        format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )
    );
    let stored: Value = serde_json::from_slice(
        &std::fs::read(dir.path().join(".clickhouse/credentials.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(
        stored["service_query_keys"][TEST_SERVICE_ID]["api_key_id"],
        DELETE_TEST_API_KEY_ID
    );
}

#[tokio::test]
async fn an_unforced_service_delete_reports_a_missing_service_without_a_confirming_read() {
    let mock = MockServer::start().await;
    let not_found = ResponseTemplate::new(404).set_body_json(serde_json::json!({
        "status": 404,
        "error": "NOT_FOUND",
    }));
    Mock::given(method("DELETE"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )))
        .respond_with(not_found)
        .expect(1)
        .mount(&mock)
        .await;

    let dir = tempfile::tempdir().unwrap();
    let output = invoke_service_delete(&mock, dir.path(), false);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "");
    let error = cloud_runtime_error(&output);
    assert!(
        error["message"].as_str().unwrap().contains(TEST_SERVICE_ID),
        "{error}"
    );
    assert_eq!(error["code"], "resource_not_found");

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url.path(),
        format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{TEST_SERVICE_ID}"
        )
    );
}

#[tokio::test]
async fn tag_filters_preserve_repeated_equality_and_existence_filters_on_wire() {
    let mock = MockServer::start().await;
    for endpoint in ["services", "usageCost"] {
        Mock::given(method("GET"))
            .and(path(format!("/v1/organizations/a0000000-0000-4000-8000-000000000001/{endpoint}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "status": 200,
                "result": if endpoint == "services" { serde_json::json!([]) } else { serde_json::json!({}) }
            })))
            .expect(1)
            .mount(&mock)
            .await;
    }
    let filters = [
        "tag:env=prod",
        "tag:active",
        "tag:empty=",
        "tag:expression=a=b & c",
    ];
    for mut args in [
        vec!["clickhouse", "list"],
        vec![
            "org",
            "usage",
            "--from-date",
            "2025-01-01",
            "--to-date",
            "2025-01-31",
        ],
    ] {
        args.extend(["--org", "a0000000-0000-4000-8000-000000000001"]);
        args.extend(filters.iter().flat_map(|value| ["--filter", *value]));
        assert_success(&invoke_cli_with_cloud_credentials(&mock, &args));
    }
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    for request in requests {
        let actual: Vec<_> = request
            .url
            .query_pairs()
            .filter(|(key, _)| key == "filter")
            .map(|(_, value)| value.into_owned())
            .collect();
        assert_eq!(actual, filters);
    }
}

async fn run_service_reset_password(
    password_response: Value,
    extra_args: &[&str],
) -> std::process::Output {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path_regex(
            r"^/v1/organizations/[^/]+/services/[^/]+/password$",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": password_response,
            "status": 200,
            "requestId": "stub-reset-password",
        })))
        .mount(&mock)
        .await;

    let url = mock.uri();
    let mut args: Vec<&str> = vec![
        "cloud",
        "--url",
        &url,
        "clickhouse",
        "reset-password",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    args.extend(extra_args);

    let home = tempfile::tempdir().unwrap();
    Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home.path())
        .current_dir(home.path())
        .args(&args)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .output()
        .expect("failed to spawn clickhousectl")
}

#[tokio::test]
async fn service_reset_password_fails_when_the_generated_password_is_absent() {
    let output = run_service_reset_password(serde_json::json!({}), &[]).await;
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(
        output.stdout.is_empty(),
        "no success output may precede the failure:\n{}",
        String::from_utf8_lossy(&output.stdout),
    );
    assert!(!output.stderr.is_empty(), "{output:?}");
}

#[tokio::test]
async fn service_reset_password_json_prints_the_generated_password() {
    let output =
        run_service_reset_password(serde_json::json!({ "password": "s3cret" }), &["--json"]).await;
    assert_success(&output);
    let body: Value =
        serde_json::from_slice(&output.stdout).expect("--json output wasn't valid JSON");
    assert_eq!(body["password"], "s3cret");
}

#[tokio::test]
async fn service_reset_password_sends_both_hashes_and_accepts_no_password() {
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/password",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {}, "status": 200, "requestId": "stub-reset-password",
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "reset-password",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--new-password-hash",
            "e3b0c442",
            "--new-double-sha1-hash",
            "aabbccdd",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::json!({})
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(
        requests[0].body_json::<Value>().unwrap(),
        serde_json::json!({"newPasswordHash": "e3b0c442", "newDoubleSha1Hash": "aabbccdd"})
    );
}

async fn mount_service_update_round_trip(mock: &MockServer, current: serde_json::Value) {
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": current,
            "status": 200,
            "requestId": "stub-service-get",
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": current,
            "status": 200,
            "requestId": "stub-service-update",
        })))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn service_update_warns_on_unmatched_private_endpoint_and_tag_removal() {
    let mock = MockServer::start().await;
    mount_service_update_round_trip(
        &mock,
        serde_json::json!({
            "id": "22222222-3333-4444-5555-666666666666",
            "name": "demo",
            "privateEndpointIds": ["pe-1"],
            "tags": [{ "key": "env", "value": "prod" }],
        }),
    )
    .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "update",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--remove-private-endpoint-id",
            "pe-missing",
            "--remove-tag",
            "missing",
            "--remove-tag",
            "env",
        ],
    );

    assert_success(&output);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let warnings: Vec<&str> = stderr.lines().collect();
    assert_eq!(warnings.len(), 2, "{stderr}");
    assert!(
        warnings[0].contains("--remove-private-endpoint-id pe-missing"),
        "{stderr}"
    );
    assert!(warnings[1].contains("--remove-tag missing"), "{stderr}");

    let requests = mock.received_requests().await.unwrap();
    let patch = requests
        .iter()
        .find(|request| request.method.as_str() == "PATCH")
        .unwrap();
    let body: Value = serde_json::from_slice(&patch.body).unwrap();
    assert_eq!(
        body["tags"]["remove"],
        serde_json::json!([{ "key": "missing" }, { "key": "env" }])
    );
}

#[tokio::test]
async fn service_update_skips_get_when_no_removals_requested() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b",
        ))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": { "id": "22222222-3333-4444-5555-666666666666", "name": "renamed" },
            "status": 200,
            "requestId": "stub-service-update",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "update",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--new-name",
            "renamed",
            "--add-tag",
            "env=prod",
            "--add-tag",
            "team=analytics",
        ],
    );

    assert_success(&output);
    assert!(
        output.stderr.is_empty(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let requests = mock.received_requests().await.unwrap();
    let body: Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body["name"], "renamed");
    assert_eq!(
        body["tags"]["add"],
        serde_json::json!([
            { "key": "env", "value": "prod" },
            { "key": "team", "value": "analytics" },
        ])
    );
}

#[tokio::test]
async fn private_endpoint_create_sends_well_formed_endpoint_id() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/privateEndpoint",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": { "id": "vpce-0123456789abcdef0", "description": "prod" },
            "status": 200,
            "requestId": "stub-private-endpoint-create",
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "private-endpoint",
            "create",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--endpoint-id",
            "vpce-0123456789abcdef0",
            "--description",
            "prod",
        ],
    );

    assert_success(&output);
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(
        requests[0].body_json::<Value>().unwrap(),
        serde_json::json!({"id": "vpce-0123456789abcdef0", "description": "prod"})
    );
}

/// Uses UUIDs for both service and org so the 400-to-not-found refinement triggers.
fn invoke_unknown_service_delete(mock: &MockServer, force: bool) -> std::process::Output {
    let mut args = vec![
        "clickhouse",
        "delete",
        "--clickhouse",
        UNKNOWN_UUID,
        "--org",
        LOOKUP_ORG_ID,
    ];
    if force {
        args.push("--force");
    }
    invoke_cli_human(mock, &args)
}

/// `--force` treats a pre-stop GET 400 like 404 and proceeds to DELETE;
/// the DELETE's 400 is then confirmed as not-found by a second GET.
#[tokio::test]
async fn forced_service_delete_proceeds_when_the_read_rejects_a_well_formed_id() {
    let mock = MockServer::start().await;
    let service_path = format!("/v1/organizations/{LOOKUP_ORG_ID}/services/{UNKNOWN_UUID}");
    Mock::given(method("GET"))
        .and(path(service_path.clone()))
        .respond_with(invalid_id_400_response("service", UNKNOWN_UUID))
        .expect(2)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(service_path.clone()))
        .respond_with(invalid_id_400_response("service", UNKNOWN_UUID))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_unknown_service_delete(&mock, true);

    assert_postgres_not_found_human(
        &output,
        &format!("BAD_REQUEST: Invalid service id string:\"{UNKNOWN_UUID}\""),
    );
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("GET".to_string(), service_path.clone()),
            ("DELETE".to_string(), service_path.clone()),
            ("GET".to_string(), service_path),
        ]
    );
}

#[tokio::test]
async fn service_delete_reports_a_well_formed_unknown_id_as_not_found() {
    let mock = MockServer::start().await;
    let service_path = format!("/v1/organizations/{LOOKUP_ORG_ID}/services/{UNKNOWN_UUID}");
    Mock::given(method("DELETE"))
        .and(path(service_path.clone()))
        .respond_with(invalid_id_400_response("service", UNKNOWN_UUID))
        .expect(1)
        .mount(&mock)
        .await;
    mount_invalid_id_400(&mock, service_path.clone(), "service", UNKNOWN_UUID).await;

    let output = invoke_unknown_service_delete(&mock, false);

    assert_postgres_not_found_human(
        &output,
        &format!("BAD_REQUEST: Invalid service id string:\"{UNKNOWN_UUID}\""),
    );
    assert_eq!(
        received_request_shape(&mock).await,
        vec![
            ("DELETE".to_string(), service_path.clone()),
            ("GET".to_string(), service_path),
        ]
    );
}

#[tokio::test]
async fn service_profile_list_sends_exact_queries_and_preserves_json() {
    let mock = MockServer::start().await;
    let result = serde_json::json!([
        { "profile": "v1-standard-byoc-4", "cpuCores": 4.0, "memoryGi": 16.0 },
        { "profile": "future-profile", "cpuCores": 12.5, "memoryGi": 48.5 }
    ]);
    Mock::given(method("GET"))
        .and(path(SERVICE_PROFILES_PATH))
        .and(query_param("region_id", "us-east-1"))
        .and(query_param("byoc_id", "byoc-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-service-profiles"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "profile",
            "list",
            "--region",
            "us-east-1",
            "--byoc-id",
            "byoc-1",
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
    let query: Vec<_> = requests[0].url.query_pairs().collect();
    assert_eq!(query.len(), 2);
    assert!(
        query
            .iter()
            .any(|(key, value)| key == "region_id" && value == "us-east-1")
    );
    assert!(
        query
            .iter()
            .any(|(key, value)| key == "byoc_id" && value == "byoc-1")
    );
    assert!(
        requests[0]
            .headers
            .get("authorization")
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("Basic ")
    );
}

#[tokio::test]
async fn service_profile_list_renders_sparse_unknown_profiles() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(SERVICE_PROFILES_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [
                { "profile": "future-profile", "memoryGi": 48.5 },
                { "cpuCores": 8.0, "memoryGi": null }
            ],
            "status": 200,
            "requestId": "stub-sparse-service-profiles"
        })))
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "clickhouse",
            "profile",
            "list",
            "--region",
            "us-east-1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("| Profile        | CPU cores | Memory GiB |"),
        "{stdout}"
    );
    assert!(
        stdout.contains("| future-profile | -         | 48.5       |"),
        "{stdout}"
    );
    assert!(
        stdout.contains("| -              | 8         | -          |"),
        "{stdout}"
    );
}

#[tokio::test]
async fn service_create_discovers_and_sends_a_dynamic_byoc_profile() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(SERVICE_PROFILES_PATH))
        .and(query_param("region_id", "us-east-1"))
        .and(query_param("byoc_id", "byoc-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{
                "profile": "v1-standard-byoc-4",
                "cpuCores": 4.0,
                "memoryGi": 48.0
            }],
            "status": 200,
            "requestId": "stub-byoc-profiles"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services",
        ))
        .and(body_json(serde_json::json!({
            "name": "byoc-service",
            "provider": "aws",
            "region": "us-east-1",
            "ipAccessList": [{
                "source": "0.0.0.0/0",
                "description": "Allow all (created by clickhousectl)"
            }],
            "minReplicaMemoryGb": 48.0,
            "maxReplicaMemoryGb": 48.0,
            "profile": "v1-standard-byoc-4",
            "byocId": "byoc-1",
            "tags": [{"key": "env", "value": "prod"}],
            "endpoints": [{"protocol": "mysql", "enabled": true}]
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "service": {"id": "22222222-3333-4444-5555-666666666666", "name": "byoc-service"},
                "password": "generated-password"
            },
            "status": 200,
            "requestId": "stub-byoc-service-create"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "create",
            "--name",
            "byoc-service",
            "--profile",
            "v1-standard-byoc-4",
            "--byoc-id",
            "byoc-1",
            "--min-replica-memory-gb",
            "48",
            "--max-replica-memory-gb",
            "48",
            "--tag",
            "env=prod",
            "--enable-endpoint",
            "mysql",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
}

#[tokio::test]
async fn service_create_sends_an_unlisted_region_and_hints_when_cloud_rejects_it() {
    let mock = MockServer::start().await;
    let api_error = "BAD_REQUEST: region is not available";
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services",
        ))
        .and(body_partial_json(
            serde_json::json!({"region": "us-esat-1"}),
        ))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": api_error,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "create",
            "--name",
            "s",
            "--region",
            "us-esat-1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(api_error), "{stderr}");
    assert!(stderr.contains("us-east-1"), "{stderr}");
}

fn backup_encryption_config_document() -> Value {
    serde_json::json!({
        "schema_version": 1,
        "restore_key_pairs": [{
            "customer_managed_encryption_key": {
                "aws_kms_key_arn": "arn:aws:kms:us-east-1:111122223333:key/1234abcd"
            },
            "encrypted_dek": "d3JhcHBlZA==",
            "future_field": { "nested": [1, null, true] }
        }]
    })
}

async fn mount_service_create_with_backup_encryption_config(mock: &MockServer) {
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services",
        ))
        .and(body_json(serde_json::json!({
            "name": "restored",
            "provider": "aws",
            "region": "us-east-1",
            "ipAccessList": [{
                "source": "0.0.0.0/0",
                "description": "Allow all (created by clickhousectl)"
            }],
            "backupId": "a1a2a3a4-b1b2-c1c2-d1d2-e1e2e3e4e5e6",
            "backupEncryptionConfig": backup_encryption_config_document()
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "service": {"id": "22222222-3333-4444-5555-666666666666", "name": "restored"},
                "password": "generated-password"
            },
            "status": 200,
            "requestId": "stub-restore-service-create"
        })))
        .expect(1)
        .mount(mock)
        .await;
}

const BACKUP_RESTORE_ARGS: [&str; 7] = [
    "clickhouse",
    "create",
    "--name",
    "restored",
    "--backup-id",
    "a1a2a3a4-b1b2-c1c2-d1d2-e1e2e3e4e5e6",
    "--backup-encryption-config",
];

#[tokio::test]
async fn service_create_reads_backup_encryption_config_from_stdin() {
    let mock = MockServer::start().await;
    mount_service_create_with_backup_encryption_config(&mock).await;

    let mut args = BACKUP_RESTORE_ARGS.to_vec();
    args.extend(["-", "--org", "a0000000-0000-4000-8000-000000000001"]);
    let output = invoke_cli_with_cloud_credentials_and_stdin(
        &mock,
        &args,
        &backup_encryption_config_document().to_string(),
    );
    assert_success(&output);
}

#[tokio::test]
async fn service_create_rejects_dynamic_profile_memory_mismatch_before_post() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(SERVICE_PROFILES_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"profile": "v1-standard-byoc-4", "memoryGi": 48.0}],
            "status": 200,
            "requestId": "stub-byoc-profiles"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "create",
            "--name",
            "byoc-service",
            "--profile",
            "v1-standard-byoc-4",
            "--byoc-id",
            "byoc-1",
            "--min-replica-memory-gb",
            "16",
            "--max-replica-memory-gb",
            "16",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("'v1-standard-byoc-4'"), "{stderr}");
    assert!(stderr.contains("48"), "{stderr}");
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method, wiremock::http::Method::GET);
}

fn invoke_service_settings_with_oauth(
    mock: &MockServer,
    cli_args: &[&str],
) -> std::process::Output {
    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let url = mock.uri();
    let mut args = vec!["cloud", "--url", &url, "--json", "clickhouse", "settings"];
    args.extend(cli_args);
    let mut command = Command::new(clickhousectl_binary());
    command.isolated_env();
    command
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .current_dir(project.path())
        .args(args)
        .output()
        .unwrap()
}

#[tokio::test]
async fn service_settings_read_routes_support_oauth_and_sparse_responses() {
    let mock = MockServer::start().await;
    let collection = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickhouseSettings";
    let item = format!("{collection}/compatibility");
    let schema = format!("{collection}/schema");

    Mock::given(method("GET"))
        .and(path(collection))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"settings": [{"name": "compatibility"}, {"value": "1"}, {}]},
            "status": 200,
            "requestId": "stub-settings-list"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&item))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"value": "24.8"},
            "status": 200,
            "requestId": "stub-setting-get"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&schema))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"settings": [
                {"name": "compatibility", "enum": [0, 1]},
                {"description": "future setting"},
                {}
            ]},
            "status": 200,
            "requestId": "stub-settings-schema"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let list = invoke_service_settings_with_oauth(
        &mock,
        &[
            "list",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&list);
    assert_eq!(
        serde_json::from_slice::<Value>(&list.stdout).unwrap(),
        serde_json::json!({"settings": [
            {"name": "compatibility"}, {"value": "1"}, {}
        ]})
    );

    let get = invoke_service_settings_with_oauth(
        &mock,
        &[
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--setting",
            "compatibility",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&get);
    assert_eq!(
        serde_json::from_slice::<Value>(&get.stdout).unwrap(),
        serde_json::json!({"value": "24.8"})
    );

    let schema_output = invoke_service_settings_with_oauth(
        &mock,
        &[
            "schema",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&schema_output);
    assert_eq!(
        serde_json::from_slice::<Value>(&schema_output.stdout).unwrap(),
        serde_json::json!({"settings": [
            {"name": "compatibility", "enum": [0, 1]},
            {"description": "future setting"},
            {}
        ]})
    );
}

#[tokio::test]
async fn service_settings_get_renders_the_setting_in_human_mode() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickhouseSettings/compatibility",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"name": "compatibility", "value": "26.2"}, "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "clickhouse",
            "settings",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--setting",
            "compatibility",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    assert!(
        serde_json::from_slice::<Value>(&output.stdout).is_err(),
        "human mode must not print JSON: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(lines.contains(&"name: compatibility"), "{stdout}");
    assert!(lines.contains(&"value: 26.2"), "{stdout}");
}

#[tokio::test]
async fn service_settings_set_and_unset_send_exact_requests_with_api_key_auth() {
    let mock = MockServer::start().await;
    let collection = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickhouseSettings";
    let item = format!("{collection}/compatibility");
    Mock::given(method("PATCH"))
        .and(path(collection))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .and(body_json(serde_json::json!({
            "settings": {"compatibility": "24.8", "enable_analyzer": 1}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "settings": {"compatibility": "24.8", "enable_analyzer": 1},
                "warnings": [{"name": "compatibility"}]
            },
            "status": 200,
            "requestId": "stub-settings-set"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(&item))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {},
            "status": 200,
            "requestId": "stub-setting-unset"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let set = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--setting",
            "compatibility=\"24.8\"",
            "--setting",
            "enable_analyzer=1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&set);
    assert_eq!(
        serde_json::from_slice::<Value>(&set.stdout).unwrap(),
        serde_json::json!({
            "settings": {"compatibility": "24.8", "enable_analyzer": 1},
            "warnings": [{"name": "compatibility"}]
        })
    );

    let unset = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "settings",
            "unset",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--setting",
            "compatibility",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&unset);
    assert_eq!(
        serde_json::from_slice::<Value>(&unset.stdout).unwrap(),
        serde_json::json!({"status": 200, "requestId": "stub-setting-unset"})
    );
}

#[tokio::test]
async fn service_settings_set_reads_a_map_from_stdin() {
    let mock = MockServer::start().await;
    let collection = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickhouseSettings";
    Mock::given(method("PATCH"))
        .and(path(collection))
        .and(body_json(serde_json::json!({
            "settings": {"bool_value": false, "future_setting": {"nested": true}}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"warnings": []},
            "status": 200,
            "requestId": "stub-settings-stdin"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let url = mock.uri();
    let cwd = tempfile::tempdir().unwrap();
    let mut child = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", cwd.path())
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(cwd.path())
        .args([
            "cloud",
            "--url",
            &url,
            "--json",
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--file",
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(br#"{"future_setting":{"nested":true},"bool_value":false}"#)
        .unwrap();
    let valid = child.wait_with_output().unwrap();
    assert_success(&valid);
}

const JWT_PROVIDERS_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/jwtProviders";

#[tokio::test]
async fn service_jwt_provider_commands_send_exact_requests_and_print_json() {
    let mock = MockServer::start().await;
    let item = format!("{JWT_PROVIDERS_PATH}/okta");
    let provider = serde_json::json!({
        "name": "okta",
        "issuer": "https://auth.example.com",
        "audience": "analytics",
        "jwksUrl": "https://auth.example.com/jwks.json",
        "rolesClaim": "clickhouse:roles"
    });
    Mock::given(method("POST"))
        .and(path(JWT_PROVIDERS_PATH))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .and(body_json(provider.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": provider, "status": 200, "requestId": "stub-jwt-create"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(JWT_PROVIDERS_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [provider, {"name": "sparse"}], "status": 200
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
    // No rolesClaim in the replacement removes the stored one.
    let replaced = serde_json::json!({
        "issuer": "https://auth2.example.com",
        "audience": "analytics",
        "jwksUrl": "https://auth2.example.com/jwks.json"
    });
    Mock::given(method("PUT"))
        .and(path(&item))
        .and(body_json(replaced.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"name": "okta", "issuer": "https://auth2.example.com"},
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(&item))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200, "requestId": "stub-jwt-delete"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let prefix = ["clickhouse", "jwt-provider"];
    let run = |args: &[&str]| {
        let mut full = prefix.to_vec();
        full.extend(args);
        full.extend(["--org", "a0000000-0000-4000-8000-000000000001"]);
        let output = invoke_cli_with_cloud_credentials(&mock, &full);
        assert_success(&output);
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };

    assert_eq!(
        run(&[
            "create",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--name",
            "okta",
            "--issuer",
            "https://auth.example.com",
            "--audience",
            "analytics",
            "--jwks-url",
            "https://auth.example.com/jwks.json",
            "--roles-claim",
            "clickhouse:roles",
        ]),
        provider
    );
    assert_eq!(
        run(&[
            "list",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b"
        ]),
        serde_json::json!([provider, {"name": "sparse"}])
    );
    assert_eq!(
        run(&[
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--jwt-provider",
            "okta"
        ]),
        provider
    );
    assert_eq!(
        run(&[
            "update",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--jwt-provider",
            "okta",
            "--issuer",
            "https://auth2.example.com",
            "--audience",
            "analytics",
            "--jwks-url",
            "https://auth2.example.com/jwks.json",
        ]),
        serde_json::json!({"name": "okta", "issuer": "https://auth2.example.com"})
    );
    assert_eq!(
        run(&[
            "delete",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--jwt-provider",
            "okta"
        ]),
        serde_json::json!({"status": 200, "requestId": "stub-jwt-delete"})
    );
}

#[tokio::test]
async fn service_jwt_provider_list_renders_a_table_with_absent_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(JWT_PROVIDERS_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [
                {"name": "okta", "issuer": "https://auth.example.com", "audience": "analytics",
                 "jwksUrl": "https://auth.example.com/jwks.json"},
                {"name": "sparse"}
            ],
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "clickhouse",
            "jwt-provider",
            "list",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(serde_json::from_str::<Value>(&stdout).is_err(), "{stdout}");
    let rows: Vec<Vec<&str>> = stdout
        .lines()
        .map(|line| line.split('|').map(str::trim).collect())
        .collect();
    assert!(
        rows.iter().any(|row| row.contains(&"okta")
            && row.contains(&"https://auth.example.com/jwks.json")),
        "{stdout}"
    );
    assert!(
        rows.iter()
            .any(|row| row.contains(&"sparse") && row.iter().filter(|c| **c == "-").count() == 4),
        "{stdout}"
    );
}

const UPGRADE_WINDOW_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/upgradeWindow";

#[tokio::test]
async fn upgrade_window_get_supports_oauth_and_preserves_sparse_json() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(UPGRADE_WINDOW_PATH))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "startHourUtc": 3,
                "duration": 8,
                "futureField": "ignored safely"
            },
            "status": 200,
            "requestId": "stub-upgrade-window-get"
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
            "clickhouse",
            "upgrade-window",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::json!({"startHourUtc": 3, "duration": 8})
    );
}

#[tokio::test]
async fn upgrade_window_get_human_output_names_weekday_and_labels_duration() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(UPGRADE_WINDOW_PATH))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"weekday": 3, "startHourUtc": 12, "duration": 6},
            "status": 200,
            "requestId": "stub-upgrade-window-human"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "clickhouse",
            "upgrade-window",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "duration: 6 hours\nstartHourUtc: 12\nweekday: Wednesday (3)\n"
    );
}

#[tokio::test]
async fn upgrade_window_set_sends_exact_body_with_basic_auth() {
    let mock = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path(UPGRADE_WINDOW_PATH))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .and(body_json(serde_json::json!({
            "weekday": 1,
            "startHourUtc": 18
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"weekday": 1, "startHourUtc": 18, "duration": 6},
            "status": 200,
            "requestId": "stub-upgrade-window-set"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "upgrade-window",
            "set",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--weekday",
            "1",
            "--start-hour",
            "18",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::json!({"weekday": 1, "startHourUtc": 18, "duration": 6})
    );
}

#[tokio::test]
async fn upgrade_window_delete_uses_basic_auth_and_prints_delete_envelope() {
    let mock = MockServer::start().await;
    Mock::given(method("DELETE"))
        .and(path(UPGRADE_WINDOW_PATH))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "stub-upgrade-window-delete"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "upgrade-window",
            "delete",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::json!({
            "status": 200,
            "requestId": "stub-upgrade-window-delete"
        })
    );
}

#[tokio::test]
async fn service_settings_set_rejects_malformed_inputs_before_organization_discovery() {
    let mock = MockServer::start().await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "clickhouse",
            "settings",
            "set",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--setting",
            "value=1e3",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--setting") && stderr.contains("'value'"),
        "{output:?}"
    );
    assert!(
        mock.received_requests().await.unwrap().is_empty(),
        "invalid local inputs must fail before even organization discovery"
    );
}

#[tokio::test]
async fn service_settings_list_renders_mixed_json_types_and_sparse_rows() {
    let mock = MockServer::start().await;
    let settings = serde_json::json!([
        {"name": "max_query_size", "value": 262146},
        {"name": "compatibility", "value": "26.2"},
        {"name": "future_bool", "value": false},
        {"name": "missing_value"},
        {"name": "null_value", "value": null},
        {"value": "unnamed"}
    ]);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickhouseSettings",
        ))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"settings": settings}, "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let args = [
        "clickhouse",
        "settings",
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
        .filter(|line| line.starts_with('|'))
        .map(|line| {
            line.split('|')
                .map(str::trim)
                .filter(|cell| !cell.is_empty())
                .collect()
        })
        .collect();
    for expected in [
        vec!["max_query_size", "262146"],
        vec!["compatibility", "26.2"],
        vec!["future_bool", "false"],
        vec!["missing_value", "-"],
        vec!["null_value", "-"],
        vec!["-", "unnamed"],
    ] {
        assert!(rows.contains(&expected), "missing {expected:?} in {stdout}");
    }
}

#[tokio::test]
async fn service_snapshot_reads_use_exact_routes_and_preserve_json() {
    let mock = MockServer::start().await;
    let snapshot = serde_json::json!({"id": "00000000-0000-0000-0000-000000000001", "status": "done", "startedAt": "2026-09-18T10:00:00Z", "bucket": {"region": "us-east-1"}});
    for (args, suffix, result) in [
        (
            vec![
                "list",
                "--clickhouse",
                "b0000000-0000-4000-8000-00000000000b",
            ],
            "snapshots",
            serde_json::json!([snapshot, {}]),
        ),
        (
            vec![
                "get",
                "--clickhouse",
                "b0000000-0000-4000-8000-00000000000b",
                "--snapshot-id",
                "snap-1",
            ],
            "snapshots/snap-1",
            snapshot,
        ),
        (
            vec![
                "config",
                "get",
                "--clickhouse",
                "b0000000-0000-4000-8000-00000000000b",
            ],
            "snapshotConfiguration",
            serde_json::json!({"enabled": true, "gap": 30.0, "timeFrame": 1440.0}),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/{suffix}"
            )))
            .and(header(
                "authorization",
                "Basic ZmFrZS1rZXktZm9yLXRlc3RzOmZha2Utc2VjcmV0LWZvci10ZXN0cw==",
            ))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": result})),
            )
            .expect(1)
            .mount(&mock)
            .await;
        let mut full = vec!["clickhouse", "snapshot"];
        full.extend(args);
        full.extend(["--org", "a0000000-0000-4000-8000-000000000001"]);
        let json = invoke_cli_with_cloud_credentials(&mock, &full);
        assert_success(&json);
        let expected = if suffix == "snapshots" {
            serde_json::json!({"result": result})
        } else {
            result
        };
        assert_eq!(
            serde_json::from_slice::<Value>(&json.stdout).unwrap(),
            expected
        );
    }
}

#[tokio::test]
async fn service_snapshot_config_patch_sends_the_builder_body() {
    let body = serde_json::json!({"enabled": true, "gap": 30.0, "timeFrame": 1440.0});
    let mock = MockServer::start().await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/snapshotConfiguration",
        ))
        .and(body_json(&body))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": body})))
        .expect(1)
        .mount(&mock)
        .await;
    let mut args = vec![
        "clickhouse",
        "snapshot",
        "config",
        "update",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    args.extend(["--enabled", "true", "--gap", "30", "--time-frame", "1440"]);
    let output = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        body
    );
}

const REPLICA_AWARE_ROUTING_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/replicaAwareRouting";

#[tokio::test]
async fn replica_aware_routing_get_supports_oauth_and_human_output() {
    let mock = MockServer::start().await;
    let routing = serde_json::json!({"httpEnabled": true, "nativeEnabled": false});
    Mock::given(method("GET"))
        .and(path(REPLICA_AWARE_ROUTING_PATH))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": routing})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(REPLICA_AWARE_ROUTING_PATH))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"result": {"nativeEnabled": true}})),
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
        .env("HOME", &home)
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "--json",
            "clickhouse",
            "replica-aware-routing",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        routing
    );

    let human = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "clickhouse",
            "replica-aware-routing",
            "get",
            "--clickhouse",
            "b0000000-0000-4000-8000-00000000000b",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&human);
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(stdout.contains("nativeEnabled: true"), "{stdout}");
    assert!(!stdout.contains("httpEnabled: true"), "{stdout}");
}

#[tokio::test]
async fn replica_aware_routing_update_sends_each_flag_to_its_field_with_basic_auth() {
    // Opposite booleans catch the two flags being swapped.
    let body = serde_json::json!({"httpEnabled": false, "nativeEnabled": true});
    let mock = MockServer::start().await;
    let result = serde_json::json!({"httpEnabled": false, "nativeEnabled": true});
    Mock::given(method("PATCH"))
        .and(path(REPLICA_AWARE_ROUTING_PATH))
        .and(wiremock::matchers::basic_auth(
            "fake-key-for-tests",
            "fake-secret-for-tests",
        ))
        .and(body_json(&body))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": result})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let mut args = vec![
        "clickhouse",
        "replica-aware-routing",
        "update",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];
    args.extend(["--http-enabled", "false", "--native-enabled", "true"]);
    let output = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
}

const SNAPSHOTS_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/snapshots";

#[tokio::test]
async fn snapshot_list_returns_one_page_and_a_continuation_hint() {
    let mock = MockServer::start().await;
    let first = serde_json::json!({"id": "00000000-0000-0000-0000-0000000000b1", "status": "done"});
    let page = serde_json::json!({
        "result": [first], "nextCursor": "-snap page 2", "limit": 100000, "totalCount": 2
    });
    mount_cursor_page_with_limit(
        &mock,
        SNAPSHOTS_PATH,
        Some("-opaque"),
        Some("100000"),
        page.clone(),
        2,
    )
    .await;
    let args = [
        "clickhouse",
        "snapshot",
        "list",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
        "--limit",
        "100000",
        "--cursor",
        "-opaque",
    ];
    let json = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&json);
    assert_eq!(serde_json::from_slice::<Value>(&json.stdout).unwrap(), page);

    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(
        stdout.contains("00000000-0000-0000-0000-0000000000b1"),
        "{stdout}"
    );
    // The next-page command names the service and passes --org, --limit and --cursor
    // once even though the user already passed all three, so it runs as printed.
    let next_page = continuation_hint_command(&stdout);
    assert_eq!(
        next_page,
        [
            "clickhouse",
            "snapshot",
            "list",
            "--clickhouse=b0000000-0000-4000-8000-00000000000b",
            "--org=a0000000-0000-4000-8000-000000000001",
            "--limit=100000",
            "--cursor=-snap page 2"
        ]
    );
    let last = serde_json::json!({
        "result": [{"id": "00000000-0000-0000-0000-0000000000b2", "status": "done"}]
    });
    mount_cursor_page_with_limit(
        &mock,
        SNAPSHOTS_PATH,
        Some("-snap page 2"),
        Some("100000"),
        last.clone(),
        1,
    )
    .await;
    let next_page: Vec<&str> = next_page.iter().map(String::as_str).collect();
    let rerun = invoke_cli_with_cloud_credentials(&mock, &next_page);
    assert_success(&rerun);
    assert_eq!(
        serde_json::from_slice::<Value>(&rerun.stdout).unwrap(),
        last
    );
}

#[tokio::test]
async fn snapshot_list_all_reads_every_page_with_the_page_size() {
    let mock = MockServer::start().await;
    let first = serde_json::json!({"id": "00000000-0000-0000-0000-0000000000b1", "status": "done"});
    let second =
        serde_json::json!({"id": "00000000-0000-0000-0000-0000000000b2", "status": "done"});
    mount_cursor_page_with_limit(
        &mock,
        SNAPSHOTS_PATH,
        None,
        Some("1"),
        serde_json::json!({"result": [first], "nextCursor": "snap-page-2", "limit": 1}),
        2,
    )
    .await;
    mount_cursor_page_with_limit(
        &mock,
        SNAPSHOTS_PATH,
        Some("snap-page-2"),
        Some("1"),
        serde_json::json!({"result": [second]}),
        2,
    )
    .await;
    let args = [
        "clickhouse",
        "snapshot",
        "list",
        "--clickhouse",
        "b0000000-0000-4000-8000-00000000000b",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
        "--all",
        "--limit",
        "1",
    ];
    let json = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        serde_json::json!({"result": [first, second]})
    );
    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(
        stdout.contains("00000000-0000-0000-0000-0000000000b1"),
        "{stdout}"
    );
    assert!(
        stdout.contains("00000000-0000-0000-0000-0000000000b2"),
        "{stdout}"
    );
    assert!(!stdout.contains("--cursor"), "{stdout}");
}

const DOTENV_SERVICE_ID: &str = "22222222-3333-4444-5555-666666666666";

fn dotenv_service_json() -> Value {
    serde_json::json!({
        "id": DOTENV_SERVICE_ID,
        "name": "analytics",
        "endpoints": [
            {"protocol": "https", "host": "abc.us-east-1.aws.clickhouse.cloud", "port": 8443},
            {"protocol": "nativesecure", "host": "abc.us-east-1.aws.clickhouse.cloud", "port": 9440}
        ]
    })
}

fn invoke_cli_in_dir(
    mock: &MockServer,
    dir: &Path,
    json: bool,
    cli_args: &[&str],
) -> std::process::Output {
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let url = mock.uri();
    let mut args = vec!["cloud", "--url", &url];
    if json {
        args.push("--json");
    }
    args.extend(cli_args);
    Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(dir)
        .args(args)
        .output()
        .expect("failed to spawn clickhousectl")
}

async fn mount_dotenv_service_get(mock: &MockServer, service: Value) {
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/{DOTENV_SERVICE_ID}"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": service, "status": 200, "requestId": "stub-dotenv-get"
        })))
        .mount(mock)
        .await;
}

#[tokio::test]
async fn service_dotenv_edits_env_in_place_without_a_password() {
    let mock = MockServer::start().await;
    mount_dotenv_service_get(&mock, dotenv_service_json()).await;
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(".env"),
        "APP=1\nCLICKHOUSE_PASSWORD=kept\nCLICKHOUSE_HOST=old\n",
    )
    .unwrap();

    let output = invoke_cli_in_dir(
        &mock,
        dir.path(),
        true,
        &[
            "clickhouse",
            "dotenv",
            "--clickhouse",
            DOTENV_SERVICE_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    assert_eq!(
        std::fs::read_to_string(dir.path().join(".env")).unwrap(),
        "APP=1\nCLICKHOUSE_PASSWORD=kept\nCLICKHOUSE_HOST=abc.us-east-1.aws.clickhouse.cloud\n\
         CLICKHOUSE_PORT=9440\nCLICKHOUSE_HTTP_PORT=8443\nCLICKHOUSE_USER=default\n\
         CLICKHOUSE_SECURE=true\n"
    );
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["file"], ".env");
    assert_eq!(result["service"], "analytics");
    let keys: Vec<&str> = result["vars"]
        .as_array()
        .unwrap()
        .iter()
        .map(|var| var["key"].as_str().unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "CLICKHOUSE_HOST",
            "CLICKHOUSE_PORT",
            "CLICKHOUSE_HTTP_PORT",
            "CLICKHOUSE_USER",
            "CLICKHOUSE_SECURE"
        ]
    );

    let local = invoke_cli_in_dir(
        &mock,
        dir.path(),
        false,
        &[
            "clickhouse",
            "dotenv",
            "--clickhouse",
            DOTENV_SERVICE_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--local",
        ],
    );
    assert_success(&local);
    let written = std::fs::read_to_string(dir.path().join(".env.local")).unwrap();
    assert!(written.starts_with("CLICKHOUSE_HOST=abc.us-east-1.aws.clickhouse.cloud\n"));
    assert!(!written.contains("CLICKHOUSE_PASSWORD"));
}

#[tokio::test]
async fn service_dotenv_without_endpoints_fails_and_writes_nothing() {
    let mock = MockServer::start().await;
    mount_dotenv_service_get(
        &mock,
        serde_json::json!({"id": DOTENV_SERVICE_ID, "name": "analytics"}),
    )
    .await;
    let dir = tempfile::tempdir().unwrap();
    let output = invoke_cli_in_dir(
        &mock,
        dir.path(),
        true,
        &[
            "clickhouse",
            "dotenv",
            "--clickhouse",
            DOTENV_SERVICE_ID,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(!dir.path().join(".env").exists());
}

async fn mount_dotenv_service_create(mock: &MockServer) {
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/services",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"service": dotenv_service_json(), "password": "one-time-secret"},
            "status": 200,
            "requestId": "stub-dotenv-create"
        })))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn service_create_dotenv_writes_the_password_and_keeps_it_off_stdout() {
    for json in [true, false] {
        let mock = MockServer::start().await;
        mount_dotenv_service_create(&mock).await;
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("app")).unwrap();
        let target = dir.path().join("app").join(".env");

        let output = invoke_cli_in_dir(
            &mock,
            dir.path(),
            json,
            &[
                "clickhouse",
                "create",
                "--name",
                "analytics",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
                "--dotenv",
                target.to_str().unwrap(),
            ],
        );
        assert_success(&output);
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(!stdout.contains("one-time-secret"), "json={json}: {stdout}");
        assert!(!String::from_utf8_lossy(&output.stderr).contains("one-time-secret"));
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "CLICKHOUSE_HOST=abc.us-east-1.aws.clickhouse.cloud\nCLICKHOUSE_PORT=9440\n\
             CLICKHOUSE_HTTP_PORT=8443\nCLICKHOUSE_USER=default\nCLICKHOUSE_SECURE=true\n\
             CLICKHOUSE_PASSWORD=one-time-secret\n"
        );
        if json {
            let result: Value = serde_json::from_str(&stdout).unwrap();
            assert!(result.get("password").is_none());
            assert_eq!(result["service"]["id"], DOTENV_SERVICE_ID);
            assert_eq!(result["dotenv"]["file"], target.to_str().unwrap());
            assert_eq!(result["dotenv"]["keys"][5], "CLICKHOUSE_PASSWORD");
            assert_eq!(result["next"]["field"], "state");
        }
    }
}

#[tokio::test]
async fn service_create_without_dotenv_still_prints_the_password() {
    let mock = MockServer::start().await;
    mount_dotenv_service_create(&mock).await;
    let dir = tempfile::tempdir().unwrap();
    let output = invoke_cli_in_dir(
        &mock,
        dir.path(),
        true,
        &[
            "clickhouse",
            "create",
            "--name",
            "analytics",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["password"], "one-time-secret");
    assert!(result.get("dotenv").is_none());
    assert_eq!(
        result["next"]["command"],
        format!(
            "clickhousectl cloud clickhouse get --clickhouse {DOTENV_SERVICE_ID} --org a0000000-0000-4000-8000-000000000001 --json"
        )
    );
    assert!(!dir.path().join(".env").exists());
}

#[tokio::test]
async fn service_create_dotenv_rejects_an_unwritable_target_before_creating() {
    let mock = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let missing_dir = dir.path().join("missing").join(".env");
    for target in [dir.path().to_str().unwrap(), missing_dir.to_str().unwrap()] {
        let output = invoke_cli_in_dir(
            &mock,
            dir.path(),
            true,
            &[
                "clickhouse",
                "create",
                "--name",
                "analytics",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
                "--dotenv",
                target,
            ],
        );
        assert_eq!(output.status.code(), Some(2), "{target}");
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

/// A missing `--clickhouse` comes from the `cloud use` pin, beside a natural-key flag too.
#[tokio::test]
async fn service_pin_fills_the_service_beside_a_natural_key() {
    const ORG: &str = "a0000000-0000-4000-8000-000000000001";
    const PINNED: &str = "b0000000-0000-4000-8000-00000000000b";
    let mock = MockServer::start().await;
    let service = format!("/v1/organizations/{ORG}/services/{PINNED}");
    for (suffix, result) in [
        (
            "clickhouseSettings/max_threads",
            serde_json::json!({"name": "max_threads", "value": "4"}),
        ),
        ("jwtProviders/okta", serde_json::json!({"name": "okta"})),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("{service}/{suffix}")))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"result": result, "status": 200})),
            )
            .expect(1)
            .mount(&mock)
            .await;
    }
    let project = tempfile::tempdir().unwrap();
    let state = project.path().join(".clickhouse");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(
        state.join("context.json"),
        serde_json::json!({
            "version": 1,
            "api_url": format!("{}/v1", mock.uri()),
            "org": {"id": ORG},
            "clickhouse": {"id": PINNED},
        })
        .to_string(),
    )
    .unwrap();
    let run = |args: &[&str]| {
        cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
            .args(args)
            .output()
            .unwrap()
    };

    for (args, name) in [
        (
            &["clickhouse", "settings", "get", "--setting", "max_threads"][..],
            "max_threads",
        ),
        (
            &[
                "clickhouse",
                "jwt-provider",
                "get",
                "--jwt-provider",
                "okta",
            ],
            "okta",
        ),
    ] {
        let output = run(args);
        assert_success(&output);
        let printed: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(printed["name"], name, "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(PINNED), "{stderr}");
        assert!(stderr.contains("context.json"), "{stderr}");
    }

    assert_eq!(mock.received_requests().await.unwrap().len(), 2);
}

// `--wait` on the lifecycle commands. The engine's classifier, deadline and
// `settle` contract are unit-tested in `src/cloud/wait.rs`; these cover what
// needs the binary: stdout, stderr and the exit code.

const WAIT_ORG_ID: &str = "a0000000-0000-4000-8000-000000000001";

fn wait_service_path() -> String {
    format!("/v1/organizations/{WAIT_ORG_ID}/services/{TEST_SERVICE_ID}")
}

fn service_state(state: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "result": {"id": TEST_SERVICE_ID, "name": "demo", "state": state},
        "status": 200,
        "requestId": "stub-service",
    }))
}

fn service_not_found() -> ResponseTemplate {
    ResponseTemplate::new(404).set_body_json(serde_json::json!({
        "status": 404,
        "error": "NOT_FOUND",
    }))
}

/// Answers `clickhouse get` with `responses` in order, repeating the last.
async fn mount_service_reads(mock: &MockServer, responses: Vec<ResponseTemplate>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let index = AtomicUsize::new(0);
    Mock::given(method("GET"))
        .and(path(wait_service_path()))
        .respond_with(move |_: &wiremock::Request| {
            let at = index.fetch_add(1, Ordering::SeqCst);
            responses[at.min(responses.len() - 1)].clone()
        })
        .mount(mock)
        .await;
}

async fn mount_state_change(mock: &MockServer, command: &str, state: &str) {
    Mock::given(method("PATCH"))
        .and(path(format!("{}/state", wait_service_path())))
        .and(body_json(serde_json::json!({"command": command})))
        .respond_with(service_state(state))
        .expect(1)
        .mount(mock)
        .await;
}

/// Runs `cloud <args> --org <ORG>` with 50 ms polls and `env` (JSON mode
/// unless `human`).
fn invoke_wait(
    mock: &MockServer,
    args: &[&str],
    env: &[(&str, &str)],
    human: bool,
) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let url = mock.uri();
    let mut argv = vec!["cloud", "--url", &url];
    if !human {
        argv.push("--json");
    }
    argv.extend(args);
    argv.extend(["--org", WAIT_ORG_ID]);
    Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", dir.path())
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .env("CHCTL_WAIT_POLL_INTERVAL_MS", "50")
        .envs(env.iter().copied())
        .current_dir(dir.path())
        .args(argv)
        .output()
        .expect("failed to run clickhousectl")
}

#[tokio::test]
async fn service_start_wait_prints_the_final_service_and_ndjson_progress() {
    let mock = MockServer::start().await;
    mount_state_change(&mock, "start", "starting").await;
    mount_service_reads(
        &mock,
        vec![service_state("starting"), service_state("running")],
    )
    .await;

    let output = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "start",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--wait",
        ],
        &[],
        false,
    );
    assert_success(&output);
    let (service, next) = take_next(&output.stdout);
    assert_eq!(service["state"], "running", "the final polled service");
    assert!(next.is_none(), "a finished wait has nothing to poll");

    let (events, error) = wait_events_and_error(&output.stderr);
    assert!(error.is_none());
    let (start, states) = events.split_first().expect("progress on stderr");
    assert_eq!(start["event"], "wait_start");
    assert_eq!(start["resource"], "clickhouse");
    assert_eq!(start["id"], TEST_SERVICE_ID);
    assert_eq!(start["operation"], "start");
    assert_eq!(
        start["next"]["command"],
        format!(
            "clickhousectl cloud clickhouse get --clickhouse {TEST_SERVICE_ID} --org {WAIT_ORG_ID} --json"
        )
    );
    let states: Vec<&Value> = states
        .iter()
        .inspect(|event| assert_eq!(event["event"], "wait_state"))
        .map(|event| &event["state"])
        .collect();
    assert_eq!(states, ["starting", "running"], "one event per transition");
}

#[tokio::test]
async fn a_failed_wait_prints_the_accepted_service_with_next_then_exits_1() {
    for (state, env, code) in [
        (
            "starting",
            &[("CHCTL_WAIT_TIMEOUT_MS", "200")][..],
            "timeout",
        ),
        ("failed", &[][..], "operation_failed"),
    ] {
        let mock = MockServer::start().await;
        mount_state_change(&mock, "start", "starting").await;
        mount_service_reads(&mock, vec![service_state(state)]).await;

        let output = invoke_wait(
            &mock,
            &[
                "clickhouse",
                "start",
                "--clickhouse",
                TEST_SERVICE_ID,
                "--wait",
            ],
            env,
            false,
        );
        assert_eq!(output.status.code(), Some(1), "{state}: {output:?}");
        let (service, next) = take_next(&output.stdout);
        assert_eq!(
            service["state"], "starting",
            "{state}: the accepted service"
        );
        let next = next.expect("the caller can keep polling");
        assert_eq!(next["until"], serde_json::json!(["running", "idle"]));
        let (events, error) = wait_events_and_error(&output.stderr);
        assert_eq!(events[0]["event"], "wait_start", "{state}");
        let error = error.expect("the wait's error follows the progress");
        assert_eq!(error["code"], code, "{state}: {error}");
        assert!(
            error["message"].as_str().unwrap().contains(TEST_SERVICE_ID),
            "{error}"
        );
    }
}

#[tokio::test]
async fn service_delete_wait_finishes_when_the_service_is_gone() {
    let mock = MockServer::start().await;
    mount_forced_delete_call(&mock, 1).await;
    mount_service_reads(
        &mock,
        vec![service_state("terminating"), service_not_found()],
    )
    .await;

    let output = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "delete",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--wait",
        ],
        &[],
        false,
    );
    assert_success(&output);
    let (response, next) = take_next(&output.stdout);
    assert_eq!(
        response["requestId"], "stub-service-delete",
        "the delete response"
    );
    assert!(next.is_none());
    let (events, error) = wait_events_and_error(&output.stderr);
    assert!(error.is_none());
    assert_eq!(events[0]["operation"], "delete");
    assert_eq!(events.last().unwrap()["state"], "terminating");
}

#[tokio::test]
async fn forced_delete_with_wait_runs_the_stop_and_the_deletion_under_one_deadline() {
    let mock = MockServer::start().await;
    mount_state_change(&mock, "stop", "stopping").await;
    mount_forced_delete_call(&mock, 1).await;
    // The pre-stop read, a stop that takes over a second, then the deletion.
    let mut reads = vec![service_state("running")];
    reads.extend(std::iter::repeat_n(service_state("stopping"), 25));
    reads.extend([service_state("stopped"), service_not_found()]);
    mount_service_reads(&mock, reads).await;

    let output = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "delete",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--force",
            "--wait",
            "--wait-timeout",
            "30",
        ],
        &[],
        false,
    );
    assert_success(&output);
    let (_, next) = take_next(&output.stdout);
    assert!(next.is_none());
    let (events, _) = wait_events_and_error(&output.stderr);
    let phases: Vec<&Value> = events
        .iter()
        .filter(|event| event["event"] == "wait_start")
        .collect();
    assert_eq!(phases.len(), 2, "{events:?}");
    assert_eq!(phases[0]["operation"], "stop");
    assert_eq!(phases[1]["operation"], "delete");
    assert_eq!(
        phases[0]["timeout_seconds"], 30,
        "--wait-timeout bounds the stop"
    );
    assert!(
        phases[1]["timeout_seconds"].as_u64().unwrap() < 30,
        "the deletion gets what the stop left of one deadline: {events:?}"
    );
}

#[tokio::test]
async fn service_create_wait_keeps_the_one_time_password() {
    let created = || {
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "service": {"id": TEST_SERVICE_ID, "name": "demo", "state": "provisioning"},
                "password": "one-time-secret",
            },
            "status": 200,
            "requestId": "stub-service-create",
        }))
    };
    let create = ["clickhouse", "create", "--name", "demo", "--wait"];

    // JSON: one object when the wait ends, password beside the final service.
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/v1/organizations/{WAIT_ORG_ID}/services")))
        .respond_with(created())
        .expect(1)
        .mount(&mock)
        .await;
    mount_service_reads(
        &mock,
        vec![service_state("provisioning"), service_state("running")],
    )
    .await;
    let output = invoke_wait(&mock, &create, &[], false);
    assert_success(&output);
    let (response, next) = take_next(&output.stdout);
    assert_eq!(response["password"], "one-time-secret");
    assert_eq!(response["service"]["state"], "running");
    assert!(next.is_none());

    // Human: the password is printed before the wait, so a timeout keeps it.
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(format!("/v1/organizations/{WAIT_ORG_ID}/services")))
        .respond_with(created())
        .expect(1)
        .mount(&mock)
        .await;
    mount_service_reads(&mock, vec![service_state("provisioning")]).await;
    let output = invoke_wait(&mock, &create, &[("CHCTL_WAIT_TIMEOUT_MS", "200")], true);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("one-time-secret"), "{stdout}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(TEST_SERVICE_ID), "{stderr}");
}

// Query Advisor and Schema Advisor wiring tests (src/cloud/services/{query,schema}_advisor.rs).

#[tokio::test]
async fn query_advisor_list_get_and_dismiss_wire_through_cli() {
    let mock = MockServer::start().await;
    let base = format!("{}/queryAdvisor/recommendations", wait_service_path());

    // Paginated list with --normalized-query-hash
    Mock::given(method("GET"))
        .and(path(&base))
        .and(query_param("limit", "100"))
        .and(query_param("normalizedQueryHash", "hash-42"))
        .and(wiremock::matchers::query_param_is_missing("cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": "qrec-1", "kind": "json_extract", "severity": "high", "normalizedQueryHash": "hash-42", "status": "active"}],
            "nextCursor": "qrec-page-2",
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&base))
        .and(query_param("limit", "100"))
        .and(query_param("normalizedQueryHash", "hash-42"))
        .and(query_param("cursor", "qrec-page-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": "qrec-2", "kind": "select_star", "severity": "low", "normalizedQueryHash": "hash-42", "status": "active"}],
            "nextCursor": null,
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path(format!("{base}/qrec-1")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "qrec-1", "kind": "json_extract", "severity": "high", "status": "active"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("PATCH"))
        .and(path(format!("{base}/qrec-1/status")))
        .and(body_json(serde_json::json!({"command": "dismiss"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "qrec-1", "status": "dismissed"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let list_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "query-advisor",
            "list",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--normalized-query-hash",
            "hash-42",
        ],
        &[],
        false,
    );
    assert_success(&list_out);
    let list: Value = serde_json::from_slice(&list_out.stdout).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 2);
    assert_eq!(list[0]["id"], "qrec-1");
    assert_eq!(list[1]["id"], "qrec-2");

    let get_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "query-advisor",
            "get",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--recommendation-id",
            "qrec-1",
        ],
        &[],
        false,
    );
    assert_success(&get_out);
    let rec: Value = serde_json::from_slice(&get_out.stdout).unwrap();
    assert_eq!(rec["id"], "qrec-1");

    let dismiss_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "query-advisor",
            "dismiss",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--recommendation-id",
            "qrec-1",
        ],
        &[],
        false,
    );
    assert_success(&dismiss_out);
    let dismissed: Value = serde_json::from_slice(&dismiss_out.stdout).unwrap();
    assert_eq!(dismissed["status"], "dismissed");
}

#[tokio::test]
async fn schema_advisor_recommendation_family_wires_list_get_dismiss_and_generate_plan() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mock = MockServer::start().await;
    let rec_base = format!("{}/schemaAdvisor/recommendations", wait_service_path());
    let plan_id = "11111111-2222-4333-8444-555555555555";
    let plan_path = format!("{}/schemaAdvisor/plans/{plan_id}", wait_service_path());

    Mock::given(method("GET"))
        .and(path(&rec_base))
        .and(query_param("limit", "100"))
        .and(query_param("tableName", "default.events"))
        .and(wiremock::matchers::query_param_is_missing("cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": "srec-1", "tableName": "default.events", "kind": "change_pk", "status": "active"}],
            "nextCursor": "srec-page-2",
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&rec_base))
        .and(query_param("limit", "100"))
        .and(query_param("tableName", "default.events"))
        .and(query_param("cursor", "srec-page-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": "srec-2", "tableName": "default.events", "kind": "add_index", "status": "active"}],
            "nextCursor": null,
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path(format!("{rec_base}/srec-1")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "srec-1", "tableName": "default.events", "status": "active"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("PATCH"))
        .and(path(format!("{rec_base}/srec-1/status")))
        .and(body_json(serde_json::json!({"command": "dismiss"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "srec-1", "status": "dismissed"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path(format!("{rec_base}/srec-1/plans")))
        .respond_with(ResponseTemplate::new(202).set_body_json(serde_json::json!({
            "result": {"planId": plan_id},
            "status": 202,
        })))
        .expect(2)
        .mount(&mock)
        .await;

    let poll_index = AtomicUsize::new(0);
    let poll_responses = [
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "planning"},
            "status": 200,
        })),
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "plan_waiting_for_approval", "title": "Optimize PK"},
            "status": 200,
        })),
    ];
    Mock::given(method("GET"))
        .and(path(&plan_path))
        .respond_with(move |_: &wiremock::Request| {
            let at = poll_index.fetch_add(1, Ordering::SeqCst);
            poll_responses[at.min(poll_responses.len() - 1)].clone()
        })
        .mount(&mock)
        .await;

    let list_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "recommendation",
            "list",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--table-name",
            "default.events",
        ],
        &[],
        false,
    );
    assert_success(&list_out);
    let recs: Value = serde_json::from_slice(&list_out.stdout).unwrap();
    assert_eq!(recs.as_array().unwrap().len(), 2);

    let get_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "recommendation",
            "get",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--recommendation-id",
            "srec-1",
        ],
        &[],
        false,
    );
    assert_success(&get_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&get_out.stdout).unwrap()["id"],
        "srec-1"
    );

    let dismiss_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "recommendation",
            "dismiss",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--recommendation-id",
            "srec-1",
        ],
        &[],
        false,
    );
    assert_success(&dismiss_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&dismiss_out.stdout).unwrap()["status"],
        "dismissed"
    );

    // Without --wait: prints planId and next hint
    let accepted_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "recommendation",
            "generate-plan",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--recommendation-id",
            "srec-1",
        ],
        &[],
        false,
    );
    assert_success(&accepted_out);
    let (accepted, next) = take_next(&accepted_out.stdout);
    assert_eq!(accepted["planId"], plan_id);
    assert_eq!(next.unwrap()["field"], "status");

    // With --wait: polls until plan_waiting_for_approval and prints full plan without next
    let waited_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "recommendation",
            "generate-plan",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--recommendation-id",
            "srec-1",
            "--wait",
        ],
        &[],
        false,
    );
    assert_success(&waited_out);
    let (plan, next) = take_next(&waited_out.stdout);
    assert_eq!(plan["planId"], plan_id);
    assert_eq!(plan["status"], "plan_waiting_for_approval");
    assert_eq!(plan["title"], "Optimize PK");
    assert!(next.is_none());
}

#[tokio::test]
async fn schema_advisor_plan_family_wires_list_generate_wait_get_approve_and_dismiss() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mock = MockServer::start().await;
    let plans_base = format!("{}/schemaAdvisor/plans", wait_service_path());
    let plan_id = "22222222-2222-4333-8444-555555555555";
    let plan_path = format!("{plans_base}/{plan_id}");

    Mock::given(method("GET"))
        .and(path(&plans_base))
        .and(query_param("limit", "100"))
        .and(wiremock::matchers::query_param_is_missing("cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"planId": plan_id, "status": "ready"}],
            "nextCursor": "plans-p2",
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&plans_base))
        .and(query_param("limit", "100"))
        .and(query_param("cursor", "plans-p2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"planId": "33333333-2222-4333-8444-555555555555", "status": "complete"}],
            "nextCursor": null,
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path(&plans_base))
        .and(body_json(serde_json::json!({
            "database": "analytics",
            "table": "events",
            "prompt": "optimize PK",
        })))
        .respond_with(ResponseTemplate::new(202).set_body_json(serde_json::json!({
            "result": {"planId": plan_id},
            "status": 202,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let poll_index = AtomicUsize::new(0);
    let poll_responses = [
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "planning"},
            "status": 200,
        })),
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "ready", "title": "Reorder PK"},
            "status": 200,
        })),
    ];
    Mock::given(method("GET"))
        .and(path(&plan_path))
        .respond_with(move |_: &wiremock::Request| {
            let at = poll_index.fetch_add(1, Ordering::SeqCst);
            poll_responses[at.min(poll_responses.len() - 1)].clone()
        })
        .mount(&mock)
        .await;

    Mock::given(method("PATCH"))
        .and(path(format!("{plan_path}/status")))
        .and(body_json(serde_json::json!({"command": "approve"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "ready"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("PATCH"))
        .and(path(format!("{plan_path}/status")))
        .and(body_json(serde_json::json!({"command": "dismiss"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "dismissed"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let list_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "plan",
            "list",
            "--clickhouse",
            TEST_SERVICE_ID,
        ],
        &[],
        false,
    );
    assert_success(&list_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&list_out.stdout)
            .unwrap()
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let gen_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "plan",
            "generate",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--table",
            "events",
            "--prompt",
            "optimize PK",
            "--database",
            "analytics",
            "--wait",
        ],
        &[],
        false,
    );
    assert_success(&gen_out);
    let (plan, next) = take_next(&gen_out.stdout);
    assert_eq!(plan["planId"], plan_id);
    assert_eq!(plan["status"], "ready");
    assert!(next.is_none());
    let (events, error) = wait_events_and_error(&gen_out.stderr);
    assert!(error.is_none());
    assert_eq!(events[0]["event"], "wait_start");
    assert_eq!(events[0]["id"], plan_id);

    let get_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "plan",
            "get",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
        ],
        &[],
        false,
    );
    assert_success(&get_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&get_out.stdout).unwrap()["status"],
        "ready"
    );

    let approve_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "plan",
            "approve",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
        ],
        &[],
        false,
    );
    assert_success(&approve_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&approve_out.stdout).unwrap()["status"],
        "ready"
    );

    let dismiss_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "plan",
            "dismiss",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
        ],
        &[],
        false,
    );
    assert_success(&dismiss_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&dismiss_out.stdout).unwrap()["status"],
        "dismissed"
    );
}

#[tokio::test]
async fn schema_advisor_benchmark_family_wires_list_start_wait_get_and_cancel() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mock = MockServer::start().await;
    let plan_id = "44444444-2222-4333-8444-555555555555";
    let bench_id = "55555555-2222-4333-8444-555555555555";
    let bench_base = format!(
        "{}/schemaAdvisor/plans/{plan_id}/benchmarks",
        wait_service_path()
    );
    let bench_path = format!("{bench_base}/{bench_id}");

    Mock::given(method("GET"))
        .and(path(&bench_base))
        .and(query_param("limit", "100"))
        .and(wiremock::matchers::query_param_is_missing("cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"benchmarkId": bench_id, "status": "completed"}],
            "nextCursor": null,
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path(&bench_base))
        .and(body_json(serde_json::json!({"target": "ephemeral"})))
        .respond_with(ResponseTemplate::new(202).set_body_json(serde_json::json!({
            "result": {"benchmarkId": bench_id},
            "status": 202,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let poll_index = AtomicUsize::new(0);
    let poll_responses = [
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"benchmarkId": bench_id, "target": "ephemeral", "status": "running"},
            "status": 200,
        })),
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "benchmarkId": bench_id,
                "target": "ephemeral",
                "status": "completed",
                "summaries": [{"queryTemplateId": "q1", "correctness": "matched"}],
            },
            "status": 200,
        })),
    ];
    Mock::given(method("GET"))
        .and(path(&bench_path))
        .respond_with(move |_: &wiremock::Request| {
            let at = poll_index.fetch_add(1, Ordering::SeqCst);
            poll_responses[at.min(poll_responses.len() - 1)].clone()
        })
        .mount(&mock)
        .await;

    Mock::given(method("PATCH"))
        .and(path(format!("{bench_path}/status")))
        .and(body_json(serde_json::json!({"command": "cancel"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"benchmarkId": bench_id, "status": "cancelled"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let list_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "benchmark",
            "list",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
        ],
        &[],
        false,
    );
    assert_success(&list_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&list_out.stdout).unwrap()[0]["benchmarkId"],
        bench_id
    );

    let start_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "benchmark",
            "start",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
            "--target",
            "ephemeral",
            "--wait",
        ],
        &[],
        false,
    );
    assert_success(&start_out);
    let (bench, next) = take_next(&start_out.stdout);
    assert_eq!(bench["benchmarkId"], bench_id);
    assert_eq!(bench["status"], "completed");
    assert_eq!(bench["summaries"][0]["correctness"], "matched");
    assert!(next.is_none());
    let (events, error) = wait_events_and_error(&start_out.stderr);
    assert!(error.is_none());
    assert_eq!(events[0]["event"], "wait_start");
    assert_eq!(events[0]["id"], bench_id);

    let get_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "benchmark",
            "get",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
            "--benchmark-id",
            bench_id,
        ],
        &[],
        false,
    );
    assert_success(&get_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&get_out.stdout).unwrap()["status"],
        "completed"
    );

    let cancel_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "benchmark",
            "cancel",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
            "--benchmark-id",
            bench_id,
        ],
        &[],
        false,
    );
    assert_success(&cancel_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&cancel_out.stdout).unwrap()["status"],
        "cancelled"
    );
}

#[tokio::test]
async fn schema_advisor_promotion_family_wires_start_wait_get_and_cancel() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let mock = MockServer::start().await;
    let plan_id = "66666666-2222-4333-8444-555555555555";
    let promo_path = format!(
        "{}/schemaAdvisor/plans/{plan_id}/promotion",
        wait_service_path()
    );

    Mock::given(method("POST"))
        .and(path(&promo_path))
        .and(body_json(serde_json::json!({
            "candidate": "reuseBenchmark",
            "verification": "checksum",
        })))
        .respond_with(ResponseTemplate::new(202).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "queued"},
            "status": 202,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let poll_index = AtomicUsize::new(0);
    let poll_responses = [
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "copying", "rowsCopied": "1000"},
            "status": 200,
        })),
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "planId": plan_id,
                "status": "completed",
                "rowsCopied": "5000",
                "verification": {"mode": "checksum", "result": "matched"},
            },
            "status": 200,
        })),
    ];
    Mock::given(method("GET"))
        .and(path(&promo_path))
        .respond_with(move |_: &wiremock::Request| {
            let at = poll_index.fetch_add(1, Ordering::SeqCst);
            poll_responses[at.min(poll_responses.len() - 1)].clone()
        })
        .mount(&mock)
        .await;

    Mock::given(method("PATCH"))
        .and(path(format!("{promo_path}/status")))
        .and(body_json(serde_json::json!({"command": "cancel"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"planId": plan_id, "status": "cancelled"},
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let start_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "promotion",
            "start",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
            "--candidate",
            "reuseBenchmark",
            "--verification",
            "checksum",
            "--wait",
        ],
        &[],
        false,
    );
    assert_success(&start_out);
    let (promo, next) = take_next(&start_out.stdout);
    assert_eq!(promo["planId"], plan_id);
    assert_eq!(promo["status"], "completed");
    assert_eq!(promo["rowsCopied"], "5000");
    assert!(next.is_none());
    let (events, error) = wait_events_and_error(&start_out.stderr);
    assert!(error.is_none());
    assert_eq!(events[0]["event"], "wait_start");
    assert_eq!(events[0]["id"], plan_id);

    let get_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "promotion",
            "get",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
        ],
        &[],
        false,
    );
    assert_success(&get_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&get_out.stdout).unwrap()["status"],
        "completed"
    );

    let cancel_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "promotion",
            "cancel",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
        ],
        &[],
        false,
    );
    assert_success(&cancel_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&cancel_out.stdout).unwrap()["status"],
        "cancelled"
    );
}

#[tokio::test]
async fn schema_advisor_finalization_family_wires_all_actions_and_requires_explicit_selector() {
    let mock = MockServer::start().await;
    let plan_id = "77777777-2222-4333-8444-555555555555";
    let fin_path = format!(
        "{}/schemaAdvisor/plans/{plan_id}/finalization",
        wait_service_path()
    );
    let status_path = format!("{fin_path}/status");

    Mock::given(method("GET"))
        .and(path(&fin_path))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "planId": plan_id,
                "mode": "cutover",
                "status": "not_applied",
                "applySql": "EXCHANGE TABLES default.events AND default.events_cand",
                "cleanupSql": "DROP TABLE default.events_cand",
            },
            "status": 200,
        })))
        .expect(1)
        .mount(&mock)
        .await;

    for (cmd, sql, resulting_status) in [
        (
            "apply",
            "EXCHANGE TABLES default.events AND default.events_cand",
            "applied",
        ),
        (
            "materialize",
            "ALTER TABLE default.events MATERIALIZE INDEX idx",
            "applied",
        ),
        ("cleanup", "DROP TABLE default.events_cand", "cleaned_up"),
    ] {
        Mock::given(method("PATCH"))
            .and(path(&status_path))
            .and(body_json(serde_json::json!({
                "command": cmd,
                "expectedSql": sql,
            })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {"planId": plan_id, "status": resulting_status},
                "status": 200,
            })))
            .expect(1)
            .mount(&mock)
            .await;
    }

    let get_out = invoke_wait(
        &mock,
        &[
            "clickhouse",
            "schema-advisor",
            "finalization",
            "get",
            "--clickhouse",
            TEST_SERVICE_ID,
            "--plan-id",
            plan_id,
        ],
        &[],
        false,
    );
    assert_success(&get_out);
    let fin: Value = serde_json::from_slice(&get_out.stdout).unwrap();
    assert_eq!(fin["mode"], "cutover");
    assert_eq!(fin["status"], "not_applied");

    for (subcmd, sql, expected_status) in [
        (
            "apply",
            "EXCHANGE TABLES default.events AND default.events_cand",
            "applied",
        ),
        (
            "materialize",
            "ALTER TABLE default.events MATERIALIZE INDEX idx",
            "applied",
        ),
        ("cleanup", "DROP TABLE default.events_cand", "cleaned_up"),
    ] {
        let out = invoke_wait(
            &mock,
            &[
                "clickhouse",
                "schema-advisor",
                "finalization",
                subcmd,
                "--clickhouse",
                TEST_SERVICE_ID,
                "--plan-id",
                plan_id,
                "--expected-sql",
                sql,
            ],
            &[],
            false,
        );
        assert_success(&out);
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout).unwrap()["status"],
            expected_status
        );
    }

    // Even with a pinned service in .clickhouse/context.json, `apply` and `cleanup`
    // must exit 2 without --clickhouse and send no HTTP requests.
    let before = mock.received_requests().await.unwrap().len();
    let project = tempfile::tempdir().unwrap();
    let state = project.path().join(".clickhouse");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(
        state.join("context.json"),
        serde_json::json!({
            "version": 1,
            "api_url": format!("{}/v1", mock.uri()),
            "org": {"id": WAIT_ORG_ID},
            "clickhouse": {"id": TEST_SERVICE_ID},
        })
        .to_string(),
    )
    .unwrap();
    for (subcmd, sql) in [
        (
            "apply",
            "EXCHANGE TABLES default.events AND default.events_cand",
        ),
        ("cleanup", "DROP TABLE default.events_cand"),
    ] {
        let output = cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
            .args([
                "clickhouse",
                "schema-advisor",
                "finalization",
                subcmd,
                "--plan-id",
                plan_id,
                "--expected-sql",
                sql,
            ])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{subcmd}: {output:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("--clickhouse"),
            "{subcmd}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert_eq!(mock.received_requests().await.unwrap().len(), before);
}
