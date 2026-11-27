use serde::{Deserialize, Serialize};

/// The request body of `POST /v1/claimable`. Serializes to `{}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClaimableOrganizationPostRequest {}

/// Resource limits for a claimable organisation. The shape is informative
/// and subject to change; kept as free-form JSON for now.
pub type ClaimableOrganizationLimits = serde_json::Value;

/// The API key pair returned by `POST /v1/claimable`.
///
/// The key secret is a write-once value: the CLI persists it to the
/// credentials file and must never log, print or store it elsewhere.
/// `Serialize` is intentionally absent — a serialization that could
/// accidentally emit `key_secret` to stdout would be a silent data-exposure
/// bug. For the same reason `Debug` redacts `key_secret`.
#[derive(Clone, Deserialize)]
pub struct ClaimableOrganizationApiKey {
    #[serde(rename = "keyId", skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
    #[serde(rename = "keySecret", skip_serializing_if = "Option::is_none")]
    pub key_secret: Option<String>,
}

impl std::fmt::Debug for ClaimableOrganizationApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaimableOrganizationApiKey")
            .field("key_id", &self.key_id)
            .field(
                "key_secret",
                &self.key_secret.as_ref().map(|_| "<redacted>"),
            )
            .finish()
    }
}

/// The result body of `POST /v1/claimable`.
#[derive(Debug, Clone, Deserialize)]
pub struct ClaimableOrganization {
    #[serde(rename = "organizationId", skip_serializing_if = "Option::is_none")]
    pub organization_id: Option<String>,
    #[serde(rename = "apiKey", skip_serializing_if = "Option::is_none")]
    pub api_key: Option<ClaimableOrganizationApiKey>,
    #[serde(rename = "expiresAt", skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<jiff::Timestamp>,
    #[serde(rename = "limits", skip_serializing_if = "Option::is_none")]
    pub limits: Option<ClaimableOrganizationLimits>,
}

/// The request body of `POST /v1/claimable/claim/{organizationId}`. The
/// endpoint takes no parameters; the body serializes to `{}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClaimPostRequest {}

/// The result body of `POST /v1/claimable/claim/{organizationId}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Claim {
    /// One-time console link a person opens to claim the organization.
    #[serde(rename = "claimUrl", skip_serializing_if = "Option::is_none")]
    pub claim_url: Option<String>,
    /// When the organization may be deleted if nobody claims it. A claim
    /// never changes it.
    #[serde(rename = "expiresAt", skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<jiff::Timestamp>,
}

/// The result body of `GET /v1/claimable/claim/{organizationId}`.
///
/// `status` (`pending`, `claimed`, `denied`) is an open set on the wire, so it
/// stays a string and a new value never fails the response.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClaimStatus {
    /// Status of the current claim.
    #[serde(rename = "status", skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// When the organization was claimed, when `status` is `claimed`. May be
    /// absent even then.
    #[serde(rename = "claimedAt", skip_serializing_if = "Option::is_none")]
    pub claimed_at: Option<jiff::Timestamp>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_redacts_the_key_secret() {
        let org: ClaimableOrganization = serde_json::from_value(serde_json::json!({
            "organizationId": "org-1",
            "apiKey": { "keyId": "key-1", "keySecret": "very-secret-value" },
        }))
        .unwrap();
        let debug = format!("{org:?}");
        assert!(!debug.contains("very-secret-value"), "{debug}");
        assert!(debug.contains("key-1"), "{debug}");
    }
}
