use super::Client;
use crate::error::Error;
use crate::meta::operations;
use crate::models::{
    ApiResponse, Claim, ClaimPostRequest, ClaimStatus, ClaimableChallenge,
    ClaimableChallengePostRequest, ClaimableOrganization, ClaimableOrganizationPostRequest,
};

impl Client {
    /// Create a new claimable organisation. Unauthenticated.
    ///
    /// This method does not add any `Authorization` header itself — it skips
    /// the per-request auth helper used by all other methods. If the
    /// underlying `reqwest::Client` was supplied via `with_http_client` or
    /// `with_http_client_bearer` and was built with a default `Authorization`
    /// header, that header will still be sent by the transport.
    ///
    /// Returns the organisation ID, a one-time API key pair, the expiry, and
    /// resource limits. The key secret must be persisted immediately; it is
    /// never returned again.
    ///
    /// The server documents this operation with `security: []`. The vendored
    /// snapshot keeps the inherited `basicAuth`, because the drift analyzer
    /// does not support anonymous requirements, so
    /// `CLAIMABLE_ORGANIZATION_CREATE.required_permissions` is empty.
    pub async fn claimable_organization_create(
        &self,
        request: &ClaimableOrganizationPostRequest,
    ) -> Result<ApiResponse<ClaimableOrganization>, Error> {
        let url = super::endpoint_url(
            &self.base_url,
            operations::CLAIMABLE_ORGANIZATION_CREATE.path,
            &[],
        )?;
        let resp = self.http.post(url).json(request).send().await?;
        proof_of_work_response(resp).await
    }

    /// Get a proof-of-work challenge for `claimable_organization_create`.
    /// Unauthenticated, like `claimable_organization_create`.
    ///
    /// Call it when `claimable_organization_create` fails with
    /// [`Error::ProofOfWork`] `proof_of_work_required`, then send the solution
    /// in `ClaimableOrganizationPostRequest::proof_of_work`. A challenge
    /// expires at `expires_at` and works once. A 400 `proof_of_work_unsupported`
    /// ([`Error::ProofOfWork`]) means the server allows none of
    /// `request.algorithms`.
    pub async fn claimable_challenge_create(
        &self,
        request: &ClaimableChallengePostRequest,
    ) -> Result<ApiResponse<ClaimableChallenge>, Error> {
        let url = super::endpoint_url(
            &self.base_url,
            operations::CLAIMABLE_CHALLENGE_CREATE.path,
            &[],
        )?;
        let resp = self.http.post(url).json(request).send().await?;
        proof_of_work_response(resp).await
    }

    /// Start a claim of an unclaimed organization.
    ///
    /// Only the API key `claimable_organization_create` returned can call it.
    /// Each call creates a new one-time claim link and invalidates the
    /// previous one. The response repeats the organization's `expires_at`,
    /// which a claim never changes. Answers 409 once the organization is
    /// claimed or its `expires_at` has passed.
    pub async fn claim_create(
        &self,
        organization_id: &str,
        body: &ClaimPostRequest,
    ) -> Result<ApiResponse<Claim>, Error> {
        let req = self
            .request(&operations::CLAIM_CREATE, &[organization_id])?
            .json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// Get the status of the claim started with [`Client::claim_create`].
    ///
    /// Only the API key `claimable_organization_create` returned can call it.
    /// Answers 404 until a claim is started, and when the key belongs to
    /// another organization.
    pub async fn claim_get(
        &self,
        organization_id: &str,
    ) -> Result<ApiResponse<ClaimStatus>, Error> {
        let req = self.request(&operations::CLAIM_GET, &[organization_id])?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }
}

/// Parses a claimable response. A 400 whose message starts with a
/// `proof_of_work_*` code is [`Error::ProofOfWork`]; other errors are as for
/// any endpoint.
async fn proof_of_work_response<T: serde::de::DeserializeOwned>(
    resp: reqwest::Response,
) -> Result<T, Error> {
    if resp.status() == reqwest::StatusCode::BAD_REQUEST {
        let retry_after = super::response_retry_after(&resp);
        let message = super::api_error_message(resp.text().await?);
        return Err(match proof_of_work_code(&message) {
            Some(code) => Error::ProofOfWork {
                code: code.to_string(),
                message,
                retry_after,
            },
            None => Error::Api {
                status: 400,
                message,
            },
        });
    }
    Ok(serde_json::from_str(&super::success_body(resp).await?)?)
}

/// The `proof_of_work_*` code at the start of a 400 message, after the
/// optional `BAD_REQUEST: ` token.
fn proof_of_work_code(message: &str) -> Option<&str> {
    let rest = message.strip_prefix("BAD_REQUEST: ").unwrap_or(message);
    let (code, _) = rest.split_once(':')?;
    let is_code = code.starts_with("proof_of_work_")
        && code.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    is_code.then_some(code)
}

#[cfg(test)]
mod tests {
    use super::proof_of_work_code;

    #[test]
    fn proof_of_work_code_reads_the_code_after_the_token() {
        assert_eq!(
            proof_of_work_code("BAD_REQUEST: proof_of_work_too_early: Send it again in 3 s."),
            Some("proof_of_work_too_early")
        );
        assert_eq!(
            proof_of_work_code("proof_of_work_required: Get a challenge."),
            Some("proof_of_work_required")
        );
    }

    #[test]
    fn proof_of_work_code_ignores_other_messages() {
        assert_eq!(proof_of_work_code("BAD_REQUEST: Invalid body"), None);
        assert_eq!(proof_of_work_code("BAD_REQUEST: proof of work: x"), None);
        assert_eq!(proof_of_work_code("proof_of_work_required"), None);
    }
}
