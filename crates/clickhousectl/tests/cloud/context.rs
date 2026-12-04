//! `cloud use` (src/cloud/context.rs): the project's pinned organization and services.

use serde_json::Value;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

const ACME: &str = "11111111-2222-4333-8444-555555555555";
const OTHER: &str = "66666666-7777-4888-8999-000000000000";

#[tokio::test]
async fn a_pinned_org_scopes_later_commands_until_cleared() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": ACME, "name": "acme"}, {"id": OTHER, "name": "other"}]
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{ACME}/services")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": []})))
        .expect(1)
        .mount(&mock)
        .await;
    let project = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
            .args(args)
            .output()
            .unwrap()
    };

    let pinned = run(&["use", "--org", "acme"]);
    assert_success(&pinned);
    let shown: Value = serde_json::from_slice(&pinned.stdout).unwrap();
    assert_eq!(shown["org"]["id"], ACME);
    let state = project.path().join(".clickhouse");
    assert!(state.join(".gitignore").exists());
    let file: Value =
        serde_json::from_slice(&std::fs::read(state.join("context.json")).unwrap()).unwrap();
    assert_eq!(file["org"]["id"], ACME);

    let listed = run(&["clickhouse", "list"]);
    assert_success(&listed);
    assert_eq!(
        serde_json::from_slice::<Value>(&listed.stdout).unwrap(),
        serde_json::json!([])
    );
    let stderr = String::from_utf8_lossy(&listed.stderr);
    assert!(stderr.contains(ACME), "{stderr}");
    assert!(stderr.contains("context.json"), "{stderr}");

    assert_success(&run(&["use", "--clear"]));
    assert!(!state.join("context.json").exists());
    let shown: Value = serde_json::from_slice(&run(&["use"]).stdout).unwrap();
    assert_eq!(shown["org"], Value::Null);
    assert_eq!(run(&["clickhouse", "list"]).status.code(), Some(2));
}

#[tokio::test]
async fn pinning_from_the_home_directory_is_refused() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": ACME, "name": "acme"}]
        })))
        .expect(0)
        .mount(&mock)
        .await;
    let home = tempfile::tempdir().unwrap();
    let state = home.path().join(".clickhouse");
    std::fs::create_dir_all(&state).unwrap();
    let run = |args: &[&str]| {
        cloud_runtime_error_command(home.path(), &mock.uri(), "human")
            .isolated_home(home.path())
            .current_dir(home.path())
            .args(args)
            .output()
            .unwrap()
    };

    let refused = run(&["use", "--org", "acme"]);
    assert_eq!(refused.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(stderr.contains("home directory"), "{stderr}");
    assert!(stderr.contains("CLICKHOUSECTL_PROJECT_DIR"), "{stderr}");
    assert!(!state.join("context.json").exists());

    assert_success(&run(&["use"]));
}

const ANALYTICS: &str = "22222222-3333-4444-8555-666666666666";

async fn mount_orgs_and_services(mock: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/v1/organizations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": ACME, "name": "acme"}, {"id": OTHER, "name": "other"}]
        })))
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{ACME}/services")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": ANALYTICS, "name": "analytics"}]
        })))
        .mount(mock)
        .await;
}

fn context_file(project: &std::path::Path) -> Value {
    serde_json::from_slice(&std::fs::read(project.join(".clickhouse/context.json")).unwrap())
        .unwrap()
}

#[tokio::test]
async fn service_pins_store_ids_follow_the_org_and_feed_later_commands() {
    let mock = MockServer::start().await;
    mount_orgs_and_services(&mock).await;
    let backups = format!("/v1/organizations/{ACME}/services/{ANALYTICS}/backups");
    Mock::given(method("GET"))
        .and(path(backups.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": []})))
        .expect(1)
        .mount(&mock)
        .await;
    let project = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
            .args(args)
            .output()
            .unwrap()
    };

    // Pinning by name stores the resolved IDs and nothing else.
    let pinned = run(&["use", "--org", "acme", "--clickhouse", "analytics"]);
    assert_success(&pinned);
    let shown: Value = serde_json::from_slice(&pinned.stdout).unwrap();
    assert_eq!(shown["org"]["id"], ACME);
    assert_eq!(shown["clickhouse"]["id"], ANALYTICS);
    let file = context_file(project.path());
    assert_eq!(file["org"], serde_json::json!({"id": ACME}));
    assert_eq!(file["clickhouse"], serde_json::json!({"id": ANALYTICS}));
    assert!(!file.to_string().contains("analytics"), "{file}");
    assert!(!file.to_string().contains("acme"), "{file}");

    // A command that takes a pinnable selector uses the pinned service and says so.
    let listed = run(&["backup", "list"]);
    assert_success(&listed);
    let stderr = String::from_utf8_lossy(&listed.stderr);
    assert!(stderr.contains(ANALYTICS), "{stderr}");
    assert!(stderr.contains("context.json"), "{stderr}");

    // A destructive command ignores the pin and requires the flag.
    let deleted = run(&["backup", "bucket", "delete"]);
    assert_eq!(deleted.status.code(), Some(2));
    assert!(deleted.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&deleted.stderr).contains("--clickhouse"),
        "{}",
        String::from_utf8_lossy(&deleted.stderr)
    );

    // Pinning another organization drops the service pin from the old one.
    let switched = run(&["use", "--org", "other"]);
    assert_success(&switched);
    let shown: Value = serde_json::from_slice(&switched.stdout).unwrap();
    assert_eq!(shown["org"]["id"], OTHER);
    assert_eq!(shown["clickhouse"], Value::Null);
    assert_eq!(shown["cleared"], serde_json::json!(["clickhouse"]));
    let file = context_file(project.path());
    assert_eq!(file["org"], serde_json::json!({"id": OTHER}));
    assert_eq!(file.get("clickhouse"), None, "{file}");

    let requests = mock.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|request| request.method != wiremock::http::Method::DELETE),
        "{requests:?}"
    );
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.url.path() == backups)
            .count(),
        1
    );
}

#[tokio::test]
async fn pinning_a_service_without_an_org_pin_is_a_usage_error_before_any_request() {
    let mock = MockServer::start().await;
    let project = tempfile::tempdir().unwrap();
    let output = cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
        .args(["use", "--clickhouse", "analytics"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("cloud use --org"), "{stderr}");
    assert!(stderr.contains("--clickhouse analytics"), "{stderr}");
    assert!(!project.path().join(".clickhouse/context.json").exists());
    assert!(mock.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn pinning_a_service_when_the_org_pin_is_for_another_api_is_refused_before_any_request() {
    let mock = MockServer::start().await;
    let project = tempfile::tempdir().unwrap();
    let state = project.path().join(".clickhouse");
    std::fs::create_dir_all(&state).unwrap();
    let elsewhere = "https://api.clickhouse.cloud/v1";
    let stored =
        serde_json::json!({"version": 1, "api_url": elsewhere, "org": {"id": ACME}}).to_string();
    std::fs::write(state.join("context.json"), &stored).unwrap();

    let output = cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
        .args(["use", "--clickhouse", "analytics"])
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    for identifier in [elsewhere, "cloud use --org", "--clickhouse analytics"] {
        assert!(stderr.contains(identifier), "{stderr}");
    }
    assert_eq!(
        std::fs::read_to_string(state.join("context.json")).unwrap(),
        stored
    );
    assert!(mock.received_requests().await.unwrap().is_empty());
}

const MISSING: &str = "33333333-4444-4555-8666-777777777777";

#[tokio::test]
async fn a_pin_that_fails_verification_writes_nothing() {
    let mock = MockServer::start().await;
    mount_orgs_and_services(&mock).await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{OTHER}/services")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": []})))
        .mount(&mock)
        .await;
    for org in [ACME, OTHER] {
        Mock::given(method("GET"))
            .and(path(format!("/v1/organizations/{org}/services/{MISSING}")))
            .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
                "status": 404, "error": "not found"
            })))
            .mount(&mock)
            .await;
    }
    let run = |project: &std::path::Path, args: &[&str]| {
        cloud_runtime_error_command(project, &mock.uri(), "explicit")
            .args(args)
            .output()
            .unwrap()
    };
    let refused = |output: &std::process::Output, args: &[&str]| {
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    };

    // No file yet: a valid --org with a service that does not verify creates none.
    for args in [
        &[
            "use",
            "--org",
            "acme",
            "--clickhouse",
            "nothing-by-this-name",
        ][..],
        &["use", "--org", "acme", "--clickhouse", MISSING],
    ] {
        let project = tempfile::tempdir().unwrap();
        refused(&run(project.path(), args), args);
        assert!(
            !project.path().join(".clickhouse/context.json").exists(),
            "{args:?}"
        );
    }

    // An existing file is left byte-for-byte, org slot included.
    let project = tempfile::tempdir().unwrap();
    assert_success(&run(
        project.path(),
        &["use", "--org", "acme", "--clickhouse", "analytics"],
    ));
    let path = project.path().join(".clickhouse/context.json");
    let before = std::fs::read(&path).unwrap();
    for args in [
        &["use", "--clickhouse", "nothing-by-this-name"][..],
        &["use", "--clickhouse", MISSING],
        &[
            "use",
            "--org",
            "other",
            "--clickhouse",
            "nothing-by-this-name",
        ],
        &["use", "--org", "other", "--clickhouse", MISSING],
    ] {
        refused(&run(project.path(), args), args);
        assert_eq!(std::fs::read(&path).unwrap(), before, "{args:?}");
    }
}

#[tokio::test]
async fn an_org_flag_keeps_the_pinned_service_and_a_miss_names_the_pin() {
    let mock = MockServer::start().await;
    mount_orgs_and_services(&mock).await;
    let in_other = format!("/v1/organizations/{OTHER}/services/{ANALYTICS}");
    Mock::given(method("GET"))
        .and(path(in_other.clone()))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404, "error": "not found"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let project = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        cloud_runtime_error_command(project.path(), &mock.uri(), "explicit")
            .args(args)
            .output()
            .unwrap()
    };
    assert_success(&run(&["use", "--org", "acme", "--clickhouse", "analytics"]));
    let before = mock.received_requests().await.unwrap().len();

    // --org replaces the org pin, not the service pin: the pinned ID is sent as is.
    let output = run(&["clickhouse", "get", "--org", OTHER]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let requests = mock.received_requests().await.unwrap();
    let paths: Vec<_> = requests[before..]
        .iter()
        .map(|request| request.url.path().to_string())
        .collect();
    assert_eq!(paths, [in_other]);

    // The pin notice precedes the JSON error on stderr.
    let stderr = String::from_utf8_lossy(&output.stderr);
    let envelope: Value = serde_json::from_str(&stderr[stderr.find('{').unwrap()..]).unwrap();
    let error = &envelope["error"];
    assert_eq!(error["code"], "resource_not_found");
    let message = error["message"].as_str().unwrap();
    let pins = std::path::Path::new(".clickhouse")
        .join("context.json")
        .display()
        .to_string();
    for identifier in [
        ANALYTICS,
        OTHER,
        pins.as_str(),
        "clickhousectl cloud use --clear clickhouse",
    ] {
        assert!(message.contains(identifier), "{message}");
    }
}
