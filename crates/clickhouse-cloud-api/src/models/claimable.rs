use serde::{Deserialize, Serialize};

/// The request body of `POST /v1/claimable`. Without `proof_of_work` it
/// serializes to `{}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClaimableOrganizationPostRequest {
    /// Solved challenge from `POST /v1/claimable/challenge`. Required only
    /// when the server asks for it.
    #[serde(rename = "proofOfWork", skip_serializing_if = "Option::is_none")]
    pub proof_of_work: Option<ClaimableProofOfWork>,
}

/// Inline enum for `ClaimableVdfProofOfWork.algorithm`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClaimableVdfProofOfWorkAlgorithm {
    #[serde(rename = "vdf-wesolowski-rsa2048-v1")]
    VdfWesolowskiRsa2048V1,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ClaimableVdfProofOfWorkAlgorithm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VdfWesolowskiRsa2048V1 => write!(f, "vdf-wesolowski-rsa2048-v1"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// A solved `vdf-wesolowski-rsa2048-v1` challenge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClaimableVdfProofOfWork {
    /// The algorithm of the challenge.
    #[serde(rename = "algorithm")]
    pub algorithm: ClaimableVdfProofOfWorkAlgorithm,
    /// The `challenge` from `POST /v1/claimable/challenge`, unchanged.
    #[serde(rename = "challenge")]
    pub challenge: String,
    /// The output `y`: 512 lowercase hex characters, normalized.
    #[serde(rename = "y")]
    pub y: String,
    /// The proof `pi`: 512 lowercase hex characters, normalized.
    #[serde(rename = "pi")]
    pub pi: String,
}

/// `ClaimableProofOfWork` - one of multiple variants.
///
/// Dispatched on the `algorithm` field (`"vdf-wesolowski-rsa2048-v1"`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ClaimableProofOfWork {
    ClaimableVdfProofOfWork(ClaimableVdfProofOfWork),
    /// Catch-all for unknown or newly-added values.
    ///
    /// Holds the raw payload as `serde_json::Value` so it round-trips
    /// losslessly; its `Display` emits the payload as compact JSON.
    Unknown(serde_json::Value),
}

discriminated_union! {
    ClaimableProofOfWork, "algorithm" {
        "vdf-wesolowski-rsa2048-v1" => ClaimableVdfProofOfWork,
    }
}

impl std::fmt::Display for ClaimableProofOfWork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ClaimableVdfProofOfWork(_) => write!(f, "ClaimableVdfProofOfWork"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// The request body of `POST /v1/claimable/challenge`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClaimableChallengePostRequest {
    /// Optional algorithms the client can solve, best first. The server picks
    /// the first one it allows, or `vdf-wesolowski-rsa2048-v1` when this is
    /// omitted.
    #[serde(rename = "algorithms", skip_serializing_if = "Option::is_none")]
    pub algorithms: Option<Vec<String>>,
}

/// Inline enum for `ClaimableVdfChallenge.algorithm`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ClaimableVdfChallengeAlgorithm {
    #[serde(rename = "vdf-wesolowski-rsa2048-v1")]
    VdfWesolowskiRsa2048V1,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ClaimableVdfChallengeAlgorithm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::VdfWesolowskiRsa2048V1 => write!(f, "vdf-wesolowski-rsa2048-v1"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// A `vdf-wesolowski-rsa2048-v1` challenge.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClaimableVdfChallenge {
    /// The algorithm of the challenge.
    #[serde(rename = "algorithm", skip_serializing_if = "Option::is_none")]
    pub algorithm: Option<ClaimableVdfChallengeAlgorithm>,
    /// Signed challenge to send back in `ClaimableVdfProofOfWork::challenge`.
    /// Opaque to the client.
    #[serde(rename = "challenge", skip_serializing_if = "Option::is_none")]
    pub challenge: Option<String>,
    /// After this time the solution is rejected.
    #[serde(rename = "expiresAt", skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<jiff::Timestamp>,
    /// Earliest time to send the solution. A solution sent before it is
    /// rejected with `proof_of_work_too_early`.
    #[serde(rename = "notBefore", skip_serializing_if = "Option::is_none")]
    pub not_before: Option<jiff::Timestamp>,
    /// Random seed: 64 lowercase hex characters.
    #[serde(rename = "seed", skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    /// Number of squarings: the difficulty.
    #[serde(rename = "t", skip_serializing_if = "Option::is_none")]
    pub t: Option<i64>,
}

/// `ClaimableChallenge` - one of multiple variants: the result body of
/// `POST /v1/claimable/challenge`.
///
/// Dispatched on the `algorithm` field (`"vdf-wesolowski-rsa2048-v1"`). A
/// challenge of an algorithm this client does not know is `Unknown`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum ClaimableChallenge {
    ClaimableVdfChallenge(ClaimableVdfChallenge),
    /// Catch-all for unknown or newly-added values.
    ///
    /// Holds the raw payload as `serde_json::Value` so it round-trips
    /// losslessly; its `Display` emits the payload as compact JSON.
    Unknown(serde_json::Value),
}

discriminated_union! {
    ClaimableChallenge, "algorithm" {
        "vdf-wesolowski-rsa2048-v1" => ClaimableVdfChallenge,
    }
}

impl std::fmt::Display for ClaimableChallenge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ClaimableVdfChallenge(_) => write!(f, "ClaimableVdfChallenge"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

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
