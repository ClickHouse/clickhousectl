use super::Client;
use crate::error::Error;
use crate::meta::operations;
use crate::models::*;

impl Client {
    /// Resolve the identity of the authenticated caller (Beta).
    ///
    /// Not scoped to an organization. A user (OAuth or JWT) resolves to
    /// [`Whoami::WhoamiUser`] with the organizations it belongs to; an
    /// organization API key resolves to [`Whoami::WhoamiApiKey`]. An
    /// unrecognized `actorType` is kept verbatim in [`Whoami::Unknown`].
    pub async fn whoami_get(&self) -> Result<ApiResponse<Whoami>, Error> {
        let req = self.request(&operations::WHOAMI_GET, &[])?;
        let resp = req.send().await?;
        let body_text = super::success_body(resp).await?;
        Ok(serde_json::from_str(&body_text)?)
    }
}
