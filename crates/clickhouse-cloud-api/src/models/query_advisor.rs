use serde::{Deserialize, Serialize};

/// `QueryAdvisorRecommendationMetadata` from the ClickHouse Cloud API (Beta).
///
/// Additional details for a query recommendation. Keys and values depend on the
/// recommendation kind.
pub type QueryAdvisorRecommendationMetadata = std::collections::BTreeMap<String, serde_json::Value>;

/// `QueryAdvisorRecommendation` from the ClickHouse Cloud API (Beta).
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct QueryAdvisorRecommendation {
    /// When this recommendation was created.
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    /// Stable ID of the recommendation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Recommendation kind, for example `json_extract`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Human-readable explanation of the recommendation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// Additional details for this recommendation, depending on `kind`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata: Option<QueryAdvisorRecommendationMetadata>,
    /// Normalized hash of the query this recommendation applies to.
    #[serde(
        rename = "normalizedQueryHash",
        skip_serializing_if = "Option::is_none"
    )]
    pub normalized_query_hash: Option<String>,
    /// How important the recommendation is, for example `low`, `medium`, or `high`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    /// Recommendation status, for example `active` or `dismissed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// Inline enum for `QueryAdvisorRecommendationStatusPatchRequest.command`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum QueryAdvisorRecommendationStatusPatchRequestCommand {
    #[serde(rename = "dismiss")]
    #[default]
    Dismiss,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl QueryAdvisorRecommendationStatusPatchRequestCommand {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["dismiss"];
}

impl std::fmt::Display for QueryAdvisorRecommendationStatusPatchRequestCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Dismiss => write!(f, "dismiss"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// `QueryAdvisorRecommendationStatusPatchRequest` from the ClickHouse Cloud API (Beta).
///
/// The server requires `command` (currently `dismiss`).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct QueryAdvisorRecommendationStatusPatchRequest {
    /// Command to change the recommendation status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<QueryAdvisorRecommendationStatusPatchRequestCommand>,
}
