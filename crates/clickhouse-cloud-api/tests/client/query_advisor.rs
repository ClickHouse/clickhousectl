use clickhouse_cloud_api::{Client, models::*};
use wiremock::matchers::{basic_auth, bearer_token, body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::{ok_json, setup};

fn sample_query_recommendation(status: &str) -> serde_json::Value {
    serde_json::json!({
        "id": "rec-query-1",
        "kind": "json_extract",
        "severity": "high",
        "metadata": {
            "column": "payload",
            "occurrences": 42
        },
        "message": "Consider materializing extracted JSON paths.",
        "normalizedQueryHash": "hash-abc-123",
        "createdAt": "2026-12-07T21:16:00Z",
        "status": status
    })
}

#[tokio::test]
async fn query_advisor_list_recommendations_encodes_params_and_reads_pagination() {
    let cases = [
        (None, None, None),
        (Some(25), None, None),
        (None, Some("cur+/=&? page"), None),
        (None, None, Some("hash-abc-123")),
        (Some(50), Some("cur-2"), Some("hash-xyz")),
    ];

    for (limit, cursor, normalized_query_hash) in cases {
        let (server, client) = setup().await;
        let items = serde_json::json!([sample_query_recommendation("active")]);
        Mock::given(method("GET"))
            .and(path(
                "/v1/organizations/org-1/services/svc-1/queryAdvisor/recommendations",
            ))
            .and(basic_auth("key", "secret"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "status": 200,
                "requestId": "req-test",
                "result": items,
                "limit": 25,
                "totalCount": 3,
                "nextCursor": "next-page"
            })))
            .expect(1)
            .mount(&server)
            .await;

        let response = client
            .query_advisor_list_recommendations(
                "org-1",
                "svc-1",
                limit,
                cursor,
                normalized_query_hash,
            )
            .await
            .unwrap();
        assert_eq!(response.status, Some(200));
        assert_eq!(response.limit, Some(25));
        assert_eq!(response.total_count, Some(3));
        assert_eq!(response.next_cursor.as_deref(), Some("next-page"));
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
        if let Some(hash) = normalized_query_hash {
            expected.insert("normalizedQueryHash".to_owned(), hash.to_owned());
        }
        assert_eq!(query, expected);
        if limit.is_none() && cursor.is_none() && normalized_query_hash.is_none() {
            assert!(requests[0].url.query().is_none());
        }
        assert!(requests[0].body.is_empty());
    }
}

#[tokio::test]
async fn query_advisor_list_recommendations_last_page_has_null_next_cursor() {
    let (server, client) = setup().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/org-1/services/svc-1/queryAdvisor/recommendations",
        ))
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
        .query_advisor_list_recommendations("org-1", "svc-1", None, None, None)
        .await
        .unwrap();
    assert_eq!(response.result, Some(vec![]));
    assert_eq!(response.limit, Some(100));
    assert_eq!(response.total_count, Some(0));
    assert_eq!(response.next_cursor, None);
}

#[tokio::test]
async fn query_advisor_get_and_update_status_use_recommendation_paths() {
    let (server, client) = setup().await;
    let rec_path =
        "/v1/organizations/org-1/services/svc-1/queryAdvisor/recommendations/rec-query-1";

    let active = sample_query_recommendation("active");
    Mock::given(method("GET"))
        .and(path(rec_path))
        .and(basic_auth("key", "secret"))
        .respond_with(ok_json(active.clone()))
        .expect(1)
        .mount(&server)
        .await;

    let got = client
        .query_advisor_get_recommendation("org-1", "svc-1", "rec-query-1")
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(got.id.as_deref(), Some("rec-query-1"));
    assert_eq!(got.normalized_query_hash.as_deref(), Some("hash-abc-123"));
    assert_eq!(
        got.created_at,
        Some("2026-12-07T21:16:00Z".parse().unwrap())
    );
    assert_eq!(serde_json::to_value(&got).unwrap(), active);

    let dismissed = sample_query_recommendation("dismissed");
    let patch_body = QueryAdvisorRecommendationStatusPatchRequest {
        command: Some(QueryAdvisorRecommendationStatusPatchRequestCommand::Dismiss),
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
        .query_advisor_recommendation_status_update("org-1", "svc-1", "rec-query-1", &patch_body)
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(updated.status.as_deref(), Some("dismissed"));
    assert_eq!(serde_json::to_value(&updated).unwrap(), dismissed);
}

#[tokio::test]
async fn query_advisor_reads_support_bearer_auth() {
    let server = MockServer::start().await;
    let client = Client::with_bearer_token(server.uri(), "token");
    for (endpoint, result) in [
        (
            "/v1/organizations/org/services/svc/queryAdvisor/recommendations",
            serde_json::json!([]),
        ),
        (
            "/v1/organizations/org/services/svc/queryAdvisor/recommendations/rec-1",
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
        .query_advisor_list_recommendations("org", "svc", None, None, None)
        .await
        .unwrap();
    client
        .query_advisor_get_recommendation("org", "svc", "rec-1")
        .await
        .unwrap();
}

#[tokio::test]
async fn query_advisor_methods_propagate_api_errors() {
    for (status, body, expected_message) in [
        (
            404,
            serde_json::json!({"status": 404, "error": "Recommendation not found"}).to_string(),
            "Recommendation not found",
        ),
        (
            409,
            serde_json::json!({"status": 409, "error": "Conflict"}).to_string(),
            "Conflict",
        ),
        (500, "internal error".to_owned(), "internal error"),
    ] {
        let (server, client) = setup().await;
        Mock::given(basic_auth("key", "secret"))
            .respond_with(ResponseTemplate::new(status).set_body_string(body))
            .expect(3)
            .mount(&server)
            .await;

        let patch = QueryAdvisorRecommendationStatusPatchRequest {
            command: Some(QueryAdvisorRecommendationStatusPatchRequestCommand::Dismiss),
        };
        let errors = [
            client
                .query_advisor_list_recommendations("org", "svc", None, None, None)
                .await
                .unwrap_err(),
            client
                .query_advisor_get_recommendation("org", "svc", "rec-1")
                .await
                .unwrap_err(),
            client
                .query_advisor_recommendation_status_update("org", "svc", "rec-1", &patch)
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
