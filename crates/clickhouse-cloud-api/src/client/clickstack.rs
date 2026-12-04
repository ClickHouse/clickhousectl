use super::Client;
use crate::error::Error;
use crate::meta::operations;
use crate::models::*;

impl Client {
    /// ClickStack: List Alerts
    ///
    /// The API defaults to 1,000 records from offset zero. Request successive
    /// pages with `limit` (1–1,000) and `offset` until a page is shorter than the limit.
    ///
    /// The optional filters narrow the result set, and `totalCount` counts only
    /// the matching alerts. An empty slice or `None` sends no filter:
    ///
    /// - `tag`: alerts that have any of these tags (at most 50, each at most 32
    ///   characters). Matches the tags stored on the alert, not tags inherited
    ///   from the linked dashboard or saved search.
    /// - `search`: alerts whose stored display name contains this text,
    ///   case-insensitively (at most 512 characters).
    /// - `source`: alerts of any of these sources.
    /// - `state`: alerts in any of these states.
    ///
    /// Each slice element is sent as its own repeated query parameter.
    #[allow(clippy::too_many_arguments)]
    pub async fn click_stack_list_alerts(
        &self,
        organization_id: &str,
        service_id: &str,
        limit: Option<i64>,
        offset: Option<i64>,
        tag: &[&str],
        search: Option<&str>,
        source: &[ClickStackListAlertsSource],
        state: &[ClickStackListAlertsState],
    ) -> Result<ApiResponse<Vec<ClickStackAlertResponse>>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_LIST_ALERTS,
            &[organization_id, service_id],
        )?;
        if let Some(limit) = limit {
            req = req.query(&[("limit", limit)]);
        }
        if let Some(offset) = offset {
            req = req.query(&[("offset", offset)]);
        }
        for value in tag {
            req = req.query(&[("tag", value)]);
        }
        if let Some(value) = search {
            req = req.query(&[("search", value)]);
        }
        for value in source {
            req = req.query(&[("source", value)]);
        }
        for value in state {
            req = req.query(&[("state", value)]);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }
    /// ClickStack: Create Alert
    pub async fn click_stack_create_alert(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackCreateAlertRequest,
    ) -> Result<ApiResponse<ClickStackAlertResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_CREATE_ALERT,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Get Alert
    pub async fn click_stack_get_alert(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_alert_id: &str,
    ) -> Result<ApiResponse<ClickStackAlertResponse>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_GET_ALERT,
            &[organization_id, service_id, click_stack_alert_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Update Alert
    pub async fn click_stack_update_alert(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_alert_id: &str,
        body: &ClickStackUpdateAlertRequest,
    ) -> Result<ApiResponse<ClickStackAlertResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_UPDATE_ALERT,
            &[organization_id, service_id, click_stack_alert_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Delete Alert
    pub async fn click_stack_delete_alert(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_alert_id: &str,
    ) -> Result<ApiResponse<serde_json::Value>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_DELETE_ALERT,
            &[organization_id, service_id, click_stack_alert_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Silence Alert
    ///
    /// Silences an alert until `body.muted_until`, which must be in the future.
    /// Notifications are suppressed while the alert is silenced. Returns the
    /// updated alert, whose `silenced` field records the silence.
    pub async fn click_stack_silence_alert(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_alert_id: &str,
        body: &ClickStackSilenceAlertRequest,
    ) -> Result<ApiResponse<ClickStackAlertResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_SILENCE_ALERT,
            &[organization_id, service_id, click_stack_alert_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Unsilence Alert
    ///
    /// Clears the silence on an alert so notifications resume. The spec gives
    /// the success response no `result`.
    pub async fn click_stack_unsilence_alert(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_alert_id: &str,
    ) -> Result<ApiResponse<serde_json::Value>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_UNSILENCE_ALERT,
            &[organization_id, service_id, click_stack_alert_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: List Saved Searches
    ///
    /// The API defaults to 1,000 records from offset zero. Request successive
    /// pages with `limit` (1–1,000) and `offset` until a page is shorter than the limit.
    pub async fn click_stack_list_saved_searches(
        &self,
        organization_id: &str,
        service_id: &str,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<ApiResponse<Vec<ClickStackSavedSearch>>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_LIST_SAVED_SEARCHES,
            &[organization_id, service_id],
        )?;
        if let Some(limit) = limit {
            req = req.query(&[("limit", limit)]);
        }
        if let Some(offset) = offset {
            req = req.query(&[("offset", offset)]);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Create Saved Search
    pub async fn click_stack_create_saved_search(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackSavedSearchInput,
    ) -> Result<ApiResponse<ClickStackSavedSearch>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_CREATE_SAVED_SEARCH,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Get Saved Search
    pub async fn click_stack_get_saved_search(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_saved_search_id: &str,
    ) -> Result<ApiResponse<ClickStackSavedSearch>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_GET_SAVED_SEARCH,
            &[organization_id, service_id, click_stack_saved_search_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Update Saved Search
    pub async fn click_stack_update_saved_search(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_saved_search_id: &str,
        body: &ClickStackSavedSearchInput,
    ) -> Result<ApiResponse<ClickStackSavedSearch>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_UPDATE_SAVED_SEARCH,
            &[organization_id, service_id, click_stack_saved_search_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Delete Saved Search
    pub async fn click_stack_delete_saved_search(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_saved_search_id: &str,
    ) -> Result<ApiResponse<serde_json::Value>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_DELETE_SAVED_SEARCH,
            &[organization_id, service_id, click_stack_saved_search_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: List Dashboards
    pub async fn click_stack_list_dashboards(
        &self,
        organization_id: &str,
        service_id: &str,
    ) -> Result<ApiResponse<Vec<ClickStackDashboardResponse>>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_LIST_DASHBOARDS,
            &[organization_id, service_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Create Dashboard
    pub async fn click_stack_create_dashboard(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackCreateDashboardRequest,
    ) -> Result<ApiResponse<ClickStackDashboardResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_CREATE_DASHBOARD,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Get Dashboard
    pub async fn click_stack_get_dashboard(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_dashboard_id: &str,
    ) -> Result<ApiResponse<ClickStackDashboardResponse>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_GET_DASHBOARD,
            &[organization_id, service_id, click_stack_dashboard_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Update Dashboard
    pub async fn click_stack_update_dashboard(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_dashboard_id: &str,
        body: &ClickStackUpdateDashboardRequest,
    ) -> Result<ApiResponse<ClickStackDashboardResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_UPDATE_DASHBOARD,
            &[organization_id, service_id, click_stack_dashboard_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Delete Dashboard
    pub async fn click_stack_delete_dashboard(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_dashboard_id: &str,
    ) -> Result<ApiResponse<serde_json::Value>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_DELETE_DASHBOARD,
            &[organization_id, service_id, click_stack_dashboard_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: List Sources
    pub async fn click_stack_list_sources(
        &self,
        organization_id: &str,
        service_id: &str,
    ) -> Result<ApiResponse<Vec<ClickStackSourceResponse>>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_LIST_SOURCES,
            &[organization_id, service_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Create Source
    pub async fn click_stack_create_source(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackSource,
    ) -> Result<ApiResponse<ClickStackSourceResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_CREATE_SOURCE,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Get Source
    pub async fn click_stack_get_source(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_source_id: &str,
    ) -> Result<ApiResponse<ClickStackSourceResponse>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_GET_SOURCE,
            &[organization_id, service_id, click_stack_source_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Update Source
    pub async fn click_stack_update_source(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_source_id: &str,
        body: &ClickStackSource,
    ) -> Result<ApiResponse<ClickStackSourceResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_UPDATE_SOURCE,
            &[organization_id, service_id, click_stack_source_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Delete Source
    pub async fn click_stack_delete_source(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_source_id: &str,
    ) -> Result<ApiResponse<serde_json::Value>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_DELETE_SOURCE,
            &[organization_id, service_id, click_stack_source_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: List Roles
    pub async fn click_stack_list_roles(
        &self,
        organization_id: &str,
        service_id: &str,
    ) -> Result<ApiResponse<Vec<ClickStackRole>>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_LIST_ROLES,
            &[organization_id, service_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Create Role
    pub async fn click_stack_create_role(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackCreateRoleRequest,
    ) -> Result<ApiResponse<ClickStackRole>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_CREATE_ROLE,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Get Role
    pub async fn click_stack_get_role(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_role_id: &str,
    ) -> Result<ApiResponse<ClickStackRole>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_GET_ROLE,
            &[organization_id, service_id, click_stack_role_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Update Role
    pub async fn click_stack_update_role(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_role_id: &str,
        body: &ClickStackUpdateRoleRequest,
    ) -> Result<ApiResponse<ClickStackRole>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_UPDATE_ROLE,
            &[organization_id, service_id, click_stack_role_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Delete Role
    pub async fn click_stack_delete_role(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_role_id: &str,
    ) -> Result<ApiResponse<serde_json::Value>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_DELETE_ROLE,
            &[organization_id, service_id, click_stack_role_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: List Webhooks
    ///
    /// The API defaults to 1,000 records from offset zero. Request successive
    /// pages with `limit` (1–1,000) and `offset` until a page is shorter than the limit.
    pub async fn click_stack_list_webhooks(
        &self,
        organization_id: &str,
        service_id: &str,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<ApiResponse<Vec<ClickStackWebhook>>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_LIST_WEBHOOKS,
            &[organization_id, service_id],
        )?;
        if let Some(limit) = limit {
            req = req.query(&[("limit", limit)]);
        }
        if let Some(offset) = offset {
            req = req.query(&[("offset", offset)]);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Create Webhook
    pub async fn click_stack_create_webhook(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackWebhookInput,
    ) -> Result<ApiResponse<ClickStackWebhook>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_CREATE_WEBHOOK,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Update Webhook
    pub async fn click_stack_update_webhook(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_webhook_id: &str,
        body: &ClickStackWebhookInput,
    ) -> Result<ApiResponse<ClickStackWebhook>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_UPDATE_WEBHOOK,
            &[organization_id, service_id, click_stack_webhook_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Delete Webhook
    pub async fn click_stack_delete_webhook(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_webhook_id: &str,
    ) -> Result<ApiResponse<serde_json::Value>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_DELETE_WEBHOOK,
            &[organization_id, service_id, click_stack_webhook_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Validate Webhook
    ///
    /// Checks a webhook body without saving it; the API does not check name
    /// uniqueness.
    pub async fn click_stack_validate_webhook(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackWebhookInput,
    ) -> Result<ApiResponse<ClickStackValidateWebhookResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_VALIDATE_WEBHOOK,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Validate Dashboard
    pub async fn click_stack_validate_dashboard(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackCreateDashboardRequest,
    ) -> Result<ApiResponse<ClickStackValidateDashboardResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_VALIDATE_DASHBOARD,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: List Apps (Beta)
    ///
    /// Lists apps the caller can see (their own and team-shared). Code, purpose,
    /// and manifest are omitted; call `click_stack_get_app` for them.
    pub async fn click_stack_list_apps(
        &self,
        organization_id: &str,
        service_id: &str,
        limit: Option<i64>,
        offset: Option<i64>,
    ) -> Result<ApiResponse<Vec<ClickStackAppListItem>>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_LIST_APPS,
            &[organization_id, service_id],
        )?;
        if let Some(limit) = limit {
            req = req.query(&[("limit", limit)]);
        }
        if let Some(offset) = offset {
            req = req.query(&[("offset", offset)]);
        }
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Create App (Beta)
    pub async fn click_stack_create_app(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackAppInput,
    ) -> Result<ApiResponse<ClickStackApp>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_CREATE_APP,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Validate App (Beta)
    pub async fn click_stack_validate_app(
        &self,
        organization_id: &str,
        service_id: &str,
        body: &ClickStackAppInput,
    ) -> Result<ApiResponse<ClickStackAppValidateResponse>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_VALIDATE_APP,
            &[organization_id, service_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Get App (Beta)
    pub async fn click_stack_get_app(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_app_id: &str,
    ) -> Result<ApiResponse<ClickStackApp>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_GET_APP,
            &[organization_id, service_id, click_stack_app_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Update App (Beta)
    pub async fn click_stack_update_app(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_app_id: &str,
        body: &ClickStackAppUpdateInput,
    ) -> Result<ApiResponse<ClickStackApp>, Error> {
        let mut req = self.request(
            &operations::CLICK_STACK_UPDATE_APP,
            &[organization_id, service_id, click_stack_app_id],
        )?;
        req = req.json(body);
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }

    /// ClickStack: Delete App (Beta)
    pub async fn click_stack_delete_app(
        &self,
        organization_id: &str,
        service_id: &str,
        click_stack_app_id: &str,
    ) -> Result<ApiResponse<serde_json::Value>, Error> {
        let req = self.request(
            &operations::CLICK_STACK_DELETE_APP,
            &[organization_id, service_id, click_stack_app_id],
        )?;
        let resp = req.send().await?;
        let status = resp.status();
        let body_text = resp.text().await?;
        if !status.is_success() {
            return Err(Error::Api {
                status: status.as_u16(),
                message: serde_json::from_str::<ApiResponse<serde_json::Value>>(&body_text)
                    .ok()
                    .and_then(|r| r.error)
                    .unwrap_or(body_text.clone()),
            });
        }
        Ok(serde_json::from_str(&body_text)?)
    }
}
