//! `cloud activity` (src/cloud/activity.rs).

use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::support::*;

/// The API treats `to_date` as exclusive, so `--to-date 2024-03-01` sends `2024-03-02`.
#[tokio::test]
async fn activity_list_without_from_date_covers_the_seven_days_ending_on_to_date() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(
            "/v1/organizations/a0000000-0000-4000-8000-000000000001/activities",
        ))
        .and(query_param("from_date", "2024-02-24"))
        .and(query_param("to_date", "2024-03-02"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "status": 200,
            "requestId": "stub-activity-list",
            "result": []
        })))
        .expect(1)
        .mount(&mock)
        .await;

    let output = invoke_cli_with_cloud_credentials(
        &mock,
        &[
            "activity",
            "list",
            "--org",
            "a0000000-0000-4000-8000-000000000001",
            "--to-date",
            "2024-03-01",
        ],
    );

    assert_success(&output);
}
