//! `cloud trial start` subprocess + wiremock tests (src/cloud/init.rs).
//!
//! These tests exercise the full binary against a mock server and assert:
//! - correct HTTP wiring (no Authorization header on POST /v1/claimable)
//! - exit codes
//! - stdout / stderr content (org_id present, key_secret absent)
//! - credentials file written correctly
//! - guard behavior when credentials already exist
//! - incomplete 2xx responses save nothing and leave `cloud trial start` rerunnable

#![cfg(feature = "experimental-claimable")]

use std::path::Path;
use std::process::Command;

use serde_json::Value;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

// ── Helpers ──────────────────────────────────────────────────────────────────

/// A fixed claimable response body. The key_secret is `very-secret-value`
/// and must NEVER appear in stdout or stderr.
fn claimable_response() -> Value {
    serde_json::json!({
        "result": {
            "organizationId": "org-claimable-1",
            "apiKey": {
                "keyId":     "returned-key-id",
                "keySecret": "very-secret-value"
            },
            "expiresAt": "2099-12-31T23:59:59Z",
            "limits": {
                "creditUsd":          25,
                "tier":               "BASIC",
                "clickHouseServices": 1,
                "postgresServices":   1,
                "clickHouseMemoryGb": 8
            }
        },
        "status":    200,
        "requestId": "stub-claimable"
    })
}

/// Spawn `cloud --url <mock> trial start [extra_args...]` with no credentials and no
/// ambient API key env vars. Returns (output, project_dir) so the caller can
/// inspect the credentials file. The project_dir is kept alive for the caller.
fn invoke_init(
    mock: &MockServer,
    extra_args: &[&str],
) -> (std::process::Output, tempfile::TempDir) {
    invoke_init_with_env(mock, extra_args, &[])
}

fn invoke_init_with_env(
    mock: &MockServer,
    extra_args: &[&str],
    env: &[(&str, &str)],
) -> (std::process::Output, tempfile::TempDir) {
    let project_dir = tempfile::tempdir().unwrap();
    let output = invoke_init_in(mock, project_dir.path(), extra_args, env);
    (output, project_dir)
}

/// Spawn `cloud --url <mock> trial start [extra_args...]` in `project_dir`, with
/// `project_dir/home` as `HOME`, so a second run sees the first one's state.
fn invoke_init_in(
    mock: &MockServer,
    project_dir: &Path,
    extra_args: &[&str],
    env: &[(&str, &str)],
) -> std::process::Output {
    let home = project_dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let url = mock.uri();
    let mut args = vec!["cloud", "--url", &url, "trial", "start"];
    args.extend(extra_args);

    Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSECTL_PROJECT_DIR", project_dir)
        .envs(env.iter().copied())
        .current_dir(project_dir)
        .args(&args)
        .output()
        .expect("failed to spawn clickhousectl")
}

/// `claimable_response()` without the field at `pointer` (under `result`).
fn claimable_response_without(pointer: &str) -> Value {
    let mut body = claimable_response();
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    body.pointer_mut(&format!("/result{parent}"))
        .and_then(Value::as_object_mut)
        .unwrap()
        .remove(key)
        .unwrap_or_else(|| panic!("{pointer} not in the response"));
    body
}

/// Nothing of the response reached the project, and the secret no stream.
fn assert_nothing_saved_and_no_secret(output: &std::process::Output, project_dir: &Path) {
    let state = project_dir.join(".clickhouse");
    assert!(!state.join("credentials.json").exists());
    assert!(!state.join("context.json").exists());
    for stream in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(stream).contains("very-secret-value"));
    }
}

/// Read the credentials file written inside `project_dir/.clickhouse/`.
fn read_credentials(project_dir: &Path) -> Value {
    let path = project_dir.join(".clickhouse/credentials.json");
    let data = std::fs::read(&path)
        .unwrap_or_else(|err| panic!("credentials.json missing at {}: {err}", path.display()));
    serde_json::from_slice(&data).expect("credentials.json is not valid JSON")
}

/// Mount a single POST /v1/claimable mock returning `status`/`body`.
async fn mount_claimable(mock: &MockServer, status: u16, body: Value) {
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(mock)
        .await;
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[tokio::test]
async fn cloud_init_happy_path() {
    let mock = MockServer::start().await;
    mount_claimable(&mock, 200, claimable_response()).await;

    let (output, project_dir) = invoke_init(&mock, &[]);

    // Exit 0.
    assert_success(&output);

    // org_id on stdout.
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("org-claimable-1"),
        "org_id missing from stdout: {stdout}"
    );

    // key_secret must NOT appear anywhere.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stdout.contains("very-secret-value"),
        "key_secret leaked to stdout: {stdout}"
    );
    assert!(
        !stderr.contains("very-secret-value"),
        "key_secret leaked to stderr: {stderr}"
    );
    assert!(
        stderr.contains("clickhousectl cloud trial claim"),
        "missing trial claim hint on stderr: {stderr}"
    );

    // Credentials file has organization_id + api_key + api_secret + expires_at.
    let creds = read_credentials(project_dir.path());
    assert_eq!(creds["organization_id"], "org-claimable-1");
    assert_eq!(creds["api_key"], "returned-key-id");
    assert_eq!(creds["api_secret"], "very-secret-value");
    assert!(
        creds["expires_at"].is_string(),
        "expires_at missing or not a string: {creds}"
    );

    // The POST carried no Authorization header.
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1, "expected exactly 1 POST");
    let req = &requests[0];
    assert!(
        !req.headers.contains_key("authorization"),
        "POST should not carry an Authorization header, but got: {:?}",
        req.headers
    );
}

// The create goes out on the CLI's HTTP client: the control plane reads the
// agent and CLI version from the User-Agent.
#[tokio::test]
async fn cloud_init_sends_the_user_agent_and_agent_headers() {
    let mock = MockServer::start().await;
    mount_claimable(&mock, 200, claimable_response()).await;

    let (output, _project_dir) = invoke_init_with_env(
        &mock,
        &[],
        &[
            ("AGENT", "claude-code"),
            ("CLAUDE_CODE_SESSION_ID", "sess-init"),
        ],
    );
    assert_success(&output);

    let requests = mock.received_requests().await.unwrap();
    let header = |name: &str| {
        requests[0]
            .headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    };
    let user_agent = header("user-agent").expect("user-agent header missing");
    assert!(user_agent.starts_with("clickhousectl/"), "{user_agent}");
    assert!(user_agent.contains("agent=claude-code"), "{user_agent}");
    assert_eq!(header("agent-session-id").as_deref(), Some("sess-init"));
    assert!(!requests[0].headers.contains_key("authorization"));
}

// The lock is held across the create, so a stalled API must time out.
#[tokio::test]
async fn cloud_init_against_a_stalled_api_times_out_and_saves_nothing() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(claimable_response())
                .set_delay(std::time::Duration::from_secs(10)),
        )
        .mount(&mock)
        .await;

    let (output, project_dir) =
        invoke_init_with_env(&mock, &["--json"], &[("CHCTL_CLAIMABLE_TIMEOUT_MS", "50")]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "timeout");
    assert!(
        !project_dir
            .path()
            .join(".clickhouse/credentials.json")
            .exists()
    );
    for stream in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(stream).contains("very-secret-value"));
    }
}

#[tokio::test]
async fn cloud_init_json_output_shape() {
    let mock = MockServer::start().await;
    mount_claimable(&mock, 200, claimable_response()).await;

    let (output, _project_dir) = invoke_init(&mock, &["--json"]);

    assert_success(&output);

    // The JSON output is on stdout.
    let json: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|err| {
        panic!(
            "stdout is not JSON ({err}): {}",
            String::from_utf8_lossy(&output.stdout)
        )
    });

    // Required keys present.
    assert!(
        json["organization_id"].is_string(),
        "organization_id missing: {json}"
    );
    assert!(json["expires_at"].is_string(), "expires_at missing: {json}");
    assert_eq!(json["organization_id"], "org-claimable-1");
    // limits pass through unchanged.
    assert_eq!(json["limits"], claimable_response()["result"]["limits"]);

    // key_secret must not appear in the JSON output.
    let raw = serde_json::to_string(&json).unwrap();
    assert!(
        !raw.contains("very-secret-value"),
        "key_secret leaked to JSON output: {raw}"
    );
    // key_secret also absent from stderr.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.contains("very-secret-value"),
        "key_secret leaked to stderr: {stderr}"
    );
}

#[tokio::test]
async fn cloud_init_already_initialized_exit_1() {
    // First run succeeds.
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(ResponseTemplate::new(200).set_body_json(claimable_response()))
        .expect(1) // exactly one POST is ever made
        .mount(&mock)
        .await;

    let (first_output, project_dir) = invoke_init(&mock, &["--json"]);
    assert_success(&first_output);

    // Second run: same project directory already has credentials.
    let second_output = invoke_init_in(&mock, project_dir.path(), &["--json"], &[]);

    // Exit 1 on second run.
    assert_eq!(
        second_output.status.code(),
        Some(1),
        "expected exit 1 on second run"
    );

    // JSON error code is "already_initialized".
    let error = cloud_runtime_error(&second_output);
    assert_eq!(
        error["code"], "already_initialized",
        "wrong error code: {error}"
    );

    // Wiremock verifies that exactly 1 POST was sent (enforced by `.expect(1)`
    // above; `MockServer::verify` runs on drop, but we can be explicit).
    mock.verify().await;
}

// A 2xx response missing a field the project needs: the organization exists,
// nothing is saved, and the error names `cloud trial start` as the way out.
#[tokio::test]
async fn cloud_init_partial_response_saves_nothing_and_names_the_recovery() {
    for field in [
        "/organizationId",
        "/apiKey/keyId",
        "/apiKey/keySecret",
        "/expiresAt",
    ] {
        let mock = MockServer::start().await;
        mount_claimable(&mock, 200, claimable_response_without(field)).await;

        let (output, project_dir) = invoke_init(&mock, &["--json"]);

        assert_eq!(output.status.code(), Some(1), "{field}: {output:?}");
        let error = cloud_runtime_error(&output);
        assert_eq!(error["code"], "claimable_response_incomplete", "{field}");
        assert_eq!(
            error["command"], "clickhousectl cloud trial start",
            "{field}"
        );
        assert_nothing_saved_and_no_secret(&output, project_dir.path());
    }
}

#[tokio::test]
async fn cloud_init_partial_response_in_human_mode_keeps_the_secret_out() {
    let mock = MockServer::start().await;
    mount_claimable(&mock, 200, claimable_response_without("/expiresAt")).await;

    let (output, project_dir) = invoke_init(&mock, &[]);

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert_nothing_saved_and_no_secret(&output, project_dir.path());
}

#[tokio::test]
async fn cloud_init_after_a_partial_response_succeeds_in_the_same_directory() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(claimable_response_without("/apiKey/keyId")),
        )
        .up_to_n_times(1)
        .mount(&mock)
        .await;
    mount_claimable(&mock, 200, claimable_response()).await;
    let project_dir = tempfile::tempdir().unwrap();

    let first = invoke_init_in(&mock, project_dir.path(), &["--json"], &[]);
    assert_eq!(first.status.code(), Some(1), "{first:?}");

    let second = invoke_init_in(&mock, project_dir.path(), &["--json"], &[]);
    assert_success(&second);
    assert_eq!(
        read_credentials(project_dir.path())["api_key"],
        "returned-key-id"
    );
    assert_eq!(mock.received_requests().await.unwrap().len(), 2);
}

#[tokio::test]
async fn cloud_init_503_claimable_unavailable() {
    let mock = MockServer::start().await;
    mount_claimable(
        &mock,
        503,
        serde_json::json!({
            "status": 503,
            "error": "Service Unavailable",
            "requestId": "stub-503"
        }),
    )
    .await;

    let (output, _project_dir) = invoke_init(&mock, &["--json"]);

    assert_eq!(output.status.code(), Some(1), "expected exit 1 for 503");

    let error = cloud_runtime_error(&output);
    assert_eq!(
        error["code"], "claimable_unavailable",
        "wrong error code for 503: {error}"
    );
}

/// A shared test vector small enough to solve at once: (seed, t, y, pi).
fn small_proof_of_work_vector() -> (String, i64, String, String) {
    let vectors: Value = serde_json::from_str(include_str!(
        "../../src/cloud/testdata/claimable-proof-of-work-vectors.json"
    ))
    .unwrap();
    let vector = vectors["vectors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["t"] == 100)
        .unwrap();
    let text = |key: &str| vector[key].as_str().unwrap().to_string();
    (text("seed"), 100, text("y"), text("pi"))
}

/// The server asks for a proof of work when the request has none.
async fn mount_proof_of_work_required(mock: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .and(body_json(serde_json::json!({})))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": "BAD_REQUEST: proof_of_work_required: Get a challenge.",
            "requestId": "stub-400"
        })))
        .expect(1)
        .mount(mock)
        .await;
}

async fn mount_challenge(mock: &MockServer, algorithm: &str, seed: &str, t: i64) {
    mount_challenge_not_before(mock, algorithm, seed, t, "2000-01-01T00:00:00Z").await;
}

async fn mount_challenge_not_before(
    mock: &MockServer,
    algorithm: &str,
    seed: &str,
    t: i64,
    not_before: &str,
) {
    Mock::given(method("POST"))
        .and(path("/v1/claimable/challenge"))
        .and(body_json(serde_json::json!({
            "algorithms": ["vdf-wesolowski-rsa2048-v1"]
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "challenge": "signed-challenge",
                "algorithm": algorithm,
                "seed": seed,
                "t": t,
                "notBefore": not_before,
                "expiresAt": "2099-12-31T23:59:59Z"
            },
            "status": 200,
            "requestId": "stub-challenge"
        })))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn cloud_init_solves_a_proof_of_work_when_asked() {
    let mock = MockServer::start().await;
    let (seed, t, y, pi) = small_proof_of_work_vector();
    mount_proof_of_work_required(&mock).await;
    mount_challenge(&mock, "vdf-wesolowski-rsa2048-v1", &seed, t).await;
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .and(body_json(serde_json::json!({
            "proofOfWork": {
                "algorithm": "vdf-wesolowski-rsa2048-v1",
                "challenge": "signed-challenge",
                "y": y,
                "pi": pi
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(claimable_response()))
        .expect(1)
        .mount(&mock)
        .await;

    let (output, project_dir) = invoke_init(&mock, &["--json"]);

    assert_success(&output);
    let creds = read_credentials(project_dir.path());
    assert_eq!(creds["api_key"], "returned-key-id");
}

async fn mount_solved_create(mock: &MockServer, y: &str, pi: &str) {
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .and(body_json(serde_json::json!({
            "proofOfWork": {
                "algorithm": "vdf-wesolowski-rsa2048-v1",
                "challenge": "signed-challenge",
                "y": y,
                "pi": pi
            }
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(claimable_response()))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn cloud_init_waits_until_not_before_to_send_the_solution() {
    let mock = MockServer::start().await;
    let (seed, t, y, pi) = small_proof_of_work_vector();
    mount_proof_of_work_required(&mock).await;
    let not_before = jiff::Timestamp::now() + jiff::SignedDuration::from_secs(2);
    mount_challenge_not_before(
        &mock,
        "vdf-wesolowski-rsa2048-v1",
        &seed,
        t,
        &not_before.to_string(),
    )
    .await;
    mount_solved_create(&mock, &y, &pi).await;

    let (output, _project_dir) = invoke_init(&mock, &["--json"]);

    assert_success(&output);
    let sent = mock
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|request| request.url.path() == "/v1/claimable")
        .count();
    assert_eq!(sent, 2);
    assert!(jiff::Timestamp::now() >= not_before);
}

#[tokio::test]
async fn cloud_init_wait_override_skips_the_not_before_wait() {
    let mock = MockServer::start().await;
    let (seed, t, y, pi) = small_proof_of_work_vector();
    mount_proof_of_work_required(&mock).await;
    let not_before = jiff::Timestamp::now() + jiff::SignedDuration::from_secs(3600);
    mount_challenge_not_before(
        &mock,
        "vdf-wesolowski-rsa2048-v1",
        &seed,
        t,
        &not_before.to_string(),
    )
    .await;
    mount_solved_create(&mock, &y, &pi).await;

    let started = std::time::Instant::now();
    let (output, _project_dir) =
        invoke_init_with_env(&mock, &["--json"], &[("CHCTL_PROOF_OF_WORK_WAIT_MS", "0")]);

    assert_success(&output);
    assert!(started.elapsed() < std::time::Duration::from_secs(60));
}

#[tokio::test]
async fn cloud_init_refuses_an_unknown_proof_of_work_algorithm() {
    let mock = MockServer::start().await;
    mount_proof_of_work_required(&mock).await;
    mount_challenge(&mock, "vdf-new-v2", &"ab".repeat(32), 100).await;

    let (output, project_dir) = invoke_init(&mock, &["--json"]);

    assert_eq!(output.status.code(), Some(1));
    let error = cloud_runtime_error(&output);
    assert_eq!(error["code"], "proof_of_work_unsupported", "{error}");
    assert!(
        !project_dir
            .path()
            .join(".clickhouse/credentials.json")
            .exists()
    );
}

#[tokio::test]
async fn cloud_init_reports_a_server_that_allows_none_of_its_algorithms() {
    let mock = MockServer::start().await;
    mount_proof_of_work_required(&mock).await;
    Mock::given(method("POST"))
        .and(path("/v1/claimable/challenge"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": "BAD_REQUEST: proof_of_work_unsupported: Update the client.",
            "requestId": "stub-400"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (output, _project_dir) = invoke_init(&mock, &["--json"]);

    assert_eq!(output.status.code(), Some(1));
    let error = cloud_runtime_error(&output);
    assert_eq!(error["code"], "proof_of_work_unsupported", "{error}");
}

#[tokio::test]
async fn cloud_init_reports_a_rejected_proof_of_work() {
    let mock = MockServer::start().await;
    let (seed, t, _, _) = small_proof_of_work_vector();
    mount_proof_of_work_required(&mock).await;
    mount_challenge(&mock, "vdf-wesolowski-rsa2048-v1", &seed, t).await;
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": "BAD_REQUEST: proof_of_work_wrong: The solution is wrong.",
            "requestId": "stub-400"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let (output, _project_dir) = invoke_init(&mock, &["--json"]);

    assert_eq!(output.status.code(), Some(1));
    let error = cloud_runtime_error(&output);
    assert_eq!(error["code"], "proof_of_work_rejected", "{error}");
}

#[tokio::test]
async fn cloud_init_403_exit_1() {
    let mock = MockServer::start().await;
    mount_claimable(
        &mock,
        403,
        serde_json::json!({
            "status": 403,
            "error": "Forbidden",
            "requestId": "stub-403"
        }),
    )
    .await;

    let (output, project_dir) = invoke_init(&mock, &["--json"]);

    // Exit 1.
    assert_eq!(output.status.code(), Some(1), "expected exit 1 for 403");

    // No credentials file should have been written.
    let creds_path = project_dir.path().join(".clickhouse/credentials.json");
    assert!(
        !creds_path.exists(),
        "credentials file must not be written on 403"
    );
}

#[tokio::test]
async fn cloud_init_ignores_ambient_api_key_env() {
    let mock = MockServer::start().await;
    mount_claimable(&mock, 200, claimable_response()).await;

    let (output, project_dir) = invoke_init_with_env(
        &mock,
        &["--json"],
        &[
            ("CLICKHOUSE_CLOUD_API_KEY", "ambient-key"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "ambient-secret"),
        ],
    );

    assert_success(&output);
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(
        !requests[0].headers.contains_key("authorization"),
        "ambient credentials must not be sent: {:?}",
        requests[0].headers
    );
    let creds = read_credentials(project_dir.path());
    assert_eq!(creds["api_key"], "returned-key-id");
}

#[tokio::test]
async fn cloud_init_overwrites_stale_pin_from_previous_cloud_use() {
    let mock = MockServer::start().await;
    mount_claimable(&mock, 200, claimable_response()).await;

    // Write a stale org pin as if `cloud use` had been run before.
    let project_dir = tempfile::tempdir().unwrap();
    let dot_dir = project_dir.path().join(".clickhouse");
    std::fs::create_dir_all(&dot_dir).unwrap();
    std::fs::write(
        dot_dir.join("context.json"),
        serde_json::to_string(&serde_json::json!({
            "version": 1,
            "api_url": format!("{}/v1", mock.uri()),
            "org": { "id": "stale-org-999", "name": "old org" }
        }))
        .unwrap(),
    )
    .unwrap();

    let home = project_dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let url = mock.uri();
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", &home)
        .env("CLICKHOUSECTL_PROJECT_DIR", project_dir.path())
        .current_dir(project_dir.path())
        .args(["cloud", "--url", &url, "trial", "start"])
        .output()
        .expect("failed to spawn clickhousectl");

    assert_success(&output);

    let context: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dot_dir.join("context.json")).unwrap())
            .unwrap();
    assert_eq!(
        context["org"]["id"], "org-claimable-1",
        "stale pin not overwritten: {context}"
    );
}

#[tokio::test]
async fn cloud_init_from_the_home_directory_is_refused_before_any_request() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(ResponseTemplate::new(200).set_body_json(claimable_response()))
        .expect(0)
        .mount(&mock)
        .await;

    // `~/.clickhouse/` is global state, not a project.
    let home = tempfile::tempdir().unwrap();
    let state = home.path().join(".clickhouse");
    std::fs::create_dir_all(&state).unwrap();
    let url = mock.uri();
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home.path())
        .current_dir(home.path())
        .args(["cloud", "--url", &url, "--json", "trial", "start"])
        .output()
        .expect("failed to spawn clickhousectl");

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("CLICKHOUSECTL_PROJECT_DIR"), "{stderr}");
    assert!(
        stderr.contains("clickhousectl cloud trial start"),
        "{stderr}"
    );
    assert!(!state.join("credentials.json").exists());
    assert!(!state.join("context.json").exists());
}

#[tokio::test]
async fn cloud_init_refuses_a_context_file_it_could_not_pin_into_before_any_request() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .respond_with(ResponseTemplate::new(200).set_body_json(claimable_response()))
        .expect(0)
        .mount(&mock)
        .await;

    let project_dir = tempfile::tempdir().unwrap();
    let dot_dir = project_dir.path().join(".clickhouse");
    std::fs::create_dir_all(&dot_dir).unwrap();
    std::fs::write(dot_dir.join("context.json"), "{ not json").unwrap();
    let home = project_dir.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    let url = mock.uri();
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", &home)
        .env("CLICKHOUSECTL_PROJECT_DIR", project_dir.path())
        .current_dir(project_dir.path())
        .args(["cloud", "--url", &url, "trial", "start"])
        .output()
        .expect("failed to spawn clickhousectl");

    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("context.json"), "{stderr}");
    assert!(!dot_dir.join("credentials.json").exists());
}
