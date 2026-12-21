use clickhouse_cloud_api::models::*;
use wiremock::matchers::{basic_auth, body_json, body_partial_json, method, path};
use wiremock::{Mock, ResponseTemplate};

use crate::{ok_empty, ok_json, setup};

#[tokio::test]
async fn list_alerts() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts",
        ))
        .respond_with(ok_json(serde_json::json!([
            {
                "id": "alert-1",
                "name": "High CPU"
            }
        ])))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_list_alerts("org-1", "svc-1", None, None, &[], None, &[], &[])
        .await
        .unwrap();
    let alerts = resp.result.unwrap();
    assert_eq!(alerts.len(), 1);
}

#[tokio::test]
async fn list_alerts_sends_repeated_filters() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts",
        ))
        .and(wiremock::matchers::query_param("search", "checkout"))
        .respond_with(ok_json(serde_json::json!([{"id": "alert-1"}])))
        .expect(1)
        .mount(&s)
        .await;

    let resp = c
        .click_stack_list_alerts(
            "org-1",
            "svc-1",
            Some(10),
            None,
            &["prod", "team a"],
            Some("checkout"),
            &[
                ClickStackListAlertsSource::Saved_search,
                ClickStackListAlertsSource::Tile,
            ],
            &[
                ClickStackListAlertsState::Alert,
                ClickStackListAlertsState::Insufficient_data,
            ],
        )
        .await
        .unwrap();
    assert_eq!(resp.result.unwrap().len(), 1);

    let requests = s.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let pairs: Vec<(String, String)> = requests[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let expected: Vec<(String, String)> = [
        ("limit", "10"),
        ("tag", "prod"),
        ("tag", "team a"),
        ("search", "checkout"),
        ("source", "saved_search"),
        ("source", "tile"),
        ("state", "ALERT"),
        ("state", "INSUFFICIENT_DATA"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value.to_string()))
    .collect();
    assert_eq!(pairs, expected);
}

#[tokio::test]
async fn list_alerts_without_filters_sends_no_filter_parameters() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts",
        ))
        .respond_with(ok_json(serde_json::json!([])))
        .expect(1)
        .mount(&s)
        .await;

    c.click_stack_list_alerts("org-1", "svc-1", None, None, &[], None, &[], &[])
        .await
        .unwrap();
    let requests = s.received_requests().await.unwrap();
    assert_eq!(requests[0].url.query(), None);
}

#[tokio::test]
async fn create_alert() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts",
        ))
        .and(body_partial_json(serde_json::json!({"name": "New Alert"})))
        .respond_with(ok_json(serde_json::json!({
            "id": "alert-1",
            "name": "New Alert"
        })))
        .mount(&s)
        .await;

    let body = ClickStackCreateAlertRequest {
        name: Some("New Alert".to_string()),
        channels: None,
        channel: None,
        chart_config: None,
        dashboard_id: None,
        display_name: None,
        group_by: None,
        interval: ClickStackCreateAlertRequestInterval::_1m,
        message: None,
        note: None,
        num_consecutive_windows: None,
        renotify_interval_minutes: None,
        saved_search_id: None,
        schedule_offset_minutes: None,
        schedule_start_at: None,
        source: None,
        tags: None,
        threshold: 0.0,
        threshold_max: None,
        threshold_type: ClickStackCreateAlertRequestThresholdtype::Above,
        tile_id: None,
    };
    let resp = c
        .click_stack_create_alert("org-1", "svc-1", &body)
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn create_inline_alert_sends_chart_config_and_reads_it_back() {
    let (s, c) = setup().await;
    let chart_config = serde_json::json!({
        "displayType": "number", "configType": "sql", "connectionId": "conn-1",
        "sqlTemplate": "SELECT count() FROM otel_logs", "name": "Error count"
    });

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts",
        ))
        .and(body_json(serde_json::json!({
            "source": "inline", "chartConfig": chart_config, "threshold": 5.0,
            "interval": "5m", "thresholdType": "above", "displayName": "Errors",
            "tags": ["p1"]
        })))
        .respond_with(ok_json(serde_json::json!({
            "id": "alert-1", "source": "inline", "chartConfig": chart_config,
            "displayName": "Errors", "tags": ["p1"]
        })))
        .mount(&s)
        .await;

    let body = ClickStackCreateAlertRequest {
        source: Some(ClickStackCreateAlertRequestSource::Inline),
        chart_config: Some(
            ClickStackAlertChartConfig::ClickStackAlertNumberChartConfig(
                ClickStackAlertNumberChartConfig::ClickStackAlertNumberRawSqlChartConfig(
                    ClickStackAlertNumberRawSqlChartConfig {
                        connection_id: "conn-1".into(),
                        sql_template: "SELECT count() FROM otel_logs".into(),
                        name: Some("Error count".into()),
                        color: None,
                        color_rules: None,
                        config_type: ClickStackNumberRawSqlChartConfigConfigtype::default(),
                        display_type: ClickStackNumberRawSqlChartConfigDisplaytype::default(),
                        number_format: None,
                        source_id: None,
                        r#where: None,
                        where_language: None,
                    },
                ),
            ),
        ),
        threshold: 5.0,
        interval: ClickStackCreateAlertRequestInterval::_5m,
        display_name: Some("Errors".into()),
        tags: Some(vec!["p1".into()]),
        channels: None,
        channel: None,
        dashboard_id: None,
        group_by: None,
        message: None,
        name: None,
        note: None,
        num_consecutive_windows: None,
        renotify_interval_minutes: None,
        saved_search_id: None,
        schedule_offset_minutes: None,
        schedule_start_at: None,
        threshold_max: None,
        threshold_type: ClickStackCreateAlertRequestThresholdtype::Above,
        tile_id: None,
    };
    let alert = c
        .click_stack_create_alert("org-1", "svc-1", &body)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(alert.source, Some(ClickStackAlertResponseSource::Inline));
    assert_eq!(alert.display_name.as_deref(), Some("Errors"));
    assert!(matches!(
        alert.chart_config,
        Some(
            ClickStackAlertChartConfigResponse::ClickStackAlertNumberChartConfig(
                ClickStackAlertNumberChartConfigResponse::ClickStackAlertNumberRawSqlChartConfig(_)
            )
        )
    ));
}

#[tokio::test]
async fn get_alert() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts/alert-1",
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "alert-1",
            "name": "My Alert"
        })))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_get_alert("org-1", "svc-1", "alert-1")
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn update_alert() {
    let (s, c) = setup().await;

    Mock::given(method("PUT"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts/alert-1",
        ))
        .and(body_partial_json(
            serde_json::json!({"name": "Updated Alert"}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "alert-1",
            "name": "Updated Alert"
        })))
        .mount(&s)
        .await;

    let body = ClickStackUpdateAlertRequest {
        name: Some("Updated Alert".to_string()),
        channels: None,
        channel: None,
        chart_config: None,
        dashboard_id: None,
        display_name: None,
        group_by: None,
        interval: ClickStackUpdateAlertRequestInterval::_1m,
        message: None,
        note: None,
        num_consecutive_windows: None,
        renotify_interval_minutes: None,
        saved_search_id: None,
        schedule_offset_minutes: None,
        schedule_start_at: None,
        source: None,
        tags: None,
        threshold: 0.0,
        threshold_max: None,
        threshold_type: ClickStackUpdateAlertRequestThresholdtype::Above,
        tile_id: None,
    };
    let resp = c
        .click_stack_update_alert("org-1", "svc-1", "alert-1", &body)
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn delete_alert() {
    let (s, c) = setup().await;

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts/alert-1",
        ))
        .respond_with(ok_empty())
        .mount(&s)
        .await;

    let resp = c
        .click_stack_delete_alert("org-1", "svc-1", "alert-1")
        .await
        .unwrap();
    assert_eq!(resp.status, Some(200));
}

#[tokio::test]
async fn silence_alert_posts_muted_until_and_returns_the_silenced_alert() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts/alert-1/silenced",
        ))
        .and(body_json(
            serde_json::json!({"mutedUntil": "2026-01-01T00:00:00Z"}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "alert-1",
            "silenced": {
                "at": "2025-12-01T00:00:00Z",
                "by": "user-1",
                "until": "2026-01-01T00:00:00Z"
            }
        })))
        .expect(1)
        .mount(&s)
        .await;

    let body = ClickStackSilenceAlertRequest {
        muted_until: "2026-01-01T00:00:00Z".parse().unwrap(),
    };
    let resp = c
        .click_stack_silence_alert("org-1", "svc-1", "alert-1", &body)
        .await
        .unwrap();
    let alert = resp.result.unwrap();
    assert_eq!(alert.id.as_deref(), Some("alert-1"));
    let silenced = alert.silenced.unwrap();
    assert_eq!(silenced.by.as_deref(), Some("user-1"));
    assert_eq!(silenced.until, Some(body.muted_until));
}

#[tokio::test]
async fn silence_alert_surfaces_a_bad_request() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts/alert-1/silenced",
        ))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": "mutedUntil must be in the future"
        })))
        .mount(&s)
        .await;

    let body = ClickStackSilenceAlertRequest {
        muted_until: "2020-01-01T00:00:00Z".parse().unwrap(),
    };
    let err = c
        .click_stack_silence_alert("org-1", "svc-1", "alert-1", &body)
        .await
        .unwrap_err();
    assert!(
        matches!(err, clickhouse_cloud_api::Error::Api { status: 400, ref message } if message.contains("mutedUntil")),
        "{err:?}"
    );
}

#[tokio::test]
async fn unsilence_alert_sends_delete_without_a_body() {
    let (s, c) = setup().await;

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/alerts/alert-1/silenced",
        ))
        .respond_with(ok_empty())
        .expect(1)
        .mount(&s)
        .await;

    let resp = c
        .click_stack_unsilence_alert("org-1", "svc-1", "alert-1")
        .await
        .unwrap();
    assert_eq!(resp.status, Some(200));
    let requests = s.received_requests().await.unwrap();
    assert!(requests[0].body.is_empty());
}

#[tokio::test]
async fn list_saved_searches() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/saved-searches",
        ))
        .respond_with(ok_json(serde_json::json!([
            {
                "id": "search-1",
                "name": "Production Errors",
                "sourceId": "source-1"
            }
        ])))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_list_saved_searches("org-1", "svc-1", None, None)
        .await
        .unwrap();
    let searches = resp.result.unwrap();
    assert_eq!(searches.len(), 1);
    assert_eq!(searches[0].source_id.as_deref(), Some("source-1"));
}

#[tokio::test]
async fn create_saved_search() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/saved-searches",
        ))
        .and(body_partial_json(serde_json::json!({
            "name": "Production Errors",
            "sourceId": "source-1"
        })))
        .respond_with(ok_json(serde_json::json!({
            "id": "search-1",
            "name": "Production Errors",
            "sourceId": "source-1"
        })))
        .mount(&s)
        .await;

    let body = ClickStackSavedSearchInput {
        name: "Production Errors".to_string(),
        source_id: "source-1".to_string(),
        filters: None,
        order_by: None,
        select: None,
        tags: None,
        r#where: None,
        where_language: None,
    };
    let resp = c
        .click_stack_create_saved_search("org-1", "svc-1", &body)
        .await
        .unwrap();
    assert_eq!(resp.result.unwrap().id.as_deref(), Some("search-1"));
}

#[tokio::test]
async fn get_saved_search() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/saved-searches/search-1",
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "search-1",
            "name": "Production Errors",
            "sourceId": "source-1"
        })))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_get_saved_search("org-1", "svc-1", "search-1")
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn update_saved_search() {
    let (s, c) = setup().await;

    Mock::given(method("PUT"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/saved-searches/search-1",
        ))
        .and(body_partial_json(serde_json::json!({
            "name": "Updated Search",
            "sourceId": "source-1"
        })))
        .respond_with(ok_json(serde_json::json!({
            "id": "search-1",
            "name": "Updated Search",
            "sourceId": "source-1"
        })))
        .mount(&s)
        .await;

    let body = ClickStackSavedSearchInput {
        name: "Updated Search".to_string(),
        source_id: "source-1".to_string(),
        filters: None,
        order_by: None,
        select: None,
        tags: None,
        r#where: None,
        where_language: None,
    };
    let resp = c
        .click_stack_update_saved_search("org-1", "svc-1", "search-1", &body)
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn delete_saved_search() {
    let (s, c) = setup().await;

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/saved-searches/search-1",
        ))
        .respond_with(ok_empty())
        .mount(&s)
        .await;

    let resp = c
        .click_stack_delete_saved_search("org-1", "svc-1", "search-1")
        .await
        .unwrap();
    assert_eq!(resp.status, Some(200));
}

#[tokio::test]
async fn list_dashboards() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/dashboards",
        ))
        .respond_with(ok_json(serde_json::json!([
            {
                "id": "dash-1",
                "name": "Overview"
            }
        ])))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_list_dashboards("org-1", "svc-1")
        .await
        .unwrap();
    let dashboards = resp.result.unwrap();
    assert_eq!(dashboards.len(), 1);
}

#[tokio::test]
async fn create_dashboard() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/dashboards",
        ))
        .and(body_partial_json(
            serde_json::json!({"name": "New Dashboard", "tiles": []}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "dash-new",
            "name": "New Dashboard"
        })))
        .mount(&s)
        .await;

    let body = ClickStackCreateDashboardRequest {
        name: "New Dashboard".to_string(),
        tiles: vec![],
        containers: None,
        filters: None,
        saved_filter_values: None,
        saved_query: None,
        saved_query_language: None,
        tags: None,
    };
    let resp = c
        .click_stack_create_dashboard("org-1", "svc-1", &body)
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn get_dashboard() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/dashboards/dash-1",
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "dash-1",
            "name": "My Dashboard"
        })))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_get_dashboard("org-1", "svc-1", "dash-1")
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn update_dashboard() {
    let (s, c) = setup().await;

    Mock::given(method("PUT"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/dashboards/dash-1",
        ))
        .and(body_partial_json(
            serde_json::json!({"name": "Updated Dashboard", "tiles": []}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "dash-1",
            "name": "Updated Dashboard"
        })))
        .mount(&s)
        .await;

    let body = ClickStackUpdateDashboardRequest {
        name: "Updated Dashboard".to_string(),
        tiles: vec![],
        containers: None,
        filters: None,
        saved_filter_values: None,
        saved_query: None,
        saved_query_language: None,
        tags: None,
    };
    let resp = c
        .click_stack_update_dashboard("org-1", "svc-1", "dash-1", &body)
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn delete_dashboard() {
    let (s, c) = setup().await;

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/dashboards/dash-1",
        ))
        .respond_with(ok_empty())
        .mount(&s)
        .await;

    let resp = c
        .click_stack_delete_dashboard("org-1", "svc-1", "dash-1")
        .await
        .unwrap();
    assert_eq!(resp.status, Some(200));
}

#[tokio::test]
async fn list_sources() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/sources",
        ))
        .respond_with(ok_json(serde_json::json!([])))
        .mount(&s)
        .await;

    let resp = c.click_stack_list_sources("org-1", "svc-1").await.unwrap();
    let sources = resp.result.unwrap();
    assert_eq!(sources.len(), 0);
}

#[tokio::test]
async fn create_source() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/sources",
        ))
        .and(body_partial_json(
            serde_json::json!({"kind": "promql", "name": "Prometheus Metrics", "minAutoGranularity": "15 second"}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "source-1",
            "kind": "promql",
            "name": "Prometheus Metrics",
            "minAutoGranularity": "15 second",
            "connection": "conn-1",
            "from": {"databaseName": "default", "tableName": "metrics"},
            "timestampValueExpression": "timestamp"
        })))
        .mount(&s)
        .await;

    let body = ClickStackSource::ClickStackPromqlSource(ClickStackPromqlSource {
        promql_backend: None,
        name: "Prometheus Metrics".to_string(),
        kind: ClickStackPromqlSourceKind::Promql,
        connection: "conn-1".to_string(),
        from: ClickStackSourceFrom {
            database_name: "default".to_string(),
            table_name: "metrics".to_string(),
        },
        timestamp_value_expression: "timestamp".to_string(),
        disabled: None,
        id: None,
        min_auto_granularity: Some("15 second".to_string()),
        query_settings: None,
        section: None,
    });
    let resp = c
        .click_stack_create_source("org-1", "svc-1", &body)
        .await
        .unwrap();
    match resp.result {
        Some(ClickStackSourceResponse::ClickStackPromqlSource(source)) => {
            assert_eq!(source.min_auto_granularity.as_deref(), Some("15 second"));
        }
        other => panic!("expected a promql source, got {other:?}"),
    }
}

#[tokio::test]
async fn get_source() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/sources/source-1",
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "source-1",
            "kind": "promql",
            "name": "My Source",
            "connection": "conn-1",
            "from": {"databaseName": "default", "tableName": "metrics"},
            "timestampValueExpression": "timestamp"
        })))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_get_source("org-1", "svc-1", "source-1")
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn update_source() {
    let (s, c) = setup().await;

    Mock::given(method("PUT"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/sources/source-1",
        ))
        .and(body_partial_json(
            serde_json::json!({"name": "Updated Source"}),
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "source-1",
            "kind": "promql",
            "name": "Updated Source",
            "connection": "conn-1",
            "from": {"databaseName": "default", "tableName": "metrics"},
            "timestampValueExpression": "timestamp"
        })))
        .mount(&s)
        .await;

    let body = ClickStackSource::ClickStackPromqlSource(ClickStackPromqlSource {
        promql_backend: None,
        name: "Updated Source".to_string(),
        kind: ClickStackPromqlSourceKind::Promql,
        connection: "conn-1".to_string(),
        from: ClickStackSourceFrom {
            database_name: "default".to_string(),
            table_name: "metrics".to_string(),
        },
        timestamp_value_expression: "timestamp".to_string(),
        disabled: None,
        id: None,
        min_auto_granularity: None,
        query_settings: None,
        section: None,
    });
    let resp = c
        .click_stack_update_source("org-1", "svc-1", "source-1", &body)
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn delete_source() {
    let (s, c) = setup().await;

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/sources/source-1",
        ))
        .respond_with(ok_empty())
        .mount(&s)
        .await;

    let resp = c
        .click_stack_delete_source("org-1", "svc-1", "source-1")
        .await
        .unwrap();
    assert_eq!(resp.status, Some(200));
}

#[tokio::test]
async fn list_webhooks() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks",
        ))
        .respond_with(ok_json(serde_json::json!([])))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_list_webhooks("org-1", "svc-1", None, None)
        .await
        .unwrap();
    let webhooks = resp.result.unwrap();
    assert_eq!(webhooks.len(), 0);
}

#[tokio::test]
async fn list_roles() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/roles",
        ))
        .respond_with(ok_json(serde_json::json!([])))
        .mount(&s)
        .await;

    let resp = c.click_stack_list_roles("org-1", "svc-1").await.unwrap();
    let roles = resp.result.unwrap();
    assert_eq!(roles.len(), 0);
}

#[tokio::test]
async fn create_role() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/roles",
        ))
        .and(body_partial_json(serde_json::json!({
            "name": "Deploy Bot",
            "permissions": [{
                "action": "read",
                "subject": "Dashboard",
                "integration": "mongodb",
                "conditions": { "team": "team-1" }
            }]
        })))
        .respond_with(ok_json(serde_json::json!({
            "id": "role-1",
            "name": "Deploy Bot",
            "isPredefined": false,
            "permissions": [{
                "action": "read",
                "subject": "Dashboard",
                "integration": "mongodb",
                "conditions": { "team": "team-1" }
            }]
        })))
        .mount(&s)
        .await;

    let body = ClickStackCreateRoleRequest {
        name: "Deploy Bot".to_string(),
        permissions: vec![ClickStackCASLPermission::ClickStackMongoDBCASLPermission(
            ClickStackMongoDBCASLPermission {
                action: ClickStackCASLPermissionAction::Read,
                subject: ClickStackCASLPermissionSubject::Dashboard,
                conditions: Some(
                    [(
                        "team".to_string(),
                        ClickStackMongoDBCASLPermissionConditionValue::String("team-1".to_string()),
                    )]
                    .into(),
                ),
                fields: None,
                integration: ClickStackMongoDBCASLPermissionIntegration::default(),
                inverted: None,
            },
        )],
        description: None,
    };
    let resp = c
        .click_stack_create_role("org-1", "svc-1", &body)
        .await
        .unwrap();
    let role = resp.result.unwrap();
    assert_eq!(role.id.as_deref(), Some("role-1"));
    assert_eq!(role.name.as_deref(), Some("Deploy Bot"));
    assert_eq!(role.is_predefined, Some(false));
    assert!(matches!(
        role.permissions.as_deref(),
        Some([ClickStackCASLPermissionResponse::ClickStackMongoDBCASLPermission(_)])
    ));
}

#[tokio::test]
async fn get_role() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/roles/role-1",
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "role-1",
            "name": "Read Only",
            "isPredefined": true,
            "permissions": [{ "action": "read", "subject": "Dashboard", "integration": "mongodb" }]
        })))
        .mount(&s)
        .await;

    let resp = c
        .click_stack_get_role("org-1", "svc-1", "role-1")
        .await
        .unwrap();
    let role = resp.result.unwrap();
    assert_eq!(role.id.as_deref(), Some("role-1"));
    assert_eq!(role.is_predefined, Some(true));
}

#[tokio::test]
async fn update_role() {
    let (s, c) = setup().await;

    Mock::given(method("PUT"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/roles/role-1",
        ))
        .and(body_partial_json(serde_json::json!({
            "permissions": [{ "action": "manage", "subject": "all", "integration": "clickhouse" }]
        })))
        .respond_with(ok_json(serde_json::json!({
            "id": "role-1",
            "name": "Deploy Bot",
            "isPredefined": false,
            "permissions": [{ "action": "manage", "subject": "all", "integration": "clickhouse" }]
        })))
        .mount(&s)
        .await;

    let body = ClickStackUpdateRoleRequest {
        permissions: vec![
            ClickStackCASLPermission::ClickStackClickHouseCASLPermission(
                ClickStackClickHouseCASLPermission {
                    action: ClickStackCASLPermissionAction::Manage,
                    subject: ClickStackCASLPermissionSubject::All,
                    conditions: None,
                    fields: None,
                    integration: ClickStackClickHouseCASLPermissionIntegration::default(),
                    inverted: None,
                },
            ),
        ],
        description: None,
        name: None,
    };
    let resp = c
        .click_stack_update_role("org-1", "svc-1", "role-1", &body)
        .await
        .unwrap();
    let role = resp.result.unwrap();
    let permissions = role.permissions.unwrap_or_default();
    assert_eq!(permissions.len(), 1);
    let ClickStackCASLPermissionResponse::ClickStackClickHouseCASLPermission(permission) =
        &permissions[0]
    else {
        panic!("expected the ClickHouse variant, got {:?}", permissions[0]);
    };
    assert_eq!(
        permission.action,
        Some(ClickStackCASLPermissionAction::Manage)
    );
}

#[tokio::test]
async fn delete_role() {
    let (s, c) = setup().await;

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/roles/role-1",
        ))
        .respond_with(ok_empty())
        .mount(&s)
        .await;

    let resp = c
        .click_stack_delete_role("org-1", "svc-1", "role-1")
        .await
        .unwrap();
    assert_eq!(resp.status, Some(200));
}

#[tokio::test]
async fn create_webhook() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks",
        ))
        .and(body_partial_json(serde_json::json!({
            "name": "Production Alerts",
            "service": "slack",
            "url": "https://hooks.slack.com/services/T/B/X"
        })))
        .respond_with(ok_json(serde_json::json!({
            "id": "webhook-1",
            "name": "Production Alerts",
            "service": "slack",
            "url": "https://hooks.slack.com/services/T/B/X",
            "createdAt": "2025-01-01T00:00:00.000Z",
            "updatedAt": "2025-06-15T10:30:00.000Z"
        })))
        .mount(&s)
        .await;

    let body = ClickStackWebhookInput {
        name: "Production Alerts".to_string(),
        service: ClickStackWebhookInputService::Slack,
        title_emoji: None,
        url: "https://hooks.slack.com/services/T/B/X".to_string(),
        body: None,
        description: None,
        headers: None,
        query_params: None,
    };
    let resp = c
        .click_stack_create_webhook("org-1", "svc-1", &body)
        .await
        .unwrap();
    assert!(resp.result.is_some());
}

#[tokio::test]
async fn update_webhook() {
    let (s, c) = setup().await;

    Mock::given(method("PUT"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks/webhook-1",
        ))
        .and(body_partial_json(serde_json::json!({
            "name": "Updated Alerts"
        })))
        .respond_with(ok_json(serde_json::json!({
            "id": "webhook-1",
            "name": "Updated Alerts",
            "service": "slack",
            "url": "https://hooks.slack.com/services/T/B/X",
            "createdAt": "2025-01-01T00:00:00.000Z",
            "updatedAt": "2025-06-15T10:30:00.000Z"
        })))
        .mount(&s)
        .await;

    let body = ClickStackWebhookInput {
        name: "Updated Alerts".to_string(),
        service: ClickStackWebhookInputService::Slack,
        title_emoji: None,
        url: "https://hooks.slack.com/services/T/B/X".to_string(),
        body: None,
        description: None,
        headers: None,
        query_params: None,
    };
    let resp = c
        .click_stack_update_webhook("org-1", "svc-1", "webhook-1", &body)
        .await
        .unwrap();
    match resp.result.unwrap() {
        ClickStackWebhook::ClickStackSlackWebhook(w) => {
            assert_eq!(w.id.as_deref(), Some("webhook-1"));
            assert_eq!(w.name.as_deref(), Some("Updated Alerts"));
        }
        other => panic!("expected Slack webhook variant, got {other}"),
    }
}

#[tokio::test]
async fn create_webhook_incidentio_response() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks",
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "webhook-2",
            "name": "Incident Alerts",
            "service": "incidentio",
            "url": "https://api.incident.io/v2/alert_events/http/abc",
            "createdAt": "2025-01-01T00:00:00.000Z",
            "updatedAt": "2025-06-15T10:30:00.000Z"
        })))
        .mount(&s)
        .await;

    let body = ClickStackWebhookInput {
        name: "Incident Alerts".to_string(),
        service: ClickStackWebhookInputService::Incidentio,
        title_emoji: None,
        url: "https://api.incident.io/v2/alert_events/http/abc".to_string(),
        body: None,
        description: None,
        headers: None,
        query_params: None,
    };
    let resp = c
        .click_stack_create_webhook("org-1", "svc-1", &body)
        .await
        .unwrap();
    match resp.result.unwrap() {
        ClickStackWebhook::ClickStackIncidentIOWebhook(w) => {
            assert_eq!(w.id.as_deref(), Some("webhook-2"));
            assert_eq!(w.name.as_deref(), Some("Incident Alerts"));
        }
        other => panic!("expected IncidentIO webhook variant, got {other}"),
    }
}

#[tokio::test]
async fn update_webhook_generic_response() {
    let (s, c) = setup().await;

    Mock::given(method("PUT"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks/webhook-3",
        ))
        .respond_with(ok_json(serde_json::json!({
            "id": "webhook-3",
            "name": "Generic Alerts",
            "service": "generic",
            "url": "https://example.com/hook",
            "body": "{\"text\": \"{{ message }}\"}",
            "createdAt": "2025-01-01T00:00:00.000Z",
            "updatedAt": "2025-06-15T10:30:00.000Z"
        })))
        .mount(&s)
        .await;

    let body = ClickStackWebhookInput {
        name: "Generic Alerts".to_string(),
        service: ClickStackWebhookInputService::Generic,
        title_emoji: None,
        url: "https://example.com/hook".to_string(),
        body: None,
        description: None,
        headers: None,
        query_params: None,
    };
    let resp = c
        .click_stack_update_webhook("org-1", "svc-1", "webhook-3", &body)
        .await
        .unwrap();
    match resp.result.unwrap() {
        ClickStackWebhook::ClickStackGenericWebhook(w) => {
            assert_eq!(w.id.as_deref(), Some("webhook-3"));
            assert_eq!(w.body.as_deref(), Some("{\"text\": \"{{ message }}\"}"));
        }
        other => panic!("expected Generic webhook variant, got {other}"),
    }
}

#[tokio::test]
async fn delete_webhook() {
    let (s, c) = setup().await;

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks/webhook-1",
        ))
        .respond_with(ok_empty())
        .mount(&s)
        .await;

    let resp = c
        .click_stack_delete_webhook("org-1", "svc-1", "webhook-1")
        .await
        .unwrap();
    assert_eq!(resp.status, Some(200));
}

#[tokio::test]
async fn validate_dashboard() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/dashboards/validate",
        ))
        .and(body_partial_json(serde_json::json!({
            "name": "My Dashboard"
        })))
        .respond_with(ok_json(serde_json::json!({
            "valid": false,
            "errors": [
                {"path": "tiles.0.config", "message": "Required"}
            ],
            "normalized": null
        })))
        .mount(&s)
        .await;

    let body = ClickStackCreateDashboardRequest {
        name: "My Dashboard".to_string(),
        containers: None,
        filters: None,
        saved_filter_values: None,
        saved_query: None,
        saved_query_language: None,
        tags: None,
        tiles: Vec::new(),
    };
    let resp = c
        .click_stack_validate_dashboard("org-1", "svc-1", &body)
        .await
        .unwrap();
    let result = resp.result.unwrap();
    assert_eq!(result.valid, Some(false));
    let errors = result.errors.as_ref().expect("errors should populate");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].path.as_deref(), Some("tiles.0.config"));
    assert_eq!(result.normalized, None);
}

#[tokio::test]
async fn validate_webhook() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks/validate",
        ))
        .and(body_json(serde_json::json!({
            "name": "Generic Alerts",
            "service": "generic",
            "url": "ftp://example.com/hook",
            "body": "{{title}}"
        })))
        .respond_with(ok_json(serde_json::json!({
            "valid": false,
            "errors": [
                {"path": "url", "message": "Invalid url"}
            ],
            "normalized": null
        })))
        .mount(&s)
        .await;

    let body = ClickStackWebhookInput {
        name: "Generic Alerts".to_string(),
        service: ClickStackWebhookInputService::Generic,
        title_emoji: None,
        url: "ftp://example.com/hook".to_string(),
        body: Some("{{title}}".to_string()),
        description: None,
        headers: None,
        query_params: None,
    };
    let resp = c
        .click_stack_validate_webhook("org-1", "svc-1", &body)
        .await
        .unwrap();
    let result = resp.result.unwrap();
    assert_eq!(result.valid, Some(false));
    let errors = result.errors.as_ref().expect("errors should populate");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].path.as_deref(), Some("url"));
    assert_eq!(errors[0].message.as_deref(), Some("Invalid url"));
    assert_eq!(result.normalized, None);
}

#[tokio::test]
async fn validate_webhook_returns_the_normalized_webhook() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks/validate",
        ))
        .respond_with(ok_json(serde_json::json!({
            "valid": true,
            "errors": [],
            "normalized": {
                "name": "Production Alerts",
                "service": "slack",
                "url": "https://hooks.slack.com/services/T/B/X"
            }
        })))
        .mount(&s)
        .await;

    let body = ClickStackWebhookInput {
        name: "Production Alerts".to_string(),
        service: ClickStackWebhookInputService::Slack,
        title_emoji: None,
        url: "https://hooks.slack.com/services/T/B/X".to_string(),
        body: None,
        description: None,
        headers: None,
        query_params: None,
    };
    let resp = c
        .click_stack_validate_webhook("org-1", "svc-1", &body)
        .await
        .unwrap();
    let result = resp.result.unwrap();
    assert_eq!(result.valid, Some(true));
    assert_eq!(result.errors.as_deref(), Some(&[][..]));
    let normalized = result.normalized.expect("normalized should populate");
    assert_eq!(normalized["service"], "slack");
}

#[tokio::test]
async fn validate_webhook_surfaces_a_bad_request() {
    let (s, c) = setup().await;

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/webhooks/validate",
        ))
        .respond_with(ResponseTemplate::new(400).set_body_json(serde_json::json!({
            "status": 400,
            "error": "Invalid request body"
        })))
        .mount(&s)
        .await;

    let err = c
        .click_stack_validate_webhook(
            "org-1",
            "svc-1",
            &ClickStackWebhookInput {
                body: None,
                description: None,
                headers: None,
                name: String::new(),
                query_params: None,
                service: ClickStackWebhookInputService::Slack,
                title_emoji: None,
                url: String::new(),
            },
        )
        .await
        .expect_err("a 400 must fail the call");
    match err {
        clickhouse_cloud_api::Error::Api { status, message } => {
            assert_eq!(status, 400);
            assert_eq!(message, "Invalid request body");
        }
        other => panic!("expected Error::Api, got {other:?}"),
    }
}

#[tokio::test]
async fn clickstack_list_pagination_encodes_only_supplied_parameters() {
    for resource in ["alerts", "saved-searches", "webhooks"] {
        for (limit, offset) in [
            (None, None),
            (Some(25), None),
            (None, Some(50)),
            (Some(25), Some(50)),
        ] {
            let (server, client) = setup().await;
            Mock::given(method("GET"))
                .and(path(format!(
                    "/v1/organizations/org-1/services/svc-1/clickstack/{resource}"
                )))
                .and(basic_auth("key", "secret"))
                .respond_with(ok_json(serde_json::json!([{}])))
                .expect(1)
                .mount(&server)
                .await;
            let count = match resource {
                "alerts" => client
                    .click_stack_list_alerts("org-1", "svc-1", limit, offset, &[], None, &[], &[])
                    .await
                    .unwrap()
                    .result
                    .unwrap()
                    .len(),
                "saved-searches" => client
                    .click_stack_list_saved_searches("org-1", "svc-1", limit, offset)
                    .await
                    .unwrap()
                    .result
                    .unwrap()
                    .len(),
                "webhooks" => client
                    .click_stack_list_webhooks("org-1", "svc-1", limit, offset)
                    .await
                    .unwrap()
                    .result
                    .unwrap()
                    .len(),
                _ => unreachable!(),
            };
            assert_eq!(count, 1);
            let requests = server.received_requests().await.unwrap();
            assert_eq!(requests.len(), 1);
            let actual: std::collections::BTreeMap<_, _> = requests[0]
                .url
                .query_pairs()
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect();
            let expected: std::collections::BTreeMap<_, _> = [("limit", limit), ("offset", offset)]
                .into_iter()
                .filter_map(|(key, value)| value.map(|value| (key.to_owned(), value.to_string())))
                .collect();
            assert_eq!(actual, expected, "{resource}");
        }
    }
}

#[tokio::test]
async fn click_stack_list_apps_sends_repeated_tags() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/apps",
        ))
        .respond_with(ok_json(serde_json::json!([{"id": "app-1"}])))
        .expect(1)
        .mount(&s)
        .await;

    let listed = c
        .click_stack_list_apps("org-1", "svc-1", Some(10), None, &["checkout", "team a"])
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(listed.len(), 1);

    let requests = s.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let pairs: Vec<(String, String)> = requests[0]
        .url
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    let expected: Vec<(String, String)> =
        [("limit", "10"), ("tags", "checkout"), ("tags", "team a")]
            .into_iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect();
    assert_eq!(pairs, expected);
}

#[tokio::test]
async fn click_stack_apps_crud_and_validate() {
    let (s, c) = setup().await;

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/apps",
        ))
        .and(wiremock::matchers::query_param("limit", "25"))
        .and(wiremock::matchers::query_param("offset", "5"))
        .respond_with(ok_json(serde_json::json!([{
            "id": "app-1",
            "name": "Checkout health",
            "isShared": true,
            "tags": ["checkout"],
            "versionId": "ver-1",
            "createdAt": "2026-01-01T00:00:00Z",
            "updatedAt": "2026-06-15T10:30:00Z"
        }])))
        .expect(1)
        .mount(&s)
        .await;

    let listed = c
        .click_stack_list_apps("org-1", "svc-1", Some(25), Some(5), &[])
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id.as_deref(), Some("app-1"));
    assert_eq!(listed[0].is_shared, Some(true));
    assert_eq!(listed[0].tags, Some(vec!["checkout".to_string()]));

    let app_payload = serde_json::json!({
        "id": "app-1",
        "name": "Checkout health",
        "isShared": true,
        "versionId": "ver-1",
        "createdAt": "2026-01-01T00:00:00Z",
        "updatedAt": "2026-06-15T10:30:00Z",
        "code": "export default function App() { return <div />; }",
        "purpose": "On-call checkout view",
        "canChangeIsShared": true,
        "manifest": {
            "purpose": "On-call checkout view",
            "requests": [],
            "runtimeVersion": 2,
            "builtAt": "2026-06-15T10:30:00Z",
            "queries": [{
                "title": "Errors",
                "line": 12,
                "query": "SELECT count() FROM otel_logs",
                "sourceId": "src-1"
            }]
        }
    });

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/apps",
        ))
        .and(wiremock::matchers::body_json(serde_json::json!({
            "name": "Checkout health",
            "code": "export default function App() { return <div />; }",
            "isShared": true,
            "purpose": "On-call checkout view",
            "tags": ["checkout", "production"]
        })))
        .respond_with(ok_json(app_payload.clone()))
        .expect(1)
        .mount(&s)
        .await;

    let input = ClickStackAppInput {
        name: "Checkout health".into(),
        code: "export default function App() { return <div />; }".into(),
        is_shared: Some(true),
        purpose: Some("On-call checkout view".into()),
        tags: Some(vec!["checkout".into(), "production".into()]),
    };
    let created = c
        .click_stack_create_app("org-1", "svc-1", &input)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(created.id.as_deref(), Some("app-1"));
    assert_eq!(created.manifest.as_ref().unwrap().runtime_version, Some(2));

    Mock::given(method("POST"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/apps/validate",
        ))
        .respond_with(ok_json(serde_json::json!({
            "valid": true,
            "errors": [],
            "normalized": {
                "name": "Checkout health",
                "code": "export default function App() { return <div />; }",
                "isShared": true
            }
        })))
        .expect(1)
        .mount(&s)
        .await;

    let validated = c
        .click_stack_validate_app("org-1", "svc-1", &input)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(validated.valid, Some(true));
    assert_eq!(
        validated.normalized.as_ref().unwrap().name.as_deref(),
        Some("Checkout health")
    );

    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/apps/app-1",
        ))
        .respond_with(ok_json(app_payload.clone()))
        .expect(1)
        .mount(&s)
        .await;

    let fetched = c
        .click_stack_get_app("org-1", "svc-1", "app-1")
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(fetched.can_change_is_shared, Some(true));

    Mock::given(method("PUT"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/apps/app-1",
        ))
        .and(wiremock::matchers::body_json(serde_json::json!({
            "name": "Checkout health v2",
            "isShared": false,
            "code": "export default function App() { return <span />; }"
        })))
        .respond_with(ok_json(app_payload))
        .expect(1)
        .mount(&s)
        .await;

    let update = ClickStackAppUpdateInput {
        name: "Checkout health v2".into(),
        is_shared: false,
        code: "export default function App() { return <span />; }".into(),
        purpose: None,
        tags: None,
    };
    let updated = c
        .click_stack_update_app("org-1", "svc-1", "app-1", &update)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(updated.id.as_deref(), Some("app-1"));

    Mock::given(method("DELETE"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/clickstack/apps/app-1",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "req-1"
        })))
        .expect(1)
        .mount(&s)
        .await;

    let deleted = c
        .click_stack_delete_app("org-1", "svc-1", "app-1")
        .await
        .unwrap();
    assert_eq!(deleted.status, Some(200));
}
