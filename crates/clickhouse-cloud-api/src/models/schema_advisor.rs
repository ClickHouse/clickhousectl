use serde::{Deserialize, Serialize};

/// `SchemaAdvisorRecommendationMetadata` from the ClickHouse Cloud API (Beta).
///
/// Additional details for a table recommendation. Keys and values depend on the
/// recommendation kind.
pub type SchemaAdvisorRecommendationMetadata =
    std::collections::BTreeMap<String, serde_json::Value>;

/// Inline enum for `SchemaAdvisorTableRecommendationStatusPatchRequest.command`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum SchemaAdvisorTableRecommendationStatusPatchRequestCommand {
    #[serde(rename = "dismiss")]
    #[default]
    Dismiss,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl SchemaAdvisorTableRecommendationStatusPatchRequestCommand {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["dismiss"];
}

impl std::fmt::Display for SchemaAdvisorTableRecommendationStatusPatchRequestCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dismiss => write!(f, "dismiss"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `SchemaAdvisorBenchmarkStatusPatchRequest.command`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum SchemaAdvisorBenchmarkStatusPatchRequestCommand {
    #[serde(rename = "cancel")]
    #[default]
    Cancel,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl SchemaAdvisorBenchmarkStatusPatchRequestCommand {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["cancel"];
}

impl std::fmt::Display for SchemaAdvisorBenchmarkStatusPatchRequestCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancel => write!(f, "cancel"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `SchemaAdvisorPlanStatusPatchRequest.command`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum SchemaAdvisorPlanStatusPatchRequestCommand {
    #[serde(rename = "approve")]
    #[default]
    Approve,
    #[serde(rename = "dismiss")]
    Dismiss,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl SchemaAdvisorPlanStatusPatchRequestCommand {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["approve", "dismiss"];
}

impl std::fmt::Display for SchemaAdvisorPlanStatusPatchRequestCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Approve => write!(f, "approve"),
            Self::Dismiss => write!(f, "dismiss"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `SchemaAdvisorFinalizationStatusPatchRequest.command`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum SchemaAdvisorFinalizationStatusPatchRequestCommand {
    #[serde(rename = "apply")]
    #[default]
    Apply,
    #[serde(rename = "materialize")]
    Materialize,
    #[serde(rename = "cleanup")]
    Cleanup,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl SchemaAdvisorFinalizationStatusPatchRequestCommand {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["apply", "materialize", "cleanup"];
}

impl std::fmt::Display for SchemaAdvisorFinalizationStatusPatchRequestCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Apply => write!(f, "apply"),
            Self::Materialize => write!(f, "materialize"),
            Self::Cleanup => write!(f, "cleanup"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `SchemaAdvisorPromotionStatusPatchRequest.command`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum SchemaAdvisorPromotionStatusPatchRequestCommand {
    #[serde(rename = "cancel")]
    #[default]
    Cancel,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl SchemaAdvisorPromotionStatusPatchRequestCommand {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["cancel"];
}

impl std::fmt::Display for SchemaAdvisorPromotionStatusPatchRequestCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancel => write!(f, "cancel"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Database and table reference in Schema Advisor plan and finalization responses.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorTableRef {
    /// Database name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    /// Table name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
}

/// Table schema SQL wrapper in Schema Advisor plan responses.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorSqlSchema {
    /// `CREATE TABLE` statement for the table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sql: Option<String>,
}

/// Unresolved review issue in [`SchemaAdvisorGetPlanResponse::unresolved_issues`].
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorPlanIssue {
    /// How serious the issue is, for example `critical`, `warning`, or `info`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    /// What the automated reviewer found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Reason a Schema Advisor plan capability is unsupported.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorSupportReason {
    /// Machine-readable reason code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    /// Human-readable explanation of `code`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// Support status and reasons for a Schema Advisor plan capability.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorCapabilitySupport {
    /// Whether the capability is supported for this plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<bool>,
    /// Reasons the capability is unsupported; empty when `supported` is `true`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasons: Option<Vec<SchemaAdvisorSupportReason>>,
}

/// Capabilities supported by a generated Schema Advisor plan.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorPlanSupport {
    /// Whether a benchmark can be started for this plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub benchmark: Option<SchemaAdvisorCapabilitySupport>,
    /// Whether a promotion or apply can be started for this plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deployment: Option<SchemaAdvisorCapabilitySupport>,
}

/// Latency summary for baseline or candidate benchmark runs.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorBenchmarkLatency {
    /// Median latency in milliseconds; `None` when no run succeeded.
    #[serde(rename = "p50Ms", skip_serializing_if = "Option::is_none")]
    pub p50_ms: Option<f64>,
    /// Rows read by the query during the benchmark, as a decimal string
    /// because counts can exceed 2^53; `None` when no run succeeded on both
    /// schemas.
    #[serde(rename = "readRows", skip_serializing_if = "Option::is_none")]
    pub read_rows: Option<String>,
    /// Bytes read by the query during the benchmark, as a decimal string
    /// because counts can exceed 2^53; `None` when no run succeeded on both
    /// schemas.
    #[serde(rename = "readBytes", skip_serializing_if = "Option::is_none")]
    pub read_bytes: Option<String>,
}

/// Availability of a single Schema Advisor finalization action.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorFinalizationActionAvailability {
    /// Whether the action can run now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allowed: Option<bool>,
    /// Why the action cannot run; `None` when `allowed` is `true`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Availability of Schema Advisor finalization actions.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorFinalizationAvailability {
    /// Availability of the `apply` action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub apply: Option<SchemaAdvisorFinalizationActionAvailability>,
    /// Availability of the `cleanup` action.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleanup: Option<SchemaAdvisorFinalizationActionAvailability>,
    /// Availability of the `materialize` action (in-place plans only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub materialize: Option<SchemaAdvisorFinalizationActionAvailability>,
}

/// Materialization mutation progress for an applied in-place Schema Advisor plan.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorFinalizationMaterialization {
    /// Materialization status, for example `not_started`, `running`, `complete`, or `failed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// When the earliest materialize mutation was created.
    #[serde(rename = "startedAt", skip_serializing_if = "Option::is_none")]
    pub started_at: Option<jiff::Timestamp>,
    /// Latest fail reason of a materialize mutation that failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Verification details and outcome for a [`SchemaAdvisorPromotionRun`].
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorPromotionVerification {
    /// Verification mode, for example `rowCount` or `checksum`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Row count of the candidate table as a string; `None` until verified.
    #[serde(rename = "candidateRowCount", skip_serializing_if = "Option::is_none")]
    pub candidate_row_count: Option<String>,
    /// Verification outcome, for example `matched` or `mismatched`; `None` until verified.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
}

/// `SchemaAdvisorTableRecommendationQuery` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorTableRecommendationQuery {
    /// Normalized hash of a query that uses this table.
    #[serde(
        rename = "normalizedQueryHash",
        skip_serializing_if = "Option::is_none"
    )]
    pub normalized_query_hash: Option<String>,
    /// Database selected when that query ran.
    #[serde(rename = "currentDatabase", skip_serializing_if = "Option::is_none")]
    pub current_database: Option<String>,
}

/// `SchemaAdvisorTableRecommendationResponse` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorTableRecommendationResponse {
    /// Stable ID of the recommendation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Recommendation kind, for example `change_pk`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// How important the recommendation is, for example `low`, `medium`, or `high`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    /// Additional details for this recommendation, depending on `kind`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<SchemaAdvisorRecommendationMetadata>,
    /// Human-readable explanation of the recommendation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Queries that this active recommendation applies to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub queries: Option<Vec<SchemaAdvisorTableRecommendationQuery>>,
    /// When this recommendation was created.
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    /// Table this recommendation applies to.
    #[serde(rename = "tableName", skip_serializing_if = "Option::is_none")]
    pub table_name: Option<String>,
    /// Recommendation status, for example `active` or `dismissed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// `SchemaAdvisorTableRecommendationStatusPatchRequest` from the ClickHouse Cloud API (Beta).
///
/// The server requires `command` (currently `dismiss`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorTableRecommendationStatusPatchRequest {
    /// Command to change the recommendation status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<SchemaAdvisorTableRecommendationStatusPatchRequestCommand>,
}

/// Request body for [`crate::Client::schema_advisor_generate_plan`] (Beta).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchemaAdvisorGeneratePlanRequest {
    /// Source database; defaults to `default` when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    /// Natural-language description of the desired optimization.
    pub prompt: String,
    /// Source table to optimize.
    pub table: String,
}

/// `SchemaAdvisorStartPlanGenerationResult` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorStartPlanGenerationResult {
    /// ID of the Schema Advisor plan.
    #[serde(rename = "planId", skip_serializing_if = "Option::is_none")]
    pub plan_id: Option<uuid::Uuid>,
}

/// `SchemaAdvisorPlanListItem` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorPlanListItem {
    /// ID of the Schema Advisor plan.
    #[serde(rename = "planId", skip_serializing_if = "Option::is_none")]
    pub plan_id: Option<uuid::Uuid>,
    /// Current plan status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// When plan generation started.
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    /// Why the plan failed; `None` when the plan has no error.
    #[serde(rename = "errorMessage", skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// Machine-readable reason for `error_message`.
    #[serde(rename = "errorCode", skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// `SchemaAdvisorGetPlanResponse` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorGetPlanResponse {
    /// ID of the Schema Advisor plan.
    #[serde(rename = "planId", skip_serializing_if = "Option::is_none")]
    pub plan_id: Option<uuid::Uuid>,
    /// Current plan status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// Short human-readable name for the schema change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Concise phrase adding one concrete detail beyond the plan title.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Prompt the plan was generated from; `None` when generated from a recommendation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// ID of the recommendation the plan was generated from; `None` when generated from a prompt.
    #[serde(rename = "recommendationId", skip_serializing_if = "Option::is_none")]
    pub recommendation_id: Option<String>,
    /// When plan generation started.
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    /// Production table whose schema the plan changes.
    #[serde(rename = "sourceTable", skip_serializing_if = "Option::is_none")]
    pub source_table: Option<SchemaAdvisorTableRef>,
    /// Sandbox table with the original schema.
    #[serde(
        rename = "baselineSandboxTable",
        skip_serializing_if = "Option::is_none"
    )]
    pub baseline_sandbox_table: Option<SchemaAdvisorTableRef>,
    /// Sandbox table with the recommended schema.
    #[serde(
        rename = "candidateSandboxTable",
        skip_serializing_if = "Option::is_none"
    )]
    pub candidate_sandbox_table: Option<SchemaAdvisorTableRef>,
    /// Schema of the source table when the plan was generated.
    #[serde(rename = "originalSchema", skip_serializing_if = "Option::is_none")]
    pub original_schema: Option<SchemaAdvisorSqlSchema>,
    /// Recommended schema for the source table.
    #[serde(rename = "recommendedSchema", skip_serializing_if = "Option::is_none")]
    pub recommended_schema: Option<SchemaAdvisorSqlSchema>,
    /// Unresolved issues found by automated review.
    #[serde(rename = "unresolvedIssues", skip_serializing_if = "Option::is_none")]
    pub unresolved_issues: Option<Vec<SchemaAdvisorPlanIssue>>,
    /// Capabilities supported by this plan.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub support: Option<SchemaAdvisorPlanSupport>,
    /// Why the plan failed; `None` when the plan has no error.
    #[serde(rename = "errorMessage", skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// Machine-readable reason for `error_message`.
    #[serde(rename = "errorCode", skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// `SchemaAdvisorPlanStatusPatchRequest` from the ClickHouse Cloud API (Beta).
///
/// The server requires `command` (currently `approve` or `dismiss`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorPlanStatusPatchRequest {
    /// Command to change the plan status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<SchemaAdvisorPlanStatusPatchRequestCommand>,
}

/// `SchemaAdvisorStartBenchmarkBody` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SchemaAdvisorStartBenchmarkBody {
    /// Where to run the benchmark, for example `source` or `ephemeral`.
    pub target: String,
}

/// `SchemaAdvisorStartBenchmarkResult` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorStartBenchmarkResult {
    /// ID of the Schema Advisor benchmark run.
    #[serde(rename = "benchmarkId", skip_serializing_if = "Option::is_none")]
    pub benchmark_id: Option<uuid::Uuid>,
}

/// `SchemaAdvisorBenchmarkListItem` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorBenchmarkListItem {
    /// ID of the Schema Advisor benchmark run.
    #[serde(rename = "benchmarkId", skip_serializing_if = "Option::is_none")]
    pub benchmark_id: Option<uuid::Uuid>,
    /// Benchmark run status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// When the benchmark run started.
    #[serde(rename = "startedAt", skip_serializing_if = "Option::is_none")]
    pub started_at: Option<jiff::Timestamp>,
    /// When the benchmark run finished; `None` while still active.
    #[serde(rename = "completedAt", skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<jiff::Timestamp>,
    /// Why the run failed; `None` when the run has no error.
    #[serde(rename = "errorMessage", skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

/// `SchemaAdvisorBenchmarkQueryTemplate` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorBenchmarkQueryTemplate {
    /// ID of the query template.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Normalized SQL of the replayed query.
    #[serde(rename = "templateSql", skip_serializing_if = "Option::is_none")]
    pub template_sql: Option<String>,
}

/// `SchemaAdvisorBenchmarkSummary` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorBenchmarkSummary {
    /// ID of the replayed query template.
    #[serde(rename = "queryTemplateId", skip_serializing_if = "Option::is_none")]
    pub query_template_id: Option<String>,
    /// Latency on the source schema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline: Option<SchemaAdvisorBenchmarkLatency>,
    /// Latency on the candidate schema.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<SchemaAdvisorBenchmarkLatency>,
    /// Whether both schemas returned the same results.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub correctness: Option<String>,
}

/// `SchemaAdvisorBenchmarkResponse` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorBenchmarkResponse {
    /// ID of the Schema Advisor benchmark run.
    #[serde(rename = "benchmarkId", skip_serializing_if = "Option::is_none")]
    pub benchmark_id: Option<uuid::Uuid>,
    /// Where the benchmark runs, for example `source` or `ephemeral`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// Benchmark run status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// When the benchmark run started.
    #[serde(rename = "startedAt", skip_serializing_if = "Option::is_none")]
    pub started_at: Option<jiff::Timestamp>,
    /// When the benchmark run finished; `None` while still active.
    #[serde(rename = "completedAt", skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<jiff::Timestamp>,
    /// Why the run failed; `None` when the run has no error.
    #[serde(rename = "errorMessage", skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    /// Replayed query templates; empty until `status` is `completed`.
    #[serde(rename = "queryTemplates", skip_serializing_if = "Option::is_none")]
    pub query_templates: Option<Vec<SchemaAdvisorBenchmarkQueryTemplate>>,
    /// Per-template comparison of source and candidate schemas; empty until `status` is `completed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summaries: Option<Vec<SchemaAdvisorBenchmarkSummary>>,
}

/// `SchemaAdvisorBenchmarkStatusPatchRequest` from the ClickHouse Cloud API (Beta).
///
/// The server requires `command` (currently `cancel`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorBenchmarkStatusPatchRequest {
    /// Command to change the benchmark status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<SchemaAdvisorBenchmarkStatusPatchRequestCommand>,
}

/// `SchemaAdvisorStartPromotionBody` from the ClickHouse Cloud API (Beta).
///
/// Both fields are optional on the wire: omitting `candidate` defaults to `auto`
/// and omitting `verification` defaults to `rowCount`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorStartPromotionBody {
    /// Candidate table selection mode, for example `auto`, `reuseBenchmark`, or `create`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate: Option<String>,
    /// Verification mode, for example `rowCount` or `checksum`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification: Option<String>,
}

/// `SchemaAdvisorPromotionRun` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorPromotionRun {
    /// ID of the Schema Advisor plan.
    #[serde(rename = "planId", skip_serializing_if = "Option::is_none")]
    pub plan_id: Option<uuid::Uuid>,
    /// Promotion run status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// When the promotion run was created.
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    /// When the promotion run last changed.
    #[serde(rename = "updatedAt", skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<jiff::Timestamp>,
    /// When the promotion run started.
    #[serde(rename = "startedAt", skip_serializing_if = "Option::is_none")]
    pub started_at: Option<jiff::Timestamp>,
    /// When the promotion run finished.
    #[serde(rename = "completedAt", skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<jiff::Timestamp>,
    /// Rows the copy read from the source table, as a string because counts can exceed `2^53`.
    #[serde(rename = "rowsCopied", skip_serializing_if = "Option::is_none")]
    pub rows_copied: Option<String>,
    /// Where the candidate table came from, for example `benchmark` or `promotion`.
    #[serde(rename = "candidateSource", skip_serializing_if = "Option::is_none")]
    pub candidate_source: Option<String>,
    /// Whether the run started without a completed benchmark.
    #[serde(rename = "bypassedBenchmark", skip_serializing_if = "Option::is_none")]
    pub bypassed_benchmark: Option<bool>,
    /// Verification mode and outcome for the candidate table.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification: Option<SchemaAdvisorPromotionVerification>,
    /// Machine-readable reason for `error_message`.
    #[serde(rename = "errorCode", skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    /// Why the run failed or was cancelled.
    #[serde(rename = "errorMessage", skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
}

/// `SchemaAdvisorPromotionStatusPatchRequest` from the ClickHouse Cloud API (Beta).
///
/// The server requires `command` (currently `cancel`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorPromotionStatusPatchRequest {
    /// Command to change the promotion status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<SchemaAdvisorPromotionStatusPatchRequestCommand>,
}

/// `SchemaAdvisorFinalization` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorFinalization {
    /// ID of the Schema Advisor plan.
    #[serde(rename = "planId", skip_serializing_if = "Option::is_none")]
    pub plan_id: Option<uuid::Uuid>,
    /// How the schema change is applied, for example `cutover` or `in_place`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Which finalization actions can run now and why not.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub availability: Option<SchemaAdvisorFinalizationAvailability>,
    /// SQL that applies the schema change to the live table.
    #[serde(rename = "applySql", skip_serializing_if = "Option::is_none")]
    pub apply_sql: Option<String>,
    /// Semicolon-separated `MATERIALIZE` statements for in-place plans.
    #[serde(rename = "materializeSql", skip_serializing_if = "Option::is_none")]
    pub materialize_sql: Option<String>,
    /// Materialization mutation progress for applied in-place plans.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub materialization: Option<SchemaAdvisorFinalizationMaterialization>,
    /// SQL that drops the sandbox tables.
    #[serde(rename = "cleanupSql", skip_serializing_if = "Option::is_none")]
    pub cleanup_sql: Option<String>,
    /// Production table the plan changes.
    #[serde(rename = "sourceTable", skip_serializing_if = "Option::is_none")]
    pub source_table: Option<SchemaAdvisorTableRef>,
    /// Sandbox table with the recommended schema.
    #[serde(
        rename = "candidateSandboxTable",
        skip_serializing_if = "Option::is_none"
    )]
    pub candidate_sandbox_table: Option<SchemaAdvisorTableRef>,
    /// Finalization status, for example `not_applied`, `applied`, or `cleaned_up`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// `SchemaAdvisorFinalizationStatusPatchRequest` from the ClickHouse Cloud API (Beta).
///
/// The server requires `command` (`apply`, `materialize`, or `cleanup`) and
/// `expected_sql` (the exact SQL returned by the latest finalization read).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SchemaAdvisorFinalizationStatusPatchRequest {
    /// Finalization command to run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<SchemaAdvisorFinalizationStatusPatchRequestCommand>,
    /// Exact SQL from the latest `GET` finalization response.
    #[serde(rename = "expectedSql", skip_serializing_if = "Option::is_none")]
    pub expected_sql: Option<String>,
}
