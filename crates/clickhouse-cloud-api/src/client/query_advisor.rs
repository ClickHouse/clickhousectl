use super::Client;
use crate::error::Error;
use crate::meta::operations;
use crate::models::*;

impl Client {
    /// List active Query Advisor recommendations for a ClickHouse service (Beta).
    ///
    /// Ordered by normalized query hash then recommendation ID. The server
    /// defaults `limit` to 100 (maximum 100). Pass the response's `next_cursor`
    /// as `cursor` until it is `None`.
    pub async fn query_advisor_list_recommendations(
        &self,
        organization_id: &str,
        service_id: &str,
        limit: Option<i64>,
        cursor: Option<&str>,
        normalized_query_hash: Option<&str>,
    ) -> Result<ApiResponse<Vec<QueryAdvisorRecommendation>>, Error> {
        let mut req = self.request(
            &operations::QUERY_ADVISOR_LIST_RECOMMENDATIONS,
            &[organization_id, service_id],
        )?;
        if let Some(limit) = limit {
            req = req.query(&[("limit", limit)]);
        }
        if let Some(cursor) = cursor {
            req = req.query(&[("cursor", cursor)]);
        }
        if let Some(normalized_query_hash) = normalized_query_hash {
            req = req.query(&[("normalizedQueryHash", normalized_query_hash)]);
        }
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Get a single Query Advisor recommendation from the latest report (Beta).
    pub async fn query_advisor_get_recommendation(
        &self,
        organization_id: &str,
        service_id: &str,
        recommendation_id: &str,
    ) -> Result<ApiResponse<QueryAdvisorRecommendation>, Error> {
        let req = self.request(
            &operations::QUERY_ADVISOR_GET_RECOMMENDATION,
            &[organization_id, service_id, recommendation_id],
        )?;
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Update a Query Advisor recommendation's status (Beta).
    ///
    /// Dismissing hides the recommendation from [`Client::query_advisor_list_recommendations`];
    /// [`Client::query_advisor_get_recommendation`] continues to return it with `status: "dismissed"`.
    pub async fn query_advisor_recommendation_status_update(
        &self,
        organization_id: &str,
        service_id: &str,
        recommendation_id: &str,
        body: &QueryAdvisorRecommendationStatusPatchRequest,
    ) -> Result<ApiResponse<QueryAdvisorRecommendation>, Error> {
        let req = self
            .request(
                &operations::QUERY_ADVISOR_RECOMMENDATION_STATUS_UPDATE,
                &[organization_id, service_id, recommendation_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }
}
