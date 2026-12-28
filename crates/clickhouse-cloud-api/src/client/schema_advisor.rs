use super::Client;
use crate::error::Error;
use crate::meta::operations;
use crate::models::*;

impl Client {
    /// List active Schema Advisor table recommendations for a ClickHouse service (Beta).
    ///
    /// Ordered by table name then recommendation ID. The server defaults `limit`
    /// to 100 (maximum 100). Pass the response's `next_cursor` as `cursor` until
    /// it is `None`.
    pub async fn schema_advisor_list_table_recommendations(
        &self,
        organization_id: &str,
        service_id: &str,
        limit: Option<i64>,
        cursor: Option<&str>,
        table_name: Option<&str>,
    ) -> Result<ApiResponse<Vec<SchemaAdvisorTableRecommendationResponse>>, Error> {
        let mut req = self.request(
            &operations::SCHEMA_ADVISOR_LIST_TABLE_RECOMMENDATIONS,
            &[organization_id, service_id],
        )?;
        if let Some(limit) = limit {
            req = req.query(&[("limit", limit)]);
        }
        if let Some(cursor) = cursor {
            req = req.query(&[("cursor", cursor)]);
        }
        if let Some(table_name) = table_name {
            req = req.query(&[("tableName", table_name)]);
        }
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Get a single Schema Advisor table recommendation from the latest report (Beta).
    pub async fn schema_advisor_get_table_recommendation(
        &self,
        organization_id: &str,
        service_id: &str,
        recommendation_id: &str,
    ) -> Result<ApiResponse<SchemaAdvisorTableRecommendationResponse>, Error> {
        let req = self.request(
            &operations::SCHEMA_ADVISOR_GET_TABLE_RECOMMENDATION,
            &[organization_id, service_id, recommendation_id],
        )?;
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Update a Schema Advisor table recommendation's status (Beta).
    ///
    /// Dismissing hides the recommendation from
    /// [`Client::schema_advisor_list_table_recommendations`];
    /// [`Client::schema_advisor_get_table_recommendation`] continues to return it
    /// with `status: "dismissed"`.
    pub async fn schema_advisor_recommendation_status_update(
        &self,
        organization_id: &str,
        service_id: &str,
        recommendation_id: &str,
        body: &SchemaAdvisorTableRecommendationStatusPatchRequest,
    ) -> Result<ApiResponse<SchemaAdvisorTableRecommendationResponse>, Error> {
        let req = self
            .request(
                &operations::SCHEMA_ADVISOR_RECOMMENDATION_STATUS_UPDATE,
                &[organization_id, service_id, recommendation_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Start asynchronous plan generation from an active table recommendation (Beta).
    ///
    /// Returns HTTP 202 with the new plan's ID; poll [`Client::schema_advisor_get_plan`]
    /// for progress.
    pub async fn schema_advisor_generate_plan_from_recommendation(
        &self,
        organization_id: &str,
        service_id: &str,
        recommendation_id: &str,
    ) -> Result<ApiResponse<SchemaAdvisorStartPlanGenerationResult>, Error> {
        let req = self.request(
            &operations::SCHEMA_ADVISOR_GENERATE_PLAN_FROM_RECOMMENDATION,
            &[organization_id, service_id, recommendation_id],
        )?;
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// List Schema Advisor plans for a ClickHouse service, newest first (Beta).
    ///
    /// The server defaults `limit` to 100 (maximum 100). Pass the response's
    /// `next_cursor` as `cursor` until it is `None`.
    pub async fn schema_advisor_list_plans(
        &self,
        organization_id: &str,
        service_id: &str,
        limit: Option<i64>,
        cursor: Option<&str>,
    ) -> Result<ApiResponse<Vec<SchemaAdvisorPlanListItem>>, Error> {
        let mut req = self.request(
            &operations::SCHEMA_ADVISOR_LIST_PLANS,
            &[organization_id, service_id],
        )?;
        if let Some(limit) = limit {
            req = req.query(&[("limit", limit)]);
        }
        if let Some(cursor) = cursor {
            req = req.query(&[("cursor", cursor)]);
        }
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Start asynchronous generation of a Schema Advisor plan from a prompt (Beta).
    ///
    /// Returns HTTP 202 with the new plan's ID; poll [`Client::schema_advisor_get_plan`]
    /// for progress.
    pub async fn schema_advisor_generate_plan(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &SchemaAdvisorGeneratePlanRequest,
    ) -> Result<ApiResponse<SchemaAdvisorStartPlanGenerationResult>, Error> {
        let req = self
            .request(
                &operations::SCHEMA_ADVISOR_GENERATE_PLAN,
                &[organization_id, service_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Get a Schema Advisor plan (Beta).
    pub async fn schema_advisor_get_plan(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
    ) -> Result<ApiResponse<SchemaAdvisorGetPlanResponse>, Error> {
        let req = self.request(
            &operations::SCHEMA_ADVISOR_GET_PLAN,
            &[organization_id, service_id, plan_id],
        )?;
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Update a Schema Advisor plan's status (Beta).
    ///
    /// `approve` approves a plan waiting for approval; `dismiss` hides the plan
    /// from the plan list and drops its sandbox tables.
    pub async fn schema_advisor_plan_status_update(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
        body: &SchemaAdvisorPlanStatusPatchRequest,
    ) -> Result<ApiResponse<SchemaAdvisorGetPlanResponse>, Error> {
        let req = self
            .request(
                &operations::SCHEMA_ADVISOR_PLAN_STATUS_UPDATE,
                &[organization_id, service_id, plan_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// List Schema Advisor benchmarks for a plan (Beta).
    ///
    /// The server defaults `limit` to 100 (maximum 100). Pass the response's
    /// `next_cursor` as `cursor` until it is `None`.
    pub async fn schema_advisor_list_benchmarks(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
        limit: Option<i64>,
        cursor: Option<&str>,
    ) -> Result<ApiResponse<Vec<SchemaAdvisorBenchmarkListItem>>, Error> {
        let mut req = self.request(
            &operations::SCHEMA_ADVISOR_LIST_BENCHMARKS,
            &[organization_id, service_id, plan_id],
        )?;
        if let Some(limit) = limit {
            req = req.query(&[("limit", limit)]);
        }
        if let Some(cursor) = cursor {
            req = req.query(&[("cursor", cursor)]);
        }
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Start an asynchronous benchmark for an approved Schema Advisor plan (Beta).
    ///
    /// Returns HTTP 202 with the benchmark run's ID; poll
    /// [`Client::schema_advisor_get_benchmark`] for progress and results.
    pub async fn schema_advisor_start_benchmark(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
        body: &SchemaAdvisorStartBenchmarkBody,
    ) -> Result<ApiResponse<SchemaAdvisorStartBenchmarkResult>, Error> {
        let req = self
            .request(
                &operations::SCHEMA_ADVISOR_START_BENCHMARK,
                &[organization_id, service_id, plan_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Get a Schema Advisor benchmark run and its impact analysis (Beta).
    pub async fn schema_advisor_get_benchmark(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
        benchmark_id: &str,
    ) -> Result<ApiResponse<SchemaAdvisorBenchmarkResponse>, Error> {
        let req = self.request(
            &operations::SCHEMA_ADVISOR_GET_BENCHMARK,
            &[organization_id, service_id, plan_id, benchmark_id],
        )?;
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Update a Schema Advisor benchmark run's status (Beta).
    ///
    /// `cancel` requests cancellation of a running benchmark.
    pub async fn schema_advisor_update_benchmark_status(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
        benchmark_id: &str,
        body: &SchemaAdvisorBenchmarkStatusPatchRequest,
    ) -> Result<ApiResponse<SchemaAdvisorBenchmarkResponse>, Error> {
        let req = self
            .request(
                &operations::SCHEMA_ADVISOR_UPDATE_BENCHMARK_STATUS,
                &[organization_id, service_id, plan_id, benchmark_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Get a Schema Advisor plan's promotion run (Beta).
    pub async fn schema_advisor_get_promotion(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
    ) -> Result<ApiResponse<SchemaAdvisorPromotionRun>, Error> {
        let req = self.request(
            &operations::SCHEMA_ADVISOR_GET_PROMOTION,
            &[organization_id, service_id, plan_id],
        )?;
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Start copying the source table into a candidate table for promotion (Beta).
    ///
    /// Accepts both HTTP 200 and HTTP 202 success responses. Poll
    /// [`Client::schema_advisor_get_promotion`] until the run completes.
    pub async fn schema_advisor_start_promotion(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
        body: &SchemaAdvisorStartPromotionBody,
    ) -> Result<ApiResponse<SchemaAdvisorPromotionRun>, Error> {
        let req = self
            .request(
                &operations::SCHEMA_ADVISOR_START_PROMOTION,
                &[organization_id, service_id, plan_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Update a Schema Advisor promotion run's status (Beta).
    ///
    /// `cancel` requests cancellation of a running promotion.
    pub async fn schema_advisor_promotion_status_update(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
        body: &SchemaAdvisorPromotionStatusPatchRequest,
    ) -> Result<ApiResponse<SchemaAdvisorPromotionRun>, Error> {
        let req = self
            .request(
                &operations::SCHEMA_ADVISOR_PROMOTION_STATUS_UPDATE,
                &[organization_id, service_id, plan_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Get a Schema Advisor plan's finalization state and SQL (Beta).
    pub async fn schema_advisor_get_finalization(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
    ) -> Result<ApiResponse<SchemaAdvisorFinalization>, Error> {
        let req = self.request(
            &operations::SCHEMA_ADVISOR_GET_FINALIZATION,
            &[organization_id, service_id, plan_id],
        )?;
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Run a finalization command (`apply`, `materialize`, or `cleanup`) on a plan (Beta).
    pub async fn schema_advisor_finalization_status_update(
        &self,
        organization_id: &str,
        service_id: &str,
        plan_id: &str,
        body: &SchemaAdvisorFinalizationStatusPatchRequest,
    ) -> Result<ApiResponse<SchemaAdvisorFinalization>, Error> {
        let req = self
            .request(
                &operations::SCHEMA_ADVISOR_FINALIZATION_STATUS_UPDATE,
                &[organization_id, service_id, plan_id],
            )?
            .json(body);
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }
}
