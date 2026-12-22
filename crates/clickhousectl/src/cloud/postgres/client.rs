use super::observability::{
    BlockingQueryListQuery, PostgresBackupPage, PostgresLogsQuery, SlowQueryDetailQuery,
    SlowQueryListQuery,
};
use crate::cloud::client::{
    CloudClient, ResourceKind, ResourceLookup, Result as CloudResult, is_not_found,
};
use crate::cloud::types::DeleteResponse;
use clickhouse_cloud_api::RunPostgresQueryRequest;
use clickhouse_cloud_api::models::PostgresBlockingQuery;
use clickhouse_cloud_api::models::{
    PostgresDataApi, PostgresDataApiPatchRequest, PostgresDataApiPostRequest,
    PostgresInstanceConfig, PostgresInstanceConfigResponse, PostgresInstanceUpdateConfigResponse,
    PostgresJwtProvider, PostgresJwtProviderPatchRequest, PostgresJwtProviderPostRequest,
    PostgresLogEntry, PostgresMetrics, PostgresPrivateEndpoint,
    PostgresPrivateEndpointPatchRequest, PostgresPrivateEndpointPostRequest, PostgresService,
    PostgresServiceListItem, PostgresServicePasswordResource, PostgresServicePatchRequest,
    PostgresServicePostRequest, PostgresServiceReadReplicaRequest, PostgresServiceRestoreRequest,
    PostgresServiceSetPassword, PostgresServiceSetState, PostgresServiceSetStateCommand,
    PostgresSlowQueryPattern, PostgresSlowQueryPatternDetail,
};

impl CloudClient {
    pub(super) async fn run_postgres_query(
        &self,
        org_id: &str,
        service_id: &str,
        request: &RunPostgresQueryRequest,
    ) -> CloudResult<reqwest::Response> {
        self.api()
            .run_postgres_query_bearer(org_id, service_id, request)
            .await
            .map_err(|error| {
                // OAuth-only route: keep 403 as a generic refusal via `convert_error` and add OAuth guidance.
                let forbidden_message = match &error {
                    clickhouse_cloud_api::Error::Api {
                        status: 403,
                        message,
                    } => Some(message.clone()),
                    _ => None,
                };
                let mut converted = self.convert_error(error);
                if let Some(message) = forbidden_message {
                    converted.message = format!(
                        "{message}\n\nConfirm your OAuth user has Postgres query access and that \
                         OAuth support for Postgres queries is deployed. Queries must be read-only."
                    );
                }
                converted
            })
    }

    pub(in crate::cloud) async fn list_postgres_services(
        &self,
        org_id: &str,
    ) -> CloudResult<Vec<PostgresServiceListItem>> {
        let response = self
            .api()
            .postgres_service_get_list(org_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    pub(super) async fn list_postgres_backups_page(
        &self,
        org_id: &str,
        postgres_id: &str,
        cursor: Option<&str>,
        limit: Option<i64>,
    ) -> CloudResult<PostgresBackupPage> {
        let mut response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_service_backup_get_list(org_id, postgres_id, cursor, limit)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        let limit = response.limit;
        let total_count = response.total_count;
        let next_cursor = response.next_cursor.take();
        Ok(PostgresBackupPage {
            result: Self::unwrap_response(response)?,
            limit,
            total_count,
            next_cursor,
        })
    }

    pub async fn get_postgres_prometheus(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<String> {
        self.convert_postgres_by_id_result(
            self.api()
                .postgres_instance_prometheus_get(org_id, postgres_id)
                .await,
            org_id,
            postgres_id,
        )
        .await
    }

    pub async fn get_postgres_org_prometheus(&self, org_id: &str) -> CloudResult<String> {
        self.api()
            .postgres_org_prometheus_get(org_id)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))
    }

    pub async fn get_postgres_metrics(
        &self,
        org_id: &str,
        postgres_id: &str,
        from_date: &str,
        to_date: &str,
        bucket_size_seconds: Option<i64>,
    ) -> CloudResult<PostgresMetrics> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_instance_metrics_get(
                        org_id,
                        postgres_id,
                        from_date,
                        to_date,
                        bucket_size_seconds,
                    )
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn list_postgres_slow_query_patterns(
        &self,
        org_id: &str,
        postgres_id: &str,
        query: &SlowQueryListQuery<'_>,
    ) -> CloudResult<Vec<PostgresSlowQueryPattern>> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .slow_query_patterns_get_list(
                        org_id,
                        postgres_id,
                        query.from_date,
                        query.to_date,
                        query.db_name,
                        query.db_user,
                        query.db_operation,
                        query.app,
                        query.sort_by.as_ref(),
                        query.sort_order.as_ref(),
                        query.limit,
                        query.offset,
                    )
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn list_postgres_blocking_queries(
        &self,
        org_id: &str,
        postgres_id: &str,
        query: &BlockingQueryListQuery<'_>,
    ) -> CloudResult<Vec<PostgresBlockingQuery>> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_blocking_queries_get_list(
                        org_id,
                        postgres_id,
                        query.from_date,
                        query.to_date,
                        query.db_name,
                        query.db_user,
                        query.app,
                        query.limit,
                        query.offset,
                    )
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn get_postgres_slow_query_pattern(
        &self,
        org_id: &str,
        postgres_id: &str,
        query_id: &str,
        query: &SlowQueryDetailQuery<'_>,
    ) -> CloudResult<PostgresSlowQueryPatternDetail> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .slow_query_pattern_get(
                        org_id,
                        postgres_id,
                        query_id,
                        query.db_name,
                        query.db_user,
                        query.db_operation,
                        query.app,
                        query.timestamp,
                    )
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    /// Disambiguates a failed subresource or write request on a Postgres service.
    /// On a 400/404 with well-formed IDs, probes `postgres_service_get` to tell a
    /// missing service apart from a missing subresource or invalid request body.
    async fn convert_postgres_by_id_result<T>(
        &self,
        result: Result<T, clickhouse_cloud_api::Error>,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<T> {
        let error = match result {
            Ok(value) => return Ok(value),
            Err(error) => error,
        };
        let lookup = ResourceLookup::in_org(ResourceKind::PostgresService, postgres_id, org_id);
        if lookup.rejected_well_formed_ids(&error)
            && let Err(get_error) = self.api().postgres_service_get(org_id, postgres_id).await
            && lookup.rejected_well_formed_ids(&get_error)
        {
            return Err(self.convert_error_for_lookup(error, lookup));
        }
        Err(self.convert_error_for_organization(error, org_id))
    }

    pub(super) async fn create_postgres_service(
        &self,
        org_id: &str,
        request: &PostgresServicePostRequest,
    ) -> CloudResult<PostgresService> {
        let response = self
            .api()
            .postgres_service_create(org_id, request)
            .await
            .map_err(|error| self.convert_error_for_organization(error, org_id))?;
        Self::unwrap_response(response)
    }

    pub(super) async fn delete_postgres_service(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<()> {
        self.api()
            .postgres_service_delete(org_id, postgres_id)
            .await
            .map_err(|error| {
                // Only a 404 indicates a missing service; `postgres_delete` just fetched it,
                // so a 400 is the API refusing deletion (e.g. deletion protection).
                if is_not_found(&error) {
                    self.convert_error_for_lookup(
                        error,
                        ResourceLookup::in_org(ResourceKind::PostgresService, postgres_id, org_id),
                    )
                } else {
                    self.convert_error_for_organization(error, org_id)
                }
            })?;
        Ok(())
    }

    pub(super) async fn get_postgres_service_certs(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<String> {
        self.convert_postgres_by_id_result(
            self.api()
                .postgres_service_certs_get(org_id, postgres_id)
                .await,
            org_id,
            postgres_id,
        )
        .await
    }

    pub(super) async fn get_postgres_config(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<PostgresInstanceConfigResponse> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_instance_config_get(org_id, postgres_id)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn replace_postgres_config(
        &self,
        org_id: &str,
        postgres_id: &str,
        config: &PostgresInstanceConfig,
    ) -> CloudResult<PostgresInstanceUpdateConfigResponse> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_instance_config_post(org_id, postgres_id, config)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn patch_postgres_config(
        &self,
        org_id: &str,
        postgres_id: &str,
        config: &PostgresInstanceConfig,
    ) -> CloudResult<PostgresInstanceUpdateConfigResponse> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_instance_config_patch(org_id, postgres_id, config)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn set_postgres_service_password(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresServiceSetPassword,
    ) -> CloudResult<PostgresServicePasswordResource> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_service_set_password(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn create_postgres_read_replica(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresServiceReadReplicaRequest,
    ) -> CloudResult<PostgresService> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_instance_create_read_replica(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn restore_postgres_service(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresServiceRestoreRequest,
    ) -> CloudResult<PostgresService> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_instance_restore(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn patch_postgres_service(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresServicePatchRequest,
    ) -> CloudResult<PostgresService> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_service_patch(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn get_postgres_service(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<PostgresService> {
        let response = self
            .api()
            .postgres_service_get(org_id, postgres_id)
            .await
            .map_err(|error| {
                self.convert_error_for_lookup(
                    error,
                    ResourceLookup::in_org(ResourceKind::PostgresService, postgres_id, org_id),
                )
            })?;
        Self::unwrap_response(response)
    }

    pub(super) async fn list_postgres_logs(
        &self,
        org_id: &str,
        postgres_id: &str,
        query: &PostgresLogsQuery,
    ) -> CloudResult<Vec<PostgresLogEntry>> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_logs_get_list(
                        org_id,
                        postgres_id,
                        &query.from_date,
                        &query.to_date,
                        query.body_contains.as_deref(),
                        query.severity.as_ref(),
                        query.sort_order.as_ref(),
                        query.limit,
                        query.offset,
                    )
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub async fn set_postgres_service_state(
        &self,
        org_id: &str,
        postgres_id: &str,
        command: PostgresServiceSetStateCommand,
    ) -> CloudResult<PostgresService> {
        let request = PostgresServiceSetState { command };
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_service_patch_state(org_id, postgres_id, &request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn get_postgres_private_endpoint(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<PostgresPrivateEndpoint> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_private_endpoint_get(org_id, postgres_id)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn create_postgres_private_endpoint(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresPrivateEndpointPostRequest,
    ) -> CloudResult<PostgresPrivateEndpoint> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_private_endpoint_post(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn update_postgres_private_endpoint(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresPrivateEndpointPatchRequest,
    ) -> CloudResult<PostgresPrivateEndpoint> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_private_endpoint_patch(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn delete_postgres_private_endpoint(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<()> {
        self.convert_postgres_by_id_result(
            self.api()
                .postgres_private_endpoint_delete(org_id, postgres_id)
                .await,
            org_id,
            postgres_id,
        )
        .await?;
        Ok(())
    }

    pub(super) async fn get_postgres_data_api(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<PostgresDataApi> {
        let response = self
            .convert_postgres_by_id_result(
                self.api().postgres_data_api_get(org_id, postgres_id).await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn create_postgres_data_api(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresDataApiPostRequest,
    ) -> CloudResult<PostgresDataApi> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_data_api_post(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn update_postgres_data_api(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresDataApiPatchRequest,
    ) -> CloudResult<PostgresDataApi> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_data_api_patch(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn delete_postgres_data_api(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<()> {
        self.convert_postgres_by_id_result(
            self.api()
                .postgres_data_api_delete(org_id, postgres_id)
                .await,
            org_id,
            postgres_id,
        )
        .await?;
        Ok(())
    }

    pub(super) async fn list_postgres_jwt_providers(
        &self,
        org_id: &str,
        postgres_id: &str,
    ) -> CloudResult<Vec<PostgresJwtProvider>> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_jwt_provider_get_list(org_id, postgres_id)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn get_postgres_jwt_provider(
        &self,
        org_id: &str,
        postgres_id: &str,
        jwt_provider_id: &str,
    ) -> CloudResult<PostgresJwtProvider> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_jwt_provider_get(org_id, postgres_id, jwt_provider_id)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn create_postgres_jwt_provider(
        &self,
        org_id: &str,
        postgres_id: &str,
        request: &PostgresJwtProviderPostRequest,
    ) -> CloudResult<PostgresJwtProvider> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_jwt_provider_post(org_id, postgres_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn update_postgres_jwt_provider(
        &self,
        org_id: &str,
        postgres_id: &str,
        jwt_provider_id: &str,
        request: &PostgresJwtProviderPatchRequest,
    ) -> CloudResult<PostgresJwtProvider> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_jwt_provider_patch(org_id, postgres_id, jwt_provider_id, request)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Self::unwrap_response(response)
    }

    pub(super) async fn delete_postgres_jwt_provider(
        &self,
        org_id: &str,
        postgres_id: &str,
        jwt_provider_id: &str,
    ) -> CloudResult<DeleteResponse> {
        let response = self
            .convert_postgres_by_id_result(
                self.api()
                    .postgres_jwt_provider_delete(org_id, postgres_id, jwt_provider_id)
                    .await,
                org_id,
                postgres_id,
            )
            .await?;
        Ok(DeleteResponse {
            status: response.status,
            request_id: response.request_id,
        })
    }
}
