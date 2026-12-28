//! Generated from the vendored OpenAPI snapshot; do not edit by hand.
//! Regenerate with `openapi-drift-analyzer --spec <snapshot> --generate-operations <file>`.

use super::OperationMetadata;

/// `GET /v1/organizations/{organizationId}/activeBalances` (`activeBalancesGet`).
pub const ACTIVE_BALANCES_GET: OperationMetadata = OperationMetadata {
    operation_id: "activeBalancesGet",
    rust_method: "active_balances_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/activeBalances",
    required_permissions: &["control-plane:organization:view-billing"],
};

/// `GET /v1/organizations/{organizationId}/activities/{activityId}` (`activityGet`).
pub const ACTIVITY_GET: OperationMetadata = OperationMetadata {
    operation_id: "activityGet",
    rust_method: "activity_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/activities/{activityId}",
    required_permissions: &["control-plane:organization:view-activities"],
};

/// `GET /v1/organizations/{organizationId}/activities` (`activityGetList`).
pub const ACTIVITY_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "activityGetList",
    rust_method: "activity_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/activities",
    required_permissions: &["control-plane:organization:view-activities"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/backupBucket` (`backupBucketCreate`).
pub const BACKUP_BUCKET_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "backupBucketCreate",
    rust_method: "backup_bucket_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/backupBucket",
    required_permissions: &["control-plane:service:manage-backups"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/backupBucket` (`backupBucketDelete`).
pub const BACKUP_BUCKET_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "backupBucketDelete",
    rust_method: "backup_bucket_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/backupBucket",
    required_permissions: &["control-plane:service:manage-backups"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/backupBucket` (`backupBucketGet`).
pub const BACKUP_BUCKET_GET: OperationMetadata = OperationMetadata {
    operation_id: "backupBucketGet",
    rust_method: "backup_bucket_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/backupBucket",
    required_permissions: &["control-plane:service:view-backups"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/backupBucket` (`backupBucketUpdate`).
pub const BACKUP_BUCKET_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "backupBucketUpdate",
    rust_method: "backup_bucket_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/backupBucket",
    required_permissions: &["control-plane:service:manage-backups"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/backupConfiguration` (`backupConfigurationGet`).
pub const BACKUP_CONFIGURATION_GET: OperationMetadata = OperationMetadata {
    operation_id: "backupConfigurationGet",
    rust_method: "backup_configuration_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/backupConfiguration",
    required_permissions: &["control-plane:service:view-backups"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/backupConfiguration` (`backupConfigurationUpdate`).
pub const BACKUP_CONFIGURATION_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "backupConfigurationUpdate",
    rust_method: "backup_configuration_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/backupConfiguration",
    required_permissions: &["control-plane:service:manage-backups"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/backups/{backupId}` (`backupGet`).
pub const BACKUP_GET: OperationMetadata = OperationMetadata {
    operation_id: "backupGet",
    rust_method: "backup_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/backups/{backupId}",
    required_permissions: &["control-plane:service:view-backups"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/backups` (`backupGetList`).
pub const BACKUP_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "backupGetList",
    rust_method: "backup_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/backups",
    required_permissions: &["control-plane:service:view-backups"],
};

/// `POST /v1/claimable/claim/{organizationId}` (`claimCreate`).
pub const CLAIM_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "claimCreate",
    rust_method: "claim_create",
    method: "POST",
    path: "/v1/claimable/claim/{organizationId}",
    required_permissions: &[],
};

/// `GET /v1/claimable/claim/{organizationId}` (`claimGet`).
pub const CLAIM_GET: OperationMetadata = OperationMetadata {
    operation_id: "claimGet",
    rust_method: "claim_get",
    method: "GET",
    path: "/v1/claimable/claim/{organizationId}",
    required_permissions: &[],
};

/// `POST /v1/claimable/challenge` (`claimableChallengeCreate`).
pub const CLAIMABLE_CHALLENGE_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "claimableChallengeCreate",
    rust_method: "claimable_challenge_create",
    method: "POST",
    path: "/v1/claimable/challenge",
    required_permissions: &[],
};

/// `POST /v1/claimable` (`claimableOrganizationCreate`).
pub const CLAIMABLE_ORGANIZATION_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "claimableOrganizationCreate",
    rust_method: "claimable_organization_create",
    method: "POST",
    path: "/v1/claimable",
    required_permissions: &[],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickpipesCdcScaling` (`clickPipeCdcScalingGet`).
pub const CLICK_PIPE_CDC_SCALING_GET: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeCdcScalingGet",
    rust_method: "click_pipe_cdc_scaling_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipesCdcScaling",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/clickpipesCdcScaling` (`clickPipeCdcScalingUpdate`).
pub const CLICK_PIPE_CDC_SCALING_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeCdcScalingUpdate",
    rust_method: "click_pipe_cdc_scaling_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipesCdcScaling",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickpipes` (`clickPipeCreate`).
pub const CLICK_PIPE_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeCreate",
    rust_method: "click_pipe_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes",
    required_permissions: &[
        "control-plane:service:manage-clickpipes",
        "sql-console:database:access",
    ],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}` (`clickPipeDelete`).
pub const CLICK_PIPE_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeDelete",
    rust_method: "click_pipe_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}",
    required_permissions: &[
        "control-plane:service:manage-clickpipes",
        "sql-console:database:access",
    ],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}` (`clickPipeGet`).
pub const CLICK_PIPE_GET: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeGet",
    rust_method: "click_pipe_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickpipes` (`clickPipeGetList`).
pub const CLICK_PIPE_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeGetList",
    rust_method: "click_pipe_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints` (`clickPipeReversePrivateEndpointCreate`).
pub const CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeReversePrivateEndpointCreate",
    rust_method: "click_pipe_reverse_private_endpoint_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints/{reversePrivateEndpointId}` (`clickPipeReversePrivateEndpointDelete`).
pub const CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeReversePrivateEndpointDelete",
    rust_method: "click_pipe_reverse_private_endpoint_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints/{reversePrivateEndpointId}",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints/{reversePrivateEndpointId}` (`clickPipeReversePrivateEndpointGet`).
pub const CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_GET: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeReversePrivateEndpointGet",
    rust_method: "click_pipe_reverse_private_endpoint_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints/{reversePrivateEndpointId}",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints` (`clickPipeReversePrivateEndpointGetList`).
pub const CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeReversePrivateEndpointGetList",
    rust_method: "click_pipe_reverse_private_endpoint_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints/{reversePrivateEndpointId}` (`clickPipeReversePrivateEndpointUpdate`).
pub const CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeReversePrivateEndpointUpdate",
    rust_method: "click_pipe_reverse_private_endpoint_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipesReversePrivateEndpoints/{reversePrivateEndpointId}",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}/scaling` (`clickPipeScalingUpdate`).
pub const CLICK_PIPE_SCALING_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeScalingUpdate",
    rust_method: "click_pipe_scaling_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}/scaling",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/schemaDiscovery` (`clickPipeSchemaDiscovery`).
pub const CLICK_PIPE_SCHEMA_DISCOVERY: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeSchemaDiscovery",
    rust_method: "click_pipe_schema_discovery",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/schemaDiscovery",
    required_permissions: &[
        "control-plane:service:manage-clickpipes",
        "sql-console:database:access",
    ],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}/settings` (`clickPipeSettingsGet`).
pub const CLICK_PIPE_SETTINGS_GET: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeSettingsGet",
    rust_method: "click_pipe_settings_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}/settings",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}/settings` (`clickPipeSettingsUpdate`).
pub const CLICK_PIPE_SETTINGS_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeSettingsUpdate",
    rust_method: "click_pipe_settings_update",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}/settings",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}/state` (`clickPipeStateUpdate`).
pub const CLICK_PIPE_STATE_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeStateUpdate",
    rust_method: "click_pipe_state_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}/state",
    required_permissions: &[
        "control-plane:service:manage-clickpipes",
        "sql-console:database:access",
    ],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}` (`clickPipeUpdate`).
pub const CLICK_PIPE_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "clickPipeUpdate",
    rust_method: "click_pipe_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/{clickPipeId}",
    required_permissions: &[
        "control-plane:service:manage-clickpipes",
        "sql-console:database:access",
    ],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickpipes/context` (`clickPipesServiceContextGet`).
pub const CLICK_PIPES_SERVICE_CONTEXT_GET: OperationMetadata = OperationMetadata {
    operation_id: "clickPipesServiceContextGet",
    rust_method: "click_pipes_service_context_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickpipes/context",
    required_permissions: &["control-plane:service:manage-clickpipes"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts` (`clickStackCreateAlert`).
pub const CLICK_STACK_CREATE_ALERT: OperationMetadata = OperationMetadata {
    operation_id: "clickStackCreateAlert",
    rust_method: "click_stack_create_alert",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps` (`clickStackCreateApp`).
pub const CLICK_STACK_CREATE_APP: OperationMetadata = OperationMetadata {
    operation_id: "clickStackCreateApp",
    rust_method: "click_stack_create_app",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards` (`clickStackCreateDashboard`).
pub const CLICK_STACK_CREATE_DASHBOARD: OperationMetadata = OperationMetadata {
    operation_id: "clickStackCreateDashboard",
    rust_method: "click_stack_create_dashboard",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles` (`clickStackCreateRole`).
pub const CLICK_STACK_CREATE_ROLE: OperationMetadata = OperationMetadata {
    operation_id: "clickStackCreateRole",
    rust_method: "click_stack_create_role",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches` (`clickStackCreateSavedSearch`).
pub const CLICK_STACK_CREATE_SAVED_SEARCH: OperationMetadata = OperationMetadata {
    operation_id: "clickStackCreateSavedSearch",
    rust_method: "click_stack_create_saved_search",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources` (`clickStackCreateSource`).
pub const CLICK_STACK_CREATE_SOURCE: OperationMetadata = OperationMetadata {
    operation_id: "clickStackCreateSource",
    rust_method: "click_stack_create_source",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks` (`clickStackCreateWebhook`).
pub const CLICK_STACK_CREATE_WEBHOOK: OperationMetadata = OperationMetadata {
    operation_id: "clickStackCreateWebhook",
    rust_method: "click_stack_create_webhook",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}` (`clickStackDeleteAlert`).
pub const CLICK_STACK_DELETE_ALERT: OperationMetadata = OperationMetadata {
    operation_id: "clickStackDeleteAlert",
    rust_method: "click_stack_delete_alert",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps/{clickStackAppId}` (`clickStackDeleteApp`).
pub const CLICK_STACK_DELETE_APP: OperationMetadata = OperationMetadata {
    operation_id: "clickStackDeleteApp",
    rust_method: "click_stack_delete_app",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps/{clickStackAppId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards/{clickStackDashboardId}` (`clickStackDeleteDashboard`).
pub const CLICK_STACK_DELETE_DASHBOARD: OperationMetadata = OperationMetadata {
    operation_id: "clickStackDeleteDashboard",
    rust_method: "click_stack_delete_dashboard",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards/{clickStackDashboardId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles/{clickStackRoleId}` (`clickStackDeleteRole`).
pub const CLICK_STACK_DELETE_ROLE: OperationMetadata = OperationMetadata {
    operation_id: "clickStackDeleteRole",
    rust_method: "click_stack_delete_role",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles/{clickStackRoleId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches/{clickStackSavedSearchId}` (`clickStackDeleteSavedSearch`).
pub const CLICK_STACK_DELETE_SAVED_SEARCH: OperationMetadata = OperationMetadata {
    operation_id: "clickStackDeleteSavedSearch",
    rust_method: "click_stack_delete_saved_search",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches/{clickStackSavedSearchId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources/{clickStackSourceId}` (`clickStackDeleteSource`).
pub const CLICK_STACK_DELETE_SOURCE: OperationMetadata = OperationMetadata {
    operation_id: "clickStackDeleteSource",
    rust_method: "click_stack_delete_source",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources/{clickStackSourceId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks/{clickStackWebhookId}` (`clickStackDeleteWebhook`).
pub const CLICK_STACK_DELETE_WEBHOOK: OperationMetadata = OperationMetadata {
    operation_id: "clickStackDeleteWebhook",
    rust_method: "click_stack_delete_webhook",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks/{clickStackWebhookId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}` (`clickStackGetAlert`).
pub const CLICK_STACK_GET_ALERT: OperationMetadata = OperationMetadata {
    operation_id: "clickStackGetAlert",
    rust_method: "click_stack_get_alert",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps/{clickStackAppId}` (`clickStackGetApp`).
pub const CLICK_STACK_GET_APP: OperationMetadata = OperationMetadata {
    operation_id: "clickStackGetApp",
    rust_method: "click_stack_get_app",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps/{clickStackAppId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards/{clickStackDashboardId}` (`clickStackGetDashboard`).
pub const CLICK_STACK_GET_DASHBOARD: OperationMetadata = OperationMetadata {
    operation_id: "clickStackGetDashboard",
    rust_method: "click_stack_get_dashboard",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards/{clickStackDashboardId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles/{clickStackRoleId}` (`clickStackGetRole`).
pub const CLICK_STACK_GET_ROLE: OperationMetadata = OperationMetadata {
    operation_id: "clickStackGetRole",
    rust_method: "click_stack_get_role",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles/{clickStackRoleId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches/{clickStackSavedSearchId}` (`clickStackGetSavedSearch`).
pub const CLICK_STACK_GET_SAVED_SEARCH: OperationMetadata = OperationMetadata {
    operation_id: "clickStackGetSavedSearch",
    rust_method: "click_stack_get_saved_search",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches/{clickStackSavedSearchId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources/{clickStackSourceId}` (`clickStackGetSource`).
pub const CLICK_STACK_GET_SOURCE: OperationMetadata = OperationMetadata {
    operation_id: "clickStackGetSource",
    rust_method: "click_stack_get_source",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources/{clickStackSourceId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts` (`clickStackListAlerts`).
pub const CLICK_STACK_LIST_ALERTS: OperationMetadata = OperationMetadata {
    operation_id: "clickStackListAlerts",
    rust_method: "click_stack_list_alerts",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps` (`clickStackListApps`).
pub const CLICK_STACK_LIST_APPS: OperationMetadata = OperationMetadata {
    operation_id: "clickStackListApps",
    rust_method: "click_stack_list_apps",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards` (`clickStackListDashboards`).
pub const CLICK_STACK_LIST_DASHBOARDS: OperationMetadata = OperationMetadata {
    operation_id: "clickStackListDashboards",
    rust_method: "click_stack_list_dashboards",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles` (`clickStackListRoles`).
pub const CLICK_STACK_LIST_ROLES: OperationMetadata = OperationMetadata {
    operation_id: "clickStackListRoles",
    rust_method: "click_stack_list_roles",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches` (`clickStackListSavedSearches`).
pub const CLICK_STACK_LIST_SAVED_SEARCHES: OperationMetadata = OperationMetadata {
    operation_id: "clickStackListSavedSearches",
    rust_method: "click_stack_list_saved_searches",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources` (`clickStackListSources`).
pub const CLICK_STACK_LIST_SOURCES: OperationMetadata = OperationMetadata {
    operation_id: "clickStackListSources",
    rust_method: "click_stack_list_sources",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks` (`clickStackListWebhooks`).
pub const CLICK_STACK_LIST_WEBHOOKS: OperationMetadata = OperationMetadata {
    operation_id: "clickStackListWebhooks",
    rust_method: "click_stack_list_webhooks",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}/silenced` (`clickStackSilenceAlert`).
pub const CLICK_STACK_SILENCE_ALERT: OperationMetadata = OperationMetadata {
    operation_id: "clickStackSilenceAlert",
    rust_method: "click_stack_silence_alert",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}/silenced",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}/silenced` (`clickStackUnsilenceAlert`).
pub const CLICK_STACK_UNSILENCE_ALERT: OperationMetadata = OperationMetadata {
    operation_id: "clickStackUnsilenceAlert",
    rust_method: "click_stack_unsilence_alert",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}/silenced",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}` (`clickStackUpdateAlert`).
pub const CLICK_STACK_UPDATE_ALERT: OperationMetadata = OperationMetadata {
    operation_id: "clickStackUpdateAlert",
    rust_method: "click_stack_update_alert",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/alerts/{clickStackAlertId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps/{clickStackAppId}` (`clickStackUpdateApp`).
pub const CLICK_STACK_UPDATE_APP: OperationMetadata = OperationMetadata {
    operation_id: "clickStackUpdateApp",
    rust_method: "click_stack_update_app",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps/{clickStackAppId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards/{clickStackDashboardId}` (`clickStackUpdateDashboard`).
pub const CLICK_STACK_UPDATE_DASHBOARD: OperationMetadata = OperationMetadata {
    operation_id: "clickStackUpdateDashboard",
    rust_method: "click_stack_update_dashboard",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards/{clickStackDashboardId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles/{clickStackRoleId}` (`clickStackUpdateRole`).
pub const CLICK_STACK_UPDATE_ROLE: OperationMetadata = OperationMetadata {
    operation_id: "clickStackUpdateRole",
    rust_method: "click_stack_update_role",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/roles/{clickStackRoleId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches/{clickStackSavedSearchId}` (`clickStackUpdateSavedSearch`).
pub const CLICK_STACK_UPDATE_SAVED_SEARCH: OperationMetadata = OperationMetadata {
    operation_id: "clickStackUpdateSavedSearch",
    rust_method: "click_stack_update_saved_search",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/saved-searches/{clickStackSavedSearchId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources/{clickStackSourceId}` (`clickStackUpdateSource`).
pub const CLICK_STACK_UPDATE_SOURCE: OperationMetadata = OperationMetadata {
    operation_id: "clickStackUpdateSource",
    rust_method: "click_stack_update_source",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/sources/{clickStackSourceId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks/{clickStackWebhookId}` (`clickStackUpdateWebhook`).
pub const CLICK_STACK_UPDATE_WEBHOOK: OperationMetadata = OperationMetadata {
    operation_id: "clickStackUpdateWebhook",
    rust_method: "click_stack_update_webhook",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks/{clickStackWebhookId}",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps/validate` (`clickStackValidateApp`).
pub const CLICK_STACK_VALIDATE_APP: OperationMetadata = OperationMetadata {
    operation_id: "clickStackValidateApp",
    rust_method: "click_stack_validate_app",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/apps/validate",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards/validate` (`clickStackValidateDashboard`).
pub const CLICK_STACK_VALIDATE_DASHBOARD: OperationMetadata = OperationMetadata {
    operation_id: "clickStackValidateDashboard",
    rust_method: "click_stack_validate_dashboard",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/dashboards/validate",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks/validate` (`clickStackValidateWebhook`).
pub const CLICK_STACK_VALIDATE_WEBHOOK: OperationMetadata = OperationMetadata {
    operation_id: "clickStackValidateWebhook",
    rust_method: "click_stack_validate_webhook",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickstack/webhooks/validate",
    required_permissions: &["control-plane:service:manage-clickstack-api"],
};

/// `GET /v1/organizations/{organizationId}/creditBalances` (`creditBalancesGet`).
pub const CREDIT_BALANCES_GET: OperationMetadata = OperationMetadata {
    operation_id: "creditBalancesGet",
    rust_method: "credit_balances_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/creditBalances",
    required_permissions: &["control-plane:organization:view-billing"],
};

/// `GET /v1/organizations/{organizationId}/inferenceUsageCost` (`inferenceUsageCostGet`).
pub const INFERENCE_USAGE_COST_GET: OperationMetadata = OperationMetadata {
    operation_id: "inferenceUsageCostGet",
    rust_method: "inference_usage_cost_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/inferenceUsageCost",
    required_permissions: &["control-plane:organization:view-billing"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/byocConnectionEndpoints` (`instanceByocConnectionEndpointsGet`).
pub const INSTANCE_BYOC_CONNECTION_ENDPOINTS_GET: OperationMetadata = OperationMetadata {
    operation_id: "instanceByocConnectionEndpointsGet",
    rust_method: "instance_byoc_connection_endpoints_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/byocConnectionEndpoints",
    required_permissions: &["control-plane:service:view"],
};

/// `POST /v1/organizations/{organizationId}/services` (`instanceCreate`).
pub const INSTANCE_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "instanceCreate",
    rust_method: "instance_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services",
    required_permissions: &[
        "control-plane:organization:create-service",
        "control-plane:service:manage",
    ],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}` (`instanceDelete`).
pub const INSTANCE_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "instanceDelete",
    rust_method: "instance_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}",
    required_permissions: &["control-plane:service:delete"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}` (`instanceGet`).
pub const INSTANCE_GET: OperationMetadata = OperationMetadata {
    operation_id: "instanceGet",
    rust_method: "instance_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}",
    required_permissions: &["control-plane:service:view"],
};

/// `GET /v1/organizations/{organizationId}/services` (`instanceGetList`).
pub const INSTANCE_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "instanceGetList",
    rust_method: "instance_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services",
    required_permissions: &[],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/password` (`instancePasswordUpdate`).
pub const INSTANCE_PASSWORD_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "instancePasswordUpdate",
    rust_method: "instance_password_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/password",
    required_permissions: &["control-plane:service:manage"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/privateEndpointConfig` (`instancePrivateEndpointConfigGet`).
pub const INSTANCE_PRIVATE_ENDPOINT_CONFIG_GET: OperationMetadata = OperationMetadata {
    operation_id: "instancePrivateEndpointConfigGet",
    rust_method: "instance_private_endpoint_config_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/privateEndpointConfig",
    required_permissions: &["control-plane:service:view-private-endpoints"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/privateEndpoint` (`instancePrivateEndpointCreate`).
pub const INSTANCE_PRIVATE_ENDPOINT_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "instancePrivateEndpointCreate",
    rust_method: "instance_private_endpoint_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/privateEndpoint",
    required_permissions: &["control-plane:service:manage-private-endpoints"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/prometheus` (`instancePrometheusGet`).
pub const INSTANCE_PROMETHEUS_GET: OperationMetadata = OperationMetadata {
    operation_id: "instancePrometheusGet",
    rust_method: "instance_prometheus_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/prometheus",
    required_permissions: &["control-plane:service:view"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/serviceQueryEndpoint` (`instanceQueryEndpointDelete`).
pub const INSTANCE_QUERY_ENDPOINT_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "instanceQueryEndpointDelete",
    rust_method: "instance_query_endpoint_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/serviceQueryEndpoint",
    required_permissions: &["control-plane:service:manage-query-api-endpoints"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/serviceQueryEndpoint` (`instanceQueryEndpointGet`).
pub const INSTANCE_QUERY_ENDPOINT_GET: OperationMetadata = OperationMetadata {
    operation_id: "instanceQueryEndpointGet",
    rust_method: "instance_query_endpoint_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/serviceQueryEndpoint",
    required_permissions: &["control-plane:service:view-query-api-endpoints"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/serviceQueryEndpoint` (`instanceQueryEndpointUpsert`).
pub const INSTANCE_QUERY_ENDPOINT_UPSERT: OperationMetadata = OperationMetadata {
    operation_id: "instanceQueryEndpointUpsert",
    rust_method: "instance_query_endpoint_upsert",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/serviceQueryEndpoint",
    required_permissions: &["control-plane:service:manage-query-api-endpoints"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/replicaScaling` (`instanceReplicaScalingUpdate`).
pub const INSTANCE_REPLICA_SCALING_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "instanceReplicaScalingUpdate",
    rust_method: "instance_replica_scaling_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/replicaScaling",
    required_permissions: &["control-plane:service:manage-scaling-config"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/scaling` (`instanceScalingUpdate`).
pub const INSTANCE_SCALING_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "instanceScalingUpdate",
    rust_method: "instance_scaling_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/scaling",
    required_permissions: &["control-plane:service:manage-scaling-config"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/state` (`instanceStateUpdate`).
pub const INSTANCE_STATE_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "instanceStateUpdate",
    rust_method: "instance_state_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/state",
    required_permissions: &[],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}` (`instanceUpdate`).
pub const INSTANCE_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "instanceUpdate",
    rust_method: "instance_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}",
    required_permissions: &["control-plane:service:manage"],
};

/// `POST /v1/organizations/{organizationId}/invitations` (`invitationCreate`).
pub const INVITATION_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "invitationCreate",
    rust_method: "invitation_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/invitations",
    required_permissions: &["control-plane:organization:manage"],
};

/// `DELETE /v1/organizations/{organizationId}/invitations/{invitationId}` (`invitationDelete`).
pub const INVITATION_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "invitationDelete",
    rust_method: "invitation_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/invitations/{invitationId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}/invitations/{invitationId}` (`invitationGet`).
pub const INVITATION_GET: OperationMetadata = OperationMetadata {
    operation_id: "invitationGet",
    rust_method: "invitation_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/invitations/{invitationId}",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/invitations` (`invitationGetList`).
pub const INVITATION_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "invitationGetList",
    rust_method: "invitation_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/invitations",
    required_permissions: &["control-plane:organization:view"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/jwtProviders` (`jwtProviderCreate`).
pub const JWT_PROVIDER_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "jwtProviderCreate",
    rust_method: "jwt_provider_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/jwtProviders",
    required_permissions: &["control-plane:service:manage"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/jwtProviders/{jwtProviderName}` (`jwtProviderDelete`).
pub const JWT_PROVIDER_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "jwtProviderDelete",
    rust_method: "jwt_provider_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/jwtProviders/{jwtProviderName}",
    required_permissions: &["control-plane:service:manage"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/jwtProviders/{jwtProviderName}` (`jwtProviderGet`).
pub const JWT_PROVIDER_GET: OperationMetadata = OperationMetadata {
    operation_id: "jwtProviderGet",
    rust_method: "jwt_provider_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/jwtProviders/{jwtProviderName}",
    required_permissions: &["control-plane:service:manage"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/jwtProviders` (`jwtProviderGetList`).
pub const JWT_PROVIDER_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "jwtProviderGetList",
    rust_method: "jwt_provider_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/jwtProviders",
    required_permissions: &["control-plane:service:manage"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/jwtProviders/{jwtProviderName}` (`jwtProviderUpdate`).
pub const JWT_PROVIDER_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "jwtProviderUpdate",
    rust_method: "jwt_provider_update",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/jwtProviders/{jwtProviderName}",
    required_permissions: &["control-plane:service:manage"],
};

/// `DELETE /v1/organizations/{organizationId}/members/{userId}` (`memberDelete`).
pub const MEMBER_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "memberDelete",
    rust_method: "member_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/members/{userId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}/members/{userId}` (`memberGet`).
pub const MEMBER_GET: OperationMetadata = OperationMetadata {
    operation_id: "memberGet",
    rust_method: "member_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/members/{userId}",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/members` (`memberGetList`).
pub const MEMBER_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "memberGetList",
    rust_method: "member_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/members",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/members/{userId}/notificationSettings` (`memberNotificationSettingsGetList`).
pub const MEMBER_NOTIFICATION_SETTINGS_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "memberNotificationSettingsGetList",
    rust_method: "member_notification_settings_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/members/{userId}/notificationSettings",
    required_permissions: &["control-plane:organization:view-notification-settings"],
};

/// `PATCH /v1/organizations/{organizationId}/members/{userId}/notificationSettings` (`memberNotificationSettingsUpdate`).
pub const MEMBER_NOTIFICATION_SETTINGS_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "memberNotificationSettingsUpdate",
    rust_method: "member_notification_settings_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/members/{userId}/notificationSettings",
    required_permissions: &["control-plane:organization:manage-notification-settings"],
};

/// `PATCH /v1/organizations/{organizationId}/members/{userId}` (`memberUpdate`).
pub const MEMBER_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "memberUpdate",
    rust_method: "member_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/members/{userId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}/notifications` (`notificationGetList`).
pub const NOTIFICATION_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "notificationGetList",
    rust_method: "notification_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/notifications",
    required_permissions: &[],
};

/// `GET /v1/organizations/{organizationId}/notificationTypes` (`notificationTypesGetList`).
pub const NOTIFICATION_TYPES_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "notificationTypesGetList",
    rust_method: "notification_types_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/notificationTypes",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/observabilityUsageCost` (`observabilityUsageCostGet`).
pub const OBSERVABILITY_USAGE_COST_GET: OperationMetadata = OperationMetadata {
    operation_id: "observabilityUsageCostGet",
    rust_method: "observability_usage_cost_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/observabilityUsageCost",
    required_permissions: &["control-plane:organization:view-billing"],
};

/// `POST /v1/organizations/{organizationId}/keys` (`openapiKeyCreate`).
pub const OPENAPI_KEY_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "openapiKeyCreate",
    rust_method: "openapi_key_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/keys",
    required_permissions: &["control-plane:organization:create-api-keys"],
};

/// `DELETE /v1/organizations/{organizationId}/keys/{keyId}` (`openapiKeyDelete`).
pub const OPENAPI_KEY_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "openapiKeyDelete",
    rust_method: "openapi_key_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/keys/{keyId}",
    required_permissions: &["control-plane:organization:view-api-keys"],
};

/// `GET /v1/organizations/{organizationId}/keys/{keyId}` (`openapiKeyGet`).
pub const OPENAPI_KEY_GET: OperationMetadata = OperationMetadata {
    operation_id: "openapiKeyGet",
    rust_method: "openapi_key_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/keys/{keyId}",
    required_permissions: &["control-plane:organization:view-api-keys"],
};

/// `GET /v1/organizations/{organizationId}/keys` (`openapiKeyGetList`).
pub const OPENAPI_KEY_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "openapiKeyGetList",
    rust_method: "openapi_key_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/keys",
    required_permissions: &["control-plane:organization:view-api-keys"],
};

/// `PATCH /v1/organizations/{organizationId}/keys/{keyId}` (`openapiKeyUpdate`).
pub const OPENAPI_KEY_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "openapiKeyUpdate",
    rust_method: "openapi_key_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/keys/{keyId}",
    required_permissions: &["control-plane:organization:view-api-keys"],
};

/// `POST /v1/organizations/{organizationId}/byocInfrastructure` (`organizationByocInfrastructureCreate`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "organizationByocInfrastructureCreate",
    rust_method: "organization_byoc_infrastructure_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/byocInfrastructure",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/customerAuthorizedAccess` (`organizationByocInfrastructureCustomerAuthorizedAccessGet`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_CUSTOMER_AUTHORIZED_ACCESS_GET: OperationMetadata =
    OperationMetadata {
        operation_id: "organizationByocInfrastructureCustomerAuthorizedAccessGet",
        rust_method: "organization_byoc_infrastructure_customer_authorized_access_get",
        method: "GET",
        path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/customerAuthorizedAccess",
        required_permissions: &["control-plane:organization:view"],
    };

/// `PATCH /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/customerAuthorizedAccess` (`organizationByocInfrastructureCustomerAuthorizedAccessUpdate`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_CUSTOMER_AUTHORIZED_ACCESS_UPDATE: OperationMetadata =
    OperationMetadata {
        operation_id: "organizationByocInfrastructureCustomerAuthorizedAccessUpdate",
        rust_method: "organization_byoc_infrastructure_customer_authorized_access_update",
        method: "PATCH",
        path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/customerAuthorizedAccess",
        required_permissions: &["control-plane:organization:manage"],
    };

/// `DELETE /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}` (`organizationByocInfrastructureDelete`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "organizationByocInfrastructureDelete",
    rust_method: "organization_byoc_infrastructure_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `POST /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/enrollmentToken` (`organizationByocInfrastructureEnrollmentTokenCreate`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_ENROLLMENT_TOKEN_CREATE: OperationMetadata =
    OperationMetadata {
        operation_id: "organizationByocInfrastructureEnrollmentTokenCreate",
        rust_method: "organization_byoc_infrastructure_enrollment_token_create",
        method: "POST",
        path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/enrollmentToken",
        required_permissions: &["control-plane:organization:manage"],
    };

/// `GET /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}` (`organizationByocInfrastructureGet`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_GET: OperationMetadata = OperationMetadata {
    operation_id: "organizationByocInfrastructureGet",
    rust_method: "organization_byoc_infrastructure_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/privateEndpointConfig` (`organizationByocInfrastructurePrivateEndpointConfigGet`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_PRIVATE_ENDPOINT_CONFIG_GET: OperationMetadata =
    OperationMetadata {
        operation_id: "organizationByocInfrastructurePrivateEndpointConfigGet",
        rust_method: "organization_byoc_infrastructure_private_endpoint_config_get",
        method: "GET",
        path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/privateEndpointConfig",
        required_permissions: &["control-plane:organization:view"],
    };

/// `GET /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/progress` (`organizationByocInfrastructureProgressGet`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_PROGRESS_GET: OperationMetadata = OperationMetadata {
    operation_id: "organizationByocInfrastructureProgressGet",
    rust_method: "organization_byoc_infrastructure_progress_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/progress",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/tags` (`organizationByocInfrastructureTagsGet`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_TAGS_GET: OperationMetadata = OperationMetadata {
    operation_id: "organizationByocInfrastructureTagsGet",
    rust_method: "organization_byoc_infrastructure_tags_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}/tags",
    required_permissions: &["control-plane:organization:view"],
};

/// `PATCH /v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}` (`organizationByocInfrastructureUpdate`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "organizationByocInfrastructureUpdate",
    rust_method: "organization_byoc_infrastructure_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/byocInfrastructure/{byocInfrastructureId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `POST /v1/organizations/{organizationId}/byocInfrastructure/validate` (`organizationByocInfrastructureValidate`).
pub const ORGANIZATION_BYOC_INFRASTRUCTURE_VALIDATE: OperationMetadata = OperationMetadata {
    operation_id: "organizationByocInfrastructureValidate",
    rust_method: "organization_byoc_infrastructure_validate",
    method: "POST",
    path: "/v1/organizations/{organizationId}/byocInfrastructure/validate",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}` (`organizationGet`).
pub const ORGANIZATION_GET: OperationMetadata = OperationMetadata {
    operation_id: "organizationGet",
    rust_method: "organization_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations` (`organizationGetList`).
pub const ORGANIZATION_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "organizationGetList",
    rust_method: "organization_get_list",
    method: "GET",
    path: "/v1/organizations",
    required_permissions: &[],
};

/// `GET /v1/organizations/{organizationId}/privateEndpointConfig` (`organizationPrivateEndpointConfigGetList`).
pub const ORGANIZATION_PRIVATE_ENDPOINT_CONFIG_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "organizationPrivateEndpointConfigGetList",
    rust_method: "organization_private_endpoint_config_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/privateEndpointConfig",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/prometheus/discovery` (`organizationPrometheusDiscoveryGet`).
pub const ORGANIZATION_PROMETHEUS_DISCOVERY_GET: OperationMetadata = OperationMetadata {
    operation_id: "organizationPrometheusDiscoveryGet",
    rust_method: "organization_prometheus_discovery_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/prometheus/discovery",
    required_permissions: &[],
};

/// `GET /v1/organizations/{organizationId}/prometheus` (`organizationPrometheusGet`).
pub const ORGANIZATION_PROMETHEUS_GET: OperationMetadata = OperationMetadata {
    operation_id: "organizationPrometheusGet",
    rust_method: "organization_prometheus_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/prometheus",
    required_permissions: &[],
};

/// `PATCH /v1/organizations/{organizationId}/previews/{previewId}` (`organizationPublicPreviewPatch`).
pub const ORGANIZATION_PUBLIC_PREVIEW_PATCH: OperationMetadata = OperationMetadata {
    operation_id: "organizationPublicPreviewPatch",
    rust_method: "organization_public_preview_patch",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/previews/{previewId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}/previews` (`organizationPublicPreviewsGetList`).
pub const ORGANIZATION_PUBLIC_PREVIEWS_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "organizationPublicPreviewsGetList",
    rust_method: "organization_public_previews_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/previews",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/quotas/{quotaCode}` (`organizationQuotaGet`).
pub const ORGANIZATION_QUOTA_GET: OperationMetadata = OperationMetadata {
    operation_id: "organizationQuotaGet",
    rust_method: "organization_quota_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/quotas/{quotaCode}",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/quotas` (`organizationQuotasGetList`).
pub const ORGANIZATION_QUOTAS_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "organizationQuotasGetList",
    rust_method: "organization_quotas_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/quotas",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/regions` (`organizationRegionsGetList`).
pub const ORGANIZATION_REGIONS_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "organizationRegionsGetList",
    rust_method: "organization_regions_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/regions",
    required_permissions: &["control-plane:organization:view"],
};

/// `DELETE /v1/organizations/{organizationId}/roles/{roleId}` (`organizationRoleDelete`).
pub const ORGANIZATION_ROLE_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "organizationRoleDelete",
    rust_method: "organization_role_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/roles/{roleId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}/roles/{roleId}` (`organizationRoleGet`).
pub const ORGANIZATION_ROLE_GET: OperationMetadata = OperationMetadata {
    operation_id: "organizationRoleGet",
    rust_method: "organization_role_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/roles/{roleId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `PATCH /v1/organizations/{organizationId}/roles/{roleId}` (`organizationRolePatch`).
pub const ORGANIZATION_ROLE_PATCH: OperationMetadata = OperationMetadata {
    operation_id: "organizationRolePatch",
    rust_method: "organization_role_patch",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/roles/{roleId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `POST /v1/organizations/{organizationId}/roles` (`organizationRolePost`).
pub const ORGANIZATION_ROLE_POST: OperationMetadata = OperationMetadata {
    operation_id: "organizationRolePost",
    rust_method: "organization_role_post",
    method: "POST",
    path: "/v1/organizations/{organizationId}/roles",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}/roles` (`organizationRolesGetList`).
pub const ORGANIZATION_ROLES_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "organizationRolesGetList",
    rust_method: "organization_roles_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/roles",
    required_permissions: &["control-plane:organization:manage"],
};

/// `PATCH /v1/organizations/{organizationId}` (`organizationUpdate`).
pub const ORGANIZATION_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "organizationUpdate",
    rust_method: "organization_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}",
    required_permissions: &["control-plane:organization:manage"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/blockingQueries` (`postgresBlockingQueriesGetList`).
pub const POSTGRES_BLOCKING_QUERIES_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "postgresBlockingQueriesGetList",
    rust_method: "postgres_blocking_queries_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/blockingQueries",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `DELETE /v1/organizations/{organizationId}/postgres/{postgresId}/dataApi` (`postgresDataApiDelete`).
pub const POSTGRES_DATA_API_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "postgresDataApiDelete",
    rust_method: "postgres_data_api_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/dataApi",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/dataApi` (`postgresDataApiGet`).
pub const POSTGRES_DATA_API_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresDataApiGet",
    rust_method: "postgres_data_api_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/dataApi",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `PATCH /v1/organizations/{organizationId}/postgres/{postgresId}/dataApi` (`postgresDataApiPatch`).
pub const POSTGRES_DATA_API_PATCH: OperationMetadata = OperationMetadata {
    operation_id: "postgresDataApiPatch",
    rust_method: "postgres_data_api_patch",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/dataApi",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `POST /v1/organizations/{organizationId}/postgres/{postgresId}/dataApi` (`postgresDataApiPost`).
pub const POSTGRES_DATA_API_POST: OperationMetadata = OperationMetadata {
    operation_id: "postgresDataApiPost",
    rust_method: "postgres_data_api_post",
    method: "POST",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/dataApi",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/config` (`postgresInstanceConfigGet`).
pub const POSTGRES_INSTANCE_CONFIG_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresInstanceConfigGet",
    rust_method: "postgres_instance_config_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/config",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `PATCH /v1/organizations/{organizationId}/postgres/{postgresId}/config` (`postgresInstanceConfigPatch`).
pub const POSTGRES_INSTANCE_CONFIG_PATCH: OperationMetadata = OperationMetadata {
    operation_id: "postgresInstanceConfigPatch",
    rust_method: "postgres_instance_config_patch",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/config",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `POST /v1/organizations/{organizationId}/postgres/{postgresId}/config` (`postgresInstanceConfigPost`).
pub const POSTGRES_INSTANCE_CONFIG_POST: OperationMetadata = OperationMetadata {
    operation_id: "postgresInstanceConfigPost",
    rust_method: "postgres_instance_config_post",
    method: "POST",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/config",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `POST /v1/organizations/{organizationId}/postgres/{postgresId}/readReplica` (`postgresInstanceCreateReadReplica`).
pub const POSTGRES_INSTANCE_CREATE_READ_REPLICA: OperationMetadata = OperationMetadata {
    operation_id: "postgresInstanceCreateReadReplica",
    rust_method: "postgres_instance_create_read_replica",
    method: "POST",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/readReplica",
    required_permissions: &[
        "control-plane:organization:create-service",
        "control-plane:postgres-service:manage",
    ],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/metrics` (`postgresInstanceMetricsGet`).
pub const POSTGRES_INSTANCE_METRICS_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresInstanceMetricsGet",
    rust_method: "postgres_instance_metrics_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/metrics",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/prometheus` (`postgresInstancePrometheusGet`).
pub const POSTGRES_INSTANCE_PROMETHEUS_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresInstancePrometheusGet",
    rust_method: "postgres_instance_prometheus_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/prometheus",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `POST /v1/organizations/{organizationId}/postgres/{postgresId}/restoredService` (`postgresInstanceRestore`).
pub const POSTGRES_INSTANCE_RESTORE: OperationMetadata = OperationMetadata {
    operation_id: "postgresInstanceRestore",
    rust_method: "postgres_instance_restore",
    method: "POST",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/restoredService",
    required_permissions: &[
        "control-plane:organization:create-service",
        "control-plane:postgres-service:manage",
    ],
};

/// `DELETE /v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders/{jwtProviderId}` (`postgresJwtProviderDelete`).
pub const POSTGRES_JWT_PROVIDER_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "postgresJwtProviderDelete",
    rust_method: "postgres_jwt_provider_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders/{jwtProviderId}",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders/{jwtProviderId}` (`postgresJwtProviderGet`).
pub const POSTGRES_JWT_PROVIDER_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresJwtProviderGet",
    rust_method: "postgres_jwt_provider_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders/{jwtProviderId}",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders` (`postgresJwtProviderGetList`).
pub const POSTGRES_JWT_PROVIDER_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "postgresJwtProviderGetList",
    rust_method: "postgres_jwt_provider_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `PATCH /v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders/{jwtProviderId}` (`postgresJwtProviderPatch`).
pub const POSTGRES_JWT_PROVIDER_PATCH: OperationMetadata = OperationMetadata {
    operation_id: "postgresJwtProviderPatch",
    rust_method: "postgres_jwt_provider_patch",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders/{jwtProviderId}",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `POST /v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders` (`postgresJwtProviderPost`).
pub const POSTGRES_JWT_PROVIDER_POST: OperationMetadata = OperationMetadata {
    operation_id: "postgresJwtProviderPost",
    rust_method: "postgres_jwt_provider_post",
    method: "POST",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/jwtProviders",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/logs` (`postgresLogsGetList`).
pub const POSTGRES_LOGS_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "postgresLogsGetList",
    rust_method: "postgres_logs_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/logs",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `GET /v1/organizations/{organizationId}/postgres/prometheus` (`postgresOrgPrometheusGet`).
pub const POSTGRES_ORG_PROMETHEUS_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresOrgPrometheusGet",
    rust_method: "postgres_org_prometheus_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/prometheus",
    required_permissions: &["control-plane:organization:view"],
};

/// `DELETE /v1/organizations/{organizationId}/postgres/{postgresId}/privateEndpoint` (`postgresPrivateEndpointDelete`).
pub const POSTGRES_PRIVATE_ENDPOINT_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "postgresPrivateEndpointDelete",
    rust_method: "postgres_private_endpoint_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/privateEndpoint",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/privateEndpoint` (`postgresPrivateEndpointGet`).
pub const POSTGRES_PRIVATE_ENDPOINT_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresPrivateEndpointGet",
    rust_method: "postgres_private_endpoint_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/privateEndpoint",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `PATCH /v1/organizations/{organizationId}/postgres/{postgresId}/privateEndpoint` (`postgresPrivateEndpointPatch`).
pub const POSTGRES_PRIVATE_ENDPOINT_PATCH: OperationMetadata = OperationMetadata {
    operation_id: "postgresPrivateEndpointPatch",
    rust_method: "postgres_private_endpoint_patch",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/privateEndpoint",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `POST /v1/organizations/{organizationId}/postgres/{postgresId}/privateEndpoint` (`postgresPrivateEndpointPost`).
pub const POSTGRES_PRIVATE_ENDPOINT_POST: OperationMetadata = OperationMetadata {
    operation_id: "postgresPrivateEndpointPost",
    rust_method: "postgres_private_endpoint_post",
    method: "POST",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/privateEndpoint",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/backups` (`postgresServiceBackupGetList`).
pub const POSTGRES_SERVICE_BACKUP_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "postgresServiceBackupGetList",
    rust_method: "postgres_service_backup_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/backups",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/caCertificates` (`postgresServiceCertsGet`).
pub const POSTGRES_SERVICE_CERTS_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresServiceCertsGet",
    rust_method: "postgres_service_certs_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/caCertificates",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `POST /v1/organizations/{organizationId}/postgres` (`postgresServiceCreate`).
pub const POSTGRES_SERVICE_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "postgresServiceCreate",
    rust_method: "postgres_service_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/postgres",
    required_permissions: &["control-plane:organization:create-service"],
};

/// `DELETE /v1/organizations/{organizationId}/postgres/{postgresId}` (`postgresServiceDelete`).
pub const POSTGRES_SERVICE_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "postgresServiceDelete",
    rust_method: "postgres_service_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}",
    required_permissions: &["control-plane:postgres-service:delete"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}` (`postgresServiceGet`).
pub const POSTGRES_SERVICE_GET: OperationMetadata = OperationMetadata {
    operation_id: "postgresServiceGet",
    rust_method: "postgres_service_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `GET /v1/organizations/{organizationId}/postgres` (`postgresServiceGetList`).
pub const POSTGRES_SERVICE_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "postgresServiceGetList",
    rust_method: "postgres_service_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `PATCH /v1/organizations/{organizationId}/postgres/{postgresId}` (`postgresServicePatch`).
pub const POSTGRES_SERVICE_PATCH: OperationMetadata = OperationMetadata {
    operation_id: "postgresServicePatch",
    rust_method: "postgres_service_patch",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `PATCH /v1/organizations/{organizationId}/postgres/{postgresId}/state` (`postgresServicePatchState`).
pub const POSTGRES_SERVICE_PATCH_STATE: OperationMetadata = OperationMetadata {
    operation_id: "postgresServicePatchState",
    rust_method: "postgres_service_patch_state",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/state",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `PATCH /v1/organizations/{organizationId}/postgres/{postgresId}/password` (`postgresServiceSetPassword`).
pub const POSTGRES_SERVICE_SET_PASSWORD: OperationMetadata = OperationMetadata {
    operation_id: "postgresServiceSetPassword",
    rust_method: "postgres_service_set_password",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/password",
    required_permissions: &["control-plane:postgres-service:manage"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/queryAdvisor/recommendations/{recommendationId}` (`queryAdvisorGetRecommendation`).
pub const QUERY_ADVISOR_GET_RECOMMENDATION: OperationMetadata = OperationMetadata {
    operation_id: "queryAdvisorGetRecommendation",
    rust_method: "query_advisor_get_recommendation",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/queryAdvisor/recommendations/{recommendationId}",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/queryAdvisor/recommendations` (`queryAdvisorListRecommendations`).
pub const QUERY_ADVISOR_LIST_RECOMMENDATIONS: OperationMetadata = OperationMetadata {
    operation_id: "queryAdvisorListRecommendations",
    rust_method: "query_advisor_list_recommendations",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/queryAdvisor/recommendations",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/queryAdvisor/recommendations/{recommendationId}/status` (`queryAdvisorRecommendationStatusUpdate`).
pub const QUERY_ADVISOR_RECOMMENDATION_STATUS_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "queryAdvisorRecommendationStatusUpdate",
    rust_method: "query_advisor_recommendation_status_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/queryAdvisor/recommendations/{recommendationId}/status",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints` (`queryApiEndpointCreate`).
pub const QUERY_API_ENDPOINT_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "queryApiEndpointCreate",
    rust_method: "query_api_endpoint_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints",
    required_permissions: &["control-plane:service:manage-query-api-endpoints"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints/{endpointId}` (`queryApiEndpointDelete`).
pub const QUERY_API_ENDPOINT_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "queryApiEndpointDelete",
    rust_method: "query_api_endpoint_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints/{endpointId}",
    required_permissions: &["control-plane:service:manage-query-api-endpoints"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints/{endpointId}` (`queryApiEndpointGet`).
pub const QUERY_API_ENDPOINT_GET: OperationMetadata = OperationMetadata {
    operation_id: "queryApiEndpointGet",
    rust_method: "query_api_endpoint_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints/{endpointId}",
    required_permissions: &["control-plane:service:view-query-api-endpoints"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints` (`queryApiEndpointList`).
pub const QUERY_API_ENDPOINT_LIST: OperationMetadata = OperationMetadata {
    operation_id: "queryApiEndpointList",
    rust_method: "query_api_endpoint_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints",
    required_permissions: &["control-plane:service:view-query-api-endpoints"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints/{endpointId}` (`queryApiEndpointUpdate`).
pub const QUERY_API_ENDPOINT_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "queryApiEndpointUpdate",
    rust_method: "query_api_endpoint_update",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/query-api-endpoints/{endpointId}",
    required_permissions: &["control-plane:service:manage-query-api-endpoints"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/replicaAwareRouting` (`replicaAwareRoutingGet`).
pub const REPLICA_AWARE_ROUTING_GET: OperationMetadata = OperationMetadata {
    operation_id: "replicaAwareRoutingGet",
    rust_method: "replica_aware_routing_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/replicaAwareRouting",
    required_permissions: &["control-plane:service:view"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/replicaAwareRouting` (`replicaAwareRoutingUpdate`).
pub const REPLICA_AWARE_ROUTING_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "replicaAwareRoutingUpdate",
    rust_method: "replica_aware_routing_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/replicaAwareRouting",
    required_permissions: &["control-plane:service:manage"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/saved-queries` (`savedQueryCreate`).
pub const SAVED_QUERY_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "savedQueryCreate",
    rust_method: "saved_query_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/saved-queries",
    required_permissions: &["control-plane:service:manage"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/saved-queries/{queryId}` (`savedQueryDelete`).
pub const SAVED_QUERY_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "savedQueryDelete",
    rust_method: "saved_query_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/saved-queries/{queryId}",
    required_permissions: &["control-plane:service:manage"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/saved-queries/{queryId}` (`savedQueryGet`).
pub const SAVED_QUERY_GET: OperationMetadata = OperationMetadata {
    operation_id: "savedQueryGet",
    rust_method: "saved_query_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/saved-queries/{queryId}",
    required_permissions: &["control-plane:service:view"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/saved-queries` (`savedQueryList`).
pub const SAVED_QUERY_LIST: OperationMetadata = OperationMetadata {
    operation_id: "savedQueryList",
    rust_method: "saved_query_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/saved-queries",
    required_permissions: &["control-plane:service:view"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/saved-queries/{queryId}` (`savedQueryUpdate`).
pub const SAVED_QUERY_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "savedQueryUpdate",
    rust_method: "saved_query_update",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/saved-queries/{queryId}",
    required_permissions: &["control-plane:service:manage"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/scalingSchedule` (`scalingScheduleDelete`).
pub const SCALING_SCHEDULE_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "scalingScheduleDelete",
    rust_method: "scaling_schedule_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/scalingSchedule",
    required_permissions: &["control-plane:service:manage-scaling-config"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/scalingSchedule` (`scalingScheduleGet`).
pub const SCALING_SCHEDULE_GET: OperationMetadata = OperationMetadata {
    operation_id: "scalingScheduleGet",
    rust_method: "scaling_schedule_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/scalingSchedule",
    required_permissions: &["control-plane:service:view"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/scalingSchedule` (`scalingScheduleUpsert`).
pub const SCALING_SCHEDULE_UPSERT: OperationMetadata = OperationMetadata {
    operation_id: "scalingScheduleUpsert",
    rust_method: "scaling_schedule_upsert",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/scalingSchedule",
    required_permissions: &["control-plane:service:manage-scaling-config"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/finalization/status` (`schemaAdvisorFinalizationStatusUpdate`).
pub const SCHEMA_ADVISOR_FINALIZATION_STATUS_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorFinalizationStatusUpdate",
    rust_method: "schema_advisor_finalization_status_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/finalization/status",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans` (`schemaAdvisorGeneratePlan`).
pub const SCHEMA_ADVISOR_GENERATE_PLAN: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorGeneratePlan",
    rust_method: "schema_advisor_generate_plan",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/recommendations/{recommendationId}/plans` (`schemaAdvisorGeneratePlanFromRecommendation`).
pub const SCHEMA_ADVISOR_GENERATE_PLAN_FROM_RECOMMENDATION: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorGeneratePlanFromRecommendation",
    rust_method: "schema_advisor_generate_plan_from_recommendation",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/recommendations/{recommendationId}/plans",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/benchmarks/{benchmarkId}` (`schemaAdvisorGetBenchmark`).
pub const SCHEMA_ADVISOR_GET_BENCHMARK: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorGetBenchmark",
    rust_method: "schema_advisor_get_benchmark",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/benchmarks/{benchmarkId}",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/finalization` (`schemaAdvisorGetFinalization`).
pub const SCHEMA_ADVISOR_GET_FINALIZATION: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorGetFinalization",
    rust_method: "schema_advisor_get_finalization",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/finalization",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}` (`schemaAdvisorGetPlan`).
pub const SCHEMA_ADVISOR_GET_PLAN: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorGetPlan",
    rust_method: "schema_advisor_get_plan",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/promotion` (`schemaAdvisorGetPromotion`).
pub const SCHEMA_ADVISOR_GET_PROMOTION: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorGetPromotion",
    rust_method: "schema_advisor_get_promotion",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/promotion",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/recommendations/{recommendationId}` (`schemaAdvisorGetTableRecommendation`).
pub const SCHEMA_ADVISOR_GET_TABLE_RECOMMENDATION: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorGetTableRecommendation",
    rust_method: "schema_advisor_get_table_recommendation",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/recommendations/{recommendationId}",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/benchmarks` (`schemaAdvisorListBenchmarks`).
pub const SCHEMA_ADVISOR_LIST_BENCHMARKS: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorListBenchmarks",
    rust_method: "schema_advisor_list_benchmarks",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/benchmarks",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans` (`schemaAdvisorListPlans`).
pub const SCHEMA_ADVISOR_LIST_PLANS: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorListPlans",
    rust_method: "schema_advisor_list_plans",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/recommendations` (`schemaAdvisorListTableRecommendations`).
pub const SCHEMA_ADVISOR_LIST_TABLE_RECOMMENDATIONS: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorListTableRecommendations",
    rust_method: "schema_advisor_list_table_recommendations",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/recommendations",
    required_permissions: &["control-plane:service:view-schema-advisor"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/status` (`schemaAdvisorPlanStatusUpdate`).
pub const SCHEMA_ADVISOR_PLAN_STATUS_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorPlanStatusUpdate",
    rust_method: "schema_advisor_plan_status_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/status",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/promotion/status` (`schemaAdvisorPromotionStatusUpdate`).
pub const SCHEMA_ADVISOR_PROMOTION_STATUS_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorPromotionStatusUpdate",
    rust_method: "schema_advisor_promotion_status_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/promotion/status",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/recommendations/{recommendationId}/status` (`schemaAdvisorRecommendationStatusUpdate`).
pub const SCHEMA_ADVISOR_RECOMMENDATION_STATUS_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorRecommendationStatusUpdate",
    rust_method: "schema_advisor_recommendation_status_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/recommendations/{recommendationId}/status",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/benchmarks` (`schemaAdvisorStartBenchmark`).
pub const SCHEMA_ADVISOR_START_BENCHMARK: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorStartBenchmark",
    rust_method: "schema_advisor_start_benchmark",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/benchmarks",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `POST /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/promotion` (`schemaAdvisorStartPromotion`).
pub const SCHEMA_ADVISOR_START_PROMOTION: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorStartPromotion",
    rust_method: "schema_advisor_start_promotion",
    method: "POST",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/promotion",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/benchmarks/{benchmarkId}/status` (`schemaAdvisorUpdateBenchmarkStatus`).
pub const SCHEMA_ADVISOR_UPDATE_BENCHMARK_STATUS: OperationMetadata = OperationMetadata {
    operation_id: "schemaAdvisorUpdateBenchmarkStatus",
    rust_method: "schema_advisor_update_benchmark_status",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/schemaAdvisor/plans/{planId}/benchmarks/{benchmarkId}/status",
    required_permissions: &["control-plane:service:manage-schema-advisor"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings/{settingName}` (`serviceClickhouseSettingDelete`).
pub const SERVICE_CLICKHOUSE_SETTING_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "serviceClickhouseSettingDelete",
    rust_method: "service_clickhouse_setting_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings/{settingName}",
    required_permissions: &["control-plane:service:manage"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings/{settingName}` (`serviceClickhouseSettingGet`).
pub const SERVICE_CLICKHOUSE_SETTING_GET: OperationMetadata = OperationMetadata {
    operation_id: "serviceClickhouseSettingGet",
    rust_method: "service_clickhouse_setting_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings/{settingName}",
    required_permissions: &["control-plane:service:view"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings` (`serviceClickhouseSettingsListGet`).
pub const SERVICE_CLICKHOUSE_SETTINGS_LIST_GET: OperationMetadata = OperationMetadata {
    operation_id: "serviceClickhouseSettingsListGet",
    rust_method: "service_clickhouse_settings_list_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings",
    required_permissions: &["control-plane:service:view"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings/schema` (`serviceClickhouseSettingsSchemaGet`).
pub const SERVICE_CLICKHOUSE_SETTINGS_SCHEMA_GET: OperationMetadata = OperationMetadata {
    operation_id: "serviceClickhouseSettingsSchemaGet",
    rust_method: "service_clickhouse_settings_schema_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings/schema",
    required_permissions: &["control-plane:service:view"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings` (`serviceClickhouseSettingsUpdate`).
pub const SERVICE_CLICKHOUSE_SETTINGS_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "serviceClickhouseSettingsUpdate",
    rust_method: "service_clickhouse_settings_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/clickhouseSettings",
    required_permissions: &["control-plane:service:manage"],
};

/// `GET /v1/organizations/{organizationId}/serviceProfiles` (`serviceProfilesList`).
pub const SERVICE_PROFILES_LIST: OperationMetadata = OperationMetadata {
    operation_id: "serviceProfilesList",
    rust_method: "service_profiles_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/serviceProfiles",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/slowQueryPatterns/{queryId}` (`slowQueryPatternGet`).
pub const SLOW_QUERY_PATTERN_GET: OperationMetadata = OperationMetadata {
    operation_id: "slowQueryPatternGet",
    rust_method: "slow_query_pattern_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/slowQueryPatterns/{queryId}",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `GET /v1/organizations/{organizationId}/postgres/{postgresId}/slowQueryPatterns` (`slowQueryPatternsGetList`).
pub const SLOW_QUERY_PATTERNS_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "slowQueryPatternsGetList",
    rust_method: "slow_query_patterns_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/postgres/{postgresId}/slowQueryPatterns",
    required_permissions: &["control-plane:postgres-service:view"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/snapshotConfiguration` (`snapshotConfigurationGet`).
pub const SNAPSHOT_CONFIGURATION_GET: OperationMetadata = OperationMetadata {
    operation_id: "snapshotConfigurationGet",
    rust_method: "snapshot_configuration_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/snapshotConfiguration",
    required_permissions: &["control-plane:service:view-snapshots"],
};

/// `PATCH /v1/organizations/{organizationId}/services/{serviceId}/snapshotConfiguration` (`snapshotConfigurationUpdate`).
pub const SNAPSHOT_CONFIGURATION_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "snapshotConfigurationUpdate",
    rust_method: "snapshot_configuration_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/snapshotConfiguration",
    required_permissions: &["control-plane:service:manage-snapshots"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/snapshots/{snapshotId}` (`snapshotGet`).
pub const SNAPSHOT_GET: OperationMetadata = OperationMetadata {
    operation_id: "snapshotGet",
    rust_method: "snapshot_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/snapshots/{snapshotId}",
    required_permissions: &["control-plane:service:view-snapshots"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/snapshots` (`snapshotGetList`).
pub const SNAPSHOT_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "snapshotGetList",
    rust_method: "snapshot_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/snapshots",
    required_permissions: &["control-plane:service:view-snapshots"],
};

/// `PUT /v1/organizations/{organizationId}/udfs/{functionName}/attachments/{serviceId}` (`udfAttach`).
pub const UDF_ATTACH: OperationMetadata = OperationMetadata {
    operation_id: "udfAttach",
    rust_method: "udf_attach",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}/attachments/{serviceId}",
    required_permissions: &["control-plane:organization:manage-udfs"],
};

/// `GET /v1/organizations/{organizationId}/udfs/{functionName}/attachments/{serviceId}` (`udfAttachmentGet`).
pub const UDF_ATTACHMENT_GET: OperationMetadata = OperationMetadata {
    operation_id: "udfAttachmentGet",
    rust_method: "udf_attachment_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}/attachments/{serviceId}",
    required_permissions: &["control-plane:organization:view-udfs"],
};

/// `GET /v1/organizations/{organizationId}/udfs/{functionName}/attachments` (`udfAttachmentList`).
pub const UDF_ATTACHMENT_LIST: OperationMetadata = OperationMetadata {
    operation_id: "udfAttachmentList",
    rust_method: "udf_attachment_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}/attachments",
    required_permissions: &["control-plane:organization:view-udfs"],
};

/// `POST /v1/organizations/{organizationId}/udfs` (`udfCreate`).
pub const UDF_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "udfCreate",
    rust_method: "udf_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/udfs",
    required_permissions: &["control-plane:organization:manage-udfs"],
};

/// `DELETE /v1/organizations/{organizationId}/udfs/{functionName}` (`udfDelete`).
pub const UDF_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "udfDelete",
    rust_method: "udf_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}",
    required_permissions: &["control-plane:organization:manage-udfs"],
};

/// `DELETE /v1/organizations/{organizationId}/udfs/{functionName}/attachments/{serviceId}` (`udfDetach`).
pub const UDF_DETACH: OperationMetadata = OperationMetadata {
    operation_id: "udfDetach",
    rust_method: "udf_detach",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}/attachments/{serviceId}",
    required_permissions: &["control-plane:organization:manage-udfs"],
};

/// `GET /v1/organizations/{organizationId}/udfs/{functionName}` (`udfGet`).
pub const UDF_GET: OperationMetadata = OperationMetadata {
    operation_id: "udfGet",
    rust_method: "udf_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}",
    required_permissions: &["control-plane:organization:view-udfs"],
};

/// `GET /v1/organizations/{organizationId}/udfs` (`udfList`).
pub const UDF_LIST: OperationMetadata = OperationMetadata {
    operation_id: "udfList",
    rust_method: "udf_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/udfs",
    required_permissions: &["control-plane:organization:view-udfs"],
};

/// `POST /v1/organizations/{organizationId}/udfUploads/url` (`udfUploadSessionCreate`).
pub const UDF_UPLOAD_SESSION_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "udfUploadSessionCreate",
    rust_method: "udf_upload_session_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/udfUploads/url",
    required_permissions: &["control-plane:organization:manage-udfs"],
};

/// `POST /v1/organizations/{organizationId}/udfs/{functionName}/versions` (`udfVersionCreate`).
pub const UDF_VERSION_CREATE: OperationMetadata = OperationMetadata {
    operation_id: "udfVersionCreate",
    rust_method: "udf_version_create",
    method: "POST",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}/versions",
    required_permissions: &["control-plane:organization:manage-udfs"],
};

/// `DELETE /v1/organizations/{organizationId}/udfs/{functionName}/versions/{version}` (`udfVersionDelete`).
pub const UDF_VERSION_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "udfVersionDelete",
    rust_method: "udf_version_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}/versions/{version}",
    required_permissions: &["control-plane:organization:manage-udfs"],
};

/// `GET /v1/organizations/{organizationId}/udfs/{functionName}/versions` (`udfVersionList`).
pub const UDF_VERSION_LIST: OperationMetadata = OperationMetadata {
    operation_id: "udfVersionList",
    rust_method: "udf_version_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/udfs/{functionName}/versions",
    required_permissions: &["control-plane:organization:view-udfs"],
};

/// `DELETE /v1/organizations/{organizationId}/services/{serviceId}/upgradeWindow` (`upgradeWindowDelete`).
pub const UPGRADE_WINDOW_DELETE: OperationMetadata = OperationMetadata {
    operation_id: "upgradeWindowDelete",
    rust_method: "upgrade_window_delete",
    method: "DELETE",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/upgradeWindow",
    required_permissions: &["control-plane:service:manage"],
};

/// `GET /v1/organizations/{organizationId}/services/{serviceId}/upgradeWindow` (`upgradeWindowGet`).
pub const UPGRADE_WINDOW_GET: OperationMetadata = OperationMetadata {
    operation_id: "upgradeWindowGet",
    rust_method: "upgrade_window_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/upgradeWindow",
    required_permissions: &["control-plane:service:view"],
};

/// `PUT /v1/organizations/{organizationId}/services/{serviceId}/upgradeWindow` (`upgradeWindowUpdate`).
pub const UPGRADE_WINDOW_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "upgradeWindowUpdate",
    rust_method: "upgrade_window_update",
    method: "PUT",
    path: "/v1/organizations/{organizationId}/services/{serviceId}/upgradeWindow",
    required_permissions: &["control-plane:service:manage"],
};

/// `GET /v1/organizations/{organizationId}/usageCost` (`usageCostGet`).
pub const USAGE_COST_GET: OperationMetadata = OperationMetadata {
    operation_id: "usageCostGet",
    rust_method: "usage_cost_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/usageCost",
    required_permissions: &["control-plane:organization:view"],
};

/// `GET /v1/organizations/{organizationId}/warehouses/{warehouseId}` (`warehouseGet`).
pub const WAREHOUSE_GET: OperationMetadata = OperationMetadata {
    operation_id: "warehouseGet",
    rust_method: "warehouse_get",
    method: "GET",
    path: "/v1/organizations/{organizationId}/warehouses/{warehouseId}",
    required_permissions: &[
        "control-plane:organization:view",
        "control-plane:service:view",
    ],
};

/// `GET /v1/organizations/{organizationId}/warehouses` (`warehouseGetList`).
pub const WAREHOUSE_GET_LIST: OperationMetadata = OperationMetadata {
    operation_id: "warehouseGetList",
    rust_method: "warehouse_get_list",
    method: "GET",
    path: "/v1/organizations/{organizationId}/warehouses",
    required_permissions: &[
        "control-plane:organization:view",
        "control-plane:service:view",
    ],
};

/// `PATCH /v1/organizations/{organizationId}/warehouses/{warehouseId}` (`warehouseUpdate`).
pub const WAREHOUSE_UPDATE: OperationMetadata = OperationMetadata {
    operation_id: "warehouseUpdate",
    rust_method: "warehouse_update",
    method: "PATCH",
    path: "/v1/organizations/{organizationId}/warehouses/{warehouseId}",
    required_permissions: &[
        "control-plane:organization:view",
        "control-plane:service:manage",
    ],
};

/// `GET /v1/whoami` (`whoamiGet`).
pub const WHOAMI_GET: OperationMetadata = OperationMetadata {
    operation_id: "whoamiGet",
    rust_method: "whoami_get",
    method: "GET",
    path: "/v1/whoami",
    required_permissions: &[],
};

/// Every supported OpenAPI operation, sorted by exact operation ID.
pub const ALL: &[OperationMetadata] = &[
    ACTIVE_BALANCES_GET,
    ACTIVITY_GET,
    ACTIVITY_GET_LIST,
    BACKUP_BUCKET_CREATE,
    BACKUP_BUCKET_DELETE,
    BACKUP_BUCKET_GET,
    BACKUP_BUCKET_UPDATE,
    BACKUP_CONFIGURATION_GET,
    BACKUP_CONFIGURATION_UPDATE,
    BACKUP_GET,
    BACKUP_GET_LIST,
    CLAIM_CREATE,
    CLAIM_GET,
    CLAIMABLE_CHALLENGE_CREATE,
    CLAIMABLE_ORGANIZATION_CREATE,
    CLICK_PIPE_CDC_SCALING_GET,
    CLICK_PIPE_CDC_SCALING_UPDATE,
    CLICK_PIPE_CREATE,
    CLICK_PIPE_DELETE,
    CLICK_PIPE_GET,
    CLICK_PIPE_GET_LIST,
    CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_CREATE,
    CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_DELETE,
    CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_GET,
    CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_GET_LIST,
    CLICK_PIPE_REVERSE_PRIVATE_ENDPOINT_UPDATE,
    CLICK_PIPE_SCALING_UPDATE,
    CLICK_PIPE_SCHEMA_DISCOVERY,
    CLICK_PIPE_SETTINGS_GET,
    CLICK_PIPE_SETTINGS_UPDATE,
    CLICK_PIPE_STATE_UPDATE,
    CLICK_PIPE_UPDATE,
    CLICK_PIPES_SERVICE_CONTEXT_GET,
    CLICK_STACK_CREATE_ALERT,
    CLICK_STACK_CREATE_APP,
    CLICK_STACK_CREATE_DASHBOARD,
    CLICK_STACK_CREATE_ROLE,
    CLICK_STACK_CREATE_SAVED_SEARCH,
    CLICK_STACK_CREATE_SOURCE,
    CLICK_STACK_CREATE_WEBHOOK,
    CLICK_STACK_DELETE_ALERT,
    CLICK_STACK_DELETE_APP,
    CLICK_STACK_DELETE_DASHBOARD,
    CLICK_STACK_DELETE_ROLE,
    CLICK_STACK_DELETE_SAVED_SEARCH,
    CLICK_STACK_DELETE_SOURCE,
    CLICK_STACK_DELETE_WEBHOOK,
    CLICK_STACK_GET_ALERT,
    CLICK_STACK_GET_APP,
    CLICK_STACK_GET_DASHBOARD,
    CLICK_STACK_GET_ROLE,
    CLICK_STACK_GET_SAVED_SEARCH,
    CLICK_STACK_GET_SOURCE,
    CLICK_STACK_LIST_ALERTS,
    CLICK_STACK_LIST_APPS,
    CLICK_STACK_LIST_DASHBOARDS,
    CLICK_STACK_LIST_ROLES,
    CLICK_STACK_LIST_SAVED_SEARCHES,
    CLICK_STACK_LIST_SOURCES,
    CLICK_STACK_LIST_WEBHOOKS,
    CLICK_STACK_SILENCE_ALERT,
    CLICK_STACK_UNSILENCE_ALERT,
    CLICK_STACK_UPDATE_ALERT,
    CLICK_STACK_UPDATE_APP,
    CLICK_STACK_UPDATE_DASHBOARD,
    CLICK_STACK_UPDATE_ROLE,
    CLICK_STACK_UPDATE_SAVED_SEARCH,
    CLICK_STACK_UPDATE_SOURCE,
    CLICK_STACK_UPDATE_WEBHOOK,
    CLICK_STACK_VALIDATE_APP,
    CLICK_STACK_VALIDATE_DASHBOARD,
    CLICK_STACK_VALIDATE_WEBHOOK,
    CREDIT_BALANCES_GET,
    INFERENCE_USAGE_COST_GET,
    INSTANCE_BYOC_CONNECTION_ENDPOINTS_GET,
    INSTANCE_CREATE,
    INSTANCE_DELETE,
    INSTANCE_GET,
    INSTANCE_GET_LIST,
    INSTANCE_PASSWORD_UPDATE,
    INSTANCE_PRIVATE_ENDPOINT_CONFIG_GET,
    INSTANCE_PRIVATE_ENDPOINT_CREATE,
    INSTANCE_PROMETHEUS_GET,
    INSTANCE_QUERY_ENDPOINT_DELETE,
    INSTANCE_QUERY_ENDPOINT_GET,
    INSTANCE_QUERY_ENDPOINT_UPSERT,
    INSTANCE_REPLICA_SCALING_UPDATE,
    INSTANCE_SCALING_UPDATE,
    INSTANCE_STATE_UPDATE,
    INSTANCE_UPDATE,
    INVITATION_CREATE,
    INVITATION_DELETE,
    INVITATION_GET,
    INVITATION_GET_LIST,
    JWT_PROVIDER_CREATE,
    JWT_PROVIDER_DELETE,
    JWT_PROVIDER_GET,
    JWT_PROVIDER_GET_LIST,
    JWT_PROVIDER_UPDATE,
    MEMBER_DELETE,
    MEMBER_GET,
    MEMBER_GET_LIST,
    MEMBER_NOTIFICATION_SETTINGS_GET_LIST,
    MEMBER_NOTIFICATION_SETTINGS_UPDATE,
    MEMBER_UPDATE,
    NOTIFICATION_GET_LIST,
    NOTIFICATION_TYPES_GET_LIST,
    OBSERVABILITY_USAGE_COST_GET,
    OPENAPI_KEY_CREATE,
    OPENAPI_KEY_DELETE,
    OPENAPI_KEY_GET,
    OPENAPI_KEY_GET_LIST,
    OPENAPI_KEY_UPDATE,
    ORGANIZATION_BYOC_INFRASTRUCTURE_CREATE,
    ORGANIZATION_BYOC_INFRASTRUCTURE_CUSTOMER_AUTHORIZED_ACCESS_GET,
    ORGANIZATION_BYOC_INFRASTRUCTURE_CUSTOMER_AUTHORIZED_ACCESS_UPDATE,
    ORGANIZATION_BYOC_INFRASTRUCTURE_DELETE,
    ORGANIZATION_BYOC_INFRASTRUCTURE_ENROLLMENT_TOKEN_CREATE,
    ORGANIZATION_BYOC_INFRASTRUCTURE_GET,
    ORGANIZATION_BYOC_INFRASTRUCTURE_PRIVATE_ENDPOINT_CONFIG_GET,
    ORGANIZATION_BYOC_INFRASTRUCTURE_PROGRESS_GET,
    ORGANIZATION_BYOC_INFRASTRUCTURE_TAGS_GET,
    ORGANIZATION_BYOC_INFRASTRUCTURE_UPDATE,
    ORGANIZATION_BYOC_INFRASTRUCTURE_VALIDATE,
    ORGANIZATION_GET,
    ORGANIZATION_GET_LIST,
    ORGANIZATION_PRIVATE_ENDPOINT_CONFIG_GET_LIST,
    ORGANIZATION_PROMETHEUS_DISCOVERY_GET,
    ORGANIZATION_PROMETHEUS_GET,
    ORGANIZATION_PUBLIC_PREVIEW_PATCH,
    ORGANIZATION_PUBLIC_PREVIEWS_GET_LIST,
    ORGANIZATION_QUOTA_GET,
    ORGANIZATION_QUOTAS_GET_LIST,
    ORGANIZATION_REGIONS_GET_LIST,
    ORGANIZATION_ROLE_DELETE,
    ORGANIZATION_ROLE_GET,
    ORGANIZATION_ROLE_PATCH,
    ORGANIZATION_ROLE_POST,
    ORGANIZATION_ROLES_GET_LIST,
    ORGANIZATION_UPDATE,
    POSTGRES_BLOCKING_QUERIES_GET_LIST,
    POSTGRES_DATA_API_DELETE,
    POSTGRES_DATA_API_GET,
    POSTGRES_DATA_API_PATCH,
    POSTGRES_DATA_API_POST,
    POSTGRES_INSTANCE_CONFIG_GET,
    POSTGRES_INSTANCE_CONFIG_PATCH,
    POSTGRES_INSTANCE_CONFIG_POST,
    POSTGRES_INSTANCE_CREATE_READ_REPLICA,
    POSTGRES_INSTANCE_METRICS_GET,
    POSTGRES_INSTANCE_PROMETHEUS_GET,
    POSTGRES_INSTANCE_RESTORE,
    POSTGRES_JWT_PROVIDER_DELETE,
    POSTGRES_JWT_PROVIDER_GET,
    POSTGRES_JWT_PROVIDER_GET_LIST,
    POSTGRES_JWT_PROVIDER_PATCH,
    POSTGRES_JWT_PROVIDER_POST,
    POSTGRES_LOGS_GET_LIST,
    POSTGRES_ORG_PROMETHEUS_GET,
    POSTGRES_PRIVATE_ENDPOINT_DELETE,
    POSTGRES_PRIVATE_ENDPOINT_GET,
    POSTGRES_PRIVATE_ENDPOINT_PATCH,
    POSTGRES_PRIVATE_ENDPOINT_POST,
    POSTGRES_SERVICE_BACKUP_GET_LIST,
    POSTGRES_SERVICE_CERTS_GET,
    POSTGRES_SERVICE_CREATE,
    POSTGRES_SERVICE_DELETE,
    POSTGRES_SERVICE_GET,
    POSTGRES_SERVICE_GET_LIST,
    POSTGRES_SERVICE_PATCH,
    POSTGRES_SERVICE_PATCH_STATE,
    POSTGRES_SERVICE_SET_PASSWORD,
    QUERY_ADVISOR_GET_RECOMMENDATION,
    QUERY_ADVISOR_LIST_RECOMMENDATIONS,
    QUERY_ADVISOR_RECOMMENDATION_STATUS_UPDATE,
    QUERY_API_ENDPOINT_CREATE,
    QUERY_API_ENDPOINT_DELETE,
    QUERY_API_ENDPOINT_GET,
    QUERY_API_ENDPOINT_LIST,
    QUERY_API_ENDPOINT_UPDATE,
    REPLICA_AWARE_ROUTING_GET,
    REPLICA_AWARE_ROUTING_UPDATE,
    SAVED_QUERY_CREATE,
    SAVED_QUERY_DELETE,
    SAVED_QUERY_GET,
    SAVED_QUERY_LIST,
    SAVED_QUERY_UPDATE,
    SCALING_SCHEDULE_DELETE,
    SCALING_SCHEDULE_GET,
    SCALING_SCHEDULE_UPSERT,
    SCHEMA_ADVISOR_FINALIZATION_STATUS_UPDATE,
    SCHEMA_ADVISOR_GENERATE_PLAN,
    SCHEMA_ADVISOR_GENERATE_PLAN_FROM_RECOMMENDATION,
    SCHEMA_ADVISOR_GET_BENCHMARK,
    SCHEMA_ADVISOR_GET_FINALIZATION,
    SCHEMA_ADVISOR_GET_PLAN,
    SCHEMA_ADVISOR_GET_PROMOTION,
    SCHEMA_ADVISOR_GET_TABLE_RECOMMENDATION,
    SCHEMA_ADVISOR_LIST_BENCHMARKS,
    SCHEMA_ADVISOR_LIST_PLANS,
    SCHEMA_ADVISOR_LIST_TABLE_RECOMMENDATIONS,
    SCHEMA_ADVISOR_PLAN_STATUS_UPDATE,
    SCHEMA_ADVISOR_PROMOTION_STATUS_UPDATE,
    SCHEMA_ADVISOR_RECOMMENDATION_STATUS_UPDATE,
    SCHEMA_ADVISOR_START_BENCHMARK,
    SCHEMA_ADVISOR_START_PROMOTION,
    SCHEMA_ADVISOR_UPDATE_BENCHMARK_STATUS,
    SERVICE_CLICKHOUSE_SETTING_DELETE,
    SERVICE_CLICKHOUSE_SETTING_GET,
    SERVICE_CLICKHOUSE_SETTINGS_LIST_GET,
    SERVICE_CLICKHOUSE_SETTINGS_SCHEMA_GET,
    SERVICE_CLICKHOUSE_SETTINGS_UPDATE,
    SERVICE_PROFILES_LIST,
    SLOW_QUERY_PATTERN_GET,
    SLOW_QUERY_PATTERNS_GET_LIST,
    SNAPSHOT_CONFIGURATION_GET,
    SNAPSHOT_CONFIGURATION_UPDATE,
    SNAPSHOT_GET,
    SNAPSHOT_GET_LIST,
    UDF_ATTACH,
    UDF_ATTACHMENT_GET,
    UDF_ATTACHMENT_LIST,
    UDF_CREATE,
    UDF_DELETE,
    UDF_DETACH,
    UDF_GET,
    UDF_LIST,
    UDF_UPLOAD_SESSION_CREATE,
    UDF_VERSION_CREATE,
    UDF_VERSION_DELETE,
    UDF_VERSION_LIST,
    UPGRADE_WINDOW_DELETE,
    UPGRADE_WINDOW_GET,
    UPGRADE_WINDOW_UPDATE,
    USAGE_COST_GET,
    WAREHOUSE_GET,
    WAREHOUSE_GET_LIST,
    WAREHOUSE_UPDATE,
    WHOAMI_GET,
];

/// Look up an exact OpenAPI operation ID. Unknown IDs return `None`.
pub fn by_operation_id(operation_id: &str) -> Option<&'static OperationMetadata> {
    ALL.binary_search_by_key(&operation_id, |operation| operation.operation_id)
        .ok()
        .map(|index| &ALL[index])
}
