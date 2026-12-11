use super::Client;
use crate::error::Error;
use crate::meta::operations;
use crate::models::{
    ApiResponse, Claim, ClaimPostRequest, ClaimStatus, ClaimableOrganization,
    ClaimableOrganizationPostRequest,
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
