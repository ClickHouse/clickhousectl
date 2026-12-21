use clickhouse_cloud_api::models::*;
use wiremock::matchers::{
    basic_auth, body_partial_json, method, path, query_param, query_param_is_missing,
};
use wiremock::{Mock, ResponseTemplate};

use crate::{ok_empty, ok_json, setup};

#[tokio::test]
async fn list_postgres_logs_with_filters() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/logs"))
        .and(query_param("from_date", "2026-08-01T00:00:00Z"))
        .and(query_param("to_date", "2026-08-02T00:00:00Z"))
        .and(query_param("body_contains", "checkpoint"))
        .and(query_param("severity", "LOG"))
        .and(query_param("sort_order", "asc"))
        .and(query_param("limit", "100"))
        .and(query_param("offset", "20"))
        .respond_with(ok_json(serde_json::json!([{
            "timestamp": "2026-08-01T12:00:00Z",
            "severity": "LOG",
            "body": "checkpoint complete"
        }])))
        .mount(&s)
        .await;

    let logs = c
        .postgres_logs_get_list(
            "org-1",
            "pg-1",
            "2026-08-01T00:00:00Z",
            "2026-08-02T00:00:00Z",
            Some("checkpoint"),
            Some(&PostgresLogsGetListSeverity::Log),
            Some(&PostgresLogsGetListSortorder::Asc),
            Some(100),
            Some(20),
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].body.as_deref(), Some("checkpoint complete"));
}

#[tokio::test]
async fn list_slow_query_patterns_with_typed_sorting() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/slowQueryPatterns",
        ))
        .and(query_param("from_date", "2026-08-01T00:00:00Z"))
        .and(query_param("to_date", "2026-08-02T00:00:00Z"))
        .and(query_param("db_name", "analytics"))
        .and(query_param("db_user", "reporter"))
        .and(query_param("db_operation", "SELECT"))
        .and(query_param("app", "dashboard"))
        .and(query_param("sort_by", "p95_duration"))
        .and(query_param("sort_order", "asc"))
        .and(query_param("limit", "100"))
        .and(query_param("offset", "20"))
        .respond_with(ok_json(serde_json::json!([])))
        .mount(&s)
        .await;

    let patterns = c
        .slow_query_patterns_get_list(
            "org-1",
            "pg-1",
            "2026-08-01T00:00:00Z",
            "2026-08-02T00:00:00Z",
            Some("analytics"),
            Some("reporter"),
            Some("SELECT"),
            Some("dashboard"),
            Some(&SlowQueryPatternsGetListSortby::P95_duration),
            Some(&SlowQueryPatternsGetListSortorder::Asc),
            Some(100),
            Some(20),
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert!(patterns.is_empty());
}

fn blocking_query_json() -> serde_json::Value {
    serde_json::json!({
        "database": "app",
        "blockedQueryId": "-123456789",
        "blockedQuery": "UPDATE accounts SET balance = $1 WHERE id = $2",
        "blockedUsers": ["writer"],
        "blockedApps": ["billing"],
        "blockedPids": [4242, 4243],
        "lockType": "transactionid",
        "blockedMode": "ShareLock",
        "blockingDatabase": "app",
        "blockingQueryId": "987654321",
        "blockingQuery": "UPDATE accounts SET balance = $1 WHERE id = $2",
        "blockingUsers": ["batch"],
        "blockingApps": [],
        "blockingPids": [17],
        "blockingPrepared": false,
        "blockingInternal": false,
        "latestBlockingState": "idle in transaction",
        "latestBlockingXactSeconds": 12.5,
        "latestBlockingBackendType": "client backend",
        "blockingSeenWaiting": false,
        "sessions": 2,
        "samples": 7,
        "longestWaitSeconds": 3.25,
        "lastSeen": "2026-04-22T14:06:00Z"
    })
}

#[tokio::test]
async fn list_postgres_blocking_queries_with_filters() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/blockingQueries",
        ))
        .and(basic_auth("key", "secret"))
        .and(query_param("from_date", "2026-04-22T00:00:00Z"))
        .and(query_param("to_date", "2026-04-23T00:00:00Z"))
        .and(query_param("db_name", "app"))
        .and(query_param("db_user", "writer"))
        .and(query_param("app", "billing"))
        .and(query_param("limit", "100"))
        .and(query_param("offset", "20"))
        .respond_with(ok_json(serde_json::json!([blocking_query_json()])))
        .expect(1)
        .mount(&s)
        .await;

    let groups = c
        .postgres_blocking_queries_get_list(
            "org-1",
            "pg-1",
            "2026-04-22T00:00:00Z",
            "2026-04-23T00:00:00Z",
            Some("app"),
            Some("writer"),
            Some("billing"),
            Some(100),
            Some(20),
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(groups.len(), 1);
    let group = &groups[0];
    assert_eq!(group.database.as_deref(), Some("app"));
    assert_eq!(group.blocked_pids, Some(vec![4242, 4243]));
    assert_eq!(group.blocking_pids, Some(vec![17]));
    assert_eq!(group.blocking_apps, Some(vec![]));
    assert_eq!(group.lock_type.as_deref(), Some("transactionid"));
    assert_eq!(group.blocking_prepared, Some(false));
    assert_eq!(group.latest_blocking_xact_seconds, Some(12.5));
    assert_eq!(group.longest_wait_seconds, Some(3.25));
    assert_eq!(group.sessions, Some(2));
    assert_eq!(group.samples, Some(7));
    assert_eq!(
        group.last_seen,
        Some("2026-04-22T14:06:00Z".parse().unwrap())
    );
    assert_eq!(
        serde_json::to_value(group).unwrap(),
        blocking_query_json(),
        "every spec field round-trips"
    );
}

#[tokio::test]
async fn list_postgres_blocking_queries_sends_only_the_time_window_by_default() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/blockingQueries",
        ))
        .and(query_param("from_date", "2026-04-22T00:00:00Z"))
        .and(query_param("to_date", "2026-04-23T00:00:00Z"))
        .and(query_param_is_missing("db_name"))
        .and(query_param_is_missing("db_user"))
        .and(query_param_is_missing("app"))
        .and(query_param_is_missing("limit"))
        .and(query_param_is_missing("offset"))
        .respond_with(ok_json(serde_json::json!([])))
        .expect(1)
        .mount(&s)
        .await;

    let groups = c
        .postgres_blocking_queries_get_list(
            "org-1",
            "pg-1",
            "2026-04-22T00:00:00Z",
            "2026-04-23T00:00:00Z",
            None,
            None,
            None,
            None,
            None,
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert!(groups.is_empty());
}

#[tokio::test]
async fn create_postgres_service() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path("/v1/organizations/org-1/postgres"))
        .and(body_partial_json(serde_json::json!({"name": "pg-svc", "provider": "aws", "region": "us-east-1", "size": "c6gd.large", "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}})))
        .respond_with(ok_json(serde_json::json!({
            "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "name": "pg-svc",
            "state": "creating",
            "provider": "aws",
            "region": "us-east-1",
            "password": "generated-pw"
        })))
        .mount(&s)
        .await;

    let body = PostgresServicePostRequest {
        name: "pg-svc".to_string(),
        provider: PgProvider::Aws,
        region: "us-east-1".to_string(),
        size: PgSize::C6gd_large,
        standby_count: None,
        pg_bouncer_config: Some(PgBouncerConfig::from([
            ("default_pool_size".into(), "16".into()),
            ("future_parameter".into(), "on".into()),
        ])),
        ha_type: None,
        ip_access_list: None,
        pg_config: None,
        postgres_version: None,
        tags: None,
    };
    let resp = c.postgres_service_create("org-1", &body).await.unwrap();
    let pg = resp.result.unwrap();
    assert_eq!(pg.name.as_deref(), Some("pg-svc"));
    assert_eq!(pg.password.as_deref(), Some("generated-pw"));
}

#[tokio::test]
async fn create_postgres_service_sends_standby_count() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path("/v1/organizations/org-1/postgres"))
        .and(body_partial_json(
            serde_json::json!({"haType": "sync", "standbyCount": 1}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "haType": "sync",
            "standbyCount": 1
        })))
        .expect(1)
        .mount(&s)
        .await;

    let body = PostgresServicePostRequest {
        name: "pg-ha".to_string(),
        provider: PgProvider::Aws,
        region: "us-east-1".to_string(),
        size: PgSize::C6gd_large,
        standby_count: Some(PgStandbyCount::One),
        pg_bouncer_config: None,
        ha_type: Some(PgHaType::Sync),
        ip_access_list: None,
        pg_config: None,
        postgres_version: None,
        tags: None,
    };
    let pg = c
        .postgres_service_create("org-1", &body)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(pg.standby_count, Some(PgStandbyCount::One));
}

#[tokio::test]
async fn postgres_list_and_get_read_standby_count() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres"))
        .respond_with(ok_json(serde_json::json!([
            {"id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee", "standbyCount": 2}
        ])))
        .expect(1)
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/pg-1"))
        .respond_with(ok_json(serde_json::json!({
            "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "standbyCount": 0
        })))
        .expect(1)
        .mount(&s)
        .await;

    let list = c.postgres_service_get_list("org-1").await.unwrap();
    assert_eq!(
        list.result.unwrap()[0].standby_count,
        Some(PgStandbyCount::Two)
    );
    let pg = c.postgres_service_get("org-1", "pg-1").await.unwrap();
    assert_eq!(pg.result.unwrap().standby_count, Some(PgStandbyCount::Zero));
}

#[tokio::test]
async fn update_postgres_service_sends_standby_count() {
    let (s, c) = setup().await;

    Mock::given(method("PATCH"))
        .and(path("/v1/organizations/org-1/postgres/pg-1"))
        .and(wiremock::matchers::body_json(
            serde_json::json!({"standbyCount": 2}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "standbyCount": 2
        })))
        .expect(1)
        .mount(&s)
        .await;

    let body = PostgresServicePatchRequest {
        standby_count: Some(PgStandbyCount::Two),
        ..Default::default()
    };
    let pg = c
        .postgres_service_patch("org-1", "pg-1", &body)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(pg.standby_count, Some(PgStandbyCount::Two));
}

#[tokio::test]
async fn list_postgres_services() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres"))
        .respond_with(ok_json(serde_json::json!([
            {
                "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
                "name": "pg-1",
                "state": "running"
            }
        ])))
        .mount(&s)
        .await;

    let resp = c.postgres_service_get_list("org-1").await.unwrap();
    let services = resp.result.unwrap();
    assert_eq!(services.len(), 1);
    assert_eq!(services[0].name.as_deref(), Some("pg-1"));
}

#[tokio::test]
async fn get_postgres_service() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/pg-1"))
        .respond_with(ok_json(serde_json::json!({
            "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "name": "pg-1",
            "state": "running",
            "connectionString": "postgres://user@host/db"
        })))
        .mount(&s)
        .await;

    let resp = c.postgres_service_get("org-1", "pg-1").await.unwrap();
    let pg = resp.result.unwrap();
    assert_eq!(pg.name.as_deref(), Some("pg-1"));
    assert_eq!(
        pg.connection_string.as_deref(),
        Some("postgres://user@host/db")
    );
}

#[tokio::test]
async fn update_postgres_service() {
    let (s, c) = setup().await;

    Mock::given(method("PATCH"))
        .and(path("/v1/organizations/org-1/postgres/pg-1"))
        .and(body_partial_json(serde_json::json!({"size": "c6gd.large"})))
        .respond_with(ok_json(serde_json::json!({
            "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "name": "pg-1"
        })))
        .mount(&s)
        .await;

    let body = PostgresServicePatchRequest {
        size: Some(PgSize::C6gd_large),
        ..Default::default()
    };
    let resp = c
        .postgres_service_patch("org-1", "pg-1", &body)
        .await
        .unwrap();
    let pg = resp.result.unwrap();
    assert_eq!(pg.name.as_deref(), Some("pg-1"));
}

#[tokio::test]
async fn delete_postgres_service() {
    let (s, c) = setup().await;

    Mock::given(method("DELETE"))
        .and(path("/v1/organizations/org-1/postgres/pg-1"))
        .respond_with(ok_empty())
        .mount(&s)
        .await;

    let resp = c.postgres_service_delete("org-1", "pg-1").await.unwrap();
    assert_eq!(resp.status, Some(200));
}

#[tokio::test]
async fn update_postgres_service_state() {
    let (s, c) = setup().await;

    Mock::given(method("PATCH"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/state"))
        .and(body_partial_json(serde_json::json!({"command": "restart"})))
        .respond_with(ok_json(serde_json::json!({
            "id": "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
            "name": "pg-1",
            "state": "restarting"
        })))
        .mount(&s)
        .await;

    let body = PostgresServiceSetState {
        command: PostgresServiceSetStateCommand::Restart,
    };
    let resp = c
        .postgres_service_patch_state("org-1", "pg-1", &body)
        .await
        .unwrap();
    let pg = resp.result.unwrap();
    assert_eq!(pg.name.as_deref(), Some("pg-1"));
}

#[tokio::test]
async fn set_postgres_password() {
    let (s, c) = setup().await;

    Mock::given(method("PATCH"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/password"))
        .and(body_partial_json(
            serde_json::json!({"password": "new-pg-password"}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "password": "new-pg-password"
        })))
        .mount(&s)
        .await;

    let body = PostgresServiceSetPassword {
        password: "new-pg-password".to_string(),
    };
    let resp = c
        .postgres_service_set_password("org-1", "pg-1", &body)
        .await
        .unwrap();
    let result = resp.result.unwrap();
    assert_eq!(result.password.as_deref(), Some("new-pg-password"));
}

#[tokio::test]
async fn get_postgres_certs() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/caCertificates"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(
                "-----BEGIN CERTIFICATE-----\nMIIC...\n-----END CERTIFICATE-----\n",
            ),
        )
        .mount(&s)
        .await;

    let resp = c.postgres_service_certs_get("org-1", "pg-1").await.unwrap();
    assert!(resp.contains("BEGIN CERTIFICATE"));
}

#[tokio::test]
async fn get_postgres_config() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/config"))
        .respond_with(ok_json(serde_json::json!({
            "pgConfig": {
                "max_connections": 100
            },
            "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}
        })))
        .mount(&s)
        .await;

    let resp = c
        .postgres_instance_config_get("org-1", "pg-1")
        .await
        .unwrap();
    let config = resp.result.unwrap();
    assert_eq!(
        config.pg_bouncer_config.as_ref().unwrap()["default_pool_size"],
        "16"
    );
    assert_eq!(
        config.pg_bouncer_config.as_ref().unwrap()["future_parameter"],
        "on"
    );
    assert_eq!(
        config
            .pg_config
            .expect("pgConfig in response")
            .max_connections,
        Some(serde_json::json!(100))
    );
}

#[tokio::test]
async fn replace_postgres_config() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/config"))
        .and(body_partial_json(
            serde_json::json!({"pgConfig": {"max_connections": 200}, "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "message": "Configuration updated",
            "pgConfig": { "max_connections": 200 },
            "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}
        })))
        .mount(&s)
        .await;

    let body = PostgresInstanceConfig {
        pg_config: PgConfig {
            max_connections: Some(serde_json::json!(200)),
            ..Default::default()
        },
        pg_bouncer_config: PgBouncerConfig::from([
            ("default_pool_size".into(), "16".into()),
            ("future_parameter".into(), "on".into()),
        ]),
    };
    let resp = c
        .postgres_instance_config_post("org-1", "pg-1", &body)
        .await
        .unwrap();
    let result = resp.result.unwrap();
    assert_eq!(
        result.pg_bouncer_config.as_ref().unwrap()["default_pool_size"],
        "16"
    );
    assert_eq!(
        result.pg_bouncer_config.as_ref().unwrap()["future_parameter"],
        "on"
    );
    assert_eq!(result.message, Some("Configuration updated".to_string()));
    assert_eq!(
        result
            .pg_config
            .expect("pgConfig in response")
            .max_connections,
        Some(serde_json::json!(200))
    );
}

#[tokio::test]
async fn patch_postgres_config() {
    let (s, c) = setup().await;

    Mock::given(method("PATCH"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/config"))
        .and(body_partial_json(
            serde_json::json!({"pgConfig": {"max_connections": 150}, "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "message": "OK",
            "pgConfig": { "max_connections": 150 },
            "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}
        })))
        .mount(&s)
        .await;

    let body = PostgresInstanceConfig {
        pg_config: PgConfig {
            max_connections: Some(serde_json::json!(150)),
            ..Default::default()
        },
        pg_bouncer_config: PgBouncerConfig::from([
            ("default_pool_size".into(), "16".into()),
            ("future_parameter".into(), "on".into()),
        ]),
    };
    let resp = c
        .postgres_instance_config_patch("org-1", "pg-1", &body)
        .await
        .unwrap();
    let result = resp.result.unwrap();
    assert_eq!(
        result.pg_bouncer_config.as_ref().unwrap()["default_pool_size"],
        "16"
    );
    assert_eq!(
        result.pg_bouncer_config.as_ref().unwrap()["future_parameter"],
        "on"
    );
    assert_eq!(
        result
            .pg_config
            .expect("pgConfig in response")
            .max_connections,
        Some(serde_json::json!(150))
    );
}

#[tokio::test]
async fn create_postgres_read_replica() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/readReplica"))
        .and(body_partial_json(
            serde_json::json!({"name": "pg-1-replica", "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "bbbbbbbb-cccc-dddd-eeee-ffffffffffff",
            "name": "pg-1-replica",
            "isPrimary": false
        })))
        .mount(&s)
        .await;

    let body = PostgresServiceReadReplicaRequest {
        name: "pg-1-replica".to_string(),
        pg_bouncer_config: Some(PgBouncerConfig::from([
            ("default_pool_size".into(), "16".into()),
            ("future_parameter".into(), "on".into()),
        ])),
        pg_config: None,
        tags: None,
    };
    let resp = c
        .postgres_instance_create_read_replica("org-1", "pg-1", &body)
        .await
        .unwrap();
    let pg = resp.result.unwrap();
    assert_eq!(pg.is_primary, Some(false));
}

#[tokio::test]
async fn restore_postgres_service() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/restoredService",
        ))
        .and(body_partial_json(
            serde_json::json!({"name": "pg-1-restored", "pgBouncerConfig": {"default_pool_size": "16", "future_parameter": "on"}}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "cccccccc-dddd-eeee-ffff-000000000000",
            "name": "pg-1-restored",
            "state": "creating"
        })))
        .mount(&s)
        .await;

    let body = PostgresServiceRestoreRequest {
        name: "pg-1-restored".to_string(),
        pg_bouncer_config: Some(PgBouncerConfig::from([
            ("default_pool_size".into(), "16".into()),
            ("future_parameter".into(), "on".into()),
        ])),
        restore_target: jiff::Timestamp::now(),
        pg_config: None,
        tags: None,
    };
    let resp = c
        .postgres_instance_restore("org-1", "pg-1", &body)
        .await
        .unwrap();
    let pg = resp.result.unwrap();
    assert_eq!(pg.name.as_deref(), Some("pg-1-restored"));
}

#[tokio::test]
async fn postgres_instance_prometheus_get_returns_metrics() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/prometheus"))
        .respond_with(ResponseTemplate::new(200).set_body_string("# HELP pg_metric\npg_metric 7\n"))
        .mount(&s)
        .await;

    let resp = c
        .postgres_instance_prometheus_get("org-1", "pg-1")
        .await
        .unwrap();
    assert!(resp.contains("pg_metric"));
}

#[tokio::test]
async fn postgres_org_prometheus_get_returns_metrics() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/prometheus"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string("# HELP pg_org_metric\npg_org_metric 3\n"),
        )
        .mount(&s)
        .await;

    let resp = c.postgres_org_prometheus_get("org-1").await.unwrap();
    assert!(resp.contains("pg_org_metric"));
}

#[tokio::test]
async fn postgres_service_backup_get_list_encodes_cursor_and_reads_envelope_pagination() {
    for (cursor, limit) in [
        (None, None),
        (Some("next+/=&? page"), None),
        (None, Some(25)),
        (Some("next+/=&? page"), Some(25)),
    ] {
        let (server, client) = setup().await;
        let backups = serde_json::json!([
            {
                "key": "basebackups_005/000000010000000000000002_backup_stop_sentinel.json",
                "lastModified": "2026-03-31T18:17:37Z"
            }
        ]);
        Mock::given(method("GET"))
            .and(path("/v1/organizations/org-1/postgres/pg-1/backups"))
            .and(basic_auth("key", "secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "status": 200,
                "requestId": "req-test",
                "result": backups,
                "limit": 25,
                "totalCount": 2,
                "nextCursor": "another-page"
            })))
            .expect(1)
            .mount(&server)
            .await;
        let response = client
            .postgres_service_backup_get_list("org-1", "pg-1", cursor, limit)
            .await
            .unwrap();
        assert_eq!(response.limit, Some(25));
        assert_eq!(response.total_count, Some(2));
        assert_eq!(response.next_cursor.as_deref(), Some("another-page"));
        let result = response.result.unwrap();
        assert_eq!(
            result[0].key.as_deref(),
            Some("basebackups_005/000000010000000000000002_backup_stop_sentinel.json")
        );
        assert_eq!(
            result[0].last_modified,
            Some("2026-03-31T18:17:37Z".parse::<jiff::Timestamp>().unwrap())
        );
        let requests = server.received_requests().await.unwrap();
        let query: std::collections::HashMap<_, _> =
            requests[0].url.query_pairs().into_owned().collect();
        let mut expected = std::collections::HashMap::new();
        if let Some(cursor) = cursor {
            expected.insert("cursor".to_owned(), cursor.to_owned());
        }
        if let Some(limit) = limit {
            expected.insert("limit".to_owned(), limit.to_string());
        }
        assert_eq!(query, expected);
        if cursor.is_none() && limit.is_none() {
            assert!(requests[0].url.query().is_none());
        }
        assert!(requests[0].body.is_empty());
    }
}

#[tokio::test]
async fn postgres_service_backup_get_list_last_page_has_null_next_cursor() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations/org/postgres/pg/backups"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "req-test",
            "result": [],
            "limit": 100,
            "totalCount": 0,
            "nextCursor": null
        })))
        .expect(1)
        .mount(&server)
        .await;
    let response = client
        .postgres_service_backup_get_list("org", "pg", None, None)
        .await
        .unwrap();
    assert_eq!(response.result, Some(vec![]));
    assert_eq!(response.next_cursor, None);
    assert_eq!(response.total_count, Some(0));
}

#[tokio::test]
async fn postgres_service_backup_get_list_propagates_api_errors() {
    for (status, body, expected_message) in [
        (
            404,
            serde_json::json!({"status": 404, "error": "Postgres service not found"}).to_string(),
            "Postgres service not found",
        ),
        (500, "upstream failed".to_owned(), "upstream failed"),
    ] {
        let (server, client) = setup().await;
        Mock::given(method("GET"))
            .and(path("/v1/organizations/org/postgres/pg/backups"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .expect(1)
            .mount(&server)
            .await;
        let error = client
            .postgres_service_backup_get_list("org", "pg", None, None)
            .await
            .unwrap_err();
        assert!(
            matches!(error, clickhouse_cloud_api::Error::Api { status: actual_status, ref message } if actual_status == status && message == expected_message),
            "unexpected error: {error:?}"
        );
    }
}

fn private_endpoint_json() -> serde_json::Value {
    serde_json::json!({
        "state": "available",
        "endpointServiceName": "com.amazonaws.vpce.us-east-1.vpce-svc-0123456789abcdef0",
        "endpointServiceId": "vpce-svc-0123456789abcdef0",
        "privateHostname": "pg-1.private.example",
        "ipAddressType": "dual",
        "ports": [{"port": 5432, "targetPort": 5432}],
        "supportedRegions": ["us-west-2"],
        "allowedVpcEndpoints": [
            {"vpcEndpointId": "vpce-0123456789abcdef0", "description": "Production VPC"}
        ]
    })
}

#[tokio::test]
async fn get_postgres_private_endpoint() {
    let (s, c) = setup().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/privateEndpoint",
        ))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(private_endpoint_json()))
        .expect(1)
        .mount(&s)
        .await;

    let endpoint = c
        .postgres_private_endpoint_get("org-1", "pg-1")
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(endpoint.state.as_deref(), Some("available"));
    assert_eq!(
        endpoint.endpoint_service_name.as_deref(),
        Some("com.amazonaws.vpce.us-east-1.vpce-svc-0123456789abcdef0")
    );
    assert_eq!(
        endpoint.ports,
        Some(vec![PostgresPrivateEndpointPort {
            port: Some(5432),
            target_port: Some(5432),
        }])
    );
    assert_eq!(endpoint.supported_regions, Some(vec!["us-west-2".into()]));
    assert_eq!(
        endpoint.allowed_vpc_endpoints,
        Some(vec![PostgresPrivateEndpointVpcEndpointResponse {
            vpc_endpoint_id: Some("vpce-0123456789abcdef0".into()),
            description: Some("Production VPC".into()),
        }])
    );
}

#[tokio::test]
async fn get_postgres_private_endpoint_not_created_is_a_404() {
    let (s, c) = setup().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/privateEndpoint",
        ))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404, "error": "Private endpoint not found"
        })))
        .mount(&s)
        .await;

    let error = c
        .postgres_private_endpoint_get("org-1", "pg-1")
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        clickhouse_cloud_api::Error::Api { status: 404, .. }
    ));
}

#[tokio::test]
async fn create_postgres_private_endpoint() {
    let (s, c) = setup().await;
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/privateEndpoint",
        ))
        .and(body_partial_json(serde_json::json!({
            "supportedRegions": ["us-west-2"]
        })))
        .respond_with(ok_json(serde_json::json!({
                "state": "creating",
            "ipAddressType": "dual",
            "ports": [],
            "supportedRegions": ["us-west-2"],
            "allowedVpcEndpoints": []
        })))
        .expect(1)
        .mount(&s)
        .await;

    let endpoint = c
        .postgres_private_endpoint_post(
            "org-1",
            "pg-1",
            &PostgresPrivateEndpointPostRequest {
                supported_regions: Some(vec!["us-west-2".into()]),
            },
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(endpoint.state.as_deref(), Some("creating"));
    assert_eq!(endpoint.endpoint_service_name, None);
}

#[tokio::test]
async fn create_postgres_private_endpoint_without_regions_sends_an_empty_object() {
    let (s, c) = setup().await;
    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/privateEndpoint",
        ))
        .respond_with(ok_json(serde_json::json!({"state": "creating"})))
        .expect(1)
        .mount(&s)
        .await;

    c.postgres_private_endpoint_post(
        "org-1",
        "pg-1",
        &PostgresPrivateEndpointPostRequest::default(),
    )
    .await
    .unwrap();
    let requests = s.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(body, serde_json::json!({}));
}

#[tokio::test]
async fn patch_postgres_private_endpoint() {
    let (s, c) = setup().await;
    Mock::given(method("PATCH"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/privateEndpoint",
        ))
        .respond_with(ok_json(private_endpoint_json()))
        .expect(1)
        .mount(&s)
        .await;

    let endpoint = c
        .postgres_private_endpoint_patch(
            "org-1",
            "pg-1",
            &PostgresPrivateEndpointPatchRequest {
                allowed_vpc_endpoints: Some(vec![PostgresPrivateEndpointVpcEndpoint {
                    vpc_endpoint_id: "vpce-0123456789abcdef0".into(),
                    description: Some("Production VPC".into()),
                }]),
                supported_regions: None,
            },
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(endpoint.state.as_deref(), Some("available"));
    let requests = s.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&requests[0].body).unwrap();
    assert_eq!(
        body,
        serde_json::json!({
            "allowedVpcEndpoints": [
                {"vpcEndpointId": "vpce-0123456789abcdef0", "description": "Production VPC"}
            ]
        })
    );
}

#[tokio::test]
async fn delete_postgres_private_endpoint() {
    let (s, c) = setup().await;
    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/postgres/pg-1/privateEndpoint",
        ))
        .respond_with(ok_empty())
        .expect(1)
        .mount(&s)
        .await;

    let resp = c
        .postgres_private_endpoint_delete("org-1", "pg-1")
        .await
        .unwrap();
    assert_eq!(resp.status, Some(200));
    assert_eq!(resp.result, None);
}

fn data_api_json() -> serde_json::Value {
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
async fn get_postgres_data_api() {
    let (s, c) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/dataApi"))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(data_api_json()))
        .expect(1)
        .mount(&s)
        .await;

    let data_api = c
        .postgres_data_api_get("org-1", "pg-1")
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(data_api.state.as_deref(), Some("ready"));
    assert_eq!(data_api.database.as_deref(), Some("app"));
    assert_eq!(
        data_api.url.as_deref(),
        Some("https://pg1a2b3c4d.dataapi.c0.us-west-2.aws.pg.clickhouse.cloud/app/rest/v1")
    );
    assert_eq!(
        data_api.keys_url.as_deref(),
        Some("https://auth.example.com/.well-known/jwks.json")
    );
    assert_eq!(
        data_api.issuer.as_deref(),
        Some("https://auth.example.com/")
    );
    assert_eq!(data_api.audience.as_deref(), Some("my-app"));
    assert_eq!(data_api.role_claim.as_deref(), Some(".role"));
    assert_eq!(
        data_api.created_at,
        Some("2026-11-23T10:00:00Z".parse().unwrap())
    );
}

#[tokio::test]
async fn get_postgres_data_api_off_is_a_404() {
    let (s, c) = setup().await;
    Mock::given(method("GET"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/dataApi"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "Data API is not enabled"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let error = c.postgres_data_api_get("org-1", "pg-1").await.unwrap_err();
    assert!(matches!(
        error,
        clickhouse_cloud_api::Error::Api { status: 404, .. }
    ));
}

#[tokio::test]
async fn create_postgres_data_api() {
    let (s, c) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/dataApi"))
        .and(basic_auth("key", "secret"))
        .and(wiremock::matchers::body_json(serde_json::json!({
            "database": "app",
            "keysUrl": "https://auth.example.com/.well-known/jwks.json",
            "issuer": "https://auth.example.com/",
            "audience": "my-app",
            "roleClaim": ".app.role"
        })))
        .respond_with(ok_json(serde_json::json!({
            "state": "provisioning",
            "database": "app",
            "url": "https://pg1a2b3c4d.dataapi.c0.us-west-2.aws.pg.clickhouse.cloud/app/rest/v1",
            "keysUrl": "https://auth.example.com/.well-known/jwks.json",
            "issuer": "https://auth.example.com/",
            "audience": "my-app",
            "roleClaim": ".app.role",
            "createdAt": "2026-11-23T10:00:00Z"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let data_api = c
        .postgres_data_api_post(
            "org-1",
            "pg-1",
            &PostgresDataApiPostRequest {
                database: "app".into(),
                keys_url: "https://auth.example.com/.well-known/jwks.json".into(),
                issuer: "https://auth.example.com/".into(),
                audience: Some("my-app".into()),
                role_claim: Some(".app.role".into()),
            },
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(data_api.state.as_deref(), Some("provisioning"));
    assert_eq!(data_api.database.as_deref(), Some("app"));
    assert_eq!(data_api.role_claim.as_deref(), Some(".app.role"));
}

#[tokio::test]
async fn create_postgres_data_api_conflict_is_a_409() {
    let (s, c) = setup().await;
    Mock::given(method("POST"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/dataApi"))
        .respond_with(ResponseTemplate::new(409).set_body_json(serde_json::json!({
            "status": 409,
            "error": "Data API is already enabled for another database"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let error = c
        .postgres_data_api_post(
            "org-1",
            "pg-1",
            &PostgresDataApiPostRequest {
                database: "other".into(),
                keys_url: "https://auth.example.com/.well-known/jwks.json".into(),
                issuer: "https://auth.example.com/".into(),
                audience: None,
                role_claim: None,
            },
        )
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        clickhouse_cloud_api::Error::Api {
            status: 409,
            ref message,
        } if message == "Data API is already enabled for another database"
    ));
}

#[tokio::test]
async fn patch_postgres_data_api() {
    let (s, c) = setup().await;
    Mock::given(method("PATCH"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/dataApi"))
        .and(basic_auth("key", "secret"))
        .and(wiremock::matchers::body_json(serde_json::json!({
            "issuer": "https://new-auth.example.com/",
            "audience": ""
        })))
        .respond_with(ok_json(serde_json::json!({
            "state": "provisioning",
            "database": "app",
            "url": "https://pg1a2b3c4d.dataapi.c0.us-west-2.aws.pg.clickhouse.cloud/app/rest/v1",
            "keysUrl": "https://auth.example.com/.well-known/jwks.json",
            "issuer": "https://new-auth.example.com/",
            "roleClaim": ".role",
            "createdAt": "2026-11-23T10:00:00Z"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let data_api = c
        .postgres_data_api_patch(
            "org-1",
            "pg-1",
            &PostgresDataApiPatchRequest {
                issuer: Some("https://new-auth.example.com/".into()),
                audience: Some(String::new()),
                ..Default::default()
            },
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(data_api.state.as_deref(), Some("provisioning"));
    assert_eq!(
        data_api.issuer.as_deref(),
        Some("https://new-auth.example.com/")
    );
    assert_eq!(data_api.audience, None);
}

#[tokio::test]
async fn delete_postgres_data_api() {
    let (s, c) = setup().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/dataApi"))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_empty())
        .expect(1)
        .mount(&s)
        .await;

    let resp = c.postgres_data_api_delete("org-1", "pg-1").await.unwrap();
    assert_eq!(resp.status, Some(200));
    assert_eq!(resp.result, None);
}

#[tokio::test]
async fn delete_postgres_data_api_not_found_is_a_404() {
    let (s, c) = setup().await;
    Mock::given(method("DELETE"))
        .and(path("/v1/organizations/org-1/postgres/pg-1/dataApi"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "status": 404,
            "error": "Postgres service not found"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let error = c
        .postgres_data_api_delete("org-1", "pg-1")
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        clickhouse_cloud_api::Error::Api { status: 404, .. }
    ));
}

const PG_JWT_PROVIDERS: &str = "/v1/organizations/org-1/postgres/pg-1/jwtProviders";
const PG_JWT_PROVIDER_ID: &str = "964f3abc-1baa-8a56-9631-81503e5de265";

fn pg_jwt_provider_json() -> serde_json::Value {
    serde_json::json!({
        "id": PG_JWT_PROVIDER_ID,
        "issuer": "https://auth.example.com",
        "audience": "pg-1",
        "jwksUrl": "https://auth.example.com/.well-known/jwks.json",
        "subjects": {"service-account-1": "app_role"},
        "createdAt": "2026-03-26T20:51:16Z"
    })
}

#[tokio::test]
async fn postgres_jwt_provider_post_sends_minimal_and_maximal_bodies() {
    let minimal = serde_json::json!({
        "issuer": "https://auth.example.com",
        "audience": "pg-1",
        "jwksUrl": "https://auth.example.com/.well-known/jwks.json"
    });
    let mut maximal = minimal.clone();
    maximal["subjects"] = serde_json::json!({"service-account-1": "app_role"});
    for body in [minimal, maximal] {
        let (server, client) = setup().await;
        let request: PostgresJwtProviderPostRequest = serde_json::from_value(body.clone()).unwrap();
        Mock::given(method("POST"))
            .and(path(PG_JWT_PROVIDERS))
            .and(basic_auth("key", "secret"))
            .and(wiremock::matchers::body_json(body.clone()))
            .respond_with(ok_json(pg_jwt_provider_json()))
            .expect(1)
            .mount(&server)
            .await;
        let created = client
            .postgres_jwt_provider_post("org-1", "pg-1", &request)
            .await
            .unwrap()
            .result
            .unwrap();
        assert_eq!(created.id.unwrap().to_string(), PG_JWT_PROVIDER_ID);
        assert_eq!(
            serde_json::to_value(created).unwrap(),
            pg_jwt_provider_json()
        );
    }
}

#[tokio::test]
async fn postgres_jwt_provider_patch_sends_minimal_maximal_and_null_subjects_bodies() {
    let subjects: PostgresJwtProviderSubjects =
        [("service-account-1".to_string(), "app_role".to_string())].into();
    let cases = [
        (
            PostgresJwtProviderPatchRequest {
                audience: Some("pg-1".into()),
                ..Default::default()
            },
            serde_json::json!({"audience": "pg-1"}),
        ),
        (
            PostgresJwtProviderPatchRequest {
                audience: Some("pg-1".into()),
                jwks_url: Some("https://auth.example.com/jwks.json".into()),
                subjects: Some(Some(subjects)),
            },
            serde_json::json!({
                "audience": "pg-1",
                "jwksUrl": "https://auth.example.com/jwks.json",
                "subjects": {"service-account-1": "app_role"}
            }),
        ),
        (
            PostgresJwtProviderPatchRequest {
                subjects: Some(None),
                ..Default::default()
            },
            serde_json::json!({"subjects": null}),
        ),
    ];
    for (request, wire) in cases {
        let (server, client) = setup().await;
        Mock::given(method("PATCH"))
            .and(path(format!("{PG_JWT_PROVIDERS}/{PG_JWT_PROVIDER_ID}")))
            .and(basic_auth("key", "secret"))
            .and(wiremock::matchers::body_json(wire))
            .respond_with(ok_json(pg_jwt_provider_json()))
            .expect(1)
            .mount(&server)
            .await;
        let updated = client
            .postgres_jwt_provider_patch("org-1", "pg-1", PG_JWT_PROVIDER_ID, &request)
            .await
            .unwrap()
            .result
            .unwrap();
        assert_eq!(updated.audience.as_deref(), Some("pg-1"));
    }
}

#[tokio::test]
async fn postgres_jwt_provider_reads_and_delete_send_no_body() {
    let (server, client) = setup().await;
    let item_path = format!("{PG_JWT_PROVIDERS}/{PG_JWT_PROVIDER_ID}");
    Mock::given(method("GET"))
        .and(path(PG_JWT_PROVIDERS))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(serde_json::json!([pg_jwt_provider_json()])))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(item_path.as_str()))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(pg_jwt_provider_json()))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(item_path.as_str()))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_empty())
        .expect(1)
        .mount(&server)
        .await;

    let listed = client
        .postgres_jwt_provider_get_list("org-1", "pg-1")
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        serde_json::to_value(&listed[0]).unwrap(),
        pg_jwt_provider_json()
    );

    let fetched = client
        .postgres_jwt_provider_get("org-1", "pg-1", PG_JWT_PROVIDER_ID)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(
        fetched
            .subjects
            .unwrap()
            .get("service-account-1")
            .map(String::as_str),
        Some("app_role")
    );

    let deleted = client
        .postgres_jwt_provider_delete("org-1", "pg-1", PG_JWT_PROVIDER_ID)
        .await
        .unwrap();
    assert_eq!(deleted.status, Some(200));
    assert!(deleted.result.is_none());

    for request in server.received_requests().await.unwrap() {
        assert!(request.body.is_empty());
        assert!(request.url.query().is_none());
    }
}

#[tokio::test]
async fn postgres_jwt_provider_methods_propagate_api_errors() {
    let (server, client) = setup().await;
    Mock::given(method("POST"))
        .and(path(PG_JWT_PROVIDERS))
        .respond_with(ResponseTemplate::new(409).set_body_json(serde_json::json!({
            "status": 409, "error": "conflicting provider"
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path(format!("{PG_JWT_PROVIDERS}/missing")))
        .respond_with(ResponseTemplate::new(404).set_body_string("not found"))
        .mount(&server)
        .await;

    let request = PostgresJwtProviderPostRequest {
        issuer: "https://auth.example.com".into(),
        audience: "pg-1".into(),
        jwks_url: "https://auth.example.com/.well-known/jwks.json".into(),
        subjects: None,
    };
    match client
        .postgres_jwt_provider_post("org-1", "pg-1", &request)
        .await
    {
        Err(clickhouse_cloud_api::Error::Api { status, message }) => {
            assert_eq!(status, 409);
            assert_eq!(message, "conflicting provider");
        }
        other => panic!("expected API error, got {other:?}"),
    }
    match client
        .postgres_jwt_provider_get("org-1", "pg-1", "missing")
        .await
    {
        Err(clickhouse_cloud_api::Error::Api { status, message }) => {
            assert_eq!(status, 404);
            assert_eq!(message, "not found");
        }
        other => panic!("expected API error, got {other:?}"),
    }
}
