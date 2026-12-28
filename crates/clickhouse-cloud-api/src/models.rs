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

// Explicit discriminator dispatch for `#[serde(untagged)]` unions, avoiding
// greedy first-match misrouting on derived untagged enums.
//
// Emits only `Deserialize`: the enum declaration, derives/attributes, and
// `Display` impl must remain literal source because the syn-based OpenAPI drift
// analyzer cannot expand macros.
//
// `none unless ...` selects an absence-discriminated variant when the key is
// absent or non-string, unless any listed key (exclusive to other variants) is
// present — preventing an all-`Option` absence variant from silently absorbing
// a payload whose discriminator was dropped.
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
mod query_advisor;
mod query_api_endpoints;
mod quotas;
mod rbac;
mod saved_queries;
mod schema_advisor;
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
    ByocInfrastructureValidationCloudprovider, ByocReportedRestrictedFacts, ByocRestrictedFacts,
    ByocRestrictedFactsResponse,
};
pub use claimable::{
    Claim, ClaimPostRequest, ClaimStatus, ClaimableChallenge, ClaimableChallengePostRequest,
    ClaimableOrganization, ClaimableOrganizationApiKey, ClaimableOrganizationLimits,
    ClaimableOrganizationPostRequest, ClaimableProofOfWork, ClaimableVdfChallenge,
    ClaimableVdfChallengeAlgorithm, ClaimableVdfProofOfWork, ClaimableVdfProofOfWorkAlgorithm,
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
    PublicPreview, PublicPreviewPatchRequest, Region, Warehouse, WarehousePatchRequest,
    WarehouseService, WarehouseSettings,
};
pub use postgres::{
    BasePostgresService, PgBouncerConfig, PgBouncerConfigResponse, PgConfig,
    PgConfigDefaultToastCompression, PgConfigDefaultTransactionIsolation,
    PgConfigEnableParallelHash, PgConfigIoMethod, PgConfigLogLockWaits, PgConfigResponse,
    PgConfigSslMinProtocolVersion, PgConfigWalCompression, PgCreatedAtProperty,
    PgDeletionProtectionProperty, PgHaType, PgIdProperty, PgIsPrimaryProperty, PgNameProperty,
    PgPassword, PgPitrRestoreTargetProperty, PgProvider, PgRegion, PgSize, PgStandbyCount,
    PgStateProperty, PgStorageSize, PgTags, PgTagsResponse, PgVersion, PostgresBackup,
    PostgresBlockingQuery, PostgresDataApi, PostgresDataApiPatchRequest,
    PostgresDataApiPostRequest, PostgresInstanceConfig, PostgresInstanceConfigResponse,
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
pub use postgres::{
    PostgresJwtProvider, PostgresJwtProviderPatchRequest, PostgresJwtProviderPostRequest,
    PostgresJwtProviderSubjects, PostgresServiceMcpEnabled,
};
pub use query_advisor::{
    QueryAdvisorRecommendation, QueryAdvisorRecommendationMetadata,
    QueryAdvisorRecommendationStatusPatchRequest,
    QueryAdvisorRecommendationStatusPatchRequestCommand,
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
pub use schema_advisor::{
    SchemaAdvisorBenchmarkLatency, SchemaAdvisorBenchmarkListItem,
    SchemaAdvisorBenchmarkQueryTemplate, SchemaAdvisorBenchmarkResponse,
    SchemaAdvisorBenchmarkStatusPatchRequest, SchemaAdvisorBenchmarkStatusPatchRequestCommand,
    SchemaAdvisorBenchmarkSummary, SchemaAdvisorCapabilitySupport, SchemaAdvisorFinalization,
    SchemaAdvisorFinalizationActionAvailability, SchemaAdvisorFinalizationAvailability,
    SchemaAdvisorFinalizationMaterialization, SchemaAdvisorFinalizationStatusPatchRequest,
    SchemaAdvisorFinalizationStatusPatchRequestCommand, SchemaAdvisorGeneratePlanRequest,
    SchemaAdvisorGetPlanResponse, SchemaAdvisorPlanIssue, SchemaAdvisorPlanListItem,
    SchemaAdvisorPlanStatusPatchRequest, SchemaAdvisorPlanStatusPatchRequestCommand,
    SchemaAdvisorPlanSupport, SchemaAdvisorPromotionRun, SchemaAdvisorPromotionStatusPatchRequest,
    SchemaAdvisorPromotionStatusPatchRequestCommand, SchemaAdvisorPromotionVerification,
    SchemaAdvisorRecommendationMetadata, SchemaAdvisorSqlSchema, SchemaAdvisorStartBenchmarkBody,
    SchemaAdvisorStartBenchmarkResult, SchemaAdvisorStartPlanGenerationResult,
    SchemaAdvisorStartPromotionBody, SchemaAdvisorSupportReason,
    SchemaAdvisorTableRecommendationQuery, SchemaAdvisorTableRecommendationResponse,
    SchemaAdvisorTableRecommendationStatusPatchRequest,
    SchemaAdvisorTableRecommendationStatusPatchRequestCommand, SchemaAdvisorTableRef,
};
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
    AutoscalingMode, BackupEncryptionConfig, ByocConnectionEndpoints, CurrentScaling,
    CurrentScalingEffectiveautoscalingmode, InferenceUsageCost, InferenceUsageCostMetric,
    InferenceUsageCostRecord, InstancePrivateEndpoint, InstancePrivateEndpointCloudprovider,
    InstancePrivateEndpointRegion, InstancePrivateEndpointsPatch,
    InstanceServiceQueryApiEndpointsPostRequest, InstanceTagsPatch, ObservabilityUsageCost,
    ObservabilityUsageCostMetric, ObservabilityUsageCostRecord, PrivateEndpointConfig,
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
    ServiceStatePatchRequest, ServiceStatePatchRequestCommand, ServiceTier,
    TransparentDataEncryptionAzureKey, TransparentDataEncryptionAzureKeyResponse, UpgradeWindow,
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
