use clickhouse_cloud_api::Client;
use clickhouse_cloud_api::models::*;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer};

use crate::ok_json;

// ===========================================================================
// Claimable organization
// ===========================================================================

#[tokio::test]
async fn claimable_organization_create_posts_an_empty_body_without_auth() {
    let s = MockServer::start().await;
    let c = Client::with_base_url(s.uri(), "", "");

    Mock::given(method("POST"))
        .and(path("/v1/claimable"))
        .and(body_json(serde_json::json!({})))
        .respond_with(ok_json(serde_json::json!({
            "organizationId": "4f1d2c3b-5a6e-4f70-8a9b-0c1d2e3f4a5b",
            "apiKey": { "keyId": "key-1", "keySecret": "secret-1" },
            "expiresAt": "2026-11-25T12:00:00Z",
            "limits": {
                "creditUsd": 25,
                "tier": "BASIC",
                "clickHouseServices": 1,
                "postgresServices": 1,
                "clickHouseMemoryGb": 8
            }
        })))
        .expect(1)
        .mount(&s)
        .await;

    let org = c
        .claimable_organization_create(&ClaimableOrganizationPostRequest::default())
        .await
        .unwrap()
        .result
        .unwrap();
    assert_eq!(
        org.organization_id.as_deref(),
        Some("4f1d2c3b-5a6e-4f70-8a9b-0c1d2e3f4a5b")
    );
    let key = org.api_key.unwrap();
    assert_eq!(key.key_id.as_deref(), Some("key-1"));
    assert_eq!(key.key_secret.as_deref(), Some("secret-1"));
    assert_eq!(
        org.expires_at,
        Some("2026-11-25T12:00:00Z".parse().unwrap())
    );
    assert_eq!(
        org.limits,
        Some(serde_json::json!({
            "creditUsd": 25,
            "tier": "BASIC",
            "clickHouseServices": 1,
            "postgresServices": 1,
            "clickHouseMemoryGb": 8
        }))
    );

    let requests = s.received_requests().await.unwrap();
    assert!(!requests[0].headers.contains_key("authorization"));
}
