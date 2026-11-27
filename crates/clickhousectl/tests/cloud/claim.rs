//! `cloud claim` subprocess + wiremock tests (src/cloud/claim.rs).
//!
//! The project's credentials file is written with `api_url` = the mock URI,
//! so the saved key is sent to the mock and no `--url` is needed.

#![cfg(feature = "experimental-claimable")]

use std::path::Path;
use std::process::Command;

use serde_json::Value;
use wiremock::matchers::{basic_auth, body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

const ORG_ID: &str = "org-claimable-1";
const CLAIM_PATH: &str = "/v1/claimable/claim/org-claimable-1";
const KEY_SECRET: &str = "very-secret-value";
const CLAIM_URL: &str = "https://console.example/claim/one-time-token";

/// A project directory whose credentials are what `cloud init` saved against
/// `mock`, plus a service query key record that every write must keep.
fn claimable_project(mock: &MockServer) -> tempfile::TempDir {
    let project_dir = tempfile::tempdir().unwrap();
    let dot_dir = project_dir.path().join(".clickhouse");
    std::fs::create_dir_all(&dot_dir).unwrap();
    let creds = serde_json::json!({
        "api_key": "saved-key-id",
        "api_secret": KEY_SECRET,
        "api_url": format!("{}/v1", mock.uri()),
        "organization_id": ORG_ID,
        "expires_at": "2099-01-01T00:00:00Z",
        "service_query_keys": {"svc-1": {"key_id": "kid"}},
    });
    std::fs::write(dot_dir.join("credentials.json"), creds.to_string()).unwrap();
    project_dir
}

fn invoke_claim(project_dir: &Path, args: &[&str], env: &[(&str, &str)]) -> std::process::Output {
    let home = project_dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSECTL_PROJECT_DIR", project_dir)
        .envs(env.iter().copied())
        .current_dir(project_dir)
        .args(["cloud", "claim"])
        .args(args)
        .output()
        .expect("failed to spawn clickhousectl")
}

fn read_credentials(project_dir: &Path) -> Value {
    let path = project_dir.join(".clickhouse/credentials.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn assert_secret_absent(output: &std::process::Output) {
    for stream in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(stream).contains(KEY_SECRET));
    }
}

async fn mount_claim(mock: &MockServer, status: u16, body: Value) {
    Mock::given(method("POST"))
        .and(path(CLAIM_PATH))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(mock)
        .await;
}

fn error_body(status: u16) -> Value {
    serde_json::json!({"status": status, "error": "refused", "requestId": "stub"})
}

#[tokio::test]
async fn claim_posts_with_the_saved_key_and_saves_the_new_expiry() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(CLAIM_PATH))
        .and(basic_auth("saved-key-id", KEY_SECRET))
        .and(body_json(serde_json::json!({})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"claimUrl": CLAIM_URL, "expiresAt": "2099-12-31T23:59:59Z"},
            "status": 200,
            "requestId": "stub-claim",
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let project_dir = claimable_project(&mock);

    // Ambient env credentials are ignored, not sent and not an error.
    let output = invoke_claim(
        project_dir.path(),
        &["--json"],
        &[
            ("CLICKHOUSE_CLOUD_API_KEY", "ambient-key"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "ambient-secret"),
        ],
    );

    assert_success(&output);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report,
        serde_json::json!({
            "organization_id": ORG_ID,
            "claim_url": CLAIM_URL,
            "expires_at": "2099-12-31T23:59:59Z",
            "browser_opened": false,
        })
    );
    assert_secret_absent(&output);

    let creds = read_credentials(project_dir.path());
    assert_eq!(creds["expires_at"], "2099-12-31T23:59:59Z");
    assert_eq!(creds["organization_id"], ORG_ID);
    assert_eq!(creds["api_key"], "saved-key-id");
    assert_eq!(creds["service_query_keys"]["svc-1"]["key_id"], "kid");
    assert!(!creds.to_string().contains(CLAIM_URL));
    mock.verify().await;
}

#[tokio::test]
async fn claim_prints_the_link_in_human_mode() {
    let mock = MockServer::start().await;
    mount_claim(
        &mock,
        200,
        serde_json::json!({
            "result": {"claimUrl": CLAIM_URL, "expiresAt": "2099-12-31T23:59:59Z"},
            "status": 200,
        }),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--debug"], &[]);

    assert_success(&output);
    assert!(String::from_utf8_lossy(&output.stdout).contains(CLAIM_URL));
    assert!(String::from_utf8_lossy(&output.stderr).contains(&mock.uri()));
    assert_secret_absent(&output);
}

#[tokio::test]
async fn claim_without_an_expiry_keeps_the_saved_one() {
    let mock = MockServer::start().await;
    mount_claim(
        &mock,
        200,
        serde_json::json!({"result": {"claimUrl": CLAIM_URL}, "status": 200}),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_success(&output);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["claim_url"], CLAIM_URL);
    assert!(report["expires_at"].is_null());
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
}

#[tokio::test]
async fn claim_without_a_link_fails_and_keeps_the_saved_expiry() {
    let mock = MockServer::start().await;
    mount_claim(
        &mock,
        200,
        serde_json::json!({"result": {"expiresAt": "2099-12-31T23:59:59Z"}, "status": 200}),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "other");
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
}

/// The saved key only goes to the API it was issued for: a different
/// `--url` is refused before any request, the same one is used.
#[tokio::test]
async fn claim_sends_the_saved_key_only_to_its_own_api() {
    let mock = MockServer::start().await;
    mount_claim(
        &mock,
        200,
        serde_json::json!({"result": {"claimUrl": CLAIM_URL}, "status": 200}),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(
        project_dir.path(),
        &["--url", "http://127.0.0.1:1", "--json"],
        &[],
    );
    assert_eq!(output.status.code(), Some(4));
    assert_eq!(cloud_runtime_error(&output)["code"], "auth_required");
    assert!(mock.received_requests().await.unwrap().is_empty());
    assert_secret_absent(&output);

    let url = mock.uri();
    let output = invoke_claim(project_dir.path(), &["--url", &url, "--json"], &[]);
    assert_success(&output);
    assert_eq!(mock.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn claim_of_a_claimed_org_keeps_the_credentials_and_exits_1() {
    let mock = MockServer::start().await;
    mount_claim(&mock, 409, error_body(409)).await;
    let project_dir = claimable_project(&mock);
    let path = project_dir.path().join(".clickhouse/credentials.json");
    let saved = std::fs::read(&path).unwrap();

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "already_claimed");
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert_secret_absent(&output);

    // `claim status` removes the expiry once it sees `claimed`; a 409 with no
    // saved expiry still reads as claimed.
    let mut creds = read_credentials(project_dir.path());
    creds.as_object_mut().unwrap().remove("expires_at");
    std::fs::write(&path, creds.to_string()).unwrap();
    let output = invoke_claim(project_dir.path(), &["--json"], &[]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "already_claimed");
}

#[tokio::test]
async fn claim_of_an_expired_org_keeps_the_credentials_and_exits_1() {
    let mock = MockServer::start().await;
    mount_claim(&mock, 409, error_body(409)).await;
    let project_dir = claimable_project(&mock);
    let path = project_dir.path().join(".clickhouse/credentials.json");
    let mut creds = read_credentials(project_dir.path());
    creds["expires_at"] = "2000-01-01T00:00:00Z".into();
    std::fs::write(&path, creds.to_string()).unwrap();
    let saved = std::fs::read(&path).unwrap();

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "claim_expired");
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert_secret_absent(&output);
}

#[tokio::test]
async fn claim_refused_by_the_api_is_not_claimable_and_keeps_the_expiry() {
    let mock = MockServer::start().await;
    // A refusal that echoes a secret and a link must not repeat them.
    mount_claim(
        &mock,
        403,
        serde_json::json!({
            "status": 403,
            "error": format!("refused {KEY_SECRET} {CLAIM_URL}"),
            "requestId": "stub",
        }),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "not_claimable");
    assert_secret_absent(&output);
    assert!(!String::from_utf8_lossy(&output.stderr).contains(CLAIM_URL));
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
}

#[tokio::test]
async fn claim_with_a_rejected_key_is_auth_required() {
    let mock = MockServer::start().await;
    mount_claim(&mock, 401, error_body(401)).await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_eq!(output.status.code(), Some(4));
    assert_eq!(cloud_runtime_error(&output)["code"], "auth_required");
    assert_secret_absent(&output);
}

#[tokio::test]
async fn claim_without_saved_credentials_fails_before_any_request() {
    let mock = MockServer::start().await;
    let project_dir = tempfile::tempdir().unwrap();
    let url = mock.uri();

    let output = invoke_claim(
        project_dir.path(),
        &["--url", &url, "--json"],
        &[
            ("CLICKHOUSE_CLOUD_API_KEY", "ambient-key"),
            ("CLICKHOUSE_CLOUD_API_SECRET", "ambient-secret"),
        ],
    );

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "not_claimable");
    assert!(mock.received_requests().await.unwrap().is_empty());
    assert!(!project_dir.path().join(".clickhouse").exists());
}
