//! `cloud claim` and `cloud claim status` subprocess + wiremock tests
//! (src/cloud/claim.rs).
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
            "next": {
                "command": "clickhousectl cloud claim status --json",
                "field": "state",
                "until": ["claimed"],
                "fail_on": ["denied"],
                "interval_seconds": 5,
            },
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

    // Neither case asks for the claim state.
    let requests = mock.received_requests().await.unwrap();
    assert!(requests.iter().all(|r| r.method.as_str() == "POST"));
}

/// A project whose saved expiry has passed, with the claim refused (409) and
/// the claim state answered with `get_status`/`get_body`. Returns the
/// project and its credentials file as saved.
async fn refused_past_the_expiry(
    mock: &MockServer,
    get_status: u16,
    get_body: Value,
) -> (tempfile::TempDir, Vec<u8>) {
    mount_claim(mock, 409, error_body(409)).await;
    Mock::given(method("GET"))
        .and(path(CLAIM_PATH))
        .and(basic_auth("saved-key-id", KEY_SECRET))
        .respond_with(ResponseTemplate::new(get_status).set_body_json(get_body))
        .expect(1)
        .mount(mock)
        .await;
    let project_dir = claimable_project(mock);
    let path = project_dir.path().join(".clickhouse/credentials.json");
    let mut creds = read_credentials(project_dir.path());
    creds["expires_at"] = "2000-01-01T00:00:00Z".into();
    std::fs::write(&path, creds.to_string()).unwrap();
    let saved = std::fs::read(&path).unwrap();
    (project_dir, saved)
}

#[tokio::test]
async fn claim_of_an_expired_org_keeps_the_credentials_and_exits_1() {
    let mock = MockServer::start().await;
    let (project_dir, saved) = refused_past_the_expiry(
        &mock,
        200,
        serde_json::json!({"result": {"status": "pending"}, "status": 200}),
    )
    .await;

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "claim_expired");
    let path = project_dir.path().join(".clickhouse/credentials.json");
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert_secret_absent(&output);
    mock.verify().await;
}

/// Claimed in the browser after the saved expiry, before any `claim status`.
#[tokio::test]
async fn claim_past_the_expiry_of_a_claimed_org_is_already_claimed_and_removes_the_expiry() {
    let mock = MockServer::start().await;
    let (project_dir, _) = refused_past_the_expiry(
        &mock,
        200,
        serde_json::json!({"result": {"status": "claimed"}, "status": 200}),
    )
    .await;

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "already_claimed");
    let creds = read_credentials(project_dir.path());
    assert!(creds.get("expires_at").is_none(), "{creds}");
    assert_eq!(creds["api_key"], "saved-key-id");
    assert_eq!(creds["organization_id"], ORG_ID);
    assert_eq!(creds["service_query_keys"]["svc-1"]["key_id"], "kid");
    assert_secret_absent(&output);
    mock.verify().await;
}

/// The expiry job revokes the key, so the check can answer 401: the 409 is
/// still the answer, not `auth_required`.
#[tokio::test]
async fn claim_past_the_expiry_with_a_failed_check_is_claim_expired() {
    let mock = MockServer::start().await;
    let (project_dir, saved) = refused_past_the_expiry(&mock, 401, error_body(401)).await;

    let output = invoke_claim(project_dir.path(), &["--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "claim_expired");
    let path = project_dir.path().join(".clickhouse/credentials.json");
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert_secret_absent(&output);
    mock.verify().await;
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

// Any other HTTP error must not repeat a body that echoes the secret or a
// link, in either command.
#[tokio::test]
async fn http_errors_do_not_repeat_a_body_that_echoes_the_secret_or_a_link() {
    let mock = MockServer::start().await;
    let body = serde_json::json!({
        "status": 500,
        "error": format!("failed {KEY_SECRET} {CLAIM_URL}"),
        "requestId": "stub",
    });
    for http_method in ["POST", "GET"] {
        Mock::given(method(http_method))
            .and(path(CLAIM_PATH))
            .respond_with(ResponseTemplate::new(500).set_body_json(&body))
            .mount(&mock)
            .await;
    }
    let project_dir = claimable_project(&mock);

    for args in [
        &["--json"][..],
        &[][..],
        &["status", "--json"][..],
        &["status"][..],
    ] {
        let output = invoke_claim(project_dir.path(), args, &[]);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_secret_absent(&output);
        for stream in [&output.stdout, &output.stderr] {
            assert!(
                !String::from_utf8_lossy(stream).contains(CLAIM_URL),
                "{args:?}"
            );
        }
    }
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

// The lock is held across the request, so a stalled API must time out.
#[tokio::test]
async fn claim_against_a_stalled_api_times_out_and_keeps_the_expiry() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(CLAIM_PATH))
        .respond_with(ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(10)))
        .mount(&mock)
        .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(
        project_dir.path(),
        &["--json"],
        &[("CHCTL_CLAIMABLE_TIMEOUT_MS", "50")],
    );

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "timeout");
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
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

// ── cloud claim status ──────────────────────────────────────────────────────

async fn mount_claim_status(mock: &MockServer, status: u16, body: Value) {
    Mock::given(method("GET"))
        .and(path(CLAIM_PATH))
        .and(basic_auth("saved-key-id", KEY_SECRET))
        .respond_with(ResponseTemplate::new(status).set_body_json(body))
        .mount(mock)
        .await;
}

fn claim_status_body(result: Value) -> Value {
    serde_json::json!({"result": result, "status": 200, "requestId": "stub-status"})
}

fn status_report(output: &std::process::Output) -> Value {
    assert_success(output);
    assert_secret_absent(output);
    serde_json::from_slice(&output.stdout).unwrap()
}

#[tokio::test]
async fn claim_status_before_any_claim_is_unclaimed_and_keeps_the_expiry() {
    let mock = MockServer::start().await;
    mount_claim_status(&mock, 404, error_body(404)).await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["status", "--json"], &[]);

    assert_eq!(
        status_report(&output),
        serde_json::json!({"organization_id": ORG_ID, "state": "unclaimed"})
    );
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method.as_str(), "GET");

    // Human mode: the state on stdout, the pointer to `cloud claim` on stderr.
    let output = invoke_claim(project_dir.path(), &["status"], &[]);
    assert_success(&output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("unclaimed"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("clickhousectl cloud claim"));
}

#[tokio::test]
async fn claim_status_reports_a_pending_claim() {
    let mock = MockServer::start().await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "pending", "claimedAt": null})),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["status", "--json", "--debug"], &[]);

    assert_eq!(
        status_report(&output),
        serde_json::json!({"organization_id": ORG_ID, "state": "pending"})
    );
    assert!(String::from_utf8_lossy(&output.stderr).contains(&mock.uri()));
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
}

#[tokio::test]
async fn claim_status_reports_a_denied_claim() {
    let mock = MockServer::start().await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "denied", "claimedAt": null})),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["status", "--json"], &[]);
    assert_eq!(
        status_report(&output),
        serde_json::json!({"organization_id": ORG_ID, "state": "denied"})
    );

    // Human mode: the state on stdout, the pointer to `cloud claim` on stderr.
    let output = invoke_claim(project_dir.path(), &["status"], &[]);
    assert_success(&output);
    assert!(String::from_utf8_lossy(&output.stdout).contains("denied"));
    assert!(String::from_utf8_lossy(&output.stderr).contains("clickhousectl cloud claim"));
    assert_secret_absent(&output);
}

#[tokio::test]
async fn claim_status_of_a_claimed_org_removes_the_expiry_and_is_repeatable() {
    let mock = MockServer::start().await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(
            serde_json::json!({"status": "claimed", "claimedAt": "2099-02-03T04:05:06Z"}),
        ),
    )
    .await;
    let project_dir = claimable_project(&mock);

    for _ in 0..2 {
        let output = invoke_claim(project_dir.path(), &["status", "--json"], &[]);
        assert_eq!(
            status_report(&output),
            serde_json::json!({
                "organization_id": ORG_ID,
                "state": "claimed",
                "claimed_at": "2099-02-03T04:05:06Z",
            })
        );
        let creds = read_credentials(project_dir.path());
        assert!(creds.get("expires_at").is_none(), "{creds}");
        assert_eq!(creds["api_key"], "saved-key-id");
        assert_eq!(creds["api_secret"], KEY_SECRET);
        assert_eq!(creds["organization_id"], ORG_ID);
        assert_eq!(creds["service_query_keys"]["svc-1"]["key_id"], "kid");
    }
}

#[tokio::test]
async fn claim_status_of_a_claimed_org_without_a_time_omits_claimed_at() {
    let mock = MockServer::start().await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "claimed", "claimedAt": null})),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["status", "--json"], &[]);

    assert_eq!(
        status_report(&output),
        serde_json::json!({"organization_id": ORG_ID, "state": "claimed"})
    );
    assert!(
        read_credentials(project_dir.path())
            .get("expires_at")
            .is_none()
    );
}

#[tokio::test]
async fn claim_status_with_an_unknown_state_fails_naming_it() {
    let mock = MockServer::start().await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "revoked"})),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["status", "--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    let error = cloud_runtime_error(&output);
    assert!(error["message"].as_str().unwrap().contains("revoked"));
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
}

#[tokio::test]
async fn claim_status_refused_by_the_api_is_not_claimable() {
    let mock = MockServer::start().await;
    mount_claim_status(&mock, 403, error_body(403)).await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["status", "--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert_eq!(cloud_runtime_error(&output)["code"], "not_claimable");
    assert_secret_absent(&output);
}

#[tokio::test]
async fn claim_status_without_saved_credentials_fails_before_any_request() {
    let mock = MockServer::start().await;
    let project_dir = tempfile::tempdir().unwrap();
    let url = mock.uri();

    let output = invoke_claim(
        project_dir.path(),
        &["status", "--url", &url, "--json"],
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

#[tokio::test]
async fn claim_status_without_a_result_fails_and_keeps_the_expiry() {
    let mock = MockServer::start().await;
    mount_claim_status(&mock, 200, claim_status_body(Value::Null)).await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["status", "--json"], &[]);

    assert_eq!(output.status.code(), Some(1));
    assert!(cloud_runtime_error(&output)["message"].is_string());
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
}

// Multi-threaded so the mock server keeps answering while the test thread
// blocks. The lock is held well past an unblocked run (about a second), so a
// run that skipped the lock has finished by the time it is checked.
#[tokio::test(flavor = "multi_thread")]
async fn claim_status_waits_for_the_credentials_lock_before_its_request() {
    let mock = MockServer::start().await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "claimed"})),
    )
    .await;
    let project_dir = claimable_project(&mock);
    let lock =
        std::fs::File::create(project_dir.path().join(".clickhouse/credentials.lock")).unwrap();
    lock.lock().unwrap();

    let dir = project_dir.path().to_path_buf();
    let child = std::thread::spawn(move || invoke_claim(&dir, &["status", "--json"], &[]));
    std::thread::sleep(std::time::Duration::from_secs(4));
    assert!(!child.is_finished());
    assert!(mock.received_requests().await.unwrap().is_empty());

    drop(lock);
    let output = child.join().unwrap();
    assert_eq!(status_report(&output)["state"], "claimed");
    assert!(
        read_credentials(project_dir.path())
            .get("expires_at")
            .is_none()
    );
}

#[cfg(unix)]
#[tokio::test]
async fn claim_status_of_a_claimed_org_fails_when_the_expiry_cannot_be_removed() {
    use std::os::unix::fs::PermissionsExt;

    let mock = MockServer::start().await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "claimed"})),
    )
    .await;
    let project_dir = claimable_project(&mock);
    let dot_dir = project_dir.path().join(".clickhouse");
    // The lock file and `.gitignore` exist, so only the credentials write is refused.
    std::fs::File::create(dot_dir.join("credentials.lock")).unwrap();
    std::fs::write(dot_dir.join(".gitignore"), "*\n").unwrap();
    std::fs::set_permissions(&dot_dir, std::fs::Permissions::from_mode(0o500)).unwrap();

    let output = invoke_claim(project_dir.path(), &["status", "--json"], &[]);
    std::fs::set_permissions(&dot_dir, std::fs::Permissions::from_mode(0o700)).unwrap();

    assert_eq!(output.status.code(), Some(1));
    assert!(cloud_runtime_error(&output)["message"].is_string());
    assert!(output.stdout.is_empty());
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-01-01T00:00:00Z"
    );
}

// `--wait` polls the claim status after the link is made.

const WAIT_ENV: &[(&str, &str)] = &[("CHCTL_WAIT_POLL_INTERVAL_MS", "20")];

async fn mount_claim_link(mock: &MockServer, expires_at: &str) {
    mount_claim(
        mock,
        200,
        serde_json::json!({
            "result": {"claimUrl": CLAIM_URL, "expiresAt": expires_at},
            "status": 200,
        }),
    )
    .await;
}

/// The JSON objects a `--wait --json` run wrote to stderr: NDJSON events,
/// then the error envelope when it failed.
fn stderr_events(output: &std::process::Output) -> Vec<Value> {
    serde_json::Deserializer::from_slice(&output.stderr)
        .into_iter::<Value>()
        .map(Result::unwrap)
        .collect()
}

#[tokio::test]
async fn claim_wait_prints_the_link_first_then_polls_until_claimed() {
    let mock = MockServer::start().await;
    mount_claim_link(&mock, "2099-12-31T23:59:59Z").await;
    Mock::given(method("GET"))
        .and(path(CLAIM_PATH))
        .and(basic_auth("saved-key-id", KEY_SECRET))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(claim_status_body(serde_json::json!({"status": "pending"}))),
        )
        .up_to_n_times(1)
        .expect(1)
        .mount(&mock)
        .await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({
            "status": "claimed",
            "claimedAt": "2099-01-02T03:04:05Z",
        })),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--wait", "--json"], WAIT_ENV);

    let report = status_report(&output);
    assert_eq!(report["state"], "claimed");
    assert_eq!(report["claimed_at"], "2099-01-02T03:04:05Z");
    assert_eq!(report["claim_url"], CLAIM_URL);
    assert!(report.get("next").is_none());

    let events = stderr_events(&output);
    assert_eq!(events[0]["event"], "claim_link");
    assert_eq!(events[0]["claim_url"], CLAIM_URL);
    assert_eq!(events[0]["organization_id"], ORG_ID);
    assert_eq!(events[1]["event"], "wait_start");
    assert_eq!(events[1]["id"], ORG_ID);
    let states: Vec<&str> = events[2..]
        .iter()
        .map(|event| event["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, ["pending", "claimed"]);

    assert!(
        read_credentials(project_dir.path())
            .get("expires_at")
            .is_none()
    );
    mock.verify().await;
}

#[tokio::test]
async fn claim_wait_fails_on_a_denied_claim_and_keeps_the_link_and_next() {
    let mock = MockServer::start().await;
    mount_claim_link(&mock, "2099-12-31T23:59:59Z").await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "denied"})),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--wait", "--json"], WAIT_ENV);

    assert_eq!(output.status.code(), Some(1));
    assert_secret_absent(&output);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["claim_url"], CLAIM_URL);
    assert_eq!(report["next"]["field"], "state");
    assert!(report.get("state").is_none());
    let last = stderr_events(&output).pop().unwrap();
    assert_eq!(last["error"]["code"], "operation_failed");
    assert_eq!(
        read_credentials(project_dir.path())["expires_at"],
        "2099-12-31T23:59:59Z"
    );
}

#[tokio::test]
async fn claim_wait_stops_with_claim_expired_once_the_org_expiry_passes() {
    let mock = MockServer::start().await;
    mount_claim_link(&mock, "2000-01-01T00:00:00Z").await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "pending"})),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--wait", "--json"], WAIT_ENV);

    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["claim_url"], CLAIM_URL);
    assert!(report["next"].is_object());
    let last = stderr_events(&output).pop().unwrap();
    assert_eq!(last["error"]["code"], "claim_expired");
    assert!(
        last["error"]["message"]
            .as_str()
            .unwrap()
            .contains("clickhousectl cloud init")
    );
}

#[tokio::test]
async fn claim_wait_past_the_expiry_reads_a_refused_status_as_claim_expired() {
    // The expiry revokes the saved key: a 401 is the org expiring, not a login
    // to redo, and ends the wait at once. A 5xx is retried first, as it may
    // hide a claim confirmed just before the expiry, then ends the same way.
    for (status, reads_at_most) in [(401, Some(1)), (503, None)] {
        let mock = MockServer::start().await;
        mount_claim_link(&mock, "2000-01-01T00:00:00Z").await;
        mount_claim_status(&mock, status, serde_json::json!({"error": "refused"})).await;
        let project_dir = claimable_project(&mock);

        let output = invoke_claim(project_dir.path(), &["--wait", "--json"], WAIT_ENV);

        assert_eq!(output.status.code(), Some(1), "{status}");
        let last = stderr_events(&output).pop().unwrap();
        assert_eq!(last["error"]["code"], "claim_expired", "{status}");
        let reads = mock
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|request| request.method.as_str() == "GET")
            .count();
        if let Some(at_most) = reads_at_most {
            assert!(reads <= at_most, "{status}: {reads} reads");
        }
        assert_secret_absent(&output);
    }
}

#[tokio::test]
async fn claim_wait_in_human_mode_prints_the_link_before_the_wait_ends() {
    let mock = MockServer::start().await;
    mount_claim_link(&mock, "2099-12-31T23:59:59Z").await;
    mount_claim_status(
        &mock,
        200,
        claim_status_body(serde_json::json!({"status": "claimed"})),
    )
    .await;
    let project_dir = claimable_project(&mock);

    let output = invoke_claim(project_dir.path(), &["--wait"], WAIT_ENV);

    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains(CLAIM_URL));
    assert!(stdout.contains(ORG_ID));
    assert_secret_absent(&output);
}
