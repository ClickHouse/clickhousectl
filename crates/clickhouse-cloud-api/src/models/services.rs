use super::{
    IpAccessListEntry, IpAccessListEntryResponse, IpAccessListPatch, ResourceTagsV1,
    ResourceTagsV1Response,
};
use serde::{Deserialize, Serialize};

/// `autoscalingMode` enum from the ClickHouse Cloud API.
///
/// Used by `Service`, `ServicePostRequest`, `ServiceReplicaScalingPatchRequest`,
/// `ServiceScalingPatchResponse`, `ScalingScheduleBaseConfig`,
/// `ScalingScheduleEntry`, and `ScalingScheduleEntryRequest`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum AutoscalingMode {
    #[serde(rename = "vertical")]
    #[default]
    Vertical,
    #[serde(rename = "horizontal")]
    Horizontal,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for AutoscalingMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Vertical => write!(f, "vertical"),
            Self::Horizontal => write!(f, "horizontal"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl AutoscalingMode {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["vertical", "horizontal"];
}

/// Role granted to a query API endpoint.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum QueryEndpointRole {
    #[serde(rename = "sql_console_read_only")]
    #[default]
    SqlConsoleReadOnly,
    #[serde(rename = "sql_console_admin")]
    SqlConsoleAdmin,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for QueryEndpointRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SqlConsoleReadOnly => write!(f, "sql_console_read_only"),
            Self::SqlConsoleAdmin => write!(f, "sql_console_admin"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl QueryEndpointRole {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["sql_console_read_only", "sql_console_admin"];
}

/// Allowed UTC start hours for a ClickHouse upgrade window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "i64", into = "i64")]
#[repr(i64)]
pub enum UpgradeWindowStartHourUtc {
    #[default]
    Hour0 = 0,
    Hour6 = 6,
    Hour12 = 12,
    Hour18 = 18,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(i64),
}

impl From<i64> for UpgradeWindowStartHourUtc {
    fn from(value: i64) -> Self {
        match value {
            0 => Self::Hour0,
            6 => Self::Hour6,
            12 => Self::Hour12,
            18 => Self::Hour18,
            value => Self::Unknown(value),
        }
    }
}

impl From<UpgradeWindowStartHourUtc> for i64 {
    fn from(value: UpgradeWindowStartHourUtc) -> Self {
        match value {
            UpgradeWindowStartHourUtc::Hour0 => 0,
            UpgradeWindowStartHourUtc::Hour6 => 6,
            UpgradeWindowStartHourUtc::Hour12 => 12,
            UpgradeWindowStartHourUtc::Hour18 => 18,
            UpgradeWindowStartHourUtc::Unknown(value) => value,
        }
    }
}

impl std::fmt::Display for UpgradeWindowStartHourUtc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", i64::from(*self))
    }
}

/// Duration of a ClickHouse upgrade window, in hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "i64", into = "i64")]
#[repr(i64)]
pub enum UpgradeWindowDuration {
    #[default]
    SixHours = 6,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(i64),
}

impl From<i64> for UpgradeWindowDuration {
    fn from(value: i64) -> Self {
        match value {
            6 => Self::SixHours,
            value => Self::Unknown(value),
        }
    }
}

impl From<UpgradeWindowDuration> for i64 {
    fn from(value: UpgradeWindowDuration) -> Self {
        match value {
            UpgradeWindowDuration::SixHours => 6,
            UpgradeWindowDuration::Unknown(value) => value,
        }
    }
}

impl std::fmt::Display for UpgradeWindowDuration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", i64::from(*self))
    }
}

/// Inline enum for `CurrentScaling.effectiveAutoscalingMode`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum CurrentScalingEffectiveautoscalingmode {
    #[serde(rename = "vertical")]
    #[default]
    Vertical,
    #[serde(rename = "horizontal")]
    Horizontal,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for CurrentScalingEffectiveautoscalingmode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Vertical => write!(f, "vertical"),
            Self::Horizontal => write!(f, "horizontal"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `InstancePrivateEndpoint.cloudProvider`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum InstancePrivateEndpointCloudprovider {
    #[serde(rename = "gcp")]
    #[default]
    Gcp,
    #[serde(rename = "aws")]
    Aws,
    #[serde(rename = "azure")]
    Azure,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for InstancePrivateEndpointCloudprovider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gcp => write!(f, "gcp"),
            Self::Aws => write!(f, "aws"),
            Self::Azure => write!(f, "azure"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `InstancePrivateEndpoint.region`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum InstancePrivateEndpointRegion {
    #[serde(rename = "ap-northeast-1")]
    #[default]
    Ap_northeast_1,
    #[serde(rename = "ap-northeast-2")]
    Ap_northeast_2,
    #[serde(rename = "ap-south-1")]
    Ap_south_1,
    #[serde(rename = "ap-southeast-1")]
    Ap_southeast_1,
    #[serde(rename = "ap-southeast-2")]
    Ap_southeast_2,
    #[serde(rename = "ca-central-1")]
    Ca_central_1,
    #[serde(rename = "eu-central-1")]
    Eu_central_1,
    #[serde(rename = "eu-west-1")]
    Eu_west_1,
    #[serde(rename = "eu-west-2")]
    Eu_west_2,
    #[serde(rename = "il-central-1")]
    Il_central_1,
    #[serde(rename = "us-east-1")]
    Us_east_1,
    #[serde(rename = "us-east-2")]
    Us_east_2,
    #[serde(rename = "us-west-2")]
    Us_west_2,
    #[serde(rename = "us-east1")]
    Us_east1,
    #[serde(rename = "us-central1")]
    Us_central1,
    #[serde(rename = "europe-west2")]
    Europe_west2,
    #[serde(rename = "europe-west4")]
    Europe_west4,
    #[serde(rename = "asia-southeast1")]
    Asia_southeast1,
    #[serde(rename = "asia-northeast1")]
    Asia_northeast1,
    #[serde(rename = "eastus")]
    Eastus,
    #[serde(rename = "eastus2")]
    Eastus2,
    #[serde(rename = "westus3")]
    Westus3,
    #[serde(rename = "germanywestcentral")]
    Germanywestcentral,
    #[serde(rename = "centralus")]
    Centralus,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for InstancePrivateEndpointRegion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ap_northeast_1 => write!(f, "ap-northeast-1"),
            Self::Ap_northeast_2 => write!(f, "ap-northeast-2"),
            Self::Ap_south_1 => write!(f, "ap-south-1"),
            Self::Ap_southeast_1 => write!(f, "ap-southeast-1"),
            Self::Ap_southeast_2 => write!(f, "ap-southeast-2"),
            Self::Ca_central_1 => write!(f, "ca-central-1"),
            Self::Eu_central_1 => write!(f, "eu-central-1"),
            Self::Eu_west_1 => write!(f, "eu-west-1"),
            Self::Eu_west_2 => write!(f, "eu-west-2"),
            Self::Il_central_1 => write!(f, "il-central-1"),
            Self::Us_east_1 => write!(f, "us-east-1"),
            Self::Us_east_2 => write!(f, "us-east-2"),
            Self::Us_west_2 => write!(f, "us-west-2"),
            Self::Us_east1 => write!(f, "us-east1"),
            Self::Us_central1 => write!(f, "us-central1"),
            Self::Europe_west2 => write!(f, "europe-west2"),
            Self::Europe_west4 => write!(f, "europe-west4"),
            Self::Asia_southeast1 => write!(f, "asia-southeast1"),
            Self::Asia_northeast1 => write!(f, "asia-northeast1"),
            Self::Eastus => write!(f, "eastus"),
            Self::Eastus2 => write!(f, "eastus2"),
            Self::Westus3 => write!(f, "westus3"),
            Self::Germanywestcentral => write!(f, "germanywestcentral"),
            Self::Centralus => write!(f, "centralus"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `Service.complianceType`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceCompliancetype {
    #[serde(rename = "hipaa")]
    #[default]
    Hipaa,
    #[serde(rename = "pci")]
    Pci,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceCompliancetype {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hipaa => write!(f, "hipaa"),
            Self::Pci => write!(f, "pci"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `Service.profile`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceProfileName {
    #[serde(rename = "v1-default")]
    #[default]
    V1_default,
    #[serde(rename = "v1-highmem-xs")]
    V1_highmem_xs,
    #[serde(rename = "v1-highmem-s")]
    V1_highmem_s,
    #[serde(rename = "v1-highmem-m")]
    V1_highmem_m,
    #[serde(rename = "v1-highmem-l")]
    V1_highmem_l,
    #[serde(rename = "v1-highmem-xl")]
    V1_highmem_xl,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceProfileName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::V1_default => write!(f, "v1-default"),
            Self::V1_highmem_xs => write!(f, "v1-highmem-xs"),
            Self::V1_highmem_s => write!(f, "v1-highmem-s"),
            Self::V1_highmem_m => write!(f, "v1-highmem-m"),
            Self::V1_highmem_l => write!(f, "v1-highmem-l"),
            Self::V1_highmem_xl => write!(f, "v1-highmem-xl"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `Service.provider`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceProvider {
    #[serde(rename = "aws")]
    #[default]
    Aws,
    #[serde(rename = "gcp")]
    Gcp,
    #[serde(rename = "azure")]
    Azure,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Aws => write!(f, "aws"),
            Self::Gcp => write!(f, "gcp"),
            Self::Azure => write!(f, "azure"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `Service.region`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceRegion {
    #[serde(rename = "ap-northeast-1")]
    #[default]
    Ap_northeast_1,
    #[serde(rename = "ap-northeast-2")]
    Ap_northeast_2,
    #[serde(rename = "ap-south-1")]
    Ap_south_1,
    #[serde(rename = "ap-southeast-1")]
    Ap_southeast_1,
    #[serde(rename = "ap-southeast-2")]
    Ap_southeast_2,
    #[serde(rename = "ca-central-1")]
    Ca_central_1,
    #[serde(rename = "eu-central-1")]
    Eu_central_1,
    #[serde(rename = "eu-west-1")]
    Eu_west_1,
    #[serde(rename = "eu-west-2")]
    Eu_west_2,
    #[serde(rename = "il-central-1")]
    Il_central_1,
    #[serde(rename = "us-east-1")]
    Us_east_1,
    #[serde(rename = "us-east-2")]
    Us_east_2,
    #[serde(rename = "us-west-2")]
    Us_west_2,
    #[serde(rename = "us-east1")]
    Us_east1,
    #[serde(rename = "us-central1")]
    Us_central1,
    #[serde(rename = "europe-west2")]
    Europe_west2,
    #[serde(rename = "europe-west4")]
    Europe_west4,
    #[serde(rename = "asia-southeast1")]
    Asia_southeast1,
    #[serde(rename = "asia-northeast1")]
    Asia_northeast1,
    #[serde(rename = "eastus")]
    Eastus,
    #[serde(rename = "eastus2")]
    Eastus2,
    #[serde(rename = "westus3")]
    Westus3,
    #[serde(rename = "germanywestcentral")]
    Germanywestcentral,
    #[serde(rename = "centralus")]
    Centralus,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceRegion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ap_northeast_1 => write!(f, "ap-northeast-1"),
            Self::Ap_northeast_2 => write!(f, "ap-northeast-2"),
            Self::Ap_south_1 => write!(f, "ap-south-1"),
            Self::Ap_southeast_1 => write!(f, "ap-southeast-1"),
            Self::Ap_southeast_2 => write!(f, "ap-southeast-2"),
            Self::Ca_central_1 => write!(f, "ca-central-1"),
            Self::Eu_central_1 => write!(f, "eu-central-1"),
            Self::Eu_west_1 => write!(f, "eu-west-1"),
            Self::Eu_west_2 => write!(f, "eu-west-2"),
            Self::Il_central_1 => write!(f, "il-central-1"),
            Self::Us_east_1 => write!(f, "us-east-1"),
            Self::Us_east_2 => write!(f, "us-east-2"),
            Self::Us_west_2 => write!(f, "us-west-2"),
            Self::Us_east1 => write!(f, "us-east1"),
            Self::Us_central1 => write!(f, "us-central1"),
            Self::Europe_west2 => write!(f, "europe-west2"),
            Self::Europe_west4 => write!(f, "europe-west4"),
            Self::Asia_southeast1 => write!(f, "asia-southeast1"),
            Self::Asia_northeast1 => write!(f, "asia-northeast1"),
            Self::Eastus => write!(f, "eastus"),
            Self::Eastus2 => write!(f, "eastus2"),
            Self::Westus3 => write!(f, "westus3"),
            Self::Germanywestcentral => write!(f, "germanywestcentral"),
            Self::Centralus => write!(f, "centralus"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `Service.releaseChannel`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceReleasechannel {
    #[serde(rename = "slow")]
    #[default]
    Slow,
    #[serde(rename = "default")]
    Default,
    #[serde(rename = "fast")]
    Fast,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceReleasechannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Slow => write!(f, "slow"),
            Self::Default => write!(f, "default"),
            Self::Fast => write!(f, "fast"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `Service.state`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceState {
    #[serde(rename = "starting")]
    #[default]
    Starting,
    #[serde(rename = "stopping")]
    Stopping,
    #[serde(rename = "terminating")]
    Terminating,
    #[serde(rename = "softdeleting")]
    Softdeleting,
    #[serde(rename = "awaking")]
    Awaking,
    #[serde(rename = "partially_running")]
    Partially_running,
    #[serde(rename = "provisioning")]
    Provisioning,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "stopped")]
    Stopped,
    #[serde(rename = "terminated")]
    Terminated,
    #[serde(rename = "softdeleted")]
    Softdeleted,
    #[serde(rename = "degraded")]
    Degraded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "idle")]
    Idle,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Starting => write!(f, "starting"),
            Self::Stopping => write!(f, "stopping"),
            Self::Terminating => write!(f, "terminating"),
            Self::Softdeleting => write!(f, "softdeleting"),
            Self::Awaking => write!(f, "awaking"),
            Self::Partially_running => write!(f, "partially_running"),
            Self::Provisioning => write!(f, "provisioning"),
            Self::Running => write!(f, "running"),
            Self::Stopped => write!(f, "stopped"),
            Self::Terminated => write!(f, "terminated"),
            Self::Softdeleted => write!(f, "softdeleted"),
            Self::Degraded => write!(f, "degraded"),
            Self::Failed => write!(f, "failed"),
            Self::Idle => write!(f, "idle"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `Service.tier`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceTier {
    #[serde(rename = "development")]
    #[default]
    Development,
    #[serde(rename = "production")]
    Production,
    #[serde(rename = "dedicated_high_mem")]
    Dedicated_high_mem,
    #[serde(rename = "dedicated_high_cpu")]
    Dedicated_high_cpu,
    #[serde(rename = "dedicated_standard")]
    Dedicated_standard,
    #[serde(rename = "dedicated_standard_n2d_standard_4")]
    Dedicated_standard_n2d_standard_4,
    #[serde(rename = "dedicated_standard_n2d_standard_8")]
    Dedicated_standard_n2d_standard_8,
    #[serde(rename = "dedicated_standard_n2d_standard_32")]
    Dedicated_standard_n2d_standard_32,
    #[serde(rename = "dedicated_standard_n2d_standard_128")]
    Dedicated_standard_n2d_standard_128,
    #[serde(rename = "dedicated_standard_n2d_standard_32_16SSD")]
    Dedicated_standard_n2d_standard_32_16SSD,
    #[serde(rename = "dedicated_standard_n2d_standard_64_24SSD")]
    Dedicated_standard_n2d_standard_64_24SSD,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Development => write!(f, "development"),
            Self::Production => write!(f, "production"),
            Self::Dedicated_high_mem => write!(f, "dedicated_high_mem"),
            Self::Dedicated_high_cpu => write!(f, "dedicated_high_cpu"),
            Self::Dedicated_standard => write!(f, "dedicated_standard"),
            Self::Dedicated_standard_n2d_standard_4 => {
                write!(f, "dedicated_standard_n2d_standard_4")
            }
            Self::Dedicated_standard_n2d_standard_8 => {
                write!(f, "dedicated_standard_n2d_standard_8")
            }
            Self::Dedicated_standard_n2d_standard_32 => {
                write!(f, "dedicated_standard_n2d_standard_32")
            }
            Self::Dedicated_standard_n2d_standard_128 => {
                write!(f, "dedicated_standard_n2d_standard_128")
            }
            Self::Dedicated_standard_n2d_standard_32_16SSD => {
                write!(f, "dedicated_standard_n2d_standard_32_16SSD")
            }
            Self::Dedicated_standard_n2d_standard_64_24SSD => {
                write!(f, "dedicated_standard_n2d_standard_64_24SSD")
            }
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceEndpoint.protocol`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceEndpointProtocol {
    #[serde(rename = "https")]
    #[default]
    Https,
    #[serde(rename = "nativesecure")]
    Nativesecure,
    #[serde(rename = "mysql")]
    Mysql,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceEndpointProtocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Https => write!(f, "https"),
            Self::Nativesecure => write!(f, "nativesecure"),
            Self::Mysql => write!(f, "mysql"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceEndpointChange.protocol`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServiceEndpointChangeProtocol {
    #[serde(rename = "mysql")]
    Mysql,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceEndpointChangeProtocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Mysql => write!(f, "mysql"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServicePatchRequest.releaseChannel`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServicePatchRequestReleasechannel {
    #[serde(rename = "slow")]
    #[default]
    Slow,
    #[serde(rename = "default")]
    Default,
    #[serde(rename = "fast")]
    Fast,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServicePatchRequestReleasechannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Slow => write!(f, "slow"),
            Self::Default => write!(f, "default"),
            Self::Fast => write!(f, "fast"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl ServicePatchRequestReleasechannel {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["slow", "default", "fast"];
}

/// Inline enum for `ServicePostRequest.complianceType`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServicePostRequestCompliancetype {
    #[serde(rename = "hipaa")]
    #[default]
    Hipaa,
    #[serde(rename = "pci")]
    Pci,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServicePostRequestCompliancetype {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hipaa => write!(f, "hipaa"),
            Self::Pci => write!(f, "pci"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl ServicePostRequestCompliancetype {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["hipaa", "pci"];
}

/// Inline enum for `ServicePostRequest.profile`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServicePostRequestProfile {
    #[serde(rename = "v1-default")]
    #[default]
    V1_default,
    #[serde(rename = "v1-highmem-xs")]
    V1_highmem_xs,
    #[serde(rename = "v1-highmem-s")]
    V1_highmem_s,
    #[serde(rename = "v1-highmem-m")]
    V1_highmem_m,
    #[serde(rename = "v1-highmem-l")]
    V1_highmem_l,
    #[serde(rename = "v1-highmem-xl")]
    V1_highmem_xl,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServicePostRequestProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::V1_default => write!(f, "v1-default"),
            Self::V1_highmem_xs => write!(f, "v1-highmem-xs"),
            Self::V1_highmem_s => write!(f, "v1-highmem-s"),
            Self::V1_highmem_m => write!(f, "v1-highmem-m"),
            Self::V1_highmem_l => write!(f, "v1-highmem-l"),
            Self::V1_highmem_xl => write!(f, "v1-highmem-xl"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl ServicePostRequestProfile {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &[
        "v1-default",
        "v1-highmem-xs",
        "v1-highmem-s",
        "v1-highmem-m",
        "v1-highmem-l",
        "v1-highmem-xl",
    ];
}

/// Inline enum for `ServicePostRequest.provider`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServicePostRequestProvider {
    #[serde(rename = "aws")]
    Aws,
    #[serde(rename = "gcp")]
    Gcp,
    #[serde(rename = "azure")]
    Azure,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServicePostRequestProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Aws => write!(f, "aws"),
            Self::Gcp => write!(f, "gcp"),
            Self::Azure => write!(f, "azure"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl ServicePostRequestProvider {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["aws", "gcp", "azure"];
}

/// Inline enum for `ServicePostRequest.region`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ServicePostRequestRegion {
    #[serde(rename = "ap-northeast-1")]
    Ap_northeast_1,
    #[serde(rename = "ap-northeast-2")]
    Ap_northeast_2,
    #[serde(rename = "ap-south-1")]
    Ap_south_1,
    #[serde(rename = "ap-southeast-1")]
    Ap_southeast_1,
    #[serde(rename = "ap-southeast-2")]
    Ap_southeast_2,
    #[serde(rename = "ca-central-1")]
    Ca_central_1,
    #[serde(rename = "eu-central-1")]
    Eu_central_1,
    #[serde(rename = "eu-west-1")]
    Eu_west_1,
    #[serde(rename = "eu-west-2")]
    Eu_west_2,
    #[serde(rename = "il-central-1")]
    Il_central_1,
    #[serde(rename = "us-east-1")]
    Us_east_1,
    #[serde(rename = "us-east-2")]
    Us_east_2,
    #[serde(rename = "us-west-2")]
    Us_west_2,
    #[serde(rename = "us-east1")]
    Us_east1,
    #[serde(rename = "us-central1")]
    Us_central1,
    #[serde(rename = "europe-west2")]
    Europe_west2,
    #[serde(rename = "europe-west4")]
    Europe_west4,
    #[serde(rename = "asia-southeast1")]
    Asia_southeast1,
    #[serde(rename = "asia-northeast1")]
    Asia_northeast1,
    #[serde(rename = "eastus")]
    Eastus,
    #[serde(rename = "eastus2")]
    Eastus2,
    #[serde(rename = "westus3")]
    Westus3,
    #[serde(rename = "germanywestcentral")]
    Germanywestcentral,
    #[serde(rename = "centralus")]
    Centralus,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServicePostRequestRegion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ap_northeast_1 => write!(f, "ap-northeast-1"),
            Self::Ap_northeast_2 => write!(f, "ap-northeast-2"),
            Self::Ap_south_1 => write!(f, "ap-south-1"),
            Self::Ap_southeast_1 => write!(f, "ap-southeast-1"),
            Self::Ap_southeast_2 => write!(f, "ap-southeast-2"),
            Self::Ca_central_1 => write!(f, "ca-central-1"),
            Self::Eu_central_1 => write!(f, "eu-central-1"),
            Self::Eu_west_1 => write!(f, "eu-west-1"),
            Self::Eu_west_2 => write!(f, "eu-west-2"),
            Self::Il_central_1 => write!(f, "il-central-1"),
            Self::Us_east_1 => write!(f, "us-east-1"),
            Self::Us_east_2 => write!(f, "us-east-2"),
            Self::Us_west_2 => write!(f, "us-west-2"),
            Self::Us_east1 => write!(f, "us-east1"),
            Self::Us_central1 => write!(f, "us-central1"),
            Self::Europe_west2 => write!(f, "europe-west2"),
            Self::Europe_west4 => write!(f, "europe-west4"),
            Self::Asia_southeast1 => write!(f, "asia-southeast1"),
            Self::Asia_northeast1 => write!(f, "asia-northeast1"),
            Self::Eastus => write!(f, "eastus"),
            Self::Eastus2 => write!(f, "eastus2"),
            Self::Westus3 => write!(f, "westus3"),
            Self::Germanywestcentral => write!(f, "germanywestcentral"),
            Self::Centralus => write!(f, "centralus"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl ServicePostRequestRegion {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &[
        "ap-northeast-1",
        "ap-northeast-2",
        "ap-south-1",
        "ap-southeast-1",
        "ap-southeast-2",
        "ca-central-1",
        "eu-central-1",
        "eu-west-1",
        "eu-west-2",
        "il-central-1",
        "us-east-1",
        "us-east-2",
        "us-west-2",
        "us-east1",
        "us-central1",
        "europe-west2",
        "europe-west4",
        "asia-southeast1",
        "asia-northeast1",
        "eastus",
        "eastus2",
        "westus3",
        "germanywestcentral",
        "centralus",
    ];
}

/// Inline enum for `ServicePostRequest.releaseChannel`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServicePostRequestReleasechannel {
    #[serde(rename = "slow")]
    #[default]
    Slow,
    #[serde(rename = "default")]
    Default,
    #[serde(rename = "fast")]
    Fast,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServicePostRequestReleasechannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Slow => write!(f, "slow"),
            Self::Default => write!(f, "default"),
            Self::Fast => write!(f, "fast"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl ServicePostRequestReleasechannel {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["slow", "default", "fast"];
}

/// Inline enum for `ServicePostRequest.tier`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServicePostRequestTier {
    #[serde(rename = "development")]
    #[default]
    Development,
    #[serde(rename = "production")]
    Production,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServicePostRequestTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Development => write!(f, "development"),
            Self::Production => write!(f, "production"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceScalingPatchResponse.complianceType`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceScalingPatchResponseCompliancetype {
    #[serde(rename = "hipaa")]
    #[default]
    Hipaa,
    #[serde(rename = "pci")]
    Pci,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceScalingPatchResponseCompliancetype {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hipaa => write!(f, "hipaa"),
            Self::Pci => write!(f, "pci"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceScalingPatchResponse.profile`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceScalingPatchResponseProfile {
    #[serde(rename = "v1-default")]
    #[default]
    V1_default,
    #[serde(rename = "v1-highmem-xs")]
    V1_highmem_xs,
    #[serde(rename = "v1-highmem-s")]
    V1_highmem_s,
    #[serde(rename = "v1-highmem-m")]
    V1_highmem_m,
    #[serde(rename = "v1-highmem-l")]
    V1_highmem_l,
    #[serde(rename = "v1-highmem-xl")]
    V1_highmem_xl,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceScalingPatchResponseProfile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::V1_default => write!(f, "v1-default"),
            Self::V1_highmem_xs => write!(f, "v1-highmem-xs"),
            Self::V1_highmem_s => write!(f, "v1-highmem-s"),
            Self::V1_highmem_m => write!(f, "v1-highmem-m"),
            Self::V1_highmem_l => write!(f, "v1-highmem-l"),
            Self::V1_highmem_xl => write!(f, "v1-highmem-xl"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceScalingPatchResponse.provider`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceScalingPatchResponseProvider {
    #[serde(rename = "aws")]
    #[default]
    Aws,
    #[serde(rename = "gcp")]
    Gcp,
    #[serde(rename = "azure")]
    Azure,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceScalingPatchResponseProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Aws => write!(f, "aws"),
            Self::Gcp => write!(f, "gcp"),
            Self::Azure => write!(f, "azure"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceScalingPatchResponse.region`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceScalingPatchResponseRegion {
    #[serde(rename = "ap-northeast-1")]
    #[default]
    Ap_northeast_1,
    #[serde(rename = "ap-northeast-2")]
    Ap_northeast_2,
    #[serde(rename = "ap-south-1")]
    Ap_south_1,
    #[serde(rename = "ap-southeast-1")]
    Ap_southeast_1,
    #[serde(rename = "ap-southeast-2")]
    Ap_southeast_2,
    #[serde(rename = "ca-central-1")]
    Ca_central_1,
    #[serde(rename = "eu-central-1")]
    Eu_central_1,
    #[serde(rename = "eu-west-1")]
    Eu_west_1,
    #[serde(rename = "eu-west-2")]
    Eu_west_2,
    #[serde(rename = "il-central-1")]
    Il_central_1,
    #[serde(rename = "us-east-1")]
    Us_east_1,
    #[serde(rename = "us-east-2")]
    Us_east_2,
    #[serde(rename = "us-west-2")]
    Us_west_2,
    #[serde(rename = "us-east1")]
    Us_east1,
    #[serde(rename = "us-central1")]
    Us_central1,
    #[serde(rename = "europe-west2")]
    Europe_west2,
    #[serde(rename = "europe-west4")]
    Europe_west4,
    #[serde(rename = "asia-southeast1")]
    Asia_southeast1,
    #[serde(rename = "asia-northeast1")]
    Asia_northeast1,
    #[serde(rename = "eastus")]
    Eastus,
    #[serde(rename = "eastus2")]
    Eastus2,
    #[serde(rename = "westus3")]
    Westus3,
    #[serde(rename = "germanywestcentral")]
    Germanywestcentral,
    #[serde(rename = "centralus")]
    Centralus,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceScalingPatchResponseRegion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ap_northeast_1 => write!(f, "ap-northeast-1"),
            Self::Ap_northeast_2 => write!(f, "ap-northeast-2"),
            Self::Ap_south_1 => write!(f, "ap-south-1"),
            Self::Ap_southeast_1 => write!(f, "ap-southeast-1"),
            Self::Ap_southeast_2 => write!(f, "ap-southeast-2"),
            Self::Ca_central_1 => write!(f, "ca-central-1"),
            Self::Eu_central_1 => write!(f, "eu-central-1"),
            Self::Eu_west_1 => write!(f, "eu-west-1"),
            Self::Eu_west_2 => write!(f, "eu-west-2"),
            Self::Il_central_1 => write!(f, "il-central-1"),
            Self::Us_east_1 => write!(f, "us-east-1"),
            Self::Us_east_2 => write!(f, "us-east-2"),
            Self::Us_west_2 => write!(f, "us-west-2"),
            Self::Us_east1 => write!(f, "us-east1"),
            Self::Us_central1 => write!(f, "us-central1"),
            Self::Europe_west2 => write!(f, "europe-west2"),
            Self::Europe_west4 => write!(f, "europe-west4"),
            Self::Asia_southeast1 => write!(f, "asia-southeast1"),
            Self::Asia_northeast1 => write!(f, "asia-northeast1"),
            Self::Eastus => write!(f, "eastus"),
            Self::Eastus2 => write!(f, "eastus2"),
            Self::Westus3 => write!(f, "westus3"),
            Self::Germanywestcentral => write!(f, "germanywestcentral"),
            Self::Centralus => write!(f, "centralus"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceScalingPatchResponse.releaseChannel`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceScalingPatchResponseReleasechannel {
    #[serde(rename = "slow")]
    #[default]
    Slow,
    #[serde(rename = "default")]
    Default,
    #[serde(rename = "fast")]
    Fast,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceScalingPatchResponseReleasechannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Slow => write!(f, "slow"),
            Self::Default => write!(f, "default"),
            Self::Fast => write!(f, "fast"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceScalingPatchResponse.state`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceScalingPatchResponseState {
    #[serde(rename = "starting")]
    #[default]
    Starting,
    #[serde(rename = "stopping")]
    Stopping,
    #[serde(rename = "terminating")]
    Terminating,
    #[serde(rename = "softdeleting")]
    Softdeleting,
    #[serde(rename = "awaking")]
    Awaking,
    #[serde(rename = "partially_running")]
    Partially_running,
    #[serde(rename = "provisioning")]
    Provisioning,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "stopped")]
    Stopped,
    #[serde(rename = "terminated")]
    Terminated,
    #[serde(rename = "softdeleted")]
    Softdeleted,
    #[serde(rename = "degraded")]
    Degraded,
    #[serde(rename = "failed")]
    Failed,
    #[serde(rename = "idle")]
    Idle,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceScalingPatchResponseState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Starting => write!(f, "starting"),
            Self::Stopping => write!(f, "stopping"),
            Self::Terminating => write!(f, "terminating"),
            Self::Softdeleting => write!(f, "softdeleting"),
            Self::Awaking => write!(f, "awaking"),
            Self::Partially_running => write!(f, "partially_running"),
            Self::Provisioning => write!(f, "provisioning"),
            Self::Running => write!(f, "running"),
            Self::Stopped => write!(f, "stopped"),
            Self::Terminated => write!(f, "terminated"),
            Self::Softdeleted => write!(f, "softdeleted"),
            Self::Degraded => write!(f, "degraded"),
            Self::Failed => write!(f, "failed"),
            Self::Idle => write!(f, "idle"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceScalingPatchResponse.tier`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceScalingPatchResponseTier {
    #[serde(rename = "development")]
    #[default]
    Development,
    #[serde(rename = "production")]
    Production,
    #[serde(rename = "dedicated_high_mem")]
    Dedicated_high_mem,
    #[serde(rename = "dedicated_high_cpu")]
    Dedicated_high_cpu,
    #[serde(rename = "dedicated_standard")]
    Dedicated_standard,
    #[serde(rename = "dedicated_standard_n2d_standard_4")]
    Dedicated_standard_n2d_standard_4,
    #[serde(rename = "dedicated_standard_n2d_standard_8")]
    Dedicated_standard_n2d_standard_8,
    #[serde(rename = "dedicated_standard_n2d_standard_32")]
    Dedicated_standard_n2d_standard_32,
    #[serde(rename = "dedicated_standard_n2d_standard_128")]
    Dedicated_standard_n2d_standard_128,
    #[serde(rename = "dedicated_standard_n2d_standard_32_16SSD")]
    Dedicated_standard_n2d_standard_32_16SSD,
    #[serde(rename = "dedicated_standard_n2d_standard_64_24SSD")]
    Dedicated_standard_n2d_standard_64_24SSD,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceScalingPatchResponseTier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Development => write!(f, "development"),
            Self::Production => write!(f, "production"),
            Self::Dedicated_high_mem => write!(f, "dedicated_high_mem"),
            Self::Dedicated_high_cpu => write!(f, "dedicated_high_cpu"),
            Self::Dedicated_standard => write!(f, "dedicated_standard"),
            Self::Dedicated_standard_n2d_standard_4 => {
                write!(f, "dedicated_standard_n2d_standard_4")
            }
            Self::Dedicated_standard_n2d_standard_8 => {
                write!(f, "dedicated_standard_n2d_standard_8")
            }
            Self::Dedicated_standard_n2d_standard_32 => {
                write!(f, "dedicated_standard_n2d_standard_32")
            }
            Self::Dedicated_standard_n2d_standard_128 => {
                write!(f, "dedicated_standard_n2d_standard_128")
            }
            Self::Dedicated_standard_n2d_standard_32_16SSD => {
                write!(f, "dedicated_standard_n2d_standard_32_16SSD")
            }
            Self::Dedicated_standard_n2d_standard_64_24SSD => {
                write!(f, "dedicated_standard_n2d_standard_64_24SSD")
            }
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `ServiceStatePatchRequest.command`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum ServiceStatePatchRequestCommand {
    #[serde(rename = "start")]
    #[default]
    Start,
    #[serde(rename = "stop")]
    Stop,
    #[serde(rename = "awake")]
    Awake,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for ServiceStatePatchRequestCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Start => write!(f, "start"),
            Self::Stop => write!(f, "stop"),
            Self::Awake => write!(f, "awake"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `UsageCostRecord.entityType`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum UsageCostRecordEntitytype {
    #[serde(rename = "datawarehouse")]
    #[default]
    Datawarehouse,
    #[serde(rename = "service")]
    Service,
    #[serde(rename = "clickpipe")]
    Clickpipe,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for UsageCostRecordEntitytype {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Datawarehouse => write!(f, "datawarehouse"),
            Self::Service => write!(f, "service"),
            Self::Clickpipe => write!(f, "clickpipe"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// `ByocConnectionEndpoints` from the ClickHouse Cloud API: the hostnames and
/// ports for each enabled connection path to a BYOC service.
///
/// Each list is present only when its path is enabled on the BYOC
/// infrastructure.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ByocConnectionEndpoints {
    /// Endpoints on the private load balancer.
    #[serde(rename = "privateLb", skip_serializing_if = "Option::is_none")]
    pub private_lb: Option<Vec<ServiceEndpoint>>,
    /// Endpoints reachable through PrivateLink.
    #[serde(rename = "privateLink", skip_serializing_if = "Option::is_none")]
    pub private_link: Option<Vec<ServiceEndpoint>>,
    /// Endpoints on the public load balancer.
    #[serde(rename = "publicLb", skip_serializing_if = "Option::is_none")]
    pub public_lb: Option<Vec<ServiceEndpoint>>,
}

/// `CurrentScaling` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CurrentScaling {
    #[serde(rename = "activeEntryId", skip_serializing_if = "Option::is_none")]
    pub active_entry_id: Option<uuid::Uuid>,
    #[serde(
        rename = "effectiveAutoscalingMode",
        skip_serializing_if = "Option::is_none"
    )]
    pub effective_autoscaling_mode: Option<CurrentScalingEffectiveautoscalingmode>,
    #[serde(
        rename = "effectiveIdleScaling",
        skip_serializing_if = "Option::is_none"
    )]
    pub effective_idle_scaling: Option<bool>,
    #[serde(
        rename = "effectiveIdleTimeoutMinutes",
        skip_serializing_if = "Option::is_none"
    )]
    pub effective_idle_timeout_minutes: Option<i64>,
    #[serde(
        rename = "effectiveMaxReplicaMemoryGb",
        skip_serializing_if = "Option::is_none"
    )]
    pub effective_max_replica_memory_gb: Option<f64>,
    #[serde(
        rename = "effectiveMaxReplicas",
        skip_serializing_if = "Option::is_none"
    )]
    pub effective_max_replicas: Option<i64>,
    #[serde(
        rename = "effectiveMinReplicaMemoryGb",
        skip_serializing_if = "Option::is_none"
    )]
    pub effective_min_replica_memory_gb: Option<f64>,
    #[serde(
        rename = "effectiveMinReplicas",
        skip_serializing_if = "Option::is_none"
    )]
    pub effective_min_replicas: Option<i64>,
}

/// `InstancePrivateEndpoint` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InstancePrivateEndpoint {
    #[serde(rename = "cloudProvider", skip_serializing_if = "Option::is_none")]
    pub cloud_provider: Option<InstancePrivateEndpointCloudprovider>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<InstancePrivateEndpointRegion>,
}

/// `InstancePrivateEndpointsPatch` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstancePrivateEndpointsPatch {
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

/// `InstanceServiceQueryApiEndpointsPostRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstanceServiceQueryApiEndpointsPostRequest {
    #[serde(rename = "allowedOrigins", skip_serializing_if = "Option::is_none")]
    pub allowed_origins: Option<String>,
    #[serde(rename = "openApiKeys")]
    pub open_api_keys: Vec<String>,
    pub roles: Vec<QueryEndpointRole>,
}

/// `InstanceTagsPatch` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstanceTagsPatch {
    pub add: Vec<ResourceTagsV1>,
    pub remove: Vec<ResourceTagsV1>,
}

/// `PrivateEndpointConfig` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PrivateEndpointConfig {
    #[serde(rename = "endpointServiceId", skip_serializing_if = "Option::is_none")]
    pub endpoint_service_id: Option<String>,
    #[serde(rename = "privateDnsHostname", skip_serializing_if = "Option::is_none")]
    pub private_dns_hostname: Option<String>,
}

/// `ScalingSchedule` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ScalingSchedule {
    #[serde(rename = "activeEntryId", skip_serializing_if = "Option::is_none")]
    pub active_entry_id: Option<uuid::Uuid>,
    #[serde(rename = "baseConfig", skip_serializing_if = "Option::is_none")]
    pub base_config: Option<ScalingScheduleBaseConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entries: Option<Vec<ScalingScheduleEntry>>,
}

/// `ScalingScheduleBaseConfig` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ScalingScheduleBaseConfig {
    #[serde(rename = "autoscalingMode", skip_serializing_if = "Option::is_none")]
    pub autoscaling_mode: Option<AutoscalingMode>,
    #[serde(rename = "idleScaling", skip_serializing_if = "Option::is_none")]
    pub idle_scaling: Option<bool>,
    #[serde(rename = "idleTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub idle_timeout_minutes: Option<i64>,
    #[serde(rename = "maxReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_replica_memory_gb: Option<f64>,
    #[serde(rename = "maxReplicas", skip_serializing_if = "Option::is_none")]
    pub max_replicas: Option<i64>,
    #[serde(rename = "minReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_replica_memory_gb: Option<f64>,
    #[serde(rename = "minReplicas", skip_serializing_if = "Option::is_none")]
    pub min_replicas: Option<i64>,
}

/// `ScalingScheduleEntry` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ScalingScheduleEntry {
    #[serde(rename = "autoscalingMode", skip_serializing_if = "Option::is_none")]
    pub autoscaling_mode: Option<AutoscalingMode>,
    #[serde(rename = "endHourUtc", skip_serializing_if = "Option::is_none")]
    pub end_hour_utc: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    #[serde(rename = "idleScaling", skip_serializing_if = "Option::is_none")]
    pub idle_scaling: Option<bool>,
    #[serde(rename = "idleTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub idle_timeout_minutes: Option<i64>,
    #[serde(rename = "isActiveNow", skip_serializing_if = "Option::is_none")]
    pub is_active_now: Option<bool>,
    #[serde(rename = "maxReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_replica_memory_gb: Option<f64>,
    #[serde(rename = "maxReplicas", skip_serializing_if = "Option::is_none")]
    pub max_replicas: Option<i64>,
    #[serde(rename = "minReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_replica_memory_gb: Option<f64>,
    #[serde(rename = "minReplicas", skip_serializing_if = "Option::is_none")]
    pub min_replicas: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "startHourUtc", skip_serializing_if = "Option::is_none")]
    pub start_hour_utc: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekdays: Option<Vec<i64>>,
}

/// `ScalingScheduleEntryRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalingScheduleEntryRequest {
    #[serde(rename = "autoscalingMode", skip_serializing_if = "Option::is_none")]
    pub autoscaling_mode: Option<AutoscalingMode>,
    #[serde(rename = "endHourUtc")]
    pub end_hour_utc: i64,
    #[serde(rename = "idleScaling", skip_serializing_if = "Option::is_none")]
    pub idle_scaling: Option<bool>,
    #[serde(rename = "idleTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub idle_timeout_minutes: Option<i64>,
    #[serde(rename = "maxReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_replica_memory_gb: Option<f64>,
    #[serde(rename = "maxReplicas", skip_serializing_if = "Option::is_none")]
    pub max_replicas: Option<i64>,
    #[serde(rename = "minReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_replica_memory_gb: Option<f64>,
    #[serde(rename = "minReplicas", skip_serializing_if = "Option::is_none")]
    pub min_replicas: Option<i64>,
    pub name: String,
    #[serde(rename = "numReplicas", skip_serializing_if = "Option::is_none")]
    pub num_replicas: Option<i64>,
    #[serde(rename = "startHourUtc")]
    pub start_hour_utc: i64,
    pub weekdays: Vec<i64>,
}

/// `ScalingSchedulePostRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScalingSchedulePostRequest {
    pub entries: Vec<ScalingScheduleEntryRequest>,
}

/// `ServicPrivateEndpointePostRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServicPrivateEndpointePostRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub id: String,
}

/// `Service` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Service {
    #[serde(
        rename = "availablePrivateEndpointIds",
        skip_serializing_if = "Option::is_none"
    )]
    pub available_private_endpoint_ids: Option<Vec<String>>,
    #[serde(rename = "autoscalingMode", skip_serializing_if = "Option::is_none")]
    pub autoscaling_mode: Option<AutoscalingMode>,
    #[serde(rename = "byocId", skip_serializing_if = "Option::is_none")]
    pub byoc_id: Option<String>,
    #[serde(rename = "clickhouseVersion", skip_serializing_if = "Option::is_none")]
    pub clickhouse_version: Option<String>,
    #[serde(rename = "complianceType", skip_serializing_if = "Option::is_none")]
    pub compliance_type: Option<ServiceCompliancetype>,
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    #[serde(rename = "currentScaling", skip_serializing_if = "Option::is_none")]
    pub current_scaling: Option<CurrentScaling>,
    #[serde(rename = "dataWarehouseId", skip_serializing_if = "Option::is_none")]
    pub data_warehouse_id: Option<String>,
    /// When true, the service cannot be deleted: the delete endpoint returns
    /// 409 until deletion protection is turned off.
    #[serde(rename = "deletionProtection", skip_serializing_if = "Option::is_none")]
    pub deletion_protection: Option<bool>,
    #[serde(rename = "enableCoreDumps", skip_serializing_if = "Option::is_none")]
    pub enable_core_dumps: Option<bool>,
    #[serde(
        rename = "encryptionAssumedRoleIdentifier",
        skip_serializing_if = "Option::is_none"
    )]
    pub encryption_assumed_role_identifier: Option<String>,
    #[serde(rename = "encryptionKey", skip_serializing_if = "Option::is_none")]
    pub encryption_key: Option<String>,
    #[serde(rename = "encryptionRoleId", skip_serializing_if = "Option::is_none")]
    pub encryption_role_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoints: Option<Vec<ServiceEndpoint>>,
    #[serde(
        rename = "hasTransparentDataEncryption",
        skip_serializing_if = "Option::is_none"
    )]
    pub has_transparent_data_encryption: Option<bool>,
    #[serde(rename = "iamRole", skip_serializing_if = "Option::is_none")]
    pub iam_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    #[serde(rename = "idleScaling", skip_serializing_if = "Option::is_none")]
    pub idle_scaling: Option<bool>,
    #[serde(rename = "idleTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub idle_timeout_minutes: Option<f64>,
    #[serde(rename = "ipAccessList", skip_serializing_if = "Option::is_none")]
    pub ip_access_list: Option<Vec<IpAccessListEntryResponse>>,
    #[serde(rename = "isPrimary", skip_serializing_if = "Option::is_none")]
    pub is_primary: Option<bool>,
    #[serde(rename = "isReadonly", skip_serializing_if = "Option::is_none")]
    pub is_readonly: Option<bool>,
    #[serde(rename = "maxReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_replica_memory_gb: Option<f64>,
    #[serde(rename = "maxReplicas", skip_serializing_if = "Option::is_none")]
    pub max_replicas: Option<i64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "maxTotalMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_total_memory_gb: Option<f64>,
    /// True if remote MCP clients can reach the service. MCP requests to a
    /// service with this off return 403.
    #[serde(rename = "mcpEnabled", skip_serializing_if = "Option::is_none")]
    pub mcp_enabled: Option<bool>,
    #[serde(rename = "minReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_replica_memory_gb: Option<f64>,
    #[serde(rename = "minReplicas", skip_serializing_if = "Option::is_none")]
    pub min_replicas: Option<i64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "minTotalMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_total_memory_gb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "numReplicas", skip_serializing_if = "Option::is_none")]
    pub num_replicas: Option<i64>,
    #[serde(rename = "privateEndpointIds", skip_serializing_if = "Option::is_none")]
    pub private_endpoint_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<ServiceProfileName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<ServiceProvider>,
    /// True if Query API endpoints can be managed on the service. When false,
    /// requests to create, list, get, update, or delete its Query API
    /// endpoints return 403.
    #[serde(
        rename = "queryEndpointsEnabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub query_endpoints_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<ServiceRegion>,
    #[serde(rename = "releaseChannel", skip_serializing_if = "Option::is_none")]
    pub release_channel: Option<ServiceReleasechannel>,
    #[serde(rename = "replicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub replica_memory_gb: Option<f64>,
    #[serde(rename = "scalingSchedule", skip_serializing_if = "Option::is_none")]
    pub scaling_schedule: Option<ScalingSchedule>,
    /// The self-serve setting for SQL console JWT sign-in. ClickHouse Cloud can
    /// also enforce JWT sign-in, in which case SQL console uses a JWT even when
    /// this is false.
    #[serde(
        rename = "sqlConsoleJwtAuthEnabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub sql_console_jwt_auth_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<ServiceState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<ResourceTagsV1Response>>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<ServiceTier>,
    /// The Azure Key Vault key used for Transparent Data Encryption on an
    /// Azure service.
    #[serde(
        rename = "transparentDataEncryptionAzureKey",
        skip_serializing_if = "Option::is_none"
    )]
    pub transparent_data_encryption_azure_key: Option<TransparentDataEncryptionAzureKeyResponse>,
    #[serde(
        rename = "transparentDataEncryptionKeyId",
        skip_serializing_if = "Option::is_none"
    )]
    pub transparent_data_encryption_key_id: Option<String>,
    /// When the service last switched to a different Transparent Data
    /// Encryption key; KMS automatic rotation does not update it. Only set
    /// when `has_transparent_data_encryption` is `true`.
    #[serde(
        rename = "dataEncryptionKeyRotatedAt",
        skip_serializing_if = "Option::is_none"
    )]
    pub data_encryption_key_rotated_at: Option<jiff::Timestamp>,
    /// When the default user's password was last reset; `None` until the
    /// first reset after the service is created.
    #[serde(
        rename = "passwordLastResetAt",
        skip_serializing_if = "Option::is_none"
    )]
    pub password_last_reset_at: Option<jiff::Timestamp>,
}

/// A native string or integer setting value from the published OpenAPI contract.
///
/// Decimal settings such as `mark_cache_ram_ratio` use strings. The unsigned
/// variant preserves integers above `i64::MAX` without rounding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ServiceClickhouseSettingValue {
    String(String),
    Integer(i64),
    UnsignedInteger(u64),
}

/// A settings map for typed PATCH requests. The request serializer rejects an
/// empty map; use the per-setting DELETE endpoint to reset an override.
pub type ServiceClickhouseSettingsMap =
    std::collections::BTreeMap<String, ServiceClickhouseSettingValue>;

/// Tolerant response value: preserve future wire types without coercion.
pub type ServiceClickhouseSettingValueResponse = serde_json::Value;

/// Tolerant settings response map, retaining unknown setting names and values.
pub type ServiceClickhouseSettingsMapResponse =
    std::collections::BTreeMap<String, ServiceClickhouseSettingValueResponse>;

/// `ServiceClickhouseSetting` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceClickhouseSetting {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The published contract permits strings and integers. Preserve future
    /// response types as JSON as well, without coercion.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<ServiceClickhouseSettingValueResponse>,
}

/// `ServiceClickhouseSettingDeleteResponse` from the ClickHouse Cloud API: the
/// result of resetting a ClickHouse setting to its default.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceClickhouseSettingDeleteResponse {
    /// Warnings about how the reset takes effect, such as a ClickHouse server
    /// rollout restart. Omitted when the setting was not configured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<ServiceClickhouseSettingWarning>>,
}

/// `ServiceClickhouseSettingSchemaEntry` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceClickhouseSettingSchemaEntry {
    #[serde(rename = "deprecationNotice", skip_serializing_if = "Option::is_none")]
    pub deprecation_notice: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#enum: Option<Vec<i64>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// `ServiceClickhouseSettingWarning` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceClickhouseSettingWarning {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// `ServiceClickhouseSettingsList` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceClickhouseSettingsList {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Vec<ServiceClickhouseSetting>>,
}

/// Settings to update as a JSON object of setting names to values.
///
/// The published OpenAPI requires a nonempty object with string/integer values.
/// Use `ServiceClickhouseSettingsPatchRequest<ServiceClickhouseSettingsMap>` for
/// that typed value contract. The default JSON-value map remains available for
/// existing callers; the API validates per-setting constraints.
/// Legacy callers may explicitly use `String` containing an encoded object;
/// serialization validates and converts it to the same object wire format.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceClickhouseSettingsPatchRequest<
    T: Serialize = std::collections::BTreeMap<String, serde_json::Value>,
> {
    /// Nonempty list of setting names to reset to their platform default.
    #[serde(rename = "resetSettings", skip_serializing_if = "Option::is_none")]
    pub reset_settings: Option<Vec<String>>,
    #[serde(
        skip_serializing_if = "Option::is_none",
        serialize_with = "serialize_clickhouse_settings"
    )]
    pub settings: Option<T>,
}

fn serialize_clickhouse_settings<T: Serialize, S: serde::Serializer>(
    settings: &Option<T>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::Error as _;

    let value = serde_json::to_value(settings).map_err(S::Error::custom)?;
    let value = match value {
        serde_json::Value::String(encoded) => {
            serde_json::from_str(&encoded).map_err(S::Error::custom)?
        }
        value => value,
    };
    if value.as_object().is_none_or(|object| object.is_empty()) {
        return Err(S::Error::custom("settings must be a non-empty object"));
    }
    value.serialize(serializer)
}

/// `ServiceClickhouseSettingsPatchResponse` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceClickhouseSettingsPatchResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<ServiceClickhouseSettingsMapResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warnings: Option<Vec<ServiceClickhouseSettingWarning>>,
}

/// `ServiceClickhouseSettingsSchema` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceClickhouseSettingsSchema {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Vec<ServiceClickhouseSettingSchemaEntry>>,
}

/// `ServiceEndpoint` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(from = "crate::serde_helpers::ServiceEndpointWire")]
pub struct ServiceEndpoint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    // The schema declares `number`, but Cloud endpoints are TCP ports and the
    // API sends integral values. `ServiceEndpointWire` accepts integral float
    // syntax on deserialize while keeping JSON output integral.
    pub port: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protocol: Option<ServiceEndpointProtocol>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

/// `ServiceEndpointChange` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServiceEndpointChange {
    pub enabled: bool,
    pub protocol: ServiceEndpointChangeProtocol,
}

/// `ServicePasswordPatchRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServicePasswordPatchRequest {
    #[serde(rename = "newDoubleSha1Hash", skip_serializing_if = "Option::is_none")]
    pub new_double_sha1_hash: Option<String>,
    #[serde(rename = "newPasswordHash", skip_serializing_if = "Option::is_none")]
    pub new_password_hash: Option<String>,
}

/// `ServicePasswordPatchResponse` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServicePasswordPatchResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// `ServicePatchRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServicePatchRequest {
    /// When true, the service cannot be deleted: the delete endpoint returns
    /// 409 until deletion protection is turned off. Changing it in either
    /// direction requires `control-plane:service:delete` on the service, in
    /// addition to `control-plane:service:manage`; sending the current value
    /// changes nothing. ClickStack services cannot be updated through the API.
    #[serde(rename = "deletionProtection", skip_serializing_if = "Option::is_none")]
    pub deletion_protection: Option<bool>,
    #[serde(rename = "enableCoreDumps", skip_serializing_if = "Option::is_none")]
    pub enable_core_dumps: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoints: Option<Vec<ServiceEndpointChange>>,
    #[serde(rename = "ipAccessList", skip_serializing_if = "Option::is_none")]
    pub ip_access_list: Option<IpAccessListPatch>,
    /// True if remote MCP clients can reach the service. Changing it requires
    /// the `control-plane:service:manage-mcp` permission on the service.
    #[serde(rename = "mcpEnabled", skip_serializing_if = "Option::is_none")]
    pub mcp_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "privateEndpointIds", skip_serializing_if = "Option::is_none")]
    pub private_endpoint_ids: Option<InstancePrivateEndpointsPatch>,
    /// True if Query API endpoints can be managed on the service. Changing it
    /// requires the `control-plane:service:manage-query-api-endpoints`
    /// permission on the service.
    #[serde(
        rename = "queryEndpointsEnabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub query_endpoints_enabled: Option<bool>,
    #[serde(rename = "releaseChannel", skip_serializing_if = "Option::is_none")]
    pub release_channel: Option<ServicePatchRequestReleasechannel>,
    /// The self-serve setting for SQL console JWT sign-in. Changing it returns
    /// 403 on services where ClickHouse Cloud already enforces JWT sign-in.
    #[serde(
        rename = "sqlConsoleJwtAuthEnabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub sql_console_jwt_auth_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<InstanceTagsPatch>,
    /// The Azure Key Vault key to rotate to, for Azure services. Use
    /// `transparent_data_encryption_key_id` for AWS and GCP services; sending
    /// both returns a 400.
    #[serde(
        rename = "transparentDataEncryptionAzureKey",
        skip_serializing_if = "Option::is_none"
    )]
    pub transparent_data_encryption_azure_key: Option<TransparentDataEncryptionAzureKey>,
    #[serde(
        rename = "transparentDataEncryptionKeyId",
        skip_serializing_if = "Option::is_none"
    )]
    pub transparent_data_encryption_key_id: Option<String>,
}

/// The `encryption_config.json` stored alongside a backup in your own bucket.
///
/// The shape is versioned and provider-specific, so the object is passed through unchanged: deserialize the file
/// contents into this map rather than constructing it field by field.
pub type BackupEncryptionConfig = std::collections::BTreeMap<String, serde_json::Value>;

/// `ServicePostRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServicePostRequest {
    #[serde(rename = "autoscalingMode", skip_serializing_if = "Option::is_none")]
    pub autoscaling_mode: Option<AutoscalingMode>,
    #[serde(rename = "backupId", skip_serializing_if = "Option::is_none")]
    pub backup_id: Option<uuid::Uuid>,
    /// Encryption config for restoring `backup_id` from your own bucket.
    ///
    /// Required when `backup_id` refers to a backup stored in your organization's own bucket, and must be
    /// omitted otherwise. Pass the contents of the backup's `encryption_config.json` verbatim.
    #[serde(
        rename = "backupEncryptionConfig",
        skip_serializing_if = "Option::is_none"
    )]
    pub backup_encryption_config: Option<BackupEncryptionConfig>,
    #[serde(rename = "byocId", skip_serializing_if = "Option::is_none")]
    pub byoc_id: Option<String>,
    #[serde(rename = "complianceType", skip_serializing_if = "Option::is_none")]
    pub compliance_type: Option<ServicePostRequestCompliancetype>,
    #[serde(rename = "dataWarehouseId", skip_serializing_if = "Option::is_none")]
    pub data_warehouse_id: Option<String>,
    /// Name of the new data warehouse this service becomes the primary of.
    /// Cannot be combined with `data_warehouse_id`.
    #[serde(rename = "dataWarehouseName", skip_serializing_if = "Option::is_none")]
    pub data_warehouse_name: Option<String>,
    /// When true, the service cannot be deleted: the delete endpoint returns
    /// 409 until deletion protection is turned off. Defaults to false. Setting
    /// it to true requires `control-plane:service:delete` granted for all
    /// services in the organization, in addition to
    /// `control-plane:organization:create-service`.
    #[serde(rename = "deletionProtection", skip_serializing_if = "Option::is_none")]
    pub deletion_protection: Option<bool>,
    #[serde(rename = "enableCoreDumps", skip_serializing_if = "Option::is_none")]
    pub enable_core_dumps: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoints: Option<Vec<ServiceEndpointChange>>,
    #[serde(
        rename = "hasTransparentDataEncryption",
        skip_serializing_if = "Option::is_none"
    )]
    pub has_transparent_data_encryption: Option<bool>,
    #[serde(rename = "idleScaling", skip_serializing_if = "Option::is_none")]
    pub idle_scaling: Option<bool>,
    #[serde(rename = "idleTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub idle_timeout_minutes: Option<f64>,
    #[serde(rename = "ipAccessList")]
    pub ip_access_list: Vec<IpAccessListEntry>,
    #[serde(rename = "isReadonly", skip_serializing_if = "Option::is_none")]
    pub is_readonly: Option<bool>,
    #[serde(rename = "maxReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_replica_memory_gb: Option<f64>,
    #[serde(rename = "maxReplicas", skip_serializing_if = "Option::is_none")]
    pub max_replicas: Option<i64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "maxTotalMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_total_memory_gb: Option<f64>,
    #[serde(rename = "minReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_replica_memory_gb: Option<f64>,
    #[serde(rename = "minReplicas", skip_serializing_if = "Option::is_none")]
    pub min_replicas: Option<i64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "minTotalMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_total_memory_gb: Option<f64>,
    pub name: String,
    #[serde(rename = "numReplicas", skip_serializing_if = "Option::is_none")]
    pub num_replicas: Option<i64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "privateEndpointIds", skip_serializing_if = "Option::is_none")]
    pub private_endpoint_ids: Option<Vec<String>>,
    #[serde(
        rename = "privatePreviewTermsChecked",
        skip_serializing_if = "Option::is_none"
    )]
    pub private_preview_terms_checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<ServicePostRequestProfile>,
    pub provider: ServicePostRequestProvider,
    pub region: ServicePostRequestRegion,
    #[serde(rename = "releaseChannel", skip_serializing_if = "Option::is_none")]
    pub release_channel: Option<ServicePostRequestReleasechannel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<ResourceTagsV1>>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<ServicePostRequestTier>,
}

impl ServicePostRequest {
    /// A request with only the required fields set. Prefer this to a struct
    /// literal: it keeps compiling when `deprecated-fields` is enabled.
    pub fn new(
        name: String,
        provider: ServicePostRequestProvider,
        region: ServicePostRequestRegion,
        ip_access_list: Vec<IpAccessListEntry>,
    ) -> Self {
        Self {
            autoscaling_mode: None,
            backup_id: None,
            backup_encryption_config: None,
            byoc_id: None,
            compliance_type: None,
            data_warehouse_id: None,
            data_warehouse_name: None,
            deletion_protection: None,
            enable_core_dumps: None,
            endpoints: None,
            has_transparent_data_encryption: None,
            idle_scaling: None,
            idle_timeout_minutes: None,
            ip_access_list,
            is_readonly: None,
            max_replica_memory_gb: None,
            max_replicas: None,
            #[cfg(feature = "deprecated-fields")]
            max_total_memory_gb: None,
            min_replica_memory_gb: None,
            min_replicas: None,
            #[cfg(feature = "deprecated-fields")]
            min_total_memory_gb: None,
            name,
            num_replicas: None,
            #[cfg(feature = "deprecated-fields")]
            private_endpoint_ids: None,
            private_preview_terms_checked: None,
            profile: None,
            provider,
            region,
            release_channel: None,
            tags: None,
            #[cfg(feature = "deprecated-fields")]
            tier: None,
        }
    }
}

/// `ServicePostResponse` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServicePostResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service: Option<Service>,
}

/// `ServiceQueryAPIEndpoint` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceQueryAPIEndpoint {
    #[serde(rename = "allowedOrigins", skip_serializing_if = "Option::is_none")]
    pub allowed_origins: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "openApiKeys", skip_serializing_if = "Option::is_none")]
    pub open_api_keys: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<QueryEndpointRole>>,
}

/// `ReplicaAwareRouting` from the ClickHouse Cloud API.
///
/// Whether replica aware (sticky) routing is enabled per protocol.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplicaAwareRouting {
    /// When enabled, HTTP clients must send the `X-ClickHouse-Replica-Tag` header.
    #[serde(rename = "httpEnabled", skip_serializing_if = "Option::is_none")]
    pub http_enabled: Option<bool>,
    #[serde(rename = "nativeEnabled", skip_serializing_if = "Option::is_none")]
    pub native_enabled: Option<bool>,
}

/// `ReplicaAwareRoutingPatchRequest` from the ClickHouse Cloud API.
///
/// Provide at least one field; an omitted field is left unchanged.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReplicaAwareRoutingPatchRequest {
    #[serde(rename = "httpEnabled", skip_serializing_if = "Option::is_none")]
    pub http_enabled: Option<bool>,
    #[serde(rename = "nativeEnabled", skip_serializing_if = "Option::is_none")]
    pub native_enabled: Option<bool>,
}

/// `ServiceReplicaScalingPatchRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceReplicaScalingPatchRequest {
    #[serde(rename = "autoscalingMode", skip_serializing_if = "Option::is_none")]
    pub autoscaling_mode: Option<AutoscalingMode>,
    #[serde(rename = "idleScaling", skip_serializing_if = "Option::is_none")]
    pub idle_scaling: Option<bool>,
    #[serde(rename = "idleTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub idle_timeout_minutes: Option<f64>,
    #[serde(rename = "maxReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_replica_memory_gb: Option<f64>,
    #[serde(rename = "maxReplicas", skip_serializing_if = "Option::is_none")]
    pub max_replicas: Option<i64>,
    #[serde(rename = "minReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_replica_memory_gb: Option<f64>,
    #[serde(rename = "minReplicas", skip_serializing_if = "Option::is_none")]
    pub min_replicas: Option<i64>,
    #[serde(rename = "numReplicas", skip_serializing_if = "Option::is_none")]
    pub num_replicas: Option<i64>,
    /// Custom instance profile, such as `v1-highmem-s`; `None` leaves the
    /// current profile unchanged.
    #[serde(rename = "profile", skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

/// `ServiceScalingPatchRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceScalingPatchRequest {
    #[serde(rename = "idleScaling", skip_serializing_if = "Option::is_none")]
    pub idle_scaling: Option<bool>,
    #[serde(rename = "idleTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub idle_timeout_minutes: Option<f64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "maxTotalMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_total_memory_gb: Option<f64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "minTotalMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_total_memory_gb: Option<f64>,
    #[serde(rename = "numReplicas", skip_serializing_if = "Option::is_none")]
    pub num_replicas: Option<i64>,
}

/// `ServiceScalingPatchResponse` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceScalingPatchResponse {
    #[serde(
        rename = "availablePrivateEndpointIds",
        skip_serializing_if = "Option::is_none"
    )]
    pub available_private_endpoint_ids: Option<Vec<String>>,
    #[serde(rename = "autoscalingMode", skip_serializing_if = "Option::is_none")]
    pub autoscaling_mode: Option<AutoscalingMode>,
    #[serde(rename = "byocId", skip_serializing_if = "Option::is_none")]
    pub byoc_id: Option<String>,
    #[serde(rename = "clickhouseVersion", skip_serializing_if = "Option::is_none")]
    pub clickhouse_version: Option<String>,
    #[serde(rename = "complianceType", skip_serializing_if = "Option::is_none")]
    pub compliance_type: Option<ServiceScalingPatchResponseCompliancetype>,
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    #[serde(rename = "currentScaling", skip_serializing_if = "Option::is_none")]
    pub current_scaling: Option<CurrentScaling>,
    #[serde(rename = "dataWarehouseId", skip_serializing_if = "Option::is_none")]
    pub data_warehouse_id: Option<String>,
    /// When true, the service cannot be deleted: the delete endpoint returns
    /// 409 until deletion protection is turned off.
    #[serde(rename = "deletionProtection", skip_serializing_if = "Option::is_none")]
    pub deletion_protection: Option<bool>,
    #[serde(rename = "enableCoreDumps", skip_serializing_if = "Option::is_none")]
    pub enable_core_dumps: Option<bool>,
    #[serde(
        rename = "encryptionAssumedRoleIdentifier",
        skip_serializing_if = "Option::is_none"
    )]
    pub encryption_assumed_role_identifier: Option<String>,
    #[serde(rename = "encryptionKey", skip_serializing_if = "Option::is_none")]
    pub encryption_key: Option<String>,
    #[serde(rename = "encryptionRoleId", skip_serializing_if = "Option::is_none")]
    pub encryption_role_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub endpoints: Option<Vec<ServiceEndpoint>>,
    #[serde(
        rename = "hasTransparentDataEncryption",
        skip_serializing_if = "Option::is_none"
    )]
    pub has_transparent_data_encryption: Option<bool>,
    #[serde(rename = "iamRole", skip_serializing_if = "Option::is_none")]
    pub iam_role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    #[serde(rename = "idleScaling", skip_serializing_if = "Option::is_none")]
    pub idle_scaling: Option<bool>,
    #[serde(rename = "idleTimeoutMinutes", skip_serializing_if = "Option::is_none")]
    pub idle_timeout_minutes: Option<f64>,
    #[serde(rename = "ipAccessList", skip_serializing_if = "Option::is_none")]
    pub ip_access_list: Option<Vec<IpAccessListEntryResponse>>,
    #[serde(rename = "isPrimary", skip_serializing_if = "Option::is_none")]
    pub is_primary: Option<bool>,
    #[serde(rename = "isReadonly", skip_serializing_if = "Option::is_none")]
    pub is_readonly: Option<bool>,
    #[serde(rename = "maxReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_replica_memory_gb: Option<f64>,
    #[serde(rename = "maxReplicas", skip_serializing_if = "Option::is_none")]
    pub max_replicas: Option<i64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "maxTotalMemoryGb", skip_serializing_if = "Option::is_none")]
    pub max_total_memory_gb: Option<f64>,
    /// True if remote MCP clients can reach the service. MCP requests to a
    /// service with this off return 403.
    #[serde(rename = "mcpEnabled", skip_serializing_if = "Option::is_none")]
    pub mcp_enabled: Option<bool>,
    #[serde(rename = "minReplicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_replica_memory_gb: Option<f64>,
    #[serde(rename = "minReplicas", skip_serializing_if = "Option::is_none")]
    pub min_replicas: Option<i64>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(rename = "minTotalMemoryGb", skip_serializing_if = "Option::is_none")]
    pub min_total_memory_gb: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(rename = "numReplicas", skip_serializing_if = "Option::is_none")]
    pub num_replicas: Option<i64>,
    #[serde(rename = "privateEndpointIds", skip_serializing_if = "Option::is_none")]
    pub private_endpoint_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<ServiceScalingPatchResponseProfile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<ServiceScalingPatchResponseProvider>,
    /// True if Query API endpoints can be managed on the service. When false,
    /// requests to create, list, get, update, or delete its Query API
    /// endpoints return 403.
    #[serde(
        rename = "queryEndpointsEnabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub query_endpoints_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<ServiceScalingPatchResponseRegion>,
    #[serde(rename = "releaseChannel", skip_serializing_if = "Option::is_none")]
    pub release_channel: Option<ServiceScalingPatchResponseReleasechannel>,
    #[serde(rename = "replicaMemoryGb", skip_serializing_if = "Option::is_none")]
    pub replica_memory_gb: Option<f64>,
    #[serde(rename = "scalingSchedule", skip_serializing_if = "Option::is_none")]
    pub scaling_schedule: Option<ScalingSchedule>,
    /// The self-serve setting for SQL console JWT sign-in. ClickHouse Cloud can
    /// also enforce JWT sign-in, in which case SQL console uses a JWT even when
    /// this is false.
    #[serde(
        rename = "sqlConsoleJwtAuthEnabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub sql_console_jwt_auth_enabled: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<ServiceScalingPatchResponseState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<ResourceTagsV1Response>>,
    #[cfg(feature = "deprecated-fields")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tier: Option<ServiceScalingPatchResponseTier>,
    /// The Azure Key Vault key used for Transparent Data Encryption on an
    /// Azure service.
    #[serde(
        rename = "transparentDataEncryptionAzureKey",
        skip_serializing_if = "Option::is_none"
    )]
    pub transparent_data_encryption_azure_key: Option<TransparentDataEncryptionAzureKeyResponse>,
    #[serde(
        rename = "transparentDataEncryptionKeyId",
        skip_serializing_if = "Option::is_none"
    )]
    pub transparent_data_encryption_key_id: Option<String>,
    /// When the service last switched to a different Transparent Data
    /// Encryption key; KMS automatic rotation does not update it. Only set
    /// when `has_transparent_data_encryption` is `true`.
    #[serde(
        rename = "dataEncryptionKeyRotatedAt",
        skip_serializing_if = "Option::is_none"
    )]
    pub data_encryption_key_rotated_at: Option<jiff::Timestamp>,
    /// When the default user's password was last reset; `None` until the
    /// first reset after the service is created.
    #[serde(
        rename = "passwordLastResetAt",
        skip_serializing_if = "Option::is_none"
    )]
    pub password_last_reset_at: Option<jiff::Timestamp>,
}

/// `ServiceStatePatchRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceStatePatchRequest {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<ServiceStatePatchRequestCommand>,
}

/// `TransparentDataEncryptionAzureKey` from the ClickHouse Cloud API: the
/// Azure Key Vault key to use for Transparent Data Encryption (request).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransparentDataEncryptionAzureKey {
    /// Name of the key in the Key Vault.
    #[serde(rename = "keyName")]
    pub key_name: String,
    /// ID of the Microsoft Entra tenant that owns the Key Vault.
    #[serde(rename = "keyTenantId")]
    pub key_tenant_id: String,
    /// URI of the Azure Key Vault that holds the key.
    #[serde(rename = "keyVaultUri")]
    pub key_vault_uri: String,
}

/// `TransparentDataEncryptionAzureKey` from the ClickHouse Cloud API, as
/// returned on a service (response).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TransparentDataEncryptionAzureKeyResponse {
    /// Name of the key in the Key Vault.
    #[serde(rename = "keyName", skip_serializing_if = "Option::is_none")]
    pub key_name: Option<String>,
    /// ID of the Microsoft Entra tenant that owns the Key Vault.
    #[serde(rename = "keyTenantId", skip_serializing_if = "Option::is_none")]
    pub key_tenant_id: Option<String>,
    /// URI of the Azure Key Vault that holds the key.
    #[serde(rename = "keyVaultUri", skip_serializing_if = "Option::is_none")]
    pub key_vault_uri: Option<String>,
}

/// `UpgradeWindow` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UpgradeWindow {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<UpgradeWindowDuration>,
    #[serde(rename = "startHourUtc", skip_serializing_if = "Option::is_none")]
    pub start_hour_utc: Option<UpgradeWindowStartHourUtc>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weekday: Option<i64>,
}

/// `UpgradeWindowPutRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UpgradeWindowPutRequest {
    #[serde(rename = "startHourUtc")]
    pub start_hour_utc: UpgradeWindowStartHourUtc,
    pub weekday: i64,
}

/// `UsageCost` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UsageCost {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub costs: Option<Vec<UsageCostRecord>>,
    #[serde(rename = "grandTotalCHC", skip_serializing_if = "Option::is_none")]
    pub grand_total_chc: Option<f64>,
}

/// `UsageCostMetrics` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UsageCostMetrics {
    #[serde(rename = "backupCHC", skip_serializing_if = "Option::is_none")]
    pub backup_chc: Option<f64>,
    #[serde(rename = "computeCHC", skip_serializing_if = "Option::is_none")]
    pub compute_chc: Option<f64>,
    #[serde(rename = "dataTransferCHC", skip_serializing_if = "Option::is_none")]
    pub data_transfer_chc: Option<f64>,
    #[serde(rename = "initialLoadCHC", skip_serializing_if = "Option::is_none")]
    pub initial_load_chc: Option<f64>,
    #[serde(
        rename = "interRegionTier1DataTransferCHC",
        skip_serializing_if = "Option::is_none"
    )]
    pub inter_region_tier1_data_transfer_chc: Option<f64>,
    #[serde(
        rename = "interRegionTier2DataTransferCHC",
        skip_serializing_if = "Option::is_none"
    )]
    pub inter_region_tier2_data_transfer_chc: Option<f64>,
    #[serde(
        rename = "interRegionTier3DataTransferCHC",
        skip_serializing_if = "Option::is_none"
    )]
    pub inter_region_tier3_data_transfer_chc: Option<f64>,
    #[serde(
        rename = "interRegionTier4DataTransferCHC",
        skip_serializing_if = "Option::is_none"
    )]
    pub inter_region_tier4_data_transfer_chc: Option<f64>,
    #[serde(
        rename = "publicDataTransferCHC",
        skip_serializing_if = "Option::is_none"
    )]
    pub public_data_transfer_chc: Option<f64>,
    #[serde(rename = "storageCHC", skip_serializing_if = "Option::is_none")]
    pub storage_chc: Option<f64>,
}

/// `UsageCostRecord` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UsageCostRecord {
    #[serde(rename = "dataWarehouseId", skip_serializing_if = "Option::is_none")]
    pub data_warehouse_id: Option<uuid::Uuid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(rename = "entityId", skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<uuid::Uuid>,
    #[serde(rename = "entityName", skip_serializing_if = "Option::is_none")]
    pub entity_name: Option<String>,
    #[serde(rename = "entityType", skip_serializing_if = "Option::is_none")]
    pub entity_type: Option<UsageCostRecordEntitytype>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<UsageCostMetrics>,
    #[serde(rename = "serviceId", skip_serializing_if = "Option::is_none")]
    pub service_id: Option<uuid::Uuid>,
    #[serde(rename = "totalCHC", skip_serializing_if = "Option::is_none")]
    pub total_chc: Option<f64>,
}

/// `InferenceUsageCost` from the ClickHouse Cloud API (Beta).
///
/// AI inference usage costs of an organization at list price, one record per
/// day, provider and model.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InferenceUsageCost {
    /// Empty when the organization has no usage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub costs: Option<Vec<InferenceUsageCostRecord>>,
    /// Grand total cost in ClickHouse Credits (CHCs).
    #[serde(rename = "grandTotalCHC", skip_serializing_if = "Option::is_none")]
    pub grand_total_chc: Option<f64>,
}

/// `InferenceUsageCostMetric` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InferenceUsageCostMetric {
    /// Name of the metric, such as `input`, `output`, `cache_read` or
    /// `cache_write_5m`. New values can appear, so it stays a string.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric: Option<String>,
    /// Average price per million tokens in CHCs: `total_chc` divided by
    /// `tokens_millions`. Zero when no tokens were used.
    #[serde(
        rename = "pricePerMillionTokensCHC",
        skip_serializing_if = "Option::is_none"
    )]
    pub price_per_million_tokens_chc: Option<f64>,
    /// Number of tokens used, in millions.
    #[serde(rename = "tokensMillions", skip_serializing_if = "Option::is_none")]
    pub tokens_millions: Option<f64>,
    /// Cost of the tokens used in CHCs.
    #[serde(rename = "totalCHC", skip_serializing_if = "Option::is_none")]
    pub total_chc: Option<f64>,
}

/// `InferenceUsageCostRecord` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InferenceUsageCostRecord {
    /// Date of the usage (ISO-8601 date, UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// When `true` the record is immutable; unlocked records may still change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// Usage and cost for each metric that has usage; the costs add up to
    /// `total_chc`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<Vec<InferenceUsageCostMetric>>,
    /// Raw model ID; `model_name` has the display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(rename = "modelName", skip_serializing_if = "Option::is_none")]
    pub model_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Total cost in CHCs for this model on this date.
    #[serde(rename = "totalCHC", skip_serializing_if = "Option::is_none")]
    pub total_chc: Option<f64>,
}

/// `ObservabilityUsageCost` from the ClickHouse Cloud API (Beta).
///
/// Daily, per-service observability (ClickStack) usage costs for an organization.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ObservabilityUsageCost {
    /// Empty when the organization has no usage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub costs: Option<Vec<ObservabilityUsageCostRecord>>,
    /// Grand total cost in ClickHouse Credits (CHCs).
    #[serde(rename = "grandTotalCHC", skip_serializing_if = "Option::is_none")]
    pub grand_total_chc: Option<f64>,
}

/// `ObservabilityUsageCostMetric` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ObservabilityUsageCostMetric {
    /// Signal the usage is for (`logs`, `traces`, `metrics`, `sessionReplays`, etc.).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metric: Option<String>,
    /// Cost of this signal in ClickHouse Credits (CHCs).
    #[serde(rename = "totalCHC", skip_serializing_if = "Option::is_none")]
    pub total_chc: Option<f64>,
    /// Unit `usage` is measured in (e.g. `GB`, `datapointMillions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    /// Average price per unit in CHCs (`total_chc` divided by `usage`; zero when unused).
    #[serde(rename = "unitPriceCHC", skip_serializing_if = "Option::is_none")]
    pub unit_price_chc: Option<f64>,
    /// Amount of usage, measured in `unit`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<f64>,
}

/// `ObservabilityUsageCostRecord` from the ClickHouse Cloud API (Beta).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ObservabilityUsageCostRecord {
    /// Cloud provider (`aws`, `gcp`, `azure`, or future providers).
    #[serde(rename = "cloudProvider", skip_serializing_if = "Option::is_none")]
    pub cloud_provider: Option<String>,
    /// Date of the usage (ISO-8601 date, UTC).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Unique ID of the ClickStack service.
    #[serde(rename = "entityId", skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<String>,
    /// Name of the ClickStack service.
    #[serde(rename = "entityName", skip_serializing_if = "Option::is_none")]
    pub entity_name: Option<String>,
    /// When `true` the record is immutable; unlocked records may still change.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// Usage and cost for each signal that has usage; the costs add up to `total_chc`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<Vec<ObservabilityUsageCostMetric>>,
    /// Total cost in CHCs for this service on this date.
    #[serde(rename = "totalCHC", skip_serializing_if = "Option::is_none")]
    pub total_chc: Option<f64>,
}

/// `ServiceProfile` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ServiceProfile {
    #[serde(rename = "profile", skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(rename = "cpuCores", skip_serializing_if = "Option::is_none")]
    pub cpu_cores: Option<f64>,
    #[serde(rename = "memoryGi", skip_serializing_if = "Option::is_none")]
    pub memory_gi: Option<f64>,
}
