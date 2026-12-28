use clickhouse_cloud_api::{Client, models::*};
use wiremock::matchers::{basic_auth, bearer_token, body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::{ok_json, setup};

const PLAN_ID: &str = "11111111-2222-4333-8444-555555555555";
const BENCHMARK_ID: &str = "22222222-3333-4444-8555-666666666666";

fn accepted_json(result: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(202).set_body_json(serde_json::json!({
        "status": 202,
        "requestId": "req-test",
        "result": result
    }))
}

fn sample_table_recommendation(status: &str) -> serde_json::Value {
    serde_json::json!({
        "id": "rec-tbl-1",
        "kind": "change_pk",
        "severity": "high",
        "metadata": {
            "suggestedOrderBy": ["tenant_id", "ts"]
        },
        "message": "Reorder primary key columns to match filter selectivity.",
        "queries": [
            {
                "normalizedQueryHash": "hash-1",
                "currentDatabase": "analytics"
            }
        ],
        "createdAt": "2026-12-07T21:16:00Z",
        "tableName": "analytics.events",
        "status": status
    })
}

fn sample_plan(status: &str) -> serde_json::Value {
    serde_json::json!({
        "planId": PLAN_ID,
        "status": status,
        "title": "Optimize events sorting key",
        "description": "Move tenant_id ahead of ts in ORDER BY",
        "prompt": "Speed up tenant filtered queries",
        "recommendationId": "rec-tbl-1",
        "createdAt": "2026-12-07T21:16:00Z",
        "sourceTable": { "database": "analytics", "table": "events" },
        "baselineSandboxTable": { "database": "analytics", "table": "events_baseline" },
        "candidateSandboxTable": { "database": "analytics", "table": "events_candidate" },
        "originalSchema": { "sql": "CREATE TABLE analytics.events (ts DateTime, tenant_id String) ENGINE = MergeTree ORDER BY ts" },
        "recommendedSchema": { "sql": "CREATE TABLE analytics.events (ts DateTime, tenant_id String) ENGINE = MergeTree ORDER BY (tenant_id, ts)" },
        "unresolvedIssues": [
            { "severity": "warning", "message": "Verify query patterns without tenant_id filter." }
        ],
        "support": {
            "benchmark": {
                "supported": true,
                "reasons": []
            },
            "deployment": {
                "supported": false,
                "reasons": [
                    {
                        "code": "SOURCE_TABLE_TOO_LARGE",
                        "message": "Source table exceeds online promotion size threshold."
                    }
                ]
            }
        },
        "errorMessage": null,
        "errorCode": null
    })
}

fn sample_benchmark(status: &str) -> serde_json::Value {
    serde_json::json!({
        "benchmarkId": BENCHMARK_ID,
        "target": "source",
        "status": status,
        "startedAt": "2026-12-07T21:16:00Z",
        "completedAt": "2026-12-07T21:20:00Z",
        "errorMessage": null,
        "queryTemplates": [
            { "id": "qt-1", "templateSql": "SELECT count() FROM analytics.events WHERE tenant_id = ?" }
        ],
        "summaries": [
            {
                "queryTemplateId": "qt-1",
                "baseline": { "p50Ms": 124.5 },
                "candidate": { "p50Ms": 18.25 },
                "correctness": "matched"
            }
        ]
    })
}

fn sample_promotion(status: &str) -> serde_json::Value {
    serde_json::json!({
        "planId": PLAN_ID,
        "status": status,
        "createdAt": "2026-12-07T21:16:00Z",
        "updatedAt": "2026-12-07T21:18:00Z",
        "startedAt": "2026-12-07T21:16:05Z",
        "completedAt": "2026-12-07T21:20:00Z",
        "rowsCopied": "9007199254740993",
        "candidateSource": "benchmark",
        "bypassedBenchmark": false,
        "verification": {
            "mode": "rowCount",
            "candidateRowCount": "9007199254740993",
            "result": "matched"
        },
        "errorCode": null,
        "errorMessage": null
    })
}

fn sample_finalization(status: &str) -> serde_json::Value {
    serde_json::json!({
        "planId": PLAN_ID,
        "mode": "in_place",
        "availability": {
            "apply": { "allowed": true, "reason": null },
            "cleanup": { "allowed": false, "reason": "Apply schema change first" },
            "materialize": { "allowed": true, "reason": null }
        },
        "applySql": "ALTER TABLE analytics.events ADD INDEX idx_tenant tenant_id TYPE bloom_filter GRANULARITY 1",
        "materializeSql": "ALTER TABLE analytics.events MATERIALIZE INDEX idx_tenant",
        "materialization": {
            "status": "running",
            "startedAt": "2026-12-07T21:25:00Z"
        },
        "cleanupSql": "DROP TABLE IF EXISTS analytics.events_candidate",
        "sourceTable": { "database": "analytics", "table": "events" },
        "candidateSandboxTable": { "database": "analytics", "table": "events_candidate" },
        "status": status
    })
}

#[tokio::test]
async fn schema_advisor_list_table_recommendations_encodes_params_and_reads_pagination() {
    let cases = [
        (None, None, None),
        (Some(10), None, None),
        (None, Some("cur+/=&?"), None),
        (None, None, Some("analytics.events")),
        (Some(25), Some("cur-2"), Some("default.logs")),
    ];

    for (limit, cursor, table_name) in cases {
        let (server, client) = setup().await;
        let items = serde_json::json!([sample_table_recommendation("active")]);
        Mock::given(method("GET"))
            .and(path(
                "/v1/organizations/org-1/services/svc-1/schemaAdvisor/recommendations",
            ))
            .and(basic_auth("key", "secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "status": 200,
                "requestId": "req-test",
                "result": items,
                "limit": 25,
                "totalCount": 2,
                "nextCursor": "next-rec-page"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let response = client
            .schema_advisor_list_table_recommendations("org-1", "svc-1", limit, cursor, table_name)
            .await
            .unwrap();
        assert_eq!(response.limit, Some(25));
        assert_eq!(response.total_count, Some(2));
        assert_eq!(response.next_cursor.as_deref(), Some("next-rec-page"));
        assert_eq!(
            serde_json::to_value(response.result.unwrap()).unwrap(),
            items
        );

        let requests = server.received_requests().await.unwrap();
        let query: std::collections::HashMap<_, _> =
            requests[0].url.query_pairs().into_owned().collect();
        let mut expected = std::collections::HashMap::new();
        if let Some(limit) = limit {
            expected.insert("limit".to_owned(), limit.to_string());
        }
        if let Some(cursor) = cursor {
            expected.insert("cursor".to_owned(), cursor.to_owned());
        }
        if let Some(table_name) = table_name {
            expected.insert("tableName".to_owned(), table_name.to_owned());
        }
        assert_eq!(query, expected);
        if limit.is_none() && cursor.is_none() && table_name.is_none() {
            assert!(requests[0].url.query().is_none());
        }
        assert!(requests[0].body.is_empty());
    }
}

#[tokio::test]
async fn schema_advisor_table_recommendation_get_status_and_generate_plan() {
    let (server, client) = setup().await;
    let rec_path = "/v1/organizations/org-1/services/svc-1/schemaAdvisor/recommendations/rec-tbl-1";

    let active = sample_table_recommendation("active");
    Mock::given(method("GET"))
        .and(path(rec_path))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(active.clone()))
        .expect(1)
        .mount(&server)
        .await;
    let rec = client
        .schema_advisor_get_table_recommendation("org-1", "svc-1", "rec-tbl-1")
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(serde_json::to_value(&rec).unwrap(), active);

    let dismissed = sample_table_recommendation("dismissed");
    let patch_body = SchemaAdvisorTableRecommendationStatusPatchRequest {
        command: Some(SchemaAdvisorTableRecommendationStatusPatchRequestCommand::Dismiss),
    };
    Mock::given(method("PATCH"))
        .and(path(format!("{rec_path}/status")))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({ "command": "dismiss" })))
        .respond_with(ok_json(dismissed.clone()))
        .expect(1)
        .mount(&server)
        .await;
    let updated = client
        .schema_advisor_recommendation_status_update("org-1", "svc-1", "rec-tbl-1", &patch_body)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(updated.status.as_deref(), Some("dismissed"));

    // POST with no request body; returns HTTP 202.
    Mock::given(method("POST"))
        .and(path(format!("{rec_path}/plans")))
        .and(basic_auth("key", "secret"))
        .respond_with(accepted_json(serde_json::json!({ "planId": PLAN_ID })))
        .expect(1)
        .mount(&server)
        .await;
    let started = client
        .schema_advisor_generate_plan_from_recommendation("org-1", "svc-1", "rec-tbl-1")
        .await
        .unwrap();
    assert_eq!(started.status, Some(202));
    assert_eq!(
        started.result.unwrap().plan_id,
        Some(uuid::Uuid::parse_str(PLAN_ID).unwrap())
    );

    let requests = server.received_requests().await.unwrap();
    let post_req = requests.last().unwrap();
    assert!(
        post_req.body.is_empty(),
        "generate_plan_from_recommendation must send an empty POST body"
    );
}

#[tokio::test]
async fn schema_advisor_plans_list_generate_get_and_status_update() {
    let (server, client) = setup().await;
    let plans_path = "/v1/organizations/org-1/services/svc-1/schemaAdvisor/plans";

    // List plans with limit + cursor
    let plan_items = serde_json::json!([{
        "planId": PLAN_ID,
        "status": "ready",
        "createdAt": "2026-12-07T21:16:00Z",
        "errorMessage": null,
        "errorCode": null
    }]);
    Mock::given(method("GET"))
        .and(path(plans_path))
        .and(basic_auth("key", "secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "req-test",
            "result": plan_items,
            "limit": 20,
            "totalCount": 1,
            "nextCursor": null
        })))
        .expect(1)
        .mount(&server)
        .await;
    let listed = client
        .schema_advisor_list_plans("org-1", "svc-1", Some(20), Some("page-1"))
        .await
        .unwrap();
    assert_eq!(listed.limit, Some(20));
    assert_eq!(listed.total_count, Some(1));
    assert_eq!(listed.next_cursor, None);
    assert_eq!(listed.result.as_ref().unwrap().len(), 1);
    assert_eq!(
        listed.result.unwrap()[0].plan_id,
        Some(uuid::Uuid::parse_str(PLAN_ID).unwrap())
    );

    // Generate plan: minimal (no database) and maximal (with database), HTTP 202
    for (req_body, expected_json) in [
        (
            SchemaAdvisorGeneratePlanRequest {
                database: None,
                prompt: "Optimize ORDER BY".into(),
                table: "events".into(),
            },
            serde_json::json!({
                "prompt": "Optimize ORDER BY",
                "table": "events"
            }),
        ),
        (
            SchemaAdvisorGeneratePlanRequest {
                database: Some("analytics".into()),
                prompt: "Optimize ORDER BY".into(),
                table: "events".into(),
            },
            serde_json::json!({
                "database": "analytics",
                "prompt": "Optimize ORDER BY",
                "table": "events"
            }),
        ),
    ] {
        Mock::given(method("POST"))
            .and(path(plans_path))
            .and(basic_auth("key", "secret"))
            .and(body_json(expected_json))
            .respond_with(accepted_json(serde_json::json!({ "planId": PLAN_ID })))
            .expect(1)
            .mount(&server)
            .await;
        let resp = client
            .schema_advisor_generate_plan("org-1", "svc-1", &req_body)
            .await
            .unwrap();
        assert_eq!(resp.status, Some(202));
        assert_eq!(
            resp.result.unwrap().plan_id,
            Some(uuid::Uuid::parse_str(PLAN_ID).unwrap())
        );
    }

    // Get plan
    let plan_path = format!("{plans_path}/{PLAN_ID}");
    Mock::given(method("GET"))
        .and(path(&plan_path))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(sample_plan("plan_waiting_for_approval")))
        .expect(1)
        .mount(&server)
        .await;
    let plan = client
        .schema_advisor_get_plan("org-1", "svc-1", PLAN_ID)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(plan.plan_id, Some(uuid::Uuid::parse_str(PLAN_ID).unwrap()));
    assert_eq!(plan.recommendation_id.as_deref(), Some("rec-tbl-1"));
    assert_eq!(
        plan.source_table.as_ref().unwrap().database.as_deref(),
        Some("analytics")
    );
    assert_eq!(
        plan.support
            .as_ref()
            .unwrap()
            .deployment
            .as_ref()
            .unwrap()
            .supported,
        Some(false)
    );

    // Update plan status
    let approve_body = SchemaAdvisorPlanStatusPatchRequest {
        command: Some(SchemaAdvisorPlanStatusPatchRequestCommand::Approve),
    };
    Mock::given(method("PATCH"))
        .and(path(format!("{plan_path}/status")))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({ "command": "approve" })))
        .respond_with(ok_json(sample_plan("ready")))
        .expect(1)
        .mount(&server)
        .await;
    let approved = client
        .schema_advisor_plan_status_update("org-1", "svc-1", PLAN_ID, &approve_body)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(approved.status.as_deref(), Some("ready"));

    let requests = server.received_requests().await.unwrap();
    let list_query: std::collections::HashMap<_, _> =
        requests[0].url.query_pairs().into_owned().collect();
    assert_eq!(
        list_query,
        std::collections::HashMap::from([
            ("limit".to_owned(), "20".to_owned()),
            ("cursor".to_owned(), "page-1".to_owned()),
        ])
    );
}

#[tokio::test]
async fn schema_advisor_benchmarks_list_start_get_and_cancel() {
    let (server, client) = setup().await;
    let benchmarks_path =
        format!("/v1/organizations/org-1/services/svc-1/schemaAdvisor/plans/{PLAN_ID}/benchmarks");

    // List benchmarks
    Mock::given(method("GET"))
        .and(path(&benchmarks_path))
        .and(basic_auth("key", "secret"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "req-test",
            "result": [{
                "benchmarkId": BENCHMARK_ID,
                "status": "running",
                "startedAt": "2026-12-07T21:16:00Z",
                "completedAt": null,
                "errorMessage": null
            }],
            "limit": 10,
            "totalCount": 1,
            "nextCursor": "bench-next"
        })))
        .expect(1)
        .mount(&server)
        .await;
    let list = client
        .schema_advisor_list_benchmarks("org-1", "svc-1", PLAN_ID, Some(10), Some("bench-cur"))
        .await
        .unwrap();
    assert_eq!(list.limit, Some(10));
    assert_eq!(list.next_cursor.as_deref(), Some("bench-next"));
    assert_eq!(
        list.result.unwrap()[0].benchmark_id,
        Some(uuid::Uuid::parse_str(BENCHMARK_ID).unwrap())
    );

    // Start benchmark (HTTP 202)
    let start_body = SchemaAdvisorStartBenchmarkBody {
        target: "source".into(),
    };
    Mock::given(method("POST"))
        .and(path(&benchmarks_path))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({ "target": "source" })))
        .respond_with(accepted_json(
            serde_json::json!({ "benchmarkId": BENCHMARK_ID }),
        ))
        .expect(1)
        .mount(&server)
        .await;
    let started = client
        .schema_advisor_start_benchmark("org-1", "svc-1", PLAN_ID, &start_body)
        .await
        .unwrap();
    assert_eq!(started.status, Some(202));
    assert_eq!(
        started.result.unwrap().benchmark_id,
        Some(uuid::Uuid::parse_str(BENCHMARK_ID).unwrap())
    );

    // Get benchmark
    let benchmark_path = format!("{benchmarks_path}/{BENCHMARK_ID}");
    Mock::given(method("GET"))
        .and(path(&benchmark_path))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(sample_benchmark("completed")))
        .expect(1)
        .mount(&server)
        .await;
    let bench = client
        .schema_advisor_get_benchmark("org-1", "svc-1", PLAN_ID, BENCHMARK_ID)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(
        bench.benchmark_id,
        Some(uuid::Uuid::parse_str(BENCHMARK_ID).unwrap())
    );
    assert_eq!(
        bench.summaries.as_ref().unwrap()[0]
            .baseline
            .as_ref()
            .unwrap()
            .p50_ms,
        Some(124.5)
    );
    assert_eq!(
        bench.summaries.as_ref().unwrap()[0]
            .candidate
            .as_ref()
            .unwrap()
            .p50_ms,
        Some(18.25)
    );

    // Update benchmark status (cancel)
    let cancel_body = SchemaAdvisorBenchmarkStatusPatchRequest {
        command: Some(SchemaAdvisorBenchmarkStatusPatchRequestCommand::Cancel),
    };
    Mock::given(method("PATCH"))
        .and(path(format!("{benchmark_path}/status")))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({ "command": "cancel" })))
        .respond_with(ok_json(sample_benchmark("cancelled")))
        .expect(1)
        .mount(&server)
        .await;
    let cancelled = client
        .schema_advisor_update_benchmark_status(
            "org-1",
            "svc-1",
            PLAN_ID,
            BENCHMARK_ID,
            &cancel_body,
        )
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(cancelled.status.as_deref(), Some("cancelled"));

    let requests = server.received_requests().await.unwrap();
    let list_query: std::collections::HashMap<_, _> =
        requests[0].url.query_pairs().into_owned().collect();
    assert_eq!(
        list_query,
        std::collections::HashMap::from([
            ("limit".to_owned(), "10".to_owned()),
            ("cursor".to_owned(), "bench-cur".to_owned()),
        ])
    );
}

#[tokio::test]
async fn schema_advisor_promotion_get_start_200_and_202_and_cancel() {
    let (server, client) = setup().await;
    let promotion_path =
        format!("/v1/organizations/org-1/services/svc-1/schemaAdvisor/plans/{PLAN_ID}/promotion");

    // Get promotion
    Mock::given(method("GET"))
        .and(path(&promotion_path))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(sample_promotion("completed")))
        .expect(1)
        .mount(&server)
        .await;
    let got = client
        .schema_advisor_get_promotion("org-1", "svc-1", PLAN_ID)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(got.plan_id, Some(uuid::Uuid::parse_str(PLAN_ID).unwrap()));
    assert_eq!(got.rows_copied.as_deref(), Some("9007199254740993"));
    assert_eq!(
        got.verification.as_ref().unwrap().result.as_deref(),
        Some("matched")
    );

    // Start promotion returning HTTP 202 with empty `{}` body
    let empty_body = SchemaAdvisorStartPromotionBody::default();
    Mock::given(method("POST"))
        .and(path(&promotion_path))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({})))
        .respond_with(accepted_json(sample_promotion("queued")))
        .expect(1)
        .mount(&server)
        .await;
    let started_202 = client
        .schema_advisor_start_promotion("org-1", "svc-1", PLAN_ID, &empty_body)
        .await
        .unwrap();
    assert_eq!(started_202.status, Some(202));
    assert_eq!(
        started_202.result.unwrap().status.as_deref(),
        Some("queued")
    );

    // Start promotion returning HTTP 200 with populated body
    let full_body = SchemaAdvisorStartPromotionBody {
        candidate: Some("reuseBenchmark".into()),
        verification: Some("checksum".into()),
    };
    Mock::given(method("POST"))
        .and(path(&promotion_path))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({
            "candidate": "reuseBenchmark",
            "verification": "checksum"
        })))
        .respond_with(ok_json(sample_promotion("completed")))
        .expect(1)
        .mount(&server)
        .await;
    let started_200 = client
        .schema_advisor_start_promotion("org-1", "svc-1", PLAN_ID, &full_body)
        .await
        .unwrap();
    assert_eq!(started_200.status, Some(200));
    assert_eq!(
        started_200.result.unwrap().status.as_deref(),
        Some("completed")
    );

    // Cancel promotion
    let cancel_body = SchemaAdvisorPromotionStatusPatchRequest {
        command: Some(SchemaAdvisorPromotionStatusPatchRequestCommand::Cancel),
    };
    Mock::given(method("PATCH"))
        .and(path(format!("{promotion_path}/status")))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({ "command": "cancel" })))
        .respond_with(ok_json(sample_promotion("cancelled")))
        .expect(1)
        .mount(&server)
        .await;
    let cancelled = client
        .schema_advisor_promotion_status_update("org-1", "svc-1", PLAN_ID, &cancel_body)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(cancelled.status.as_deref(), Some("cancelled"));
}

#[tokio::test]
async fn schema_advisor_finalization_get_and_status_update() {
    let (server, client) = setup().await;
    let finalization_path = format!(
        "/v1/organizations/org-1/services/svc-1/schemaAdvisor/plans/{PLAN_ID}/finalization"
    );

    Mock::given(method("GET"))
        .and(path(&finalization_path))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(sample_finalization("not_applied")))
        .expect(1)
        .mount(&server)
        .await;
    let fin = client
        .schema_advisor_get_finalization("org-1", "svc-1", PLAN_ID)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(fin.plan_id, Some(uuid::Uuid::parse_str(PLAN_ID).unwrap()));
    assert_eq!(fin.mode.as_deref(), Some("in_place"));
    assert_eq!(
        fin.availability
            .as_ref()
            .unwrap()
            .apply
            .as_ref()
            .unwrap()
            .allowed,
        Some(true)
    );
    assert_eq!(
        fin.materialization.as_ref().unwrap().started_at,
        Some("2026-12-07T21:25:00Z".parse().unwrap())
    );

    let apply_sql = "EXCHANGE TABLES analytics.events AND analytics.events_candidate";
    let patch_body = SchemaAdvisorFinalizationStatusPatchRequest {
        command: Some(SchemaAdvisorFinalizationStatusPatchRequestCommand::Apply),
        expected_sql: Some(apply_sql.into()),
    };
    Mock::given(method("PATCH"))
        .and(path(format!("{finalization_path}/status")))
        .and(basic_auth("key", "secret"))
        .and(body_json(serde_json::json!({
            "command": "apply",
            "expectedSql": apply_sql
        })))
        .respond_with(ok_json(sample_finalization("applied")))
        .expect(1)
        .mount(&server)
        .await;
    let applied = client
        .schema_advisor_finalization_status_update("org-1", "svc-1", PLAN_ID, &patch_body)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(applied.status.as_deref(), Some("applied"));
}

#[tokio::test]
async fn schema_advisor_reads_support_bearer_auth() {
    let server = MockServer::start().await;
    let client = Client::with_bearer_token(server.uri(), "token");
    for (endpoint, result) in [
        (
            "/v1/organizations/org/services/svc/schemaAdvisor/recommendations",
            serde_json::json!([]),
        ),
        (
            "/v1/organizations/org/services/svc/schemaAdvisor/plans",
            serde_json::json!([]),
        ),
        (
            &format!("/v1/organizations/org/services/svc/schemaAdvisor/plans/{PLAN_ID}"),
            serde_json::json!({}),
        ),
        (
            &format!(
                "/v1/organizations/org/services/svc/schemaAdvisor/plans/{PLAN_ID}/finalization"
            ),
            serde_json::json!({}),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(endpoint))
            .and(bearer_token("token"))
            .respond_with(ok_json(result))
            .expect(1)
            .mount(&server)
            .await;
    }

    client
        .schema_advisor_list_table_recommendations("org", "svc", None, None, None)
        .await
        .unwrap();
    client
        .schema_advisor_list_plans("org", "svc", None, None)
        .await
        .unwrap();
    client
        .schema_advisor_get_plan("org", "svc", PLAN_ID)
        .await
        .unwrap();
    client
        .schema_advisor_get_finalization("org", "svc", PLAN_ID)
        .await
        .unwrap();
}

#[tokio::test]
async fn schema_advisor_methods_propagate_api_errors() {
    for (status, body, expected_message) in [
        (
            404,
            serde_json::json!({"status": 404, "error": "Plan not found"}).to_string(),
            "Plan not found",
        ),
        (
            409,
            serde_json::json!({"status": 409, "error": "Benchmark already in progress"})
                .to_string(),
            "Benchmark already in progress",
        ),
        (500, "upstream failure".to_owned(), "upstream failure"),
    ] {
        let (server, client) = setup().await;
        Mock::given(basic_auth("key", "secret"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .expect(17)
            .mount(&server)
            .await;

        let gen_body = SchemaAdvisorGeneratePlanRequest {
            database: None,
            prompt: "Optimize".into(),
            table: "events".into(),
        };
        let bench_body = SchemaAdvisorStartBenchmarkBody {
            target: "source".into(),
        };
        let promo_body = SchemaAdvisorStartPromotionBody::default();
        let rec_patch = SchemaAdvisorTableRecommendationStatusPatchRequest {
            command: Some(SchemaAdvisorTableRecommendationStatusPatchRequestCommand::Dismiss),
        };
        let plan_patch = SchemaAdvisorPlanStatusPatchRequest {
            command: Some(SchemaAdvisorPlanStatusPatchRequestCommand::Approve),
        };
        let bench_patch = SchemaAdvisorBenchmarkStatusPatchRequest {
            command: Some(SchemaAdvisorBenchmarkStatusPatchRequestCommand::Cancel),
        };
        let promo_patch = SchemaAdvisorPromotionStatusPatchRequest {
            command: Some(SchemaAdvisorPromotionStatusPatchRequestCommand::Cancel),
        };
        let fin_patch = SchemaAdvisorFinalizationStatusPatchRequest {
            command: Some(SchemaAdvisorFinalizationStatusPatchRequestCommand::Apply),
            expected_sql: Some("ALTER TABLE t ADD INDEX i x TYPE minmax GRANULARITY 1".into()),
        };

        let errors = [
            client
                .schema_advisor_list_table_recommendations("org", "svc", None, None, None)
                .await
                .unwrap_err(),
            client
                .schema_advisor_get_table_recommendation("org", "svc", "rec-1")
                .await
                .unwrap_err(),
            client
                .schema_advisor_recommendation_status_update("org", "svc", "rec-1", &rec_patch)
                .await
                .unwrap_err(),
            client
                .schema_advisor_generate_plan_from_recommendation("org", "svc", "rec-1")
                .await
                .unwrap_err(),
            client
                .schema_advisor_list_plans("org", "svc", None, None)
                .await
                .unwrap_err(),
            client
                .schema_advisor_generate_plan("org", "svc", &gen_body)
                .await
                .unwrap_err(),
            client
                .schema_advisor_get_plan("org", "svc", PLAN_ID)
                .await
                .unwrap_err(),
            client
                .schema_advisor_plan_status_update("org", "svc", PLAN_ID, &plan_patch)
                .await
                .unwrap_err(),
            client
                .schema_advisor_list_benchmarks("org", "svc", PLAN_ID, None, None)
                .await
                .unwrap_err(),
            client
                .schema_advisor_start_benchmark("org", "svc", PLAN_ID, &bench_body)
                .await
                .unwrap_err(),
            client
                .schema_advisor_get_benchmark("org", "svc", PLAN_ID, BENCHMARK_ID)
                .await
                .unwrap_err(),
            client
                .schema_advisor_update_benchmark_status(
                    "org",
                    "svc",
                    PLAN_ID,
                    BENCHMARK_ID,
                    &bench_patch,
                )
                .await
                .unwrap_err(),
            client
                .schema_advisor_get_promotion("org", "svc", PLAN_ID)
                .await
                .unwrap_err(),
            client
                .schema_advisor_start_promotion("org", "svc", PLAN_ID, &promo_body)
                .await
                .unwrap_err(),
            client
                .schema_advisor_promotion_status_update("org", "svc", PLAN_ID, &promo_patch)
                .await
                .unwrap_err(),
            client
                .schema_advisor_get_finalization("org", "svc", PLAN_ID)
                .await
                .unwrap_err(),
            client
                .schema_advisor_finalization_status_update("org", "svc", PLAN_ID, &fin_patch)
                .await
                .unwrap_err(),
        ];

        for error in errors {
            assert!(
                matches!(
                    error,
                    clickhouse_cloud_api::Error::Api {
                        status: actual_status,
                        message
                    } if actual_status == status && message == expected_message
                ),
                "unexpected error for status {status}"
            );
        }
    }
}
