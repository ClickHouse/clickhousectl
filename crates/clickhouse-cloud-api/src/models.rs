//! Typed models for ClickHouse Cloud API schemas.
//!
//! Derived from the OpenAPI specification and kept in step with it by the drift
//! analyzer, which parses the private module tree rooted at this facade. Every
//! model struct, enum and type alias remains literal source in that tree.
//!
//! Request models are strict and response models have every field `Option<T>`; a
//! schema used in both directions appears twice, as `{Name}` and
//! `{Name}Response`. `#[serde(default)]` is banned. See the crate-level docs for
//! the policy and the reasoning behind it.

/// Generates the `Deserialize` impl for an externally-discriminated
/// `#[serde(untagged)]` enum.
///
/// Every ClickHouse Cloud "one of multiple variants" model whose JSON carries a
/// string discriminator field (e.g. `bucketProvider`, `type`, `kind`,
/// `displayType`, `service`, `operator`) shares the same deserialization shape:
/// buffer the payload as a [`serde_json::Value`], read the discriminator key,
/// and route each known wire value to the matching variant via
/// [`serde_json::from_value`]. This explicit dispatch avoids the greedy
/// first-match misrouting that `#[serde(untagged)]` derives suffer when variants
/// share a discriminator.
///
/// Once the payload buffers into a `Value`, deserialization cannot fail. Two
/// routes reach the enum's `Unknown(serde_json::Value)` catch-all, which holds
/// the payload verbatim so it round-trips losslessly:
///
/// * an unrecognized discriminator value, through the final catch-all arm;
/// * a recognized discriminator whose payload does not fit the selected variant
///   — e.g. the API changes a field from an array to a string — through
///   [`crate::serde_helpers::deserialize_or_raw`]. Field-level tolerance covers
///   a field the API stops sending; this covers a field whose shape it changes.
///
/// The macro emits **only** the `Deserialize` impl. The enum declaration, its
/// derives/serde attributes, and its `Display` impl must remain literal source
/// so the syn-based OpenAPI drift analyzer can inventory them structurally (it
/// cannot expand macros).
///
/// Each arm lists one or more discriminator wire values mapping to a single
/// variant, so several values can share a variant:
///
/// ```ignore
/// discriminated_union! {
///     ClickStackNumberTileColorCondition, "operator" {
///         "gt" | "gte" | "lt" | "lte" => ClickStackNumericColorCondition,
///         "between" => ClickStackBetweenColorCondition,
///         "eq" | "neq" => ClickStackEqualityColorCondition,
///     }
/// }
/// ```
///
/// Some unions discriminate one variant by the *absence* of the key rather than
/// by a wire value of it (e.g. a ClickStack chart config carries
/// `configType: "sql"` or `configType: "promql"` when it is a raw-SQL or PromQL
/// config and carries no `configType` at all when it is a builder config). Such
/// a union adds a trailing `none` arm naming the variant the key's absence
/// selects, plus the keys whose presence disqualifies that variant:
///
/// ```ignore
/// discriminated_union! {
///     ClickStackLineChartConfig, "configType" {
///         "sql" => ClickStackLineRawSqlChartConfig,
///         "promql" => ClickStackLinePromqlChartConfig,
///         none unless "connectionId" | "sqlTemplate" | "expressions" => ClickStackLineBuilderChartConfig,
///     }
/// }
/// ```
///
/// The `none` arm pins two semantics:
///
/// * It deliberately conflates "key absent" and "key present but not a string":
///   both produce a `None` scrutinee, so both take the arm.
/// * The `unless` keys guard against a *dropped* discriminator. A total absence
///   variant — one that cannot fail to deserialize, because none of its fields
///   is required — would otherwise absorb any keyless payload, silently
///   retyping a raw-SQL config as an empty builder config and discarding its
///   `connectionId`/`sqlTemplate` (or a PromQL config's `expressions`). Listing keys that only the other variants
///   carry routes such a payload to `Unknown` instead, where it survives
///   intact. Unknown *added* keys are not listed and stay ignored. If the spec
///   ever gives the absence variant one of the guard keys, drop that key from
///   the list.
///
/// Without a `none` arm, an absent or non-string discriminator falls to
/// `Unknown` through the final catch-all.
///
/// New discriminated unions in the model tree should use this macro rather than
/// hand-writing the impl. Enums whose variants need multi-level or nested
/// dispatch do not fit this single-key shape and must stay hand-written.
macro_rules! discriminated_union {
    (
        $enum:ident, $key:literal {
            $( $( $wire:literal )|+ => $variant:ident, )+
            $( none unless $( $guard:literal )|+ => $absent:ident, )?
        }
    ) => {
        impl<'de> Deserialize<'de> for $enum {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                let value = serde_json::Value::deserialize(deserializer)?;
                match value.get($key).and_then(|v| v.as_str()) {
                    $(
                        $( Some($wire) )|+ => Ok(
                            crate::serde_helpers::deserialize_or_raw(value)
                                .map($enum::$variant)
                                .unwrap_or_else($enum::Unknown),
                        ),
                    )+
                    $(
                        None => Ok(
                            if [$($guard),+].iter().any(|key| value.get(key).is_some()) {
                                $enum::Unknown(value)
                            } else {
                                crate::serde_helpers::deserialize_or_raw(value)
                                    .map($enum::$absent)
                                    .unwrap_or_else($enum::Unknown)
                            },
                        ),
                    )?
                    _ => Ok($enum::Unknown(value)),
                }
            }
        }
    };
}

mod activity;
mod api_keys;
mod backups;
mod byoc;
mod claimable;
mod clickpipes;
mod clickstack;
mod invitations;
mod jwt_providers;
mod members;
mod organization_private_endpoints;
mod organizations;
mod postgres;
mod query_api_endpoints;
mod quotas;
mod rbac;
mod saved_queries;
mod scim;
mod services;
mod shared;
mod udfs;
mod whoami;

pub use activity::{Activity, ActivityActortype, ActivityKeyupdatetype, ActivityType};
pub use api_keys::{
    ApiKey, ApiKeyHashData, ApiKeyPatchRequest, ApiKeyPatchRequestState, ApiKeyPostRequest,
    ApiKeyPostRequestState, ApiKeyPostResponse, ApiKeyState,
};
pub use backups::{
    AwsBackupBucket, AwsBackupBucketBucketprovider, AwsBackupBucketPatchRequestV1,
    AwsBackupBucketPatchRequestV1Bucketprovider, AwsBackupBucketPostRequestV1,
    AwsBackupBucketPostRequestV1Bucketprovider, AwsBackupBucketProperties,
    AwsBackupBucketPropertiesBucketprovider, AzureBackupBucket, AzureBackupBucketBucketprovider,
    AzureBackupBucketPatchRequestV1, AzureBackupBucketPatchRequestV1Bucketprovider,
    AzureBackupBucketPostRequestV1, AzureBackupBucketPostRequestV1Bucketprovider,
    AzureBackupBucketProperties, AzureBackupBucketPropertiesBucketprovider, Backup, BackupBucket,
    BackupBucketPatchRequest, BackupBucketPostRequest, BackupBucketProperties, BackupConfiguration,
    BackupConfigurationPatchRequest, BackupStatus, BackupType, GcpBackupBucket,
    GcpBackupBucketBucketprovider, GcpBackupBucketPatchRequestV1,
    GcpBackupBucketPatchRequestV1Bucketprovider, GcpBackupBucketPostRequestV1,
    GcpBackupBucketPostRequestV1Bucketprovider, GcpBackupBucketProperties,
    GcpBackupBucketPropertiesBucketprovider, Snapshot, SnapshotConfiguration,
    SnapshotConfigurationPatchRequest, SnapshotStatus, SnapshotType,
};
pub use byoc::{
    ByocAvailabilityZoneSuffix, ByocConfig, ByocConfigCloudprovider, ByocConfigRegionid,
    ByocConfigState, ByocConnector, ByocConnectorComponent, ByocCustomerAuthorizedAccess,
    ByocCustomerAuthorizedAccessPatchRequest, ByocInfrastructureDetails,
    ByocInfrastructureDetailsCloudprovider, ByocInfrastructureDetailsRegionid,
    ByocInfrastructureDetailsState, ByocInfrastructureEnrollmentToken,
    ByocInfrastructureEnrollmentTokenPostRequest, ByocInfrastructurePatchRequest,
    ByocInfrastructurePostRequest, ByocInfrastructurePostRequestRegionid,
    ByocInfrastructurePrivateEndpointConfig, ByocInfrastructureProgress,
    ByocInfrastructureProgressStage, ByocInfrastructureProgressStageStatus,
    ByocInfrastructureProgressStatus, ByocInfrastructureTags, ByocInfrastructureTagsResponse,
    ByocInfrastructureValidatePostRequest, ByocInfrastructureValidatePostRequestRegionid,
    ByocInfrastructureValidation, ByocInfrastructureValidationCheck,
    ByocInfrastructureValidationCloudprovider, ByocRestrictedFacts, ByocRestrictedFactsResponse,
};
pub use claimable::{
    Claim, ClaimPostRequest, ClaimStatus, ClaimableOrganization, ClaimableOrganizationApiKey,
    ClaimableOrganizationLimits, ClaimableOrganizationPostRequest,
};
pub use clickpipes::*;
pub use clickstack::*;
pub use invitations::{
    Invitation, InvitationPostRequest, InvitationPostRequestRole, InvitationRole,
};
pub use jwt_providers::{JwtProvider, JwtProviderPostRequest, JwtProviderPutRequest};
pub use members::{
    Member, MemberNotificationSettingsPatchRequest, MemberNotificationSettingsPatchResponse,
    MemberPatchRequest, MemberPatchRequestRole, MemberRole, NotificationSetting,
    NotificationSettingRule,
};
pub use organization_private_endpoints::{
    OrganizationCloudRegionPrivateEndpointConfig, OrganizationPatchPrivateEndpoint,
    OrganizationPatchPrivateEndpointCloudprovider, OrganizationPatchPrivateEndpointRegion,
    OrganizationPrivateEndpoint, OrganizationPrivateEndpointCloudprovider,
    OrganizationPrivateEndpointRegion, OrganizationPrivateEndpointsPatch,
};
pub use organizations::{
    ActiveBalance, ActiveBalances, CreditBalance, CreditBalanceType, CreditBalances, Notification,
    NotificationType, NotificationTypeSeverity, Organization, OrganizationCapabilities,
    OrganizationPatchRequest, PrometheusDiscoveryLabels, PrometheusDiscoveryTargetGroup,
    PublicPreview, PublicPreviewPatchRequest,
};
pub use postgres::{
    BasePostgresService, PgBouncerConfig, PgBouncerConfigResponse, PgConfig,
    PgConfigDefaultToastCompression, PgConfigDefaultTransactionIsolation,
    PgConfigEnableParallelHash, PgConfigIoMethod, PgConfigLogLockWaits, PgConfigResponse,
    PgConfigSslMinProtocolVersion, PgConfigWalCompression, PgCreatedAtProperty,
    PgDeletionProtectionProperty, PgHaType, PgIdProperty, PgIsPrimaryProperty, PgNameProperty,
    PgPassword, PgPitrRestoreTargetProperty, PgProvider, PgRegion, PgSize, PgStandbyCount,
    PgStateProperty, PgStorageSize, PgTags, PgTagsResponse, PgVersion, PostgresBackup,
    PostgresBlockingQuery, PostgresInstanceConfig, PostgresInstanceConfigResponse,
    PostgresInstanceUpdateConfigResponse, PostgresIpAccessListEntry,
    PostgresIpAccessListEntryResponse, PostgresIpAccessListPatch,
    PostgresIpAccessListRuleReference, PostgresLogEntry, PostgresLogsGetListSeverity,
    PostgresLogsGetListSortorder, PostgresMetric, PostgresMetricDataPoint, PostgresMetricSeries,
    PostgresMetrics, PostgresPrivateEndpoint, PostgresPrivateEndpointPatchRequest,
    PostgresPrivateEndpointPort, PostgresPrivateEndpointPostRequest,
    PostgresPrivateEndpointVpcEndpoint, PostgresPrivateEndpointVpcEndpointResponse,
    PostgresQueryExecution, PostgresService, PostgresServiceListItem,
    PostgresServicePasswordResource, PostgresServicePatchRequest, PostgresServicePostRequest,
    PostgresServiceReadReplicaRequest, PostgresServiceRestoreRequest, PostgresServiceSetPassword,
    PostgresServiceSetState, PostgresServiceSetStateCommand, PostgresSlowQueryPattern,
    PostgresSlowQueryPatternDetail, RunPostgresQueryRequest, SlowQueryPatternsGetListSortby,
    SlowQueryPatternsGetListSortorder,
};
pub use query_api_endpoints::{
    PublicQueryApiEndpoint, PublicQueryApiEndpointListItem,
    PublicQueryApiEndpointListItemOwnertype, PublicQueryApiEndpointOwnertype,
    PublicQueryApiEndpointRequest, QueryApiEndpointListResponse,
};
pub use quotas::{OrganizationQuota, OrganizationQuotaQuotacode, OrganizationQuotaScope};
pub use rbac::{
    AssignableRole, AssignableRolePolicy, AssignableRolePolicyTags, RBACPolicy,
    RBACPolicyAllowdeny, RBACPolicyCreateRequest, RBACPolicyCreateRequestAllowdeny, RBACPolicyTags,
    RBACPolicyTagsResponse, RBACPolicyTagsRolev2, RBACRole, RBACRoleType, RoleCreateRequest,
    RoleUpdateRequest,
};
pub use saved_queries::{PublicSavedQuery, PublicSavedQueryListItem, PublicSavedQueryRequest};
pub use scim::{
    ScimAuthenticationScheme, ScimBooleanFeature, ScimEnterpriseManager, ScimEnterpriseUser,
    ScimGroup, ScimGroupListResponse, ScimGroupMember, ScimGroupMeta, ScimGroupPostRequest,
    ScimGroupPutRequest, ScimListResponse, ScimPatchOp, ScimPatchOpMeta, ScimPatchOperation,
    ScimPatchOperationOp, ScimResourceType, ScimResourceTypeListResponse, ScimResourceTypeMeta,
    ScimSchema, ScimSchemaAttribute, ScimSchemaExtension, ScimSchemaListResponse, ScimSchemaMeta,
    ScimServiceProviderConfig, ScimServiceProviderConfigBulk, ScimServiceProviderConfigFilter,
    ScimServiceProviderConfigMeta, ScimServiceProviderConfigPatch, ScimUser, ScimUserAddress,
    ScimUserEmail, ScimUserEntitlement, ScimUserGroup, ScimUserIm, ScimUserMeta, ScimUserName,
    ScimUserPhoneNumber, ScimUserPhoto, ScimUserPostRequest, ScimUserPutRequest, ScimUserRole,
    ScimX509Certificate,
};
pub use services::{
    AutoscalingMode, BackupEncryptionConfig, CurrentScaling,
    CurrentScalingEffectiveautoscalingmode, InferenceUsageCost, InferenceUsageCostMetric,
    InferenceUsageCostRecord, InstancePrivateEndpoint, InstancePrivateEndpointCloudprovider,
    InstancePrivateEndpointRegion, InstancePrivateEndpointsPatch,
    InstanceServiceQueryApiEndpointsPostRequest, InstanceTagsPatch, PrivateEndpointConfig,
    QueryEndpointRole, ReplicaAwareRouting, ReplicaAwareRoutingPatchRequest, ScalingSchedule,
    ScalingScheduleBaseConfig, ScalingScheduleEntry, ScalingScheduleEntryRequest,
    ScalingSchedulePostRequest, ServicPrivateEndpointePostRequest, Service,
    ServiceClickhouseSetting, ServiceClickhouseSettingDeleteResponse,
    ServiceClickhouseSettingSchemaEntry, ServiceClickhouseSettingValue,
    ServiceClickhouseSettingValueResponse, ServiceClickhouseSettingWarning,
    ServiceClickhouseSettingsList, ServiceClickhouseSettingsMap,
    ServiceClickhouseSettingsMapResponse, ServiceClickhouseSettingsPatchRequest,
    ServiceClickhouseSettingsPatchResponse, ServiceClickhouseSettingsSchema, ServiceCompliancetype,
    ServiceEndpoint, ServiceEndpointChange, ServiceEndpointChangeProtocol, ServiceEndpointProtocol,
    ServicePasswordPatchRequest, ServicePasswordPatchResponse, ServicePatchRequest,
    ServicePatchRequestReleasechannel, ServicePostRequest, ServicePostRequestCompliancetype,
    ServicePostRequestProfile, ServicePostRequestProvider, ServicePostRequestRegion,
    ServicePostRequestReleasechannel, ServicePostRequestTier, ServicePostResponse, ServiceProfile,
    ServiceProfileName, ServiceProvider, ServiceQueryAPIEndpoint, ServiceRegion,
    ServiceReleasechannel, ServiceReplicaScalingPatchRequest, ServiceScalingPatchRequest,
    ServiceScalingPatchResponse, ServiceScalingPatchResponseCompliancetype,
    ServiceScalingPatchResponseProfile, ServiceScalingPatchResponseProvider,
    ServiceScalingPatchResponseRegion, ServiceScalingPatchResponseReleasechannel,
    ServiceScalingPatchResponseState, ServiceScalingPatchResponseTier, ServiceState,
    ServiceStatePatchRequest, ServiceStatePatchRequestCommand, ServiceTier, UpgradeWindow,
    UpgradeWindowDuration, UpgradeWindowPutRequest, UpgradeWindowStartHourUtc, UsageCost,
    UsageCostMetrics, UsageCostRecord, UsageCostRecordEntitytype,
};
pub use shared::{
    ApiResponse, AssignedRole, AssignedRoleRoletype, IpAccessListEntry, IpAccessListEntryResponse,
    IpAccessListPatch, License, ResourceTagsV1, ResourceTagsV1Response,
};
pub use udfs::{
    Pagination, Udf, UdfArgument, UdfArgumentOutput, UdfArgumentResponse, UdfAttachErrorCode,
    UdfAttachResponse424, UdfAttachment, UdfAttachmentListResponse, UdfAttachmentStatus,
    UdfCreateRequest, UdfCreateRequestV1, UdfCreateRequestV1Type, UdfCreateRequestV2,
    UdfCreateRequestV2Type, UdfListResponse, UdfRuntime, UdfSandboxType, UdfSandboxVersion,
    UdfStatus, UdfType, UdfUploadSession, UdfVersionCreateRequest, UdfVersionCreateRequestV1,
    UdfVersionCreateRequestV1Type, UdfVersionCreateRequestV2, UdfVersionCreateRequestV2Type,
    UdfVersionListResponse,
};
pub use whoami::{
    Whoami, WhoamiApiKey, WhoamiApiKeyActortype, WhoamiOrganization, WhoamiUser,
    WhoamiUserActortype,
};
