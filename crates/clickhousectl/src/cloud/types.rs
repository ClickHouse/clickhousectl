use serde::{Deserialize, Serialize};

/// Delete confirmation payload carrying optional API status and request ID.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResponse {
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "clickhouse_cloud_api::serde_helpers::deserialize_optional_integral_i64"
    )]
    pub status: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}
