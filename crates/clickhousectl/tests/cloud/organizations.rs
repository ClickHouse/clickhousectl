//! `cloud org`, `cloud member` and `cloud invitation` (src/cloud/organizations/).

use std::process::Command;

use serde_json::Value;
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

const ONLY_ORG_ID: &str = "11111111-2222-3333-4444-555555555555";

async fn start_mock_org_reads_api() -> MockServer {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{ONLY_ORG_ID}/prometheus")))
        .respond_with(ResponseTemplate::new(200).set_body_string("metric 1\n"))
        .mount(&mock)
        .await;

    let usage = serde_json::json!({
        "result": { "grandTotalCHC": 0.0, "costs": [] },
        "status": 200,
        "requestId": "stub-org-usage",
    });
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{ONLY_ORG_ID}/usageCost")))
        .respond_with(ResponseTemplate::new(200).set_body_json(usage))
        .mount(&mock)
        .await;

    mock
}

#[tokio::test]
async fn org_balance_preserves_json_and_supports_oauth() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "totalRemainingCredits": 12.5,
        "balances": [
            {
                "id": "11111111-1111-1111-1111-111111111111",
                "type": "trial",
                "remainingCredits": 2.5,
                "totalAmount": 5.0,
                "amountSpent": 2.5,
                "startDate": "2026-01-01T00:00:00Z",
                "expirationDate": "2026-02-01T00:00:00Z"
            },
            {
                "id": "22222222-2222-2222-2222-222222222222",
                "type": "prepaid",
                "remainingCredits": 10.0,
                "totalAmount": 20.0,
                "amountSpent": 10.0,
                "startDate": "2026-02-01T00:00:00Z",
                "expirationDate": "2027-02-01T00:00:00Z"
            }
        ]
    });
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/{ONLY_ORG_ID}/creditBalances"
        )))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-credit-balances"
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
        .args(["cloud", "--url", &mock.uri(), "--json", "org", "balance"])
        .args(["--org", ONLY_ORG_ID])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
    let requests = mock.received_requests().await.unwrap();
    let balance_request = requests
        .iter()
        .find(|request| request.url.path().ends_with("/creditBalances"))
        .unwrap();
    assert!(balance_request.url.query().is_none());
}

#[tokio::test]
async fn org_balance_human_output_handles_sparse_and_future_balances() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/creditBalances",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "balances": [{ "type": "promotional", "remainingCredits": 3.25 }]
            },
            "status": 200,
            "requestId": "stub-sparse-credit-balances"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "balance",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );

    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout
            .lines()
            .any(|line| !line.starts_with('|') && line.ends_with(": - CHC")),
        "{stdout}"
    );
    assert!(stdout.contains(
        "| ID | Type        | Remaining (CHC) | Total (CHC) | Spent (CHC) | Start | Expires |"
    ));
    assert!(stdout.contains("| -  | promotional | 3.25"));
}

const ORG_ROLES_PATH: &str = "/v1/organizations/a0000000-0000-4000-8000-000000000001/roles";

fn organization_role_envelope(result: Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "result": result,
        "status": 200,
        "requestId": "stub-org-role"
    }))
}

#[tokio::test]
async fn organization_role_writes_use_expected_routes_auth_and_bodies() {
    organization_role_writes_use_expected_routes_auth_and_bodies_with_file_flag("--file").await;
}

async fn organization_role_writes_use_expected_routes_auth_and_bodies_with_file_flag(
    file_flag: &str,
) {
    let mock = MockServer::start().await;
    let create_body = serde_json::json!({
        "name": "auditor",
        "actors": ["user/user-1", "apiKey/key-1"],
        "policies": [{
            "allowDeny": "ALLOW",
            "permissions": ["control-plane:organization:view"],
            "resources": ["organization/a0000000-0000-4000-8000-000000000001"],
            "tags": {
                "grants": ["SELECT"],
                "roleV2": "sql-console-readonly"
            }
        }]
    });
    Mock::given(method("POST"))
        .and(path(ORG_ROLES_PATH))
        .and(header("authorization", BASIC_TEST_AUTH))
        .and(body_json(create_body.clone()))
        .respond_with(organization_role_envelope(serde_json::json!({
            "id": "a1e00000-0000-4000-8000-000000000001",
            "name": "auditor",
            "type": "custom"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let directory = tempfile::tempdir().unwrap();
    let config_file = directory.path().join("role.json");
    std::fs::write(&config_file, create_body.to_string()).unwrap();
    let create = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "role",
            "create",
            file_flag,
            config_file.to_str().unwrap(),
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&create);

    Mock::given(method("GET"))
        .and(path(ORG_ROLES_PATH))
        .and(header("authorization", BASIC_TEST_AUTH))
        .respond_with(organization_role_envelope(serde_json::json!([
            {"id": "a1e00000-0000-4000-8000-000000000001", "name": "auditor", "type": "custom"}
        ])))
        .expect(1)
        .mount(&mock)
        .await;
    let update_body = serde_json::json!({"name": "renamed"});
    Mock::given(method("PATCH"))
        .and(path(format!(
            "{ORG_ROLES_PATH}/a1e00000-0000-4000-8000-000000000001"
        )))
        .and(header("authorization", BASIC_TEST_AUTH))
        .and(body_json(update_body.clone()))
        .respond_with(organization_role_envelope(serde_json::json!({
            "id": "a1e00000-0000-4000-8000-000000000001",
            "name": "renamed",
            "type": "custom"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let update = invoke_cli_with_cloud_credentials_and_stdin(
        &mock,
        &[
            "org",
            "role",
            "update",
            "--role",
            "auditor",
            file_flag,
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        &update_body.to_string(),
    );
    assert_success(&update);

    Mock::given(method("DELETE"))
        .and(path(format!(
            "{ORG_ROLES_PATH}/a1e00000-0000-4000-8000-000000000001"
        )))
        .and(header("authorization", BASIC_TEST_AUTH))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "stub-role-delete"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let delete = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "role",
            "delete",
            "--role",
            "a1e00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&delete);
    assert_eq!(
        serde_json::from_slice::<Value>(&delete.stdout).unwrap(),
        serde_json::json!({"status": 200, "requestId": "stub-role-delete"})
    );

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 4);
    assert!(requests.iter().all(|request| request.url.query().is_none()));
}

#[tokio::test]
async fn organization_role_list_returns_one_page_and_all_and_lookup_follow_every_page() {
    let mock = MockServer::start().await;
    let first_page = serde_json::json!({
        "result": [{"id": "system-1", "name": "admin", "type": "system"}],
        "limit": 1, "nextCursor": "page-2"
    });
    let second_page = serde_json::json!({
        "result": [{"id": "role-2", "name": "auditor", "type": "custom"}],
        "limit": 1, "nextCursor": null
    });
    // One page by default, human and JSON; the name lookup walks with the server default.
    mount_cursor_page(&mock, ORG_ROLES_PATH, None, first_page.clone(), 3).await;
    mount_cursor_page(
        &mock,
        ORG_ROLES_PATH,
        Some("page-2"),
        second_page.clone(),
        1,
    )
    .await;
    // --all walks with the requested page size.
    mount_cursor_page_with_limit(
        &mock,
        ORG_ROLES_PATH,
        None,
        Some("1"),
        first_page.clone(),
        1,
    )
    .await;
    mount_cursor_page_with_limit(
        &mock,
        ORG_ROLES_PATH,
        Some("page-2"),
        Some("1"),
        second_page.clone(),
        1,
    )
    .await;
    Mock::given(method("GET"))
        .and(path(format!("{ORG_ROLES_PATH}/role-2")))
        .respond_with(organization_role_envelope(serde_json::json!({
            "id": "role-2", "name": "auditor", "type": "custom"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let list = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "role",
            "list",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&list);
    assert_eq!(
        serde_json::from_slice::<Value>(&list.stdout).unwrap(),
        first_page
    );
    let human = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "role",
            "list",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&human);
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(stdout.contains("system-1"), "{stdout}");
    assert!(!stdout.contains("role-2"), "{stdout}");
    assert_eq!(
        continuation_hint_command(&stdout),
        [
            "org",
            "role",
            "list",
            "--org=a0000000-0000-4000-8000-000000000001",
            "--cursor=page-2"
        ]
    );

    // One page forwards --limit and --cursor; the next-page command keeps --limit
    // and passes each flag once, so it runs as printed.
    mount_cursor_page_with_limit(
        &mock,
        ORG_ROLES_PATH,
        Some("-c"),
        Some("5"),
        first_page.clone(),
        1,
    )
    .await;
    let paged = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "role",
            "list",
            "--limit",
            "5",
            "--cursor",
            "-c",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&paged);
    let next_page = continuation_hint_command(&String::from_utf8(paged.stdout).unwrap());
    assert_eq!(
        next_page,
        [
            "org",
            "role",
            "list",
            "--org=a0000000-0000-4000-8000-000000000001",
            "--limit=5",
            "--cursor=page-2"
        ]
    );
    mount_cursor_page_with_limit(
        &mock,
        ORG_ROLES_PATH,
        Some("page-2"),
        Some("5"),
        second_page.clone(),
        1,
    )
    .await;
    let next_page: Vec<&str> = next_page.iter().map(String::as_str).collect();
    let rerun = invoke_cli_with_cloud_credentials(&mock, &next_page);
    assert_success(&rerun);
    assert_eq!(
        serde_json::from_slice::<Value>(&rerun.stdout).unwrap()["result"],
        second_page["result"]
    );

    let all = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "role",
            "list",
            "--all",
            "--limit",
            "1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&all);
    let ids: Vec<_> = serde_json::from_slice::<Value>(&all.stdout).unwrap()["result"]
        .as_array()
        .unwrap()
        .iter()
        .map(|role| role["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(ids, ["system-1", "role-2"]);

    // A role on the second page still resolves by name without --all.
    let get = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "role",
            "get",
            "--role",
            "auditor",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&get);
    let role: Value = serde_json::from_slice(&get.stdout).unwrap();
    assert_eq!(role["id"], "role-2");
}

#[tokio::test]
async fn organization_role_human_output_handles_sparse_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(ORG_ROLES_PATH))
        .respond_with(organization_role_envelope(serde_json::json!([
            {},
            {"id": "system-1", "name": "admin", "type": "system"},
            {"id": "role-1", "name": "reader", "type": "custom",
             "actors": ["user/user-1", "apiKey/key-1"], "policies": []}
        ])))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!(
            "{ORG_ROLES_PATH}/a1e00000-0000-4000-8000-0000000000ff"
        )))
        .respond_with(organization_role_envelope(serde_json::json!({})))
        .expect(1)
        .mount(&mock)
        .await;

    let list = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "role",
            "list",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&list);
    let stdout = String::from_utf8_lossy(&list.stdout);
    let rows: Vec<Vec<&str>> = stdout
        .lines()
        .filter(|line| line.starts_with('|') && !line.starts_with("|-"))
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    assert_eq!(
        rows,
        [
            ["Name", "ID", "Type", "Actors", "Policies"],
            ["-", "-", "-", "-", "-"],
            ["admin", "system-1", "system", "-", "-"],
            ["reader", "role-1", "custom", "2", "0"],
        ],
        "{stdout}"
    );

    let get = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "role",
            "get",
            "--role",
            "a1e00000-0000-4000-8000-0000000000ff",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&get);
}

#[tokio::test]
async fn org_quota_list_preserves_sparse_json_and_supports_oauth() {
    let mock = MockServer::start().await;
    let result = serde_json::json!([
        {
            "quotaCode": "services-per-organization",
            "name": "Services per organization",
            "description": "Limits services.",
            "scope": "organization",
            "value": 20,
            "usage": 3,
            "adjustable": true
        },
        { "quotaCode": "future-quota" }
    ]);
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{ONLY_ORG_ID}/quotas")))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result,
            "status": 200,
            "requestId": "stub-quota-list"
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
            "org",
            "quota",
            "list",
            "--org",
            ONLY_ORG_ID,
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
}

#[tokio::test]
async fn org_quota_get_uses_lookup_key_and_human_detail_output() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/quotas/replicas-per-warehouse",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "quotaCode": "replicas-per-warehouse",
                "name": "Replicas per warehouse",
                "scope": "warehouse",
                "value": 20,
                "adjustable": true
            },
            "status": 200,
            "requestId": "stub-quota-get"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "org",
            "quota",
            "get",
            "--quota",
            "replicas-per-warehouse",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "adjustable: true\nname: Replicas per warehouse\nquotaCode: replicas-per-warehouse\nscope: warehouse\nvalue: 20\n"
    );
}

#[tokio::test]
async fn org_quota_list_human_output_handles_missing_fields() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/quotas",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{ "quotaCode": "future-quota" }],
            "status": 200,
            "requestId": "stub-sparse-quota-list"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "org",
            "quota",
            "list",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("| Name | Code         | Scope | Usage | Limit | Adjustable |"));
    assert!(stdout.contains("| -    | future-quota | -     | -     | -     | -          |"));
}

#[tokio::test]
async fn org_prometheus_reads_the_selected_organization() {
    let mock = start_mock_org_reads_api().await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "prometheus",
            "--filtered-metrics",
            "true",
            "--org",
            ONLY_ORG_ID,
        ],
    );
    assert_success(&output);
    assert_eq!(String::from_utf8_lossy(&output.stdout), "metric 1\n\n");

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url.path(),
        format!("/v1/organizations/{ONLY_ORG_ID}/prometheus")
    );
    assert_eq!(requests[0].url.query(), Some("filtered_metrics=true"));
}

#[tokio::test]
async fn org_prometheus_discovery_preserves_groups_and_supports_oauth() {
    let mock = MockServer::start().await;
    let result = serde_json::json!([{
        "targets": ["api.clickhouse.cloud:443"],
        "labels": {
            "__scheme__": "https",
            "__metrics_path__": "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/svc-1/prometheus",
            "__param_filtered_metrics": "false",
            "clickhouse_org_id": "11111111-2222-3333-4444-555555555555",
            "clickhouse_service_id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "clickhouse_discovery_service_name": "analytics"
        }
    }]);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/prometheus/discovery",
        ))
        .and(query_param("filtered_metrics", "false"))
        .and(query_param("service_type", "all"))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(&result))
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
            "org",
            "prometheus",
            "discovery",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--filtered-metrics",
            "false",
            "--service-type",
            "all",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
}

#[tokio::test]
async fn org_prometheus_discovery_renders_sparse_human_output() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/prometheus/discovery",
        ))
        .and(wiremock::matchers::query_param_is_missing(
            "filtered_metrics",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
            { "targets": ["api.clickhouse.cloud:443"] },
            { "labels": { "__scheme__": "https" } }
        ])))
        .expect(1)
        .mount(&mock)
        .await;

    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let output = Command::new(clickhousectl_binary())
        .isolated_env()
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(project.path())
        .args([
            "cloud",
            "--url",
            &mock.uri(),
            "org",
            "prometheus",
            "discovery",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ])
        .output()
        .unwrap();

    assert_success(&output);
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "- targets: [api.clickhouse.cloud:443]\n- labels:\n    __scheme__: https\n"
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests[0].url.query(), None);
}

#[tokio::test]
async fn org_usage_reads_the_selected_organization() {
    let mock = start_mock_org_reads_api().await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "usage",
            "--from-date",
            "2025-01-01",
            "--to-date",
            "2025-01-31",
            "--org",
            ONLY_ORG_ID,
        ],
    );
    assert_success(&output);

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(
        requests[0].url.path(),
        format!("/v1/organizations/{ONLY_ORG_ID}/usageCost")
    );
    let query = requests[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect::<Vec<_>>();
    assert!(query.contains(&("from_date".into(), "2025-01-01".into())));
    assert!(query.contains(&("to_date".into(), "2025-01-31".into())));
}

async fn start_mock_usage_entities_api() -> MockServer {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/usageCost",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {
                "grandTotalCHC": 3.0,
                "costs": [
                    {
                        "entityId": "11111111-2222-3333-4444-555555555555",
                        "entityName": "production",
                        "date": "2025-01-01",
                        "totalCHC": 1.0,
                    },
                    {
                        "entityId": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
                        "date": "2025-01-01",
                        "totalCHC": 2.0,
                    },
                ],
            },
            "status": 200,
            "requestId": "stub-org-usage",
        })))
        .mount(&mock)
        .await;
    mock
}

fn invoke_org_usage(mock: &MockServer, json: bool) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let url = mock.uri();
    let mut args = vec!["cloud", "--url", &url];
    if json {
        args.push("--json");
    }
    args.extend([
        "org",
        "usage",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
        "--from-date",
        "2025-01-01",
        "--to-date",
        "2025-01-31",
    ]);
    let mut command = Command::new(clickhousectl_binary());
    command.isolated_env();
    command
        .env("DO_NOT_TRACK", "1")
        .env("HOME", dir.path().join("home"))
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(dir.path())
        .args(args)
        .output()
        .expect("failed to spawn clickhousectl")
}

#[tokio::test]
async fn org_usage_marks_uuid_only_entities_as_unknown_only_in_human_output() {
    let mock = start_mock_usage_entities_api().await;
    let output = invoke_org_usage(&mock, false);
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("production"));
    let cell = stdout
        .split('|')
        .map(str::trim)
        .find(|cell| cell.contains("aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee"))
        .unwrap_or_else(|| panic!("{stdout}"));
    assert_ne!(cell, "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "{stdout}");

    let output = invoke_org_usage(&mock, true);
    assert_success(&output);
    let usage: Value = serde_json::from_slice(&output.stdout).unwrap();
    let unknown = &usage["costs"][1];
    assert_eq!(unknown["entityId"], "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee");
    assert!(unknown.get("entityName").is_none());
}

#[tokio::test]
async fn member_update_sends_set_and_cleared_role_lists() {
    let cases: &[(&[&str], Value)] = &[
        (
            &["--role-id", "role-1", "--role-id", "role-2"],
            serde_json::json!({"assignedRoleIds": ["role-1", "role-2"]}),
        ),
        (
            &["--clear-roles"],
            serde_json::json!({"assignedRoleIds": []}),
        ),
    ];

    for (flags, expected_body) in cases {
        let mock = MockServer::start().await;
        Mock::given(method("PATCH"))
            .and(path(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/members/user-1",
            ))
            .and(body_json(expected_body.clone()))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "result": {"email": "member@example.com"},
                "status": 200,
            })))
            .expect(1)
            .mount(&mock)
            .await;

        let mut args = vec![
            "member",
            "update",
            "--user-id",
            "user-1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ];
        args.extend_from_slice(flags);
        let output = invoke_cli_with_cloud_credentials(&mock, &args);

        assert_success(&output);
        assert_eq!(mock.received_requests().await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn byoc_infrastructure_commands_send_exact_paths_and_bodies() {
    let mock = MockServer::start().await;
    let collection = "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure";
    let item = "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure/b0c00000-0000-4000-8000-000000000001";

    Mock::given(method("POST"))
        .and(path(collection))
        .and(body_json(serde_json::json!({
            "regionId": "us-east-1",
            "accountId": "123456789012",
            "availabilityZoneSuffixes": ["a", "b"],
            "vpcCidrRange": "10.0.0.0/16",
            "displayName": "production"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "b0c00000-0000-4000-8000-000000000001", "displayName": "production"},
            "status": 200,
            "requestId": "stub-byoc-create"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(item))
        .and(body_json(serde_json::json!({"displayName": "renamed"})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "b0c00000-0000-4000-8000-000000000001", "displayName": "renamed"},
            "status": 200,
            "requestId": "stub-byoc-update"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(item))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "stub-byoc-delete"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let create = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "byoc",
            "create",
            "--region",
            "us-east-1",
            "--account-id",
            "123456789012",
            "--availability-zone-suffix",
            "a",
            "--availability-zone-suffix",
            "b",
            "--vpc-cidr-range",
            "10.0.0.0/16",
            "--display-name",
            "production",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&create);
    let printed: Value = serde_json::from_slice(&create.stdout).unwrap();
    assert_eq!(
        printed,
        serde_json::json!({"id": "b0c00000-0000-4000-8000-000000000001", "displayName": "production"})
    );

    let update = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "byoc",
            "update",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--display-name",
            "renamed",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&update);
    let stdout = String::from_utf8(update.stdout).unwrap();
    assert!(serde_json::from_str::<Value>(&stdout).is_err(), "{stdout}");
    assert!(
        stdout.lines().any(|line| line == "displayName: renamed"),
        "{stdout}"
    );

    let delete = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "byoc",
            "delete",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&delete);
    assert_eq!(
        serde_json::from_slice::<Value>(&delete.stdout).unwrap(),
        serde_json::json!({"status": 200, "requestId": "stub-byoc-delete"})
    );
}

fn byoc_envelope(result: Value, request_id: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(serde_json::json!({
        "result": result,
        "status": 200,
        "requestId": request_id
    }))
}

#[tokio::test]
async fn byoc_get_and_progress_send_exact_paths_and_print_results() {
    let mock = MockServer::start().await;
    let item = "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure/b0c00000-0000-4000-8000-000000000001";
    let details = serde_json::json!({
        "id": "b0c00000-0000-4000-8000-000000000001",
        "accountId": "123456789012",
        "state": "infra-ready",
        "isByoVpc": true,
        "byoVpcId": "vpc-1",
        "byoVpcPrivateSubnetIds": ["subnet-a"]
    });
    let progress = serde_json::json!({
        "id": "b0c00000-0000-4000-8000-000000000001",
        "status": "in_progress",
        "updatedAt": "2026-09-30T10:00:00Z",
        "stages": [{
            "name": "network",
            "status": "in_progress",
            "subStages": [
                {"name": "vpc", "status": "ready"},
                {"name": "nat-gateway", "status": "pending", "message": "waiting for quota"}
            ]
        }]
    });
    Mock::given(method("GET"))
        .and(path(item))
        .respond_with(byoc_envelope(details.clone(), "stub-byoc-get"))
        .expect(2)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{item}/progress")))
        .respond_with(byoc_envelope(progress.clone(), "stub-byoc-progress"))
        .expect(2)
        .mount(&mock)
        .await;

    let get = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "byoc",
            "get",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&get);
    assert_eq!(
        serde_json::from_slice::<Value>(&get.stdout).unwrap(),
        details
    );

    let progress_json = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "byoc",
            "progress",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&progress_json);
    assert_eq!(
        serde_json::from_slice::<Value>(&progress_json.stdout).unwrap(),
        progress
    );

    let get_human = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "byoc",
            "get",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&get_human);
    let stdout = String::from_utf8_lossy(&get_human.stdout);
    assert!(stdout.contains("infra-ready"), "{stdout}");
    assert!(stdout.contains("vpc-1"), "{stdout}");

    let progress_human = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "byoc",
            "progress",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&progress_human);
    let stdout = String::from_utf8_lossy(&progress_human.stdout);
    for nested in ["network", "nat-gateway", "waiting for quota"] {
        assert!(stdout.contains(nested), "{nested}: {stdout}");
    }

    for request in mock.received_requests().await.unwrap() {
        assert_eq!(request.method.as_str(), "GET");
        assert!(request.body.is_empty());
    }
}

fn byoc_validate_args<'a>() -> Vec<&'a str> {
    vec![
        "org",
        "byoc",
        "validate",
        "--region",
        "us-east-1",
        "--account-id",
        "123456789012",
        "--availability-zone-suffix",
        "a",
        "--vpc-id",
        "vpc-1",
        "--private-subnet-id",
        "subnet-a",
        "--private-subnet-id",
        "subnet-b",
        "--public-subnet-id",
        "subnet-pub",
        "--external-id",
        "external-1",
        "--tag",
        "team=data",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ]
}

fn byoc_validate_body() -> Value {
    serde_json::json!({
        "regionId": "us-east-1",
        "accountId": "123456789012",
        "availabilityZoneSuffixes": ["a"],
        "vpcId": "vpc-1",
        "privateSubnetIds": ["subnet-a", "subnet-b"],
        "publicSubnetIds": ["subnet-pub"],
        "externalId": "external-1",
        "tags": {"team": "data"}
    })
}

#[tokio::test]
async fn byoc_validate_posts_the_shared_body_and_succeeds_when_checks_pass() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "cloudProvider": "aws",
        "supported": true,
        "allPassed": true,
        "anyPassed": true,
        "checks": [{"name": "Create VPC endpoint", "action": "ec2:CreateVpcEndpoint", "allowed": true, "group": "base"}]
    });
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure/validate",
        ))
        .and(body_json(byoc_validate_body()))
        .respond_with(byoc_envelope(result.clone(), "stub-byoc-validate"))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials(&mock, &byoc_validate_args());
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
}

#[tokio::test]
async fn byoc_validate_prints_denied_checks_and_exits_one() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "cloudProvider": "aws",
        "supported": true,
        "allPassed": false,
        "anyPassed": true,
        "checks": [
            {"name": "Create VPC endpoint", "action": "ec2:CreateVpcEndpoint", "allowed": true},
            {"name": "Tag resources", "action": "ec2:CreateTags", "allowed": false, "reason": "explicitDeny"}
        ]
    });
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure/validate",
        ))
        .and(body_json(byoc_validate_body()))
        .respond_with(byoc_envelope(result.clone(), "stub-byoc-validate-denied"))
        .expect(2)
        .mount(&mock)
        .await;

    let json = invoke_cli_with_cloud_credentials(&mock, &byoc_validate_args());
    assert_eq!(json.status.code(), Some(1));
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        result
    );
    // Extracted digits: 1 denied of 2 checks.
    assert_eq!(
        digits(cloud_runtime_error(&json)["message"].as_str().unwrap()),
        "12"
    );

    let human = invoke_cli_with_cloud_credentials_human(&mock, &byoc_validate_args());
    assert_eq!(human.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&human.stdout);
    for shown in ["Tag resources", "ec2:CreateTags", "explicitDeny"] {
        assert!(stdout.contains(shown), "{shown}: {stdout}");
    }
    // Extracted digits: 1 denied of 2 checks.
    let stderr = String::from_utf8_lossy(&human.stderr);
    assert_eq!(digits(&stderr), "12", "{stderr}");
}

#[tokio::test]
async fn byoc_validate_unsupported_configuration_is_reported_not_failed() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure/validate",
        ))
        .respond_with(byoc_envelope(
            serde_json::json!({"cloudProvider": "azure", "supported": false, "checks": []}),
            "stub-byoc-validate-unsupported",
        ))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "byoc",
            "validate",
            "--region",
            "eastus",
            "--account-id",
            "subscription-1",
            "--tenant-id",
            "tenant-1",
            "--service-principal-client-id",
            "client-1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    // Three response fields plus one notice line.
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("supported: false"), "{stdout}");
    assert_eq!(
        stdout.lines().filter(|line| !line.is_empty()).count(),
        4,
        "{stdout}"
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&requests[0].body).unwrap(),
        serde_json::json!({
            "regionId": "eastus",
            "accountId": "subscription-1",
            "tenantId": "tenant-1",
            "servicePrincipalClientId": "client-1"
        })
    );
}

fn invoke_org_with_oauth(mock: &MockServer, cli_args: &[&str]) -> std::process::Output {
    let project = tempfile::tempdir().unwrap();
    let home = project.path().join("home");
    let cloud_dir = home.join(".clickhouse");
    std::fs::create_dir_all(&cloud_dir).unwrap();
    write_oauth_tokens(&cloud_dir, &mock.uri());
    let url = mock.uri();
    let mut args = vec!["cloud", "--url", &url, "--json", "org"];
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
async fn byoc_private_endpoint_config_and_tags_read_exact_paths() {
    let mock = MockServer::start().await;
    let item = "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure/b0c00000-0000-4000-8000-000000000001";
    let config = serde_json::json!({
        "endpointName": "com.amazonaws.vpce.us-east-1.vpce-svc-1",
        "privateDnsHostname": "b0c00000-0000-4000-8000-000000000001.private.example.com"
    });
    let tags = serde_json::json!({"tags": {"team": "data", "env": "prod"}});
    Mock::given(method("GET"))
        .and(path(format!("{item}/privateEndpointConfig")))
        .respond_with(byoc_envelope(config.clone(), "stub-byoc-pe-config"))
        .expect(2)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{item}/tags")))
        .respond_with(byoc_envelope(tags.clone(), "stub-byoc-tags"))
        .expect(2)
        .mount(&mock)
        .await;

    for (subcommand, expected) in [("private-endpoint-config", &config), ("tags", &tags)] {
        let output = invoke_cli_with_cloud_credentials(
            &mock,
            &[
                "org",
                "byoc",
                subcommand,
                "--byoc",
                "b0c00000-0000-4000-8000-000000000001",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
        );
        assert_success(&output);
        assert_eq!(
            &serde_json::from_slice::<Value>(&output.stdout).unwrap(),
            expected
        );
    }

    let config_human = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "byoc",
            "private-endpoint-config",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&config_human);
    let stdout = String::from_utf8_lossy(&config_human.stdout);
    assert!(
        stdout.contains("b0c00000-0000-4000-8000-000000000001.private.example.com"),
        "{stdout}"
    );

    let tags_human = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "byoc",
            "tags",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&tags_human);
    let stdout = String::from_utf8_lossy(&tags_human.stdout);
    for value in ["team", "data", "env", "prod"] {
        assert!(stdout.contains(value), "{value}: {stdout}");
    }

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 4);
    for request in requests {
        assert_eq!(request.method.as_str(), "GET");
        assert!(request.body.is_empty());
    }
}

#[tokio::test]
async fn org_notification_types_is_an_oauth_read_preserving_json() {
    let mock = MockServer::start().await;
    let result = serde_json::json!([
        {
            "name": "billing.credit_low",
            "title": "Credits running low",
            "description": "Remaining credits fell below the threshold.",
            "category": "billing",
            "severity": "warning",
            "resourceType": "organization",
            "isConfigurable": true,
            "isAvailable": false
        },
        {"name": "future.type", "severity": "emergency"}
    ]);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/notificationTypes",
        ))
        .and(header("authorization", "Bearer test-bearer-token"))
        .respond_with(byoc_envelope(result.clone(), "stub-notification-types"))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_org_with_oauth(
        &mock,
        &[
            "notification-types",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        result
    );
}

#[tokio::test]
async fn org_notification_types_human_output_lists_rows() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/notificationTypes",
        ))
        .respond_with(byoc_envelope(
            serde_json::json!([
                {
                    "name": "billing.credit_low",
                    "title": "Credits running low",
                    "category": "billing",
                    "severity": "critical",
                    "resourceType": "organization",
                    "isConfigurable": false,
                    "isAvailable": true
                },
                {}
            ]),
            "stub-notification-types",
        ))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "notification-types",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let rows: Vec<Vec<&str>> = stdout
        .lines()
        .filter(|line| line.starts_with('|') && !line.starts_with("|-"))
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    assert_eq!(
        rows,
        [
            vec![
                "Name",
                "Title",
                "Category",
                "Severity",
                "Resource Type",
                "Configurable",
                "Available"
            ],
            vec![
                "billing.credit_low",
                "Credits running low",
                "billing",
                "critical",
                "organization",
                "false",
                "true"
            ],
            vec!["-", "-", "-", "-", "-", "-", "-"],
        ],
        "{stdout}"
    );
}

#[tokio::test]
async fn org_get_and_update_act_on_the_selected_organization() {
    const ORG: &str = "00000000-0000-0000-0000-000000000001";
    for subcommand in ["get", "update"] {
        let mock = MockServer::start().await;
        let home = tempfile::tempdir().unwrap();
        let result = serde_json::json!({"id": ORG, "name": "Selected org"});
        let mut target = Mock::given(method(if subcommand == "get" { "GET" } else { "PATCH" }))
            .and(path(format!("/v1/organizations/{ORG}")))
            .and(header(
                "authorization",
                "Basic dGVzdC1rZXk6dGVzdC1zZWNyZXQ=",
            ));
        if subcommand == "update" {
            target = target.and(body_json(serde_json::json!({
                "name": "Selected org",
                "enableCoreDumps": false,
                "privateEndpoints": {"remove": [
                    {"id": "pe-1", "cloudProvider": "aws", "region": "us-east-1"}
                ]}
            })));
        }
        target
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": result})),
            )
            .expect(1)
            .mount(&mock)
            .await;
        // The update also covers the human branch.
        let human = subcommand == "update";
        let mut cmd = Command::new(clickhousectl_binary());
        cmd.isolated_env();
        cmd.current_dir(home.path())
            .env("HOME", home.path())
            .env("DO_NOT_TRACK", "1")
            .args([
                "cloud",
                "--url",
                &mock.uri(),
                "--api-key",
                "test-key",
                "--api-secret",
                "test-secret",
                "org",
                subcommand,
                "--org",
                ORG,
            ]);
        if !human {
            cmd.arg("--json");
        }
        if subcommand == "update" {
            cmd.args([
                "--new-name",
                "Selected org",
                "--remove-private-endpoint",
                "pe-1,cloud-provider=aws,region=us-east-1",
                "--enable-core-dumps",
                "false",
            ]);
        }
        let output = cmd.output().unwrap();
        assert_success(&output);
        if human {
            let stdout = String::from_utf8_lossy(&output.stdout);
            assert_eq!(stdout.lines().count(), 1, "{stdout}");
            assert!(
                stdout.contains("Selected org") && stdout.contains(ORG),
                "{stdout}"
            );
        } else {
            assert_eq!(
                serde_json::from_slice::<Value>(&output.stdout).unwrap(),
                result
            );
        }
        assert_eq!(mock.received_requests().await.unwrap().len(), 1);
    }
}

#[tokio::test]
async fn an_unselected_organization_is_a_usage_error_before_any_request() {
    // The credentials can see exactly one organization: it is still not chosen for them.
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": ONLY_ORG_ID, "name": "Only org"}]
        })))
        .expect(0)
        .mount(&mock)
        .await;
    for args in [
        &["org", "get"][..],
        &["org", "update", "--new-name", "Renamed"],
        &["clickhouse", "list"],
    ] {
        // Exit 2 with plain stderr, even under `--json`.
        let output = invoke_cli_with_cloud_credentials(&mock, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(serde_json::from_str::<Value>(&stderr).is_err(), "{stderr}");
        for identifier in ["--org", "cloud use --org", "cloud org list"] {
            assert!(
                stderr.contains(identifier),
                "missing {identifier}: {stderr}"
            );
        }
    }
    assert!(mock.received_requests().await.unwrap().is_empty());
}

async fn mount_two_org_pages(mock: &MockServer, expected: u64) {
    mount_cursor_page(
        mock,
        "/v1/organizations",
        None,
        serde_json::json!({
            "result": [{"id": PAGED_ORG_FIRST, "name": "first-org"}],
            "nextCursor": "org-page-2"
        }),
        expected,
    )
    .await;
    mount_cursor_page(
        mock,
        "/v1/organizations",
        Some("org-page-2"),
        serde_json::json!({
            "result": [{"id": PAGED_ORG_SECOND, "name": "second-org"}],
            "nextCursor": null
        }),
        expected,
    )
    .await;
}

#[tokio::test]
async fn org_list_returns_one_unscoped_page_and_a_continuation_hint() {
    let mock = MockServer::start().await;
    let page = serde_json::json!({
        "result": [{"id": PAGED_ORG_FIRST, "name": "first-org"}],
        "limit": 100000,
        "nextCursor": "-org page 2"
    });
    mount_cursor_page_with_limit(
        &mock,
        "/v1/organizations",
        Some("-opaque"),
        Some("100000"),
        page.clone(),
        2,
    )
    .await;
    let args = ["org", "list", "--limit", "100000", "--cursor", "-opaque"];
    let json = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&json);
    assert_eq!(serde_json::from_slice::<Value>(&json.stdout).unwrap(), page);
    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(stdout.contains("first-org"), "{stdout}");
    // Organizations are not org-scoped, so the next-page command has no --org, and it
    // passes --limit and --cursor once even though the user already passed both.
    let next_page = continuation_hint_command(&stdout);
    assert_eq!(
        next_page,
        ["org", "list", "--limit=100000", "--cursor=-org page 2"]
    );
    let last = serde_json::json!({"result": [{"id": PAGED_ORG_SECOND, "name": "second-org"}]});
    mount_cursor_page_with_limit(
        &mock,
        "/v1/organizations",
        Some("-org page 2"),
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
async fn org_list_empty_page_with_a_cursor_still_offers_the_next_page() {
    let mock = MockServer::start().await;
    let page = serde_json::json!({"result": [], "nextCursor": "n"});
    mount_cursor_page(&mock, "/v1/organizations", None, page.clone(), 2).await;
    let json = invoke_cli_with_cloud_credentials(&mock, &["org", "list"]);
    assert_success(&json);
    assert_eq!(serde_json::from_slice::<Value>(&json.stdout).unwrap(), page);
    let human = invoke_cli_with_cloud_credentials_human(&mock, &["org", "list"]);
    assert_success(&human);
    assert_eq!(
        continuation_hint_command(&String::from_utf8(human.stdout).unwrap()),
        ["org", "list", "--cursor=n"]
    );
}

#[tokio::test]
async fn org_list_empty_first_and_last_page_says_no_organizations_found() {
    let mock = MockServer::start().await;
    mount_cursor_page(
        &mock,
        "/v1/organizations",
        None,
        serde_json::json!({"result": []}),
        1,
    )
    .await;
    let human = invoke_cli_with_cloud_credentials_human(&mock, &["org", "list"]);
    assert_success(&human);
    assert_eq!(
        String::from_utf8(human.stdout).unwrap(),
        "No organizations found\n"
    );
}

#[tokio::test]
async fn org_list_empty_page_reached_with_a_cursor_says_on_this_page() {
    let mock = MockServer::start().await;
    mount_cursor_page(
        &mock,
        "/v1/organizations",
        Some("p2"),
        serde_json::json!({"result": []}),
        1,
    )
    .await;
    let human = invoke_cli_with_cloud_credentials_human(&mock, &["org", "list", "--cursor", "p2"]);
    assert_success(&human);
    assert_eq!(
        String::from_utf8(human.stdout).unwrap(),
        "No organizations found on this page\n"
    );
}

#[tokio::test]
async fn org_list_all_prints_nothing_when_a_later_page_fails() {
    // Org, role and snapshot --all share `collect_cursor_pages`; one command covers it.
    let mock = MockServer::start().await;
    mount_cursor_page(
        &mock,
        "/v1/organizations",
        None,
        serde_json::json!({"result": [{"id": PAGED_ORG_FIRST}], "nextCursor": "p2"}),
        1,
    )
    .await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations"))
        .and(query_param("cursor", "p2"))
        .respond_with(
            ResponseTemplate::new(500).set_body_json(serde_json::json!({"error": "boom"})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials(&mock, &["org", "list", "--all"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    assert_eq!(cloud_runtime_error(&output)["code"], "http_5xx");
}

#[tokio::test]
async fn org_list_all_reads_every_page_in_json_and_human_output() {
    let mock = MockServer::start().await;
    for (cursor, body) in [
        (
            None,
            serde_json::json!({
                "result": [{"id": PAGED_ORG_FIRST, "name": "first-org"}],
                "nextCursor": "org-page-2"
            }),
        ),
        (
            Some("org-page-2"),
            serde_json::json!({
                "result": [{"id": PAGED_ORG_SECOND, "name": "second-org"}],
                "nextCursor": null
            }),
        ),
    ] {
        mount_cursor_page_with_limit(&mock, "/v1/organizations", cursor, Some("1"), body, 2).await;
    }
    let args = ["org", "list", "--all", "--limit", "1"];
    let json = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        serde_json::json!({"result": [
            {"id": PAGED_ORG_FIRST, "name": "first-org"},
            {"id": PAGED_ORG_SECOND, "name": "second-org"}
        ]})
    );
    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8(human.stdout).unwrap();
    assert!(stdout.contains("first-org"), "{stdout}");
    assert!(stdout.contains("second-org"), "{stdout}");
    assert!(!stdout.contains("--cursor"), "{stdout}");
}

#[tokio::test]
async fn org_name_resolution_reads_every_page() {
    let mock = MockServer::start().await;
    mount_two_org_pages(&mock, 1).await;
    Mock::given(method("GET"))
        .and(path(format!(
            "/v1/organizations/{PAGED_ORG_SECOND}/services"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": []})))
        .expect(1)
        .mount(&mock)
        .await;

    let named =
        invoke_cli_with_cloud_credentials(&mock, &["clickhouse", "list", "--org", "second-org"]);
    assert_success(&named);
    assert_eq!(
        serde_json::from_slice::<Value>(&named.stdout).unwrap(),
        serde_json::json!([])
    );
}

#[tokio::test]
async fn org_notifications_forwards_filters_and_keeps_pagination() {
    let mock = MockServer::start().await;
    let cursor = "-opaque +/=&?'雪";
    let result = serde_json::json!([
        {"title": "Backup failed", "type": "future.type", "severity": "future.severity",
         "resourceType": "service", "resourceId": "service-1", "resourceName": "analytics",
         "description": "Review backup settings."},
        {"id": null, "createdAt": null}
    ]);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/notifications",
        ))
        .and(query_param("limit", "25"))
        .and(query_param("cursor", cursor))
        .and(query_param("severity", "future.severity"))
        .and(query_param("type", "future.type"))
        .and(query_param("resource_id", "service-1"))
        .and(query_param("resource_type", "service"))
        .and(query_param("from_date", "2026-10-01T00:00:00+02:00"))
        .and(query_param("to_date", "2026-10-08T00:00:00Z"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": result, "limit": 25, "nextCursor": ""
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "notifications",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--limit",
            "25",
            "--cursor",
            cursor,
            "--severity",
            "future.severity",
            "--type",
            "future.type",
            "--resource-id",
            "service-1",
            "--resource-type",
            "service",
            "--from-date",
            "2026-10-01T00:00:00+02:00",
            "--to-date",
            "2026-10-08T00:00:00Z",
        ],
    );
    assert_success(&output);
    let mut expected = result;
    expected[1] = serde_json::json!({});
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        serde_json::json!({
            "result": expected, "limit": 25, "nextCursor": ""
        })
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].body.is_empty());
}

#[tokio::test]
async fn org_notifications_human_output_prints_rows_and_the_next_cursor() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/notifications",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{}, {"title": "Backup failed", "severity": "warning"}], "nextCursor": ""
        })))
        .expect(1)
        .mount(&mock)
        .await;
    let output = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "notifications",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Backup failed"), "{stdout}");
    assert!(
        stdout.lines().any(|line| line.ends_with(": \"\"")),
        "{stdout}"
    );
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests[0].url.query(), None);
}

#[tokio::test]
async fn byoc_access_get_and_update_send_exact_paths_and_bodies() {
    let mock = MockServer::start().await;
    let access = "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure/b0c00000-0000-4000-8000-000000000001/customerAuthorizedAccess";
    let stored = serde_json::json!({
        "mode": "window",
        "startTimestamp": "2026-11-10T07:00:00Z",
        "durationSeconds": 14400,
        "allowed": false
    });
    Mock::given(method("GET"))
        .and(path(access))
        .respond_with(byoc_envelope(
            serde_json::json!({"mode": "always", "allowed": true}),
            "stub-access-get",
        ))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(access))
        .and(body_json(serde_json::json!({
            "mode": "window",
            "startTimestamp": "2026-11-10T07:00:00Z",
            "durationSeconds": 14400
        })))
        .respond_with(byoc_envelope(stored.clone(), "stub-access-update"))
        .expect(1)
        .mount(&mock)
        .await;

    let get = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "byoc",
            "access",
            "get",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&get);
    assert_eq!(
        serde_json::from_slice::<Value>(&get.stdout).unwrap(),
        serde_json::json!({"mode": "always", "allowed": true})
    );

    let update = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "byoc",
            "access",
            "update",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--mode",
            "window",
            "--start",
            "2026-11-10T09:00:00+02:00",
            "--duration",
            "14400",
        ],
    );
    assert_success(&update);
    assert_eq!(
        serde_json::from_slice::<Value>(&update.stdout).unwrap(),
        stored
    );
}

#[tokio::test]
async fn org_preview_list_and_update_send_exact_paths_and_bodies() {
    let mock = MockServer::start().await;
    let previews = serde_json::json!([{
        "id": "preview-1",
        "name": "Feature",
        "description": "What it does",
        "docsUrl": "https://clickhouse.com/docs",
        "enabled": true,
        "canToggle": true
    }]);
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/previews",
        ))
        .respond_with(byoc_envelope(previews.clone(), "stub-previews"))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/previews/preview-1",
        ))
        .and(body_json(serde_json::json!({"enabled": false})))
        .respond_with(byoc_envelope(
            serde_json::json!({"id": "preview-1", "enabled": false}),
            "stub-preview-update",
        ))
        .expect(1)
        .mount(&mock)
        .await;

    let list = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "preview",
            "list",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&list);
    assert_eq!(
        serde_json::from_slice::<Value>(&list.stdout).unwrap(),
        previews
    );

    let update = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "preview",
            "update",
            "--preview-id",
            "preview-1",
            "--enabled",
            "false",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&update);
    assert_eq!(
        serde_json::from_slice::<Value>(&update.stdout).unwrap(),
        serde_json::json!({"id": "preview-1", "enabled": false})
    );
}

#[tokio::test]
async fn member_notification_settings_list_and_update_send_exact_requests() {
    let mock = MockServer::start().await;
    let settings = "/v1/organizations/a0000000-0000-4000-8000-000000000001/members/user-1/notificationSettings";
    let setting = serde_json::json!({
        "type": "service_backup_failed",
        "resourceType": "service",
        "resourceId": "service-1",
        "channelType": "email",
        "effect": "disabled"
    });
    Mock::given(method("GET"))
        .and(path(settings))
        .and(query_param("limit", "10"))
        .and(query_param("cursor", "-opaque"))
        .and(query_param("type", "service_backup_failed"))
        .and(query_param("resource_id", "service-1"))
        .and(query_param("resource_type", "service"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [setting.clone()], "limit": 10, "nextCursor": "next"
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(settings))
        .and(body_json(serde_json::json!({"rules": [{
            "effect": "disabled",
            "notifications": ["service_backup_failed"],
            "resources": ["service-1"],
            "channels": ["email"]
        }]})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"settings": [setting.clone()]}, "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let list = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "member",
            "notification-settings",
            "list",
            "--user-id",
            "user-1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--limit",
            "10",
            "--cursor",
            "-opaque",
            "--type",
            "service_backup_failed",
            "--resource-id",
            "service-1",
            "--resource-type",
            "service",
        ],
    );
    assert_success(&list);
    assert_eq!(
        serde_json::from_slice::<Value>(&list.stdout).unwrap(),
        serde_json::json!({"result": [setting.clone()], "limit": 10, "nextCursor": "next"})
    );

    let update = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "member",
            "notification-settings",
            "update",
            "--user-id",
            "user-1",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--effect",
            "disabled",
            "--notification",
            "service_backup_failed",
            "--resource",
            "service-1",
            "--channel",
            "email",
        ],
    );
    assert_success(&update);
    assert_eq!(
        serde_json::from_slice::<Value>(&update.stdout).unwrap(),
        serde_json::json!({"settings": [setting]})
    );
}

#[tokio::test]
async fn org_inference_usage_sends_the_window_and_prints_rows_and_total() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "grandTotalCHC": 4.25,
        "costs": [{
            "date": "2026-01-01",
            "provider": "anthropic",
            "model": "model-raw-id",
            "modelName": "Model Display",
            "totalCHC": 4.25,
            "locked": true,
            "metrics": [{
                "metric": "input",
                "tokensMillions": 1.5,
                "pricePerMillionTokensCHC": 2.5,
                "totalCHC": 3.75
            }]
        }]
    });
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/inferenceUsageCost",
        ))
        .and(query_param("from_date", "2026-01-01"))
        .and(query_param("to_date", "2026-01-31"))
        .respond_with(byoc_envelope(result.clone(), "stub-inference-usage"))
        .expect(2)
        .mount(&mock)
        .await;
    let args = [
        "org",
        "inference-usage",
        "--from-date",
        "2026-01-01",
        "--to-date",
        "2026-01-31",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];

    let json = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        result
    );

    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8_lossy(&human.stdout);
    for expected in ["2026-01-01", "anthropic", "Model Display", "4.25"] {
        assert!(stdout.contains(expected), "{expected}: {stdout}");
    }
    // The per-metric breakdown is only in --json.
    assert!(!stdout.contains("3.75"), "{stdout}");
}

#[tokio::test]
async fn byoc_enrollment_token_posts_the_ttl_and_prints_the_token_once() {
    let mock = MockServer::start().await;
    let endpoint = "/v1/organizations/a0000000-0000-4000-8000-000000000001/byocInfrastructure/b0c00000-0000-4000-8000-000000000001/enrollmentToken";
    let result = serde_json::json!({
        "token": "enroll-secret",
        "expiresAt": "2026-11-23T16:00:00Z",
        "enrollEndpoint": "https://enroll.byoc.clickhouse.cloud/v1/enroll"
    });
    Mock::given(method("POST"))
        .and(path(endpoint))
        .and(body_json(serde_json::json!({})))
        .respond_with(byoc_envelope(result.clone(), "stub-enrollment-default"))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path(endpoint))
        .and(body_json(serde_json::json!({"ttlSeconds": 7200})))
        .respond_with(byoc_envelope(result.clone(), "stub-enrollment-ttl"))
        .expect(1)
        .mount(&mock)
        .await;

    let json = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "byoc",
            "enrollment-token",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        result
    );

    let human = invoke_cli_with_cloud_credentials_human(
        &mock,
        &[
            "org",
            "byoc",
            "enrollment-token",
            "--byoc",
            "b0c00000-0000-4000-8000-000000000001",
            "--ttl-seconds",
            "7200",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
    );
    assert_success(&human);
    let stdout = String::from_utf8_lossy(&human.stdout);
    assert_eq!(stdout.matches("enroll-secret").count(), 1, "{stdout}");
    assert!(stdout.contains("2026-11-23T16:00:00Z"), "{stdout}");
    assert!(
        stdout.contains("https://enroll.byoc.clickhouse.cloud/v1/enroll"),
        "{stdout}"
    );
    assert!(
        !String::from_utf8_lossy(&human.stderr).contains("enroll-secret"),
        "the token goes to stdout only"
    );
}

#[tokio::test]
async fn org_observability_usage_sends_the_window_and_prints_rows_and_total() {
    let mock = MockServer::start().await;
    let result = serde_json::json!({
        "grandTotalCHC": 12.5,
        "costs": [{
            "date": "2026-11-01",
            "entityId": "svc-1",
            "entityName": "Prod ClickStack",
            "cloudProvider": "aws",
            "totalCHC": 12.5,
            "locked": true,
            "metrics": [{
                "metric": "logs",
                "unit": "GB",
                "usage": 5.0,
                "unitPriceCHC": 2.5,
                "totalCHC": 12.5
            }]
        }]
    });
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/observabilityUsageCost",
        ))
        .and(query_param("from_date", "2026-11-01"))
        .and(query_param("to_date", "2026-11-30"))
        .respond_with(byoc_envelope(result.clone(), "stub-observability-usage"))
        .expect(2)
        .mount(&mock)
        .await;
    let args = [
        "org",
        "observability-usage",
        "--from-date",
        "2026-11-01",
        "--to-date",
        "2026-11-30",
        "--org",
        "a0000000-0000-4000-8000-000000000001",
    ];

    let json = invoke_cli_with_cloud_credentials(&mock, &args);
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        result
    );

    let human = invoke_cli_with_cloud_credentials_human(&mock, &args);
    assert_success(&human);
    let stdout = String::from_utf8_lossy(&human.stdout);
    for expected in ["2026-11-01", "Prod ClickStack", "aws", "12.50"] {
        assert!(stdout.contains(expected), "{expected}: {stdout}");
    }
    // Per-signal breakdown is only in --json.
    assert!(!stdout.contains("logs"), "{stdout}");
}

/// Each selector flag's lookup (its list route and match field) once, by name and by
/// ID: a name reads the list then acts on the one exact (case-sensitive) match; an ID
/// acts directly, so the list may be forbidden.
#[tokio::test]
async fn org_resource_selectors_match_exact_names_and_use_ids_without_listing() {
    const ORG: &str = "a0000000-0000-4000-8000-000000000001";
    const ID: &str = "11111111-2222-3333-4444-555555555555";
    // (command, list route ("" = `org get`), target route, verb, name flag, ID flag, name field, ID field)
    type Case = (
        &'static [&'static str],
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    );
    let cases: &[Case] = &[
        (
            &["org", "role", "get"],
            "roles",
            "roles",
            "GET",
            "--role",
            "--role",
            "name",
            "id",
        ),
        (
            &["org", "role", "delete"],
            "roles",
            "roles",
            "DELETE",
            "--role",
            "--role",
            "name",
            "id",
        ),
        (
            &["org", "byoc", "delete"],
            "",
            "byocInfrastructure",
            "DELETE",
            "--byoc",
            "--byoc",
            "displayName",
            "id",
        ),
        (
            &["org", "warehouse", "get"],
            "warehouses",
            "warehouses",
            "GET",
            "--warehouse",
            "--warehouse",
            "name",
            "id",
        ),
        (
            &["member", "get"],
            "members",
            "members",
            "GET",
            "--email",
            "--user-id",
            "email",
            "userId",
        ),
        (
            &["member", "remove"],
            "members",
            "members",
            "DELETE",
            "--email",
            "--user-id",
            "email",
            "userId",
        ),
        (
            &["invitation", "get"],
            "invitations",
            "invitations",
            "GET",
            "--email",
            "--invitation-id",
            "email",
            "id",
        ),
        (
            &["invitation", "delete"],
            "invitations",
            "invitations",
            "DELETE",
            "--email",
            "--invitation-id",
            "email",
            "id",
        ),
    ];
    for (prefix, list_suffix, target_suffix, verb, name_flag, id_flag, name_field, id_field) in
        cases
    {
        for named in [true, false] {
            let mock = MockServer::start().await;
            let list_path = if list_suffix.is_empty() {
                format!("/v1/organizations/{ORG}")
            } else {
                format!("/v1/organizations/{ORG}/{list_suffix}")
            };
            let row = serde_json::json!({*name_field: "Exact", *id_field: ID});
            let other = serde_json::json!({
                *name_field: "exact",
                *id_field: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            });
            let rows = serde_json::json!([other, row]);
            let result = if list_suffix.is_empty() {
                serde_json::json!({"byocConfig": rows})
            } else {
                rows
            };
            Mock::given(method("GET"))
                .and(path(&list_path))
                .respond_with(if named {
                    ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": result}))
                } else {
                    ResponseTemplate::new(403).set_body_string("list forbidden")
                })
                .expect(u64::from(named))
                .mount(&mock)
                .await;
            Mock::given(method(*verb))
                .and(path(format!(
                    "/v1/organizations/{ORG}/{target_suffix}/{ID}"
                )))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_json(serde_json::json!({"result": {}, "status": 200})),
                )
                .expect(1)
                .mount(&mock)
                .await;
            let mut args = prefix.to_vec();
            args.extend(if named {
                [*name_flag, "Exact"]
            } else {
                [*id_flag, ID]
            });
            args.extend(["--org", ORG]);
            let output = invoke_cli_with_cloud_credentials(&mock, &args);
            assert!(
                output.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert_eq!(
                mock.received_requests().await.unwrap().len(),
                if named { 2 } else { 1 },
                "{args:?}"
            );
        }
    }
}

#[tokio::test]
async fn org_warehouse_list_follows_every_page_and_renders_json_and_human() {
    const ORG: &str = "a0000000-0000-4000-8000-000000000001";
    const WH_1: &str = "a1b2c3d4-e5f6-7890-abcd-ef1234567891";
    const WH_2: &str = "a1b2c3d4-e5f6-7890-abcd-ef1234567892";
    let list_path = format!("/v1/organizations/{ORG}/warehouses");

    let first = serde_json::json!({
        "id": WH_1,
        "name": "analytics-wh",
        "provider": "gcp",
        "region": "us-central1",
        "createdAt": "2026-03-14T09:21:00Z",
        "settings": {"releaseChannel": "fast"},
        "services": [
            {
                "id": "b1b2c3d4-e5f6-7890-abcd-ef1234567891",
                "name": "primary-svc",
                "isPrimary": true,
                "isReadonly": false,
                "state": "running"
            }
        ]
    });
    let second = serde_json::json!({
        "id": WH_2,
        "name": "events-wh",
        "provider": "aws",
        "region": "us-east-1",
        "createdAt": "2026-04-01T12:00:00Z",
        "settings": {"releaseChannel": "default"},
        "services": []
    });

    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(&list_path))
        .and(query_param("limit", "250"))
        .and(wiremock::matchers::query_param_is_missing("cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [first.clone()],
            "limit": 250,
            "totalCount": 2,
            "nextCursor": "wh-page-2"
        })))
        .expect(2)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&list_path))
        .and(query_param("limit", "250"))
        .and(query_param("cursor", "wh-page-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [second.clone()],
            "limit": 250,
            "totalCount": 2,
            "nextCursor": null
        })))
        .expect(2)
        .mount(&mock)
        .await;

    let json = invoke_org_with_oauth(&mock, &["warehouse", "list", "--org", ORG]);
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        serde_json::json!([first, second])
    );

    let human =
        invoke_cli_with_cloud_credentials_human(&mock, &["org", "warehouse", "list", "--org", ORG]);
    assert_success(&human);
    let stdout = String::from_utf8_lossy(&human.stdout);
    for expected in [
        WH_1,
        "analytics-wh",
        "gcp",
        "us-central1",
        "fast",
        "2026-03-14T09:21:00Z",
        WH_2,
        "events-wh",
        "aws",
        "us-east-1",
        "default",
        "2026-04-01T12:00:00Z",
    ] {
        assert!(stdout.contains(expected), "{expected}: {stdout}");
    }

    let empty_mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(&list_path))
        .and(query_param("limit", "250"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [],
            "limit": 250,
            "nextCursor": null
        })))
        .expect(1)
        .mount(&empty_mock)
        .await;
    let empty_human = invoke_cli_with_cloud_credentials_human(
        &empty_mock,
        &["org", "warehouse", "list", "--org", ORG],
    );
    assert_success(&empty_human);
    assert!(
        !String::from_utf8_lossy(&empty_human.stdout)
            .trim()
            .is_empty(),
        "empty list should print a human message"
    );
}

#[tokio::test]
async fn org_warehouse_get_supports_uuid_name_lookup_and_404_envelope() {
    const ORG: &str = "a0000000-0000-4000-8000-000000000001";
    const WH_ID: &str = "a1b2c3d4-e5f6-7890-abcd-ef1234567890";
    const MISSING_WH_ID: &str = "a1b2c3d4-e5f6-7890-abcd-ef12345678ff";
    const SVC_ID: &str = "b1b2c3d4-e5f6-7890-abcd-ef1234567890";
    let list_path = format!("/v1/organizations/{ORG}/warehouses");
    let get_path = format!("{list_path}/{WH_ID}");

    let warehouse = serde_json::json!({
        "id": WH_ID,
        "name": "analytics-wh",
        "provider": "gcp",
        "region": "us-central1",
        "createdAt": "2026-03-14T09:21:00Z",
        "settings": {"releaseChannel": "fast"},
        "services": [
            {
                "id": SVC_ID,
                "name": "primary-svc",
                "isPrimary": true,
                "isReadonly": false,
                "state": "running"
            }
        ]
    });

    // Direct UUID lookup never calls the list route.
    let direct_mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(&list_path))
        .respond_with(ResponseTemplate::new(403).set_body_string("list forbidden"))
        .expect(0)
        .mount(&direct_mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&get_path))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": warehouse.clone(),
            "status": 200
        })))
        .expect(2)
        .mount(&direct_mock)
        .await;

    let json = invoke_cli_with_cloud_credentials(
        &direct_mock,
        &[
            "org",
            "warehouse",
            "get",
            "--warehouse",
            WH_ID,
            "--org",
            ORG,
        ],
    );
    assert_success(&json);
    assert_eq!(
        serde_json::from_slice::<Value>(&json.stdout).unwrap(),
        warehouse
    );

    let human = invoke_cli_with_cloud_credentials_human(
        &direct_mock,
        &[
            "org",
            "warehouse",
            "get",
            "--warehouse",
            WH_ID,
            "--org",
            ORG,
        ],
    );
    assert_success(&human);
    let stdout = String::from_utf8_lossy(&human.stdout);
    for expected in [
        WH_ID,
        "analytics-wh",
        "gcp",
        "us-central1",
        "fast",
        "2026-03-14T09:21:00Z",
        SVC_ID,
        "primary-svc",
        "running",
    ] {
        assert!(stdout.contains(expected), "{expected}: {stdout}");
    }

    // Name lookup pages through list then GETs the matched UUID.
    let named_mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(&list_path))
        .and(query_param("limit", "250"))
        .and(wiremock::matchers::query_param_is_missing("cursor"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": "a1b2c3d4-e5f6-7890-abcd-ef1234567899", "name": "other-wh"}],
            "limit": 250,
            "nextCursor": "page-2"
        })))
        .expect(1)
        .mount(&named_mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&list_path))
        .and(query_param("limit", "250"))
        .and(query_param("cursor", "page-2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": WH_ID, "name": "analytics-wh"}],
            "limit": 250,
            "nextCursor": null
        })))
        .expect(1)
        .mount(&named_mock)
        .await;
    Mock::given(method("GET"))
        .and(path(&get_path))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": warehouse.clone(),
            "status": 200
        })))
        .expect(1)
        .mount(&named_mock)
        .await;

    let named = invoke_cli_with_cloud_credentials(
        &named_mock,
        &[
            "org",
            "warehouse",
            "get",
            "--warehouse",
            "analytics-wh",
            "--org",
            ORG,
        ],
    );
    assert_success(&named);
    assert_eq!(
        serde_json::from_slice::<Value>(&named.stdout).unwrap(),
        warehouse
    );

    // 404 returns structured resource_not_found JSON error envelope.
    let not_found_mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("{list_path}/{MISSING_WH_ID}")))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "Warehouse not found"
        })))
        .expect(1)
        .mount(&not_found_mock)
        .await;

    let missing = invoke_cli_with_cloud_credentials(
        &not_found_mock,
        &[
            "org",
            "warehouse",
            "get",
            "--warehouse",
            MISSING_WH_ID,
            "--org",
            ORG,
        ],
    );
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    let envelope: Value = serde_json::from_slice(&missing.stderr).unwrap();
    assert_eq!(envelope["error"]["code"], "resource_not_found");
    assert_eq!(
        envelope["error"]["command"],
        format!("clickhousectl cloud org warehouse list --org {ORG}")
    );
}

#[tokio::test]
async fn org_warehouse_update_resolves_a_name_and_patches_the_new_name() {
    const ORG: &str = "a0000000-0000-4000-8000-000000000001";
    const WH_ID: &str = "a1b2c3d4-e5f6-7890-abcd-ef1234567890";
    let list_path = format!("/v1/organizations/{ORG}/warehouses");
    let renamed = serde_json::json!({"id": WH_ID, "name": "Analytics Warehouse"});

    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(&list_path))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": WH_ID, "name": "analytics-wh"}],
            "limit": 250,
            "nextCursor": null
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PATCH"))
        .and(path(format!("{list_path}/{WH_ID}")))
        .and(body_json(
            serde_json::json!({"name": "Analytics Warehouse"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": renamed.clone(),
            "status": 200
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "org",
            "warehouse",
            "update",
            "--warehouse",
            "analytics-wh",
            "--new-name",
            "Analytics Warehouse",
            "--org",
            ORG,
        ],
    );
    assert_success(&output);
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        renamed
    );
}

#[tokio::test]
async fn org_warehouse_list_and_name_lookup_classify_404_as_missing_organization() {
    const MISSING_ORG: &str = "a0000000-0000-4000-8000-0000000000ff";
    let list_path = format!("/v1/organizations/{MISSING_ORG}/warehouses");

    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(&list_path))
        .and(query_param("limit", "250"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "Organization not found"
        })))
        .expect(2)
        .mount(&mock)
        .await;

    for args in [
        &["org", "warehouse", "list", "--org", MISSING_ORG][..],
        &[
            "org",
            "warehouse",
            "get",
            "--warehouse",
            "analytics-wh",
            "--org",
            MISSING_ORG,
        ][..],
    ] {
        let output = invoke_cli_with_cloud_credentials(&mock, args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let error = cloud_runtime_error(&output);
        assert_eq!(error["code"], "resource_not_found", "{args:?}: {error}");
        assert_eq!(
            error["command"], "clickhousectl cloud org list",
            "{args:?}: {error}"
        );
        let message = error["message"].as_str().unwrap();
        assert!(message.contains(MISSING_ORG), "{args:?}: {message}");
    }
}
