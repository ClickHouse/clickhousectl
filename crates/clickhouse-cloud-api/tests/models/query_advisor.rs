use clickhouse_cloud_api::models::*;

#[test]
fn query_advisor_recommendation_round_trips_and_ignores_unknown_fields() {
    let wire = serde_json::json!({
        "createdAt": "2026-12-07T21:16:00Z",
        "id": "rec-query-1",
        "kind": "json_extract",
        "message": "Avoid repeated JSONExtract calls in hot filters.",
        "metadata": {
            "count": 12,
            "path": "payload.user.id"
        },
        "normalizedQueryHash": "1234567890abcdef",
        "severity": "medium",
        "status": "active"
    });
    let mut with_extra = wire.clone();
    with_extra["futureField"] = serde_json::json!({"nested": true});

    let rec: QueryAdvisorRecommendation = serde_json::from_value(with_extra).unwrap();
    assert_eq!(
        rec.created_at,
        Some("2026-12-07T21:16:00Z".parse().unwrap())
    );
    assert_eq!(rec.id.as_deref(), Some("rec-query-1"));
    assert_eq!(
        rec.normalized_query_hash.as_deref(),
        Some("1234567890abcdef")
    );
    assert_eq!(serde_json::to_value(&rec).unwrap(), wire);
}

#[test]
fn query_advisor_recommendation_tolerates_empty_and_all_null_payloads() {
    for wire in [
        serde_json::json!({}),
        serde_json::json!({
            "createdAt": null,
            "id": null,
            "kind": null,
            "message": null,
            "metadata": null,
            "normalizedQueryHash": null,
            "severity": null,
            "status": null
        }),
    ] {
        let rec: QueryAdvisorRecommendation = serde_json::from_value(wire).unwrap();
        assert_eq!(rec, QueryAdvisorRecommendation::default());
        assert_eq!(serde_json::to_value(rec).unwrap(), serde_json::json!({}));
    }
}

#[test]
fn query_advisor_status_patch_command_enum_values_display_and_unknown() {
    assert_eq!(
        QueryAdvisorRecommendationStatusPatchRequestCommand::VALUES,
        &["dismiss"]
    );
    assert_eq!(
        QueryAdvisorRecommendationStatusPatchRequestCommand::default(),
        QueryAdvisorRecommendationStatusPatchRequestCommand::Dismiss
    );
    assert_eq!(
        QueryAdvisorRecommendationStatusPatchRequestCommand::Dismiss.to_string(),
        "dismiss"
    );

    let known: QueryAdvisorRecommendationStatusPatchRequestCommand =
        serde_json::from_value(serde_json::json!("dismiss")).unwrap();
    assert_eq!(
        known,
        QueryAdvisorRecommendationStatusPatchRequestCommand::Dismiss
    );
    assert_eq!(
        serde_json::to_value(&known).unwrap(),
        serde_json::json!("dismiss")
    );

    let unknown: QueryAdvisorRecommendationStatusPatchRequestCommand =
        serde_json::from_value(serde_json::json!("reopen")).unwrap();
    assert_eq!(
        unknown,
        QueryAdvisorRecommendationStatusPatchRequestCommand::Unknown("reopen".into())
    );
    assert_eq!(unknown.to_string(), "reopen");
    assert_eq!(
        serde_json::to_value(&unknown).unwrap(),
        serde_json::json!("reopen")
    );
}

#[test]
fn query_advisor_status_patch_request_omits_none_and_serializes_command() {
    let empty = QueryAdvisorRecommendationStatusPatchRequest::default();
    assert_eq!(serde_json::to_value(&empty).unwrap(), serde_json::json!({}));
    assert_eq!(
        serde_json::from_value::<QueryAdvisorRecommendationStatusPatchRequest>(serde_json::json!(
            {}
        ))
        .unwrap(),
        empty
    );
    assert_eq!(
        serde_json::from_value::<QueryAdvisorRecommendationStatusPatchRequest>(serde_json::json!({
            "command": null
        }))
        .unwrap(),
        empty
    );

    let dismiss = QueryAdvisorRecommendationStatusPatchRequest {
        command: Some(QueryAdvisorRecommendationStatusPatchRequestCommand::Dismiss),
    };
    assert_eq!(
        serde_json::to_value(&dismiss).unwrap(),
        serde_json::json!({ "command": "dismiss" })
    );
}
