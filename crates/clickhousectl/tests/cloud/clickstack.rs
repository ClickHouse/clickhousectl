//! `cloud clickstack` (src/cloud/clickstack.rs).

use std::io::Write as _;
use std::process::{Command, Stdio};

use serde_json::Value;
use wiremock::matchers::{body_json, method, path, query_param, query_param_is_missing};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

const SVC: &str = "b0000000-0000-4000-8000-00000000000b";

fn invoke_clickstack_cli(
    mock: &MockServer,
    cli_args: &[&str],
    stdin: Option<&str>,
    json: bool,
) -> std::process::Output {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path().join("home");
    std::fs::create_dir(&home).unwrap();
    let url = mock.uri();
    let mut args = vec!["cloud", "--url", url.as_str()];
    if json {
        args.push("--json");
    }
    args.extend_from_slice(cli_args);
    let mut command = Command::new(clickhousectl_binary());
    command.isolated_env();
    command
        .env("DO_NOT_TRACK", "1")
        .env("HOME", home)
        .env("CLICKHOUSE_CLOUD_API_KEY", "fake-key-for-tests")
        .env("CLICKHOUSE_CLOUD_API_SECRET", "fake-secret-for-tests")
        .current_dir(directory.path())
        .args(args);
    if let Some(input) = stdin {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("failed to spawn clickhousectl");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    } else {
        command.output().expect("failed to spawn clickhousectl")
    }
}

async fn mount_clickstack_success_routes(mock: &MockServer) {
    let sources = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/sources";
    let roles = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/roles";
    Mock::given(method("GET"))
        .and(path(sources))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{}]
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{sources}/aaaaaaaaaaaaaaaaaaaa0001")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"kind": "log", "name": null}
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("POST"))
        .and(path(sources))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"kind": "promql", "id": "source-created"}
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("PUT"))
        .and(path(format!("{sources}/aaaaaaaaaaaaaaaaaaaa0002")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"kind": "promql", "id": "aaaaaaaaaaaaaaaaaaaa0002"}
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("{sources}/aaaaaaaaaaaaaaaaaaaa0003")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"status": 200})))
        .expect(1)
        .mount(mock)
        .await;

    Mock::given(method("GET"))
        .and(path(roles))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{}]
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{roles}/bbbbbbbbbbbbbbbbbbbb0001")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"name": null}
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("POST"))
        .and(path(roles))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "role-created"}
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("PUT"))
        .and(path(format!("{roles}/bbbbbbbbbbbbbbbbbbbb0002")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "bbbbbbbbbbbbbbbbbbbb0002"}
        })))
        .expect(1)
        .mount(mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("{roles}/bbbbbbbbbbbbbbbbbbbb0003")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"status": 200})))
        .expect(1)
        .mount(mock)
        .await;
}

#[tokio::test]
async fn clickstack_all_ten_routes_use_service_org_auth_and_full_bodies() {
    let file_flag = "--file";
    let mock = MockServer::start().await;
    mount_clickstack_success_routes(&mock).await;
    let directory = tempfile::tempdir().unwrap();
    let source_file = directory.path().join("source.json");
    let role_file = directory.path().join("role.json");
    let source = serde_json::json!({
        "kind": "promql",
        "name": "Prometheus",
        "connection": "connection-1",
        "from": {"databaseName": "default", "tableName": "metrics"},
        "timestampValueExpression": "timestamp",
        "section": "production",
        "disabled": false,
        "querySettings": [{"setting": "max_threads", "value": "2"}]
    });
    let role = serde_json::json!({
        "name": "Operators",
        "description": "Production operators",
        "permissions": [{
            "action": "manage",
            "subject": "Dashboard",
            "inverted": false,
            "integration": "mongodb",
            "conditions": {"team": "team-1"}
        }]
    });
    std::fs::write(&source_file, source.to_string()).unwrap();
    std::fs::write(&role_file, role.to_string()).unwrap();
    let source_path = source_file.to_str().unwrap();
    let role_path = role_file.to_str().unwrap();
    let role_stdin = role.to_string();
    let commands: Vec<(Vec<&str>, Option<&str>)> = vec![
        (
            vec![
                "clickstack",
                "source",
                "list",
                "--clickhouse",
                SVC,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "source",
                "get",
                "--clickhouse",
                SVC,
                "--source",
                "aaaaaaaaaaaaaaaaaaaa0001",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "source",
                "create",
                "--clickhouse",
                SVC,
                file_flag,
                source_path,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "source",
                "update",
                "--clickhouse",
                SVC,
                "--source",
                "aaaaaaaaaaaaaaaaaaaa0002",
                file_flag,
                source_path,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "source",
                "delete",
                "--clickhouse",
                SVC,
                "--source",
                "aaaaaaaaaaaaaaaaaaaa0003",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "role",
                "list",
                "--clickhouse",
                SVC,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "role",
                "get",
                "--clickhouse",
                SVC,
                "--role",
                "bbbbbbbbbbbbbbbbbbbb0001",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "role",
                "create",
                "--clickhouse",
                SVC,
                file_flag,
                role_path,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "role",
                "update",
                "--clickhouse",
                SVC,
                "--role",
                "bbbbbbbbbbbbbbbbbbbb0002",
                file_flag,
                "-",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            Some(role_stdin.as_str()),
        ),
        (
            vec![
                "clickstack",
                "role",
                "delete",
                "--clickhouse",
                SVC,
                "--role",
                "bbbbbbbbbbbbbbbbbbbb0003",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
    ];
    for (args, stdin) in commands {
        let output = invoke_clickstack_cli(&mock, &args, stdin, true);
        assert_success(&output);
        let printed = serde_json::from_slice::<Value>(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "invalid JSON output for {args:?}: {error}\n{}",
                String::from_utf8_lossy(&output.stdout)
            )
        });
        if args[2] == "delete" {
            assert_eq!(printed, serde_json::json!({"deleted": args[6]}), "{args:?}");
        }
    }

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 10);
    for request in &requests {
        assert!(
            request
                .headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("Basic "),
            "{} {}",
            request.method,
            request.url.path()
        );
    }
    let write_bodies = requests
        .iter()
        .filter(|request| {
            request.method == wiremock::http::Method::POST
                || request.method == wiremock::http::Method::PUT
        })
        .map(|request| request.body_json::<Value>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        write_bodies,
        vec![source.clone(), source, role.clone(), role]
    );
}

#[tokio::test]
async fn clickstack_human_lists_render_every_resource_table() {
    for (resource, route, result, header, rows) in [
        (
            "source",
            "sources",
            serde_json::json!([{}]),
            vec!["Name", "ID", "Kind"],
            vec![vec!["-", "-", "-"]],
        ),
        (
            "role",
            "roles",
            serde_json::json!([
                {"name": "ops", "id": "bbbbbbbbbbbbbbbbbbbb0004", "isPredefined": false, "description": "Operators"},
                {}
            ]),
            vec!["Name", "ID", "Predefined", "Description"],
            vec![
                vec!["ops", "bbbbbbbbbbbbbbbbbbbb0004", "false", "Operators"],
                vec!["-", "-", "-", "-"],
            ],
        ),
        (
            "dashboard",
            "dashboards",
            serde_json::json!([{}]),
            vec!["Name", "ID", "Tiles", "Tags"],
            vec![vec!["-", "-", "-", "-"]],
        ),
        (
            "alert",
            "alerts",
            serde_json::json!([{}]),
            vec!["Name", "ID", "Source", "State", "Interval"],
            vec![vec!["-", "-", "-", "-", "-"]],
        ),
        (
            "webhook",
            "webhooks",
            serde_json::json!([
                {"service": "future", "name": "hook", "futureField": true},
                {}
            ]),
            vec!["Name", "ID", "Service", "URL"],
            vec![vec!["hook", "-", "future", "-"], vec!["-", "-", "-", "-"]],
        ),
        (
            "saved-search",
            "saved-searches",
            serde_json::json!([
                {"name": "errors", "id": "cccccccccccccccccccc0004", "sourceId": "aaaaaaaaaaaaaaaaaaaa0004", "whereLanguage": "sql"},
                {}
            ]),
            vec!["Name", "ID", "Source ID", "Language"],
            vec![
                vec![
                    "errors",
                    "cccccccccccccccccccc0004",
                    "aaaaaaaaaaaaaaaaaaaa0004",
                    "sql",
                ],
                vec!["-", "-", "-", "-"],
            ],
        ),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(format!(
                "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/{route}"
            )))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"result": result})),
            )
            .expect(1)
            .mount(&mock)
            .await;
        let output = invoke_clickstack_cli(
            &mock,
            &[
                "clickstack",
                resource,
                "list",
                "--clickhouse",
                SVC,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
            false,
        );
        assert_success(&output);
        let stdout = String::from_utf8(output.stdout).unwrap();
        let table: Vec<Vec<&str>> = stdout
            .lines()
            .filter(|line| line.starts_with('\u{2502}'))
            .map(|line| {
                line.trim_matches('\u{2502}')
                    .split('\u{2502}')
                    .map(str::trim)
                    .collect()
            })
            .collect();
        let mut expected = vec![header];
        expected.extend(rows);
        assert_eq!(table, expected, "{resource}:\n{stdout}");
    }
}

#[tokio::test]
async fn clickstack_saved_search_all_five_routes_preserve_bodies_and_json_output() {
    let file_flag = "--file";
    let mock = MockServer::start().await;
    let searches = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/saved-searches";
    Mock::given(method("GET"))
        .and(path(searches))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{}]
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{searches}/cccccccccccccccccccc0001")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "cccccccccccccccccccc0001", "name": null, "futureField": "kept-compatible"}
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path(searches))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "search-created"}
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PUT"))
        .and(path(format!("{searches}/cccccccccccccccccccc0002")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": "cccccccccccccccccccc0002", "sourceId": null}
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("{searches}/cccccccccccccccccccc0003")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"status": 200})))
        .expect(1)
        .mount(&mock)
        .await;

    let directory = tempfile::tempdir().unwrap();
    let file = directory.path().join("saved-search.json");
    let body = serde_json::json!({
        "name": "production errors",
        "sourceId": "aaaaaaaaaaaaaaaaaaaa0004",
        "select": "Timestamp, Body",
        "where": "SeverityText = 'ERROR'",
        "whereLanguage": "sql",
        "orderBy": "Timestamp DESC",
        "tags": ["production", "errors"],
        "filters": [{"type": "sql", "condition": "ServiceName = 'api'"}]
    });
    std::fs::write(&file, body.to_string()).unwrap();
    let body_stdin = body.to_string();
    let commands: Vec<(Vec<&str>, Option<&str>)> = vec![
        (
            vec![
                "clickstack",
                "saved-search",
                "list",
                "--clickhouse",
                SVC,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "saved-search",
                "get",
                "--clickhouse",
                SVC,
                "--saved-search",
                "cccccccccccccccccccc0001",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "saved-search",
                "create",
                "--clickhouse",
                SVC,
                file_flag,
                file.to_str().unwrap(),
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "saved-search",
                "update",
                "--clickhouse",
                SVC,
                "--saved-search",
                "cccccccccccccccccccc0002",
                file_flag,
                "-",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            Some(body_stdin.as_str()),
        ),
        (
            vec![
                "clickstack",
                "saved-search",
                "delete",
                "--clickhouse",
                SVC,
                "--saved-search",
                "cccccccccccccccccccc0003",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
    ];
    for (args, stdin) in commands {
        let output = invoke_clickstack_cli(&mock, &args, stdin, true);
        assert_success(&output);
        let printed = serde_json::from_slice::<Value>(&output.stdout).unwrap_or_else(|error| {
            panic!(
                "invalid JSON output for {args:?}: {error}\n{}",
                String::from_utf8_lossy(&output.stdout)
            )
        });
        if args[2] == "delete" {
            assert_eq!(printed, serde_json::json!({"deleted": args[6]}), "{args:?}");
        }
    }

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 5);
    for request in &requests {
        assert!(
            request
                .headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("Basic "),
            "{} {}",
            request.method,
            request.url.path()
        );
    }
    let write_bodies = requests
        .iter()
        .filter(|request| {
            request.method == wiremock::http::Method::POST
                || request.method == wiremock::http::Method::PUT
        })
        .map(|request| request.body_json::<Value>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(write_bodies, vec![body.clone(), body]);
}

#[tokio::test]
async fn clickstack_dashboard_all_six_routes_preserve_typed_bodies_and_auth() {
    let file_flag = "--file";
    let mock = MockServer::start().await;
    let dashboards = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/dashboards";
    Mock::given(method("GET"))
        .and(path(dashboards))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result":[{}]})))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{dashboards}/dddddddddddddddddddd0001")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"result":{}})))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path(dashboards))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"result":{"id":"dash-created"}})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("PUT"))
        .and(path(format!("{dashboards}/dddddddddddddddddddd0002")))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"result":{"id":"dddddddddddddddddddd0002"}})),
        )
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("{dashboards}/dddddddddddddddddddd0003")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"status":200})))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("{dashboards}/validate")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result":{"valid":true,"errors":[],"normalized":{"name":"minimal"}}
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let create = serde_json::json!({
        "name":"minimal", "tiles":[], "savedQuery":null, "savedQueryLanguage":null
    });
    let update = serde_json::json!({
        "name":"replacement", "tags":[], "filters":[], "savedFilterValues":[], "containers":[],
        "tiles":[{"name":"rps","x":0,"y":0,"w":6,"h":3,"config":{
            "configType":"promql", "displayType":"line", "sourceId":"prom-1",
            "expressions":[{"expression":"sum(rate(http_requests_total[5m]))","alias":"rps"}],
            "legendTemplate":"{{service}}", "lineInterpolation":"step"
        }}]
    });
    let directory = tempfile::tempdir().unwrap();
    let create_file = directory.path().join("create.json");
    std::fs::write(&create_file, create.to_string()).unwrap();
    let create_path = create_file.to_str().unwrap();
    let update_stdin = update.to_string();
    let commands: Vec<(Vec<&str>, Option<&str>)> = vec![
        (
            vec![
                "clickstack",
                "dashboard",
                "list",
                "--clickhouse",
                SVC,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "dashboard",
                "get",
                "--clickhouse",
                SVC,
                "--dashboard",
                "dddddddddddddddddddd0001",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "dashboard",
                "create",
                "--clickhouse",
                SVC,
                file_flag,
                create_path,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "dashboard",
                "update",
                "--clickhouse",
                SVC,
                "--dashboard",
                "dddddddddddddddddddd0002",
                file_flag,
                "-",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            Some(update_stdin.as_str()),
        ),
        (
            vec![
                "clickstack",
                "dashboard",
                "delete",
                "--clickhouse",
                SVC,
                "--dashboard",
                "dddddddddddddddddddd0003",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "dashboard",
                "validate",
                "--clickhouse",
                SVC,
                file_flag,
                create_path,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
    ];
    for (args, stdin) in commands {
        let output = invoke_clickstack_cli(&mock, &args, stdin, true);
        assert_success(&output);
        let printed = serde_json::from_slice::<Value>(&output.stdout).unwrap();
        if args[2] == "delete" {
            assert_eq!(printed, serde_json::json!({"deleted": args[6]}), "{args:?}");
        }
    }

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 6);
    for request in &requests {
        assert!(
            request
                .headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("Basic ")
        );
    }
    let writes = requests
        .iter()
        .filter(|request| {
            matches!(
                request.method,
                wiremock::http::Method::POST | wiremock::http::Method::PUT
            )
        })
        .map(|request| {
            (
                request.url.path().to_owned(),
                request.body_json::<Value>().unwrap(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(writes.len(), 3);
    assert_eq!(
        writes[0].1,
        serde_json::json!({"name":"minimal","tiles":[]})
    );
    assert_eq!(writes[1].1, update);
    assert_eq!(
        writes[2].1,
        serde_json::json!({"name":"minimal","tiles":[]})
    );
}

#[tokio::test]
async fn clickstack_alert_and_webhook_all_nine_routes_preserve_bodies_and_auth() {
    let file_flag = "--file";
    let mock = MockServer::start().await;
    let alerts = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/alerts";
    let webhooks = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/webhooks";
    for (method_name, route, result) in [
        ("GET", alerts.to_owned(), serde_json::json!([{}])),
        (
            "GET",
            format!("{alerts}/eeeeeeeeeeeeeeeeeeee0001"),
            serde_json::json!({}),
        ),
        (
            "POST",
            alerts.to_owned(),
            serde_json::json!({"id":"alert-created"}),
        ),
        (
            "PUT",
            format!("{alerts}/eeeeeeeeeeeeeeeeeeee0002"),
            serde_json::json!({"id":"eeeeeeeeeeeeeeeeeeee0002"}),
        ),
        (
            "GET",
            webhooks.to_owned(),
            serde_json::json!([{"service":"generic"}]),
        ),
        (
            "POST",
            webhooks.to_owned(),
            serde_json::json!({"service":"generic","id":"hook-created"}),
        ),
        (
            "PUT",
            format!("{webhooks}/ffffffffffffffffffff0002"),
            serde_json::json!({"service":"generic","id":"ffffffffffffffffffff0002"}),
        ),
    ] {
        Mock::given(method(method_name))
            .and(path(route))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"result":result})),
            )
            .expect(1)
            .mount(&mock)
            .await;
    }
    for route in [
        format!("{alerts}/eeeeeeeeeeeeeeeeeeee0003"),
        format!("{webhooks}/ffffffffffffffffffff0003"),
    ] {
        Mock::given(method("DELETE"))
            .and(path(route))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(serde_json::json!({"status":200})),
            )
            .expect(1)
            .mount(&mock)
            .await;
    }

    let alert = serde_json::json!({
        "source":"tile", "dashboardId":"dddddddddddddddddddd0004", "tileId":"tile-1", "groupBy":"service",
        "threshold":10.0, "thresholdMax":20.0, "interval":"30s", "thresholdType":"between",
        "scheduleOffsetMinutes":0, "scheduleStartAt":"2026-09-05T10:00:00Z",
        "channel":{"type":"webhook","webhookId":"ffffffffffffffffffff0004","webhookService":"pagerduty_api",
            "slackChannelId":"C123","severity":"critical"},
        "channels":[
            {"type":"webhook","webhookId":"ffffffffffffffffffff0004","webhookService":"pagerduty_api","severity":"warning"},
            {"type":"email","emailRecipients":["ops@example.com"]}
        ],
        "name":"Latency", "message":"Slow", "note":"Runbook", "numConsecutiveWindows":3
    });
    let webhook = serde_json::json!({
        "name":"Receiver", "service":"generic", "url":"https://example.com/hook",
        "description":"Production", "body":"{\"title\":\"{{title}}\"}",
        "headers":{"Authorization":"Bearer secret"}, "queryParams":{"team":"ops"}
    });
    let directory = tempfile::tempdir().unwrap();
    let alert_file = directory.path().join("alert.json");
    let webhook_file = directory.path().join("webhook.json");
    std::fs::write(&alert_file, alert.to_string()).unwrap();
    std::fs::write(&webhook_file, webhook.to_string()).unwrap();
    let alert_path = alert_file.to_str().unwrap();
    let webhook_path = webhook_file.to_str().unwrap();
    let alert_stdin = alert.to_string();
    let webhook_stdin = webhook.to_string();
    let commands: Vec<(Vec<&str>, Option<&str>)> = vec![
        (
            vec![
                "clickstack",
                "alert",
                "list",
                "--clickhouse",
                SVC,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "alert",
                "get",
                "--clickhouse",
                SVC,
                "--alert",
                "eeeeeeeeeeeeeeeeeeee0001",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "alert",
                "create",
                "--clickhouse",
                SVC,
                file_flag,
                alert_path,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "alert",
                "update",
                "--clickhouse",
                SVC,
                "--alert",
                "eeeeeeeeeeeeeeeeeeee0002",
                file_flag,
                "-",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            Some(alert_stdin.as_str()),
        ),
        (
            vec![
                "clickstack",
                "alert",
                "delete",
                "--clickhouse",
                SVC,
                "--alert",
                "eeeeeeeeeeeeeeeeeeee0003",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "webhook",
                "list",
                "--clickhouse",
                SVC,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "webhook",
                "create",
                "--clickhouse",
                SVC,
                file_flag,
                webhook_path,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
        (
            vec![
                "clickstack",
                "webhook",
                "update",
                "--clickhouse",
                SVC,
                "--webhook",
                "ffffffffffffffffffff0002",
                file_flag,
                "-",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            Some(webhook_stdin.as_str()),
        ),
        (
            vec![
                "clickstack",
                "webhook",
                "delete",
                "--clickhouse",
                SVC,
                "--webhook",
                "ffffffffffffffffffff0003",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
        ),
    ];
    for (args, stdin) in commands {
        let output = invoke_clickstack_cli(&mock, &args, stdin, true);
        assert_success(&output);
        let printed = serde_json::from_slice::<Value>(&output.stdout).unwrap();
        if args[2] == "delete" {
            assert_eq!(printed, serde_json::json!({"deleted": args[6]}), "{args:?}");
        }
    }
    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 9);
    assert!(requests.iter().all(|request| {
        request
            .headers
            .get("authorization")
            .unwrap()
            .to_str()
            .unwrap()
            .starts_with("Basic ")
    }));
    let bodies = requests
        .iter()
        .filter(|request| {
            matches!(
                request.method,
                wiremock::http::Method::POST | wiremock::http::Method::PUT
            )
        })
        .map(|request| request.body_json::<Value>().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(bodies, vec![alert.clone(), alert, webhook.clone(), webhook]);
}

#[tokio::test]
async fn clickstack_webhook_validate_posts_full_body_and_reports_results() {
    let route = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/webhooks/validate";
    let body = serde_json::json!({
        "name":"Receiver", "service":"generic", "url":"https://example.com/hook",
        "description":"Production", "body":"{\"title\":\"{{title}}\"}",
        "headers":{"Authorization":"Bearer secret"}, "queryParams":{"team":"ops"}
    });
    let stdin = body.to_string();
    for (result, json) in [
        (
            serde_json::json!({"valid":true,"errors":[],"normalized":{
                "name":"Receiver","service":"generic","url":"https://example.com/hook"
            }}),
            true,
        ),
        (
            serde_json::json!({"valid":false,"errors":[{"path":"url","message":"Invalid URL"}],"normalized":null}),
            false,
        ),
    ] {
        let mock = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path(route))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"result":result.clone()})),
            )
            .expect(1)
            .mount(&mock)
            .await;
        let output = invoke_clickstack_cli(
            &mock,
            &[
                "clickstack",
                "webhook",
                "validate",
                "--clickhouse",
                SVC,
                "--file",
                "-",
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            Some(stdin.as_str()),
            json,
        );
        assert_success(&output);
        let requests = mock.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, wiremock::http::Method::POST);
        assert_eq!(requests[0].url.path(), route);
        assert!(
            requests[0]
                .headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with("Basic ")
        );
        assert_eq!(requests[0].body_json::<Value>().unwrap(), body);
        let normalized = result.get("normalized").filter(|value| !value.is_null());
        if json {
            let output: Value = serde_json::from_slice(&output.stdout).unwrap();
            assert_eq!(output.get("valid"), result.get("valid"));
            assert_eq!(output.get("errors"), result.get("errors"));
            assert_eq!(output.get("normalized"), normalized);
        } else {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let valid = result["valid"].as_bool().unwrap();
            assert!(stdout.contains(&valid.to_string()), "{stdout}");
            assert_eq!(stdout.contains("Invalid URL"), !valid, "{stdout}");
            assert_eq!(
                stdout.contains("https://example.com/hook"),
                normalized.is_some(),
                "{stdout}"
            );
        }
    }
}

#[tokio::test]
async fn clickstack_alert_list_filters_and_name_selector_use_display_name() {
    let mock = MockServer::start().await;
    let alerts = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/alerts";
    let alert_list = serde_json::json!({
        "result":[
            {"id":"eeeeeeeeeeeeeeeeeeee0004","displayName":"Checkout errors","name":"Errors hit {{value}}","tags":[]},
            {"id":"alert-2","displayName":"Latency","tags":[]}
        ]
    });
    Mock::given(method("GET"))
        .and(path(alerts))
        .and(|request: &wiremock::Request| {
            let mut pairs: Vec<(String, String)> = request
                .url
                .query_pairs()
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            pairs.sort();
            pairs
                == [
                    ("search", "checkout errors"),
                    ("source", "saved_search"),
                    ("source", "tile"),
                    ("state", "ALERT"),
                    ("tag", "checkout"),
                    ("tag", "prod"),
                ]
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
        })
        .respond_with(ResponseTemplate::new(200).set_body_json(alert_list.clone()))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(alerts))
        .and(query_param("offset", "0"))
        .and(query_param_is_missing("tag"))
        .and(query_param_is_missing("search"))
        .and(query_param_is_missing("source"))
        .and(query_param_is_missing("state"))
        .respond_with(ResponseTemplate::new(200).set_body_json(alert_list))
        .expect(2)
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{alerts}/eeeeeeeeeeeeeeeeeeee0004")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result":{"id":"eeeeeeeeeeeeeeeeeeee0004","displayName":"Checkout errors","tags":[]}
        })))
        .expect(2)
        .mount(&mock)
        .await;

    let output = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "alert",
            "list",
            "--clickhouse",
            SVC,
            "--tag",
            "prod",
            "--tag",
            "checkout",
            "--search",
            "checkout errors",
            "--source",
            "saved_search",
            "--source",
            "tile",
            "--state",
            "ALERT",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        None,
        false,
    );
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Checkout errors"), "{stdout}");
    assert!(!stdout.contains("Errors hit"), "{stdout}");

    for name in ["Checkout errors", "Errors hit {{value}}"] {
        let output = invoke_clickstack_cli(
            &mock,
            &[
                "clickstack",
                "alert",
                "get",
                "--clickhouse",
                SVC,
                "--alert",
                name,
                "--org",
                "a0000000-0000-4000-8000-000000000001",
            ],
            None,
            true,
        );
        assert_success(&output);
        let output: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(output["id"], "eeeeeeeeeeeeeeeeeeee0004");
    }
}

#[tokio::test]
async fn clickstack_alert_silence_and_unsilence_send_the_silence_and_confirm_it() {
    let mock = MockServer::start().await;
    let silenced = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/alerts/eeeeeeeeeeeeeeeeeeee0004/silenced";
    Mock::given(method("POST"))
        .and(path(silenced))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result":{
                "id":"eeeeeeeeeeeeeeeeeeee0004", "displayName":"Checkout errors",
                "silenced":{
                    "at":"2026-11-23T12:00:00Z", "by":"user-1", "until":"2999-01-01T00:00:00Z"
                }
            }
        })))
        .expect(2)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(silenced))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"status":200})))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "alert",
            "silence",
            "--clickhouse",
            SVC,
            "--alert",
            "eeeeeeeeeeeeeeeeeeee0004",
            "--until",
            "2999-01-01T02:00:00+02:00",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        None,
        true,
    );
    assert_success(&output);
    let printed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(printed["id"], "eeeeeeeeeeeeeeeeeeee0004");
    assert_eq!(printed["silenced"]["until"], "2999-01-01T00:00:00Z");
    assert_eq!(printed["silenced"]["by"], "user-1");

    let before = jiff::Timestamp::now().as_second();
    let output = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "alert",
            "silence",
            "--clickhouse",
            SVC,
            "--alert",
            "eeeeeeeeeeeeeeeeeeee0004",
            "--for",
            "2h",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        None,
        false,
    );
    let after = jiff::Timestamp::now().as_second();
    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    for expected in [
        "eeeeeeeeeeeeeeeeeeee0004",
        "Checkout errors",
        "2999-01-01T00:00:00Z",
        "user-1",
    ] {
        assert!(stdout.contains(expected), "{expected}: {stdout}");
    }

    let output = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "alert",
            "unsilence",
            "--clickhouse",
            SVC,
            "--alert",
            "eeeeeeeeeeeeeeeeeeee0004",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        None,
        true,
    );
    assert_success(&output);
    let printed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        printed,
        serde_json::json!({"unsilenced":"eeeeeeeeeeeeeeeeeeee0004"})
    );

    let requests = mock.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(
        requests[0].body_json::<Value>().unwrap(),
        serde_json::json!({"mutedUntil":"2999-01-01T00:00:00Z"})
    );
    let body = requests[1].body_json::<Value>().unwrap();
    assert_eq!(body.as_object().unwrap().len(), 1, "{body}");
    let muted_until = body["mutedUntil"]
        .as_str()
        .unwrap()
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_second();
    let two_hours = 2 * 60 * 60;
    assert!(
        (before + two_hours..=after + two_hours).contains(&muted_until),
        "{body}"
    );
    assert_eq!(requests[2].method, wiremock::http::Method::DELETE);
    assert!(requests[2].body.is_empty());
}

#[tokio::test]
async fn clickstack_app_commands_wire_crud_and_validate() {
    let mock = MockServer::start().await;
    let apps = "/v1/organizations/a0000000-0000-4000-8000-000000000001/services/b0000000-0000-4000-8000-00000000000b/clickstack/apps";
    let app_json = serde_json::json!({
        "id": "999999999999999999990004",
        "name": "Checkout health",
        "isShared": true,
        "versionId": "ver-1",
        "code": "export default function App() { return <div />; }",
        "purpose": "On-call view",
        "canChangeIsShared": true
    });
    let list_response = serde_json::json!({
        "status": 200,
        "result": [{
            "id": "999999999999999999990004",
            "name": "Checkout health",
            "isShared": true,
            "versionId": "ver-1"
        }]
    });
    let create_body = serde_json::json!({
        "name": "Checkout health",
        "code": "export default function App() { return <div />; }",
        "isShared": false,
        "purpose": "On-call view"
    });
    let invalid_validate_body = serde_json::json!({
        "name": "Broken app",
        "code": "export default (",
        "isShared": true,
        "purpose": "Broken view"
    });
    let invalid_errors = serde_json::json!([
        {"path": "code", "message": "Unexpected token"}
    ]);
    let update_body = serde_json::json!({
        "name": "Checkout health",
        "isShared": true,
        "code": "export default function App() { return <main />; }",
        "purpose": "Updated on-call view"
    });

    Mock::given(method("GET"))
        .and(path(apps))
        .and(query_param_is_missing("limit"))
        .and(query_param_is_missing("offset"))
        .and(query_param_is_missing("tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(list_response.clone()))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path(apps))
        .and(query_param("limit", "1000"))
        .and(query_param("offset", "0"))
        .and(query_param_is_missing("tags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(list_response))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path(apps))
        .and(|request: &wiremock::Request| {
            let mut pairs: Vec<(String, String)> = request
                .url
                .query_pairs()
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            pairs.sort();
            pairs
                == [("tags", "checkout"), ("tags", "prod")]
                    .map(|(key, value)| (key.to_owned(), value.to_owned()))
        })
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "result": [{
                "id": "999999999999999999990004",
                "name": "Checkout health",
                "tags": ["checkout", "prod"]
            }]
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path(format!("{apps}/validate")))
        .and(body_json(&create_body))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "result": {
                "valid": true,
                "errors": [],
                "normalized": create_body
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path(format!("{apps}/validate")))
        .and(body_json(&invalid_validate_body))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "result": {
                "valid": false,
                "errors": invalid_errors,
                "normalized": null
            }
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("POST"))
        .and(path(apps))
        .and(body_json(&create_body))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "result": app_json
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("GET"))
        .and(path(format!("{apps}/999999999999999999990004")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "result": app_json
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("PUT"))
        .and(path(format!("{apps}/999999999999999999990004")))
        .and(body_json(&update_body))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "result": app_json
        })))
        .expect(1)
        .mount(&mock)
        .await;

    Mock::given(method("DELETE"))
        .and(path(format!("{apps}/999999999999999999990004")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "req-1"
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let list_out = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "app",
            "list",
            "--clickhouse",
            SVC,
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        None,
        true,
    );
    assert_success(&list_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&list_out.stdout).unwrap()[0]["id"],
        "999999999999999999990004"
    );

    let filtered_out = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "app",
            "list",
            "--clickhouse",
            SVC,
            "--tag",
            "prod",
            "--tag",
            "checkout",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        None,
        true,
    );
    assert_success(&filtered_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&filtered_out.stdout).unwrap()[0]["tags"],
        serde_json::json!(["checkout", "prod"])
    );

    let create_stdin = create_body.to_string();
    let validate_out = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "app",
            "validate",
            "--clickhouse",
            SVC,
            "--file",
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        Some(create_stdin.as_str()),
        true,
    );
    assert_success(&validate_out);
    let validate_json: Value = serde_json::from_slice(&validate_out.stdout).unwrap();
    assert_eq!(validate_json["valid"], true);
    assert_eq!(validate_json["errors"], serde_json::json!([]));

    let invalid_validate_stdin = invalid_validate_body.to_string();
    let invalid_validate_out = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "app",
            "validate",
            "--clickhouse",
            SVC,
            "--file",
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        Some(invalid_validate_stdin.as_str()),
        true,
    );
    assert_success(&invalid_validate_out);
    let invalid_validate_json: Value =
        serde_json::from_slice(&invalid_validate_out.stdout).unwrap();
    assert_eq!(invalid_validate_json["valid"], false);
    assert_eq!(invalid_validate_json["errors"], invalid_errors);

    let create_out = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "app",
            "create",
            "--clickhouse",
            SVC,
            "--file",
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        Some(create_stdin.as_str()),
        true,
    );
    assert_success(&create_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&create_out.stdout).unwrap()["id"],
        "999999999999999999990004"
    );

    let get_out = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "app",
            "get",
            "--clickhouse",
            SVC,
            "--app",
            "Checkout health",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        None,
        true,
    );
    assert_success(&get_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&get_out.stdout).unwrap()["id"],
        "999999999999999999990004"
    );

    let update_stdin = update_body.to_string();
    let update_out = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "app",
            "update",
            "--clickhouse",
            SVC,
            "--app",
            "999999999999999999990004",
            "--file",
            "-",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        Some(update_stdin.as_str()),
        true,
    );
    assert_success(&update_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&update_out.stdout).unwrap()["id"],
        "999999999999999999990004"
    );

    let delete_out = invoke_clickstack_cli(
        &mock,
        &[
            "clickstack",
            "app",
            "delete",
            "--clickhouse",
            SVC,
            "--app",
            "999999999999999999990004",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
        ],
        None,
        true,
    );
    assert_success(&delete_out);
    assert_eq!(
        serde_json::from_slice::<Value>(&delete_out.stdout).unwrap(),
        serde_json::json!({"deleted": "999999999999999999990004"})
    );
}

#[tokio::test]
async fn clickstack_commands_use_the_pinned_service_and_resolve_a_child_by_name() {
    const ORG: &str = "a0000000-0000-4000-8000-000000000001";
    const DASHBOARD: &str = "65f5e4a3b9e77c001a567890";
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{ORG}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": ORG, "name": "acme"}
        })))
        .mount(&mock)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("/v1/organizations/{ORG}/services/{SVC}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": {"id": SVC, "name": "observability"}
        })))
        .mount(&mock)
        .await;
    let dashboards = format!("/v1/organizations/{ORG}/services/{SVC}/clickstack/dashboards");
    Mock::given(method("GET"))
        .and(path(dashboards.clone()))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "result": [{"id": DASHBOARD, "name": "Checkout"}]
        })))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("DELETE"))
        .and(path(format!("{dashboards}/{DASHBOARD}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"status": 200})))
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

    assert_success(&run(&["use", "--org", ORG, "--clickhouse", SVC]));
    // A named child delete may take its service from the pin.
    let deleted = run(&[
        "clickstack",
        "dashboard",
        "delete",
        "--dashboard",
        "Checkout",
    ]);
    assert_success(&deleted);
    assert_eq!(
        serde_json::from_slice::<Value>(&deleted.stdout).unwrap(),
        serde_json::json!({"deleted": DASHBOARD})
    );
    let stderr = String::from_utf8_lossy(&deleted.stderr);
    assert!(stderr.contains(SVC), "{stderr}");
    assert!(stderr.contains("context.json"), "{stderr}");
}
