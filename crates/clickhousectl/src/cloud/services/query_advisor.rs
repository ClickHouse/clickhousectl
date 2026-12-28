use crate::cloud::client::{CloudClient, Result as CloudResult};
use crate::cloud::output::{or_absent, print_human};
use crate::cloud::shared::{format_rfc3339, resolve_org_id};
use clickhouse_cloud_api::models::{
    QueryAdvisorRecommendation, QueryAdvisorRecommendationStatusPatchRequest,
    QueryAdvisorRecommendationStatusPatchRequestCommand,
};
use tabled::{Table, Tabled, settings::Style};

fn build_query_advisor_dismiss_request() -> QueryAdvisorRecommendationStatusPatchRequest {
    QueryAdvisorRecommendationStatusPatchRequest {
        command: Some(QueryAdvisorRecommendationStatusPatchRequestCommand::Dismiss),
    }
}

fn print_recommendation(
    recommendation: &QueryAdvisorRecommendation,
    json: bool,
) -> CloudResult<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(recommendation)?);
    } else {
        print_human(recommendation)?;
    }
    Ok(())
}

pub(super) async fn query_advisor_list(
    client: &CloudClient,
    service_id: &str,
    normalized_query_hash: Option<&str>,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let recommendations = client
        .list_query_advisor_recommendations(&org_id, service_id, normalized_query_hash)
        .await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&recommendations)?);
        return Ok(());
    }
    if recommendations.is_empty() {
        println!("No Query Advisor recommendations found");
        return Ok(());
    }
    println!("{}", format_recommendations_table(recommendations));
    Ok(())
}

fn format_recommendations_table(recommendations: Vec<QueryAdvisorRecommendation>) -> String {
    #[derive(Tabled)]
    struct Row {
        #[tabled(rename = "ID")]
        id: String,
        #[tabled(rename = "Severity")]
        severity: String,
        #[tabled(rename = "Kind")]
        kind: String,
        #[tabled(rename = "Query hash")]
        query_hash: String,
        #[tabled(rename = "Status")]
        status: String,
        #[tabled(rename = "Created")]
        created: String,
    }
    let rows: Vec<Row> = recommendations
        .into_iter()
        .map(|recommendation| Row {
            id: or_absent(recommendation.id),
            severity: or_absent(recommendation.severity),
            kind: or_absent(recommendation.kind),
            query_hash: or_absent(recommendation.normalized_query_hash),
            status: or_absent(recommendation.status),
            created: or_absent(recommendation.created_at.map(format_rfc3339)),
        })
        .collect();
    Table::new(rows).with(Style::markdown()).to_string()
}

pub(super) async fn query_advisor_get(
    client: &CloudClient,
    service_id: &str,
    recommendation_id: &str,
    json: bool,
) -> CloudResult<()> {
    let org_id = resolve_org_id(client).await?;
    let recommendation = client
        .get_query_advisor_recommendation(&org_id, service_id, recommendation_id)
        .await?;
    print_recommendation(&recommendation, json)
}

pub(super) async fn query_advisor_dismiss(
    client: &CloudClient,
    service_id: &str,
    recommendation_id: &str,
    json: bool,
) -> CloudResult<()> {
    let request = build_query_advisor_dismiss_request();
    let org_id = resolve_org_id(client).await?;
    let recommendation = client
        .update_query_advisor_recommendation_status(
            &org_id,
            service_id,
            recommendation_id,
            &request,
        )
        .await?;
    print_recommendation(&recommendation, json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_query_advisor_dismiss_request_serializes_dismiss_command() {
        let request = build_query_advisor_dismiss_request();
        assert_eq!(
            request.command,
            Some(QueryAdvisorRecommendationStatusPatchRequestCommand::Dismiss)
        );
        assert_eq!(
            serde_json::to_value(&request).unwrap(),
            serde_json::json!({"command": "dismiss"})
        );
    }

    #[test]
    fn format_recommendations_table_renders_present_and_absent_fields() {
        let rendered = format_recommendations_table(vec![
            QueryAdvisorRecommendation {
                id: Some("rec-1".into()),
                severity: Some("high".into()),
                kind: Some("json_extract".into()),
                normalized_query_hash: Some("hash-1".into()),
                status: Some("active".into()),
                created_at: Some("2026-12-07T21:16:00Z".parse().unwrap()),
                ..Default::default()
            },
            QueryAdvisorRecommendation::default(),
        ]);
        for expected in [
            "rec-1",
            "high",
            "json_extract",
            "hash-1",
            "active",
            "2026-12-07T21:16:00Z",
            "| -",
        ] {
            assert!(rendered.contains(expected), "{expected}: {rendered}");
        }
    }
}
