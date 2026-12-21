use super::{ResourceTagsV1, ResourceTagsV1Response};
use serde::{Deserialize, Serialize};

/// Request body for the non-OpenAPI Postgres Query API endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RunPostgresQueryRequest {
    /// SQL statement to run with read-only access.
    pub sql: String,
    /// Database to query; omission uses `postgres`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
}

/// `pgHaType` enum from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgHaType {
    #[serde(rename = "none")]
    #[default]
    None,
    #[serde(rename = "async")]
    Async,
    #[serde(rename = "sync")]
    Sync,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgHaType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => write!(f, "none"),
            Self::Async => write!(f, "async"),
            Self::Sync => write!(f, "sync"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgHaType {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["none", "async", "sync"];
}

/// `pgStandbyCount` enum from the ClickHouse Cloud API: the number of hot
/// standby instances.
///
/// Accepted values and defaults depend on `haType`: `none` takes 0 (default),
/// `async` takes 1 (default), and `sync` takes 1 or 2 (default). When `haType`
/// is updated without a standby count, the default for the new `haType`
/// applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i64", into = "i64")]
#[repr(i64)]
pub enum PgStandbyCount {
    Zero = 0,
    One = 1,
    Two = 2,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(i64),
}

impl From<i64> for PgStandbyCount {
    fn from(value: i64) -> Self {
        match value {
            0 => Self::Zero,
            1 => Self::One,
            2 => Self::Two,
            value => Self::Unknown(value),
        }
    }
}

impl From<PgStandbyCount> for i64 {
    fn from(value: PgStandbyCount) -> Self {
        match value {
            PgStandbyCount::Zero => 0,
            PgStandbyCount::One => 1,
            PgStandbyCount::Two => 2,
            PgStandbyCount::Unknown(value) => value,
        }
    }
}

impl std::fmt::Display for PgStandbyCount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", i64::from(*self))
    }
}

/// `pgProvider` enum from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgProvider {
    #[serde(rename = "aws")]
    #[default]
    Aws,
    #[serde(rename = "gcp")]
    Gcp,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Aws => write!(f, "aws"),
            Self::Gcp => write!(f, "gcp"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgProvider {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["aws", "gcp"];
}

/// Inline enum for `postgresLogsGetList.sort_order`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PostgresLogsGetListSortorder {
    #[serde(rename = "asc")]
    Asc,
    #[serde(rename = "desc")]
    #[default]
    Desc,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PostgresLogsGetListSortorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Asc => write!(f, "asc"),
            Self::Desc => write!(f, "desc"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `postgresLogsGetList.severity`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PostgresLogsGetListSeverity {
    #[serde(rename = "DEBUG")]
    #[default]
    Debug,
    #[serde(rename = "LOG")]
    Log,
    #[serde(rename = "INFO")]
    Info,
    #[serde(rename = "NOTICE")]
    Notice,
    #[serde(rename = "WARNING")]
    Warning,
    #[serde(rename = "ERROR")]
    Error,
    #[serde(rename = "FATAL")]
    Fatal,
    #[serde(rename = "PANIC")]
    Panic,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PostgresLogsGetListSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Debug => write!(f, "DEBUG"),
            Self::Log => write!(f, "LOG"),
            Self::Info => write!(f, "INFO"),
            Self::Notice => write!(f, "NOTICE"),
            Self::Warning => write!(f, "WARNING"),
            Self::Error => write!(f, "ERROR"),
            Self::Fatal => write!(f, "FATAL"),
            Self::Panic => write!(f, "PANIC"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PostgresLogsGetListSeverity {
    pub const VALUES: &'static [&'static str] = &[
        "DEBUG", "LOG", "INFO", "NOTICE", "WARNING", "ERROR", "FATAL", "PANIC",
    ];
}

/// Inline enum for `slowQueryPatternsGetList.sort_by`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum SlowQueryPatternsGetListSortby {
    #[serde(rename = "total_duration")]
    #[default]
    Total_duration,
    #[serde(rename = "avg_duration")]
    Avg_duration,
    #[serde(rename = "call_count")]
    Call_count,
    #[serde(rename = "total_blks_read")]
    Total_blks_read,
    #[serde(rename = "total_cpu_time")]
    Total_cpu_time,
    #[serde(rename = "error_count")]
    Error_count,
    #[serde(rename = "max_duration")]
    Max_duration,
    #[serde(rename = "p50_duration")]
    P50_duration,
    #[serde(rename = "p95_duration")]
    P95_duration,
    #[serde(rename = "p99_duration")]
    P99_duration,
    #[serde(rename = "total_rows")]
    Total_rows,
    #[serde(rename = "total_shared_blks_hit")]
    Total_shared_blks_hit,
    #[serde(rename = "total_wal_bytes")]
    Total_wal_bytes,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for SlowQueryPatternsGetListSortby {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Total_duration => write!(f, "total_duration"),
            Self::Avg_duration => write!(f, "avg_duration"),
            Self::Call_count => write!(f, "call_count"),
            Self::Total_blks_read => write!(f, "total_blks_read"),
            Self::Total_cpu_time => write!(f, "total_cpu_time"),
            Self::Error_count => write!(f, "error_count"),
            Self::Max_duration => write!(f, "max_duration"),
            Self::P50_duration => write!(f, "p50_duration"),
            Self::P95_duration => write!(f, "p95_duration"),
            Self::P99_duration => write!(f, "p99_duration"),
            Self::Total_rows => write!(f, "total_rows"),
            Self::Total_shared_blks_hit => write!(f, "total_shared_blks_hit"),
            Self::Total_wal_bytes => write!(f, "total_wal_bytes"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl SlowQueryPatternsGetListSortby {
    pub const VALUES: &'static [&'static str] = &[
        "total_duration",
        "avg_duration",
        "call_count",
        "total_blks_read",
        "total_cpu_time",
        "error_count",
        "max_duration",
        "p50_duration",
        "p95_duration",
        "p99_duration",
        "total_rows",
        "total_shared_blks_hit",
        "total_wal_bytes",
    ];
}

/// Inline enum for `slowQueryPatternsGetList.sort_order`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum SlowQueryPatternsGetListSortorder {
    #[serde(rename = "asc")]
    Asc,
    #[serde(rename = "desc")]
    #[default]
    Desc,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for SlowQueryPatternsGetListSortorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Asc => write!(f, "asc"),
            Self::Desc => write!(f, "desc"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl SlowQueryPatternsGetListSortorder {
    pub const VALUES: &'static [&'static str] = &["asc", "desc"];
}

/// `pgSize` enum from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgSize {
    #[serde(rename = "c6gd.large")]
    #[default]
    C6gd_large,
    #[serde(rename = "c6gd.xlarge")]
    C6gd_xlarge,
    #[serde(rename = "c6gd.2xlarge")]
    C6gd_2xlarge,
    #[serde(rename = "c6gd.4xlarge")]
    C6gd_4xlarge,
    #[serde(rename = "c6gd.8xlarge")]
    C6gd_8xlarge,
    #[serde(rename = "c6gd.16xlarge")]
    C6gd_16xlarge,
    #[serde(rename = "i7i.large")]
    I7i_large,
    #[serde(rename = "i7i.xlarge")]
    I7i_xlarge,
    #[serde(rename = "i7i.2xlarge")]
    I7i_2xlarge,
    #[serde(rename = "i7i.4xlarge")]
    I7i_4xlarge,
    #[serde(rename = "i7i.8xlarge")]
    I7i_8xlarge,
    #[serde(rename = "i7i.12xlarge")]
    I7i_12xlarge,
    #[serde(rename = "i7i.16xlarge")]
    I7i_16xlarge,
    #[serde(rename = "i7i.24xlarge")]
    I7i_24xlarge,
    #[serde(rename = "i7ie.large")]
    I7ie_large,
    #[serde(rename = "i7ie.xlarge")]
    I7ie_xlarge,
    #[serde(rename = "i7ie.2xlarge")]
    I7ie_2xlarge,
    #[serde(rename = "i7ie.3xlarge")]
    I7ie_3xlarge,
    #[serde(rename = "i7ie.6xlarge")]
    I7ie_6xlarge,
    #[serde(rename = "i7ie.12xlarge")]
    I7ie_12xlarge,
    #[serde(rename = "i7ie.18xlarge")]
    I7ie_18xlarge,
    #[serde(rename = "i7ie.24xlarge")]
    I7ie_24xlarge,
    #[serde(rename = "i8g.large")]
    I8g_large,
    #[serde(rename = "i8g.xlarge")]
    I8g_xlarge,
    #[serde(rename = "i8g.2xlarge")]
    I8g_2xlarge,
    #[serde(rename = "i8g.4xlarge")]
    I8g_4xlarge,
    #[serde(rename = "i8g.8xlarge")]
    I8g_8xlarge,
    #[serde(rename = "i8g.16xlarge")]
    I8g_16xlarge,
    #[serde(rename = "i8g.24xlarge")]
    I8g_24xlarge,
    #[serde(rename = "i8ge.large")]
    I8ge_large,
    #[serde(rename = "i8ge.xlarge")]
    I8ge_xlarge,
    #[serde(rename = "i8ge.2xlarge")]
    I8ge_2xlarge,
    #[serde(rename = "i8ge.3xlarge")]
    I8ge_3xlarge,
    #[serde(rename = "i8ge.6xlarge")]
    I8ge_6xlarge,
    #[serde(rename = "i8ge.12xlarge")]
    I8ge_12xlarge,
    #[serde(rename = "i8ge.18xlarge")]
    I8ge_18xlarge,
    #[serde(rename = "i8ge.24xlarge")]
    I8ge_24xlarge,
    #[serde(rename = "m6gd.large")]
    M6gd_large,
    #[serde(rename = "m6gd.xlarge")]
    M6gd_xlarge,
    #[serde(rename = "m6gd.2xlarge")]
    M6gd_2xlarge,
    #[serde(rename = "m6gd.4xlarge")]
    M6gd_4xlarge,
    #[serde(rename = "m6gd.8xlarge")]
    M6gd_8xlarge,
    #[serde(rename = "m6gd.16xlarge")]
    M6gd_16xlarge,
    #[serde(rename = "m6id.large")]
    M6id_large,
    #[serde(rename = "m6id.xlarge")]
    M6id_xlarge,
    #[serde(rename = "m6id.2xlarge")]
    M6id_2xlarge,
    #[serde(rename = "m6id.4xlarge")]
    M6id_4xlarge,
    #[serde(rename = "m6id.8xlarge")]
    M6id_8xlarge,
    #[serde(rename = "m6id.16xlarge")]
    M6id_16xlarge,
    #[serde(rename = "m8gd.large")]
    M8gd_large,
    #[serde(rename = "m8gd.xlarge")]
    M8gd_xlarge,
    #[serde(rename = "m8gd.2xlarge")]
    M8gd_2xlarge,
    #[serde(rename = "m8gd.4xlarge")]
    M8gd_4xlarge,
    #[serde(rename = "m8gd.8xlarge")]
    M8gd_8xlarge,
    #[serde(rename = "m8gd.16xlarge")]
    M8gd_16xlarge,
    #[serde(rename = "r6gd.medium")]
    R6gd_medium,
    #[serde(rename = "r6gd.large")]
    R6gd_large,
    #[serde(rename = "r6gd.xlarge")]
    R6gd_xlarge,
    #[serde(rename = "r6gd.2xlarge")]
    R6gd_2xlarge,
    #[serde(rename = "r6gd.4xlarge")]
    R6gd_4xlarge,
    #[serde(rename = "r6gd.8xlarge")]
    R6gd_8xlarge,
    #[serde(rename = "r6gd.12xlarge")]
    R6gd_12xlarge,
    #[serde(rename = "r6gd.16xlarge")]
    R6gd_16xlarge,
    #[serde(rename = "r6id.large")]
    R6id_large,
    #[serde(rename = "r6id.xlarge")]
    R6id_xlarge,
    #[serde(rename = "r6id.2xlarge")]
    R6id_2xlarge,
    #[serde(rename = "r6id.4xlarge")]
    R6id_4xlarge,
    #[serde(rename = "r6id.8xlarge")]
    R6id_8xlarge,
    #[serde(rename = "r6id.12xlarge")]
    R6id_12xlarge,
    #[serde(rename = "r6id.16xlarge")]
    R6id_16xlarge,
    #[serde(rename = "r6id.24xlarge")]
    R6id_24xlarge,
    #[serde(rename = "r6id.32xlarge")]
    R6id_32xlarge,
    #[serde(rename = "r8gd.medium")]
    R8gd_medium,
    #[serde(rename = "r8gd.large")]
    R8gd_large,
    #[serde(rename = "r8gd.xlarge")]
    R8gd_xlarge,
    #[serde(rename = "r8gd.2xlarge")]
    R8gd_2xlarge,
    #[serde(rename = "r8gd.4xlarge")]
    R8gd_4xlarge,
    #[serde(rename = "r8gd.8xlarge")]
    R8gd_8xlarge,
    #[serde(rename = "r8gd.12xlarge")]
    R8gd_12xlarge,
    #[serde(rename = "r8gd.16xlarge")]
    R8gd_16xlarge,
    #[serde(rename = "r8gd.24xlarge")]
    R8gd_24xlarge,
    #[serde(rename = "r8gd.48xlarge")]
    R8gd_48xlarge,
    #[serde(rename = "c4a-highmem-lssd-4")]
    C4a_highmem_lssd_4,
    #[serde(rename = "c4a-highmem-lssd-8")]
    C4a_highmem_lssd_8,
    #[serde(rename = "c4a-highmem-lssd-16")]
    C4a_highmem_lssd_16,
    #[serde(rename = "c4a-highmem-lssd-32")]
    C4a_highmem_lssd_32,
    #[serde(rename = "c4a-highmem-lssd-48")]
    C4a_highmem_lssd_48,
    #[serde(rename = "c4a-highmem-lssd-64")]
    C4a_highmem_lssd_64,
    #[serde(rename = "c4a-highmem-lssd-72")]
    C4a_highmem_lssd_72,
    #[serde(rename = "c4a-standard-lssd-4")]
    C4a_standard_lssd_4,
    #[serde(rename = "c4a-standard-lssd-8")]
    C4a_standard_lssd_8,
    #[serde(rename = "c4a-standard-lssd-16")]
    C4a_standard_lssd_16,
    #[serde(rename = "c4a-standard-lssd-32")]
    C4a_standard_lssd_32,
    #[serde(rename = "c4a-standard-lssd-48")]
    C4a_standard_lssd_48,
    #[serde(rename = "c4a-standard-lssd-64")]
    C4a_standard_lssd_64,
    #[serde(rename = "c4a-standard-lssd-72")]
    C4a_standard_lssd_72,
    #[serde(rename = "c4-highmem-lssd-4")]
    C4_highmem_lssd_4,
    #[serde(rename = "c4-highmem-lssd-8")]
    C4_highmem_lssd_8,
    #[serde(rename = "c4-highmem-lssd-16")]
    C4_highmem_lssd_16,
    #[serde(rename = "c4-highmem-lssd-24")]
    C4_highmem_lssd_24,
    #[serde(rename = "c4-highmem-lssd-32")]
    C4_highmem_lssd_32,
    #[serde(rename = "c4-highmem-lssd-48")]
    C4_highmem_lssd_48,
    #[serde(rename = "c4-highmem-lssd-96")]
    C4_highmem_lssd_96,
    #[serde(rename = "c4-highmem-lssd-144")]
    C4_highmem_lssd_144,
    #[serde(rename = "c4-highmem-lssd-192")]
    C4_highmem_lssd_192,
    #[serde(rename = "c4-highmem-lssd-288")]
    C4_highmem_lssd_288,
    #[serde(rename = "c4-standard-lssd-4")]
    C4_standard_lssd_4,
    #[serde(rename = "c4-standard-lssd-8")]
    C4_standard_lssd_8,
    #[serde(rename = "c4-standard-lssd-16")]
    C4_standard_lssd_16,
    #[serde(rename = "c4-standard-lssd-24")]
    C4_standard_lssd_24,
    #[serde(rename = "c4-standard-lssd-32")]
    C4_standard_lssd_32,
    #[serde(rename = "c4-standard-lssd-48")]
    C4_standard_lssd_48,
    #[serde(rename = "c4-standard-lssd-96")]
    C4_standard_lssd_96,
    #[serde(rename = "c4-standard-lssd-144")]
    C4_standard_lssd_144,
    #[serde(rename = "c4-standard-lssd-192")]
    C4_standard_lssd_192,
    #[serde(rename = "c4-standard-lssd-288")]
    C4_standard_lssd_288,
    #[serde(rename = "c4d-highmem-lssd-8")]
    C4d_highmem_lssd_8,
    #[serde(rename = "c4d-highmem-lssd-16")]
    C4d_highmem_lssd_16,
    #[serde(rename = "c4d-highmem-lssd-32")]
    C4d_highmem_lssd_32,
    #[serde(rename = "c4d-highmem-lssd-48")]
    C4d_highmem_lssd_48,
    #[serde(rename = "c4d-highmem-lssd-64")]
    C4d_highmem_lssd_64,
    #[serde(rename = "c4d-highmem-lssd-96")]
    C4d_highmem_lssd_96,
    #[serde(rename = "c4d-highmem-lssd-192")]
    C4d_highmem_lssd_192,
    #[serde(rename = "c4d-highmem-lssd-384")]
    C4d_highmem_lssd_384,
    #[serde(rename = "c4d-standard-lssd-8")]
    C4d_standard_lssd_8,
    #[serde(rename = "c4d-standard-lssd-16")]
    C4d_standard_lssd_16,
    #[serde(rename = "c4d-standard-lssd-32")]
    C4d_standard_lssd_32,
    #[serde(rename = "c4d-standard-lssd-48")]
    C4d_standard_lssd_48,
    #[serde(rename = "c4d-standard-lssd-64")]
    C4d_standard_lssd_64,
    #[serde(rename = "c4d-standard-lssd-96")]
    C4d_standard_lssd_96,
    #[serde(rename = "c4d-standard-lssd-192")]
    C4d_standard_lssd_192,
    #[serde(rename = "c4d-standard-lssd-384")]
    C4d_standard_lssd_384,
    #[serde(rename = "c3-standard-lssd-4")]
    C3_standard_lssd_4,
    #[serde(rename = "c3-standard-lssd-8")]
    C3_standard_lssd_8,
    #[serde(rename = "c3-standard-lssd-22")]
    C3_standard_lssd_22,
    #[serde(rename = "c3-standard-lssd-44")]
    C3_standard_lssd_44,
    #[serde(rename = "c3-standard-lssd-88")]
    C3_standard_lssd_88,
    #[serde(rename = "c3-standard-lssd-176")]
    C3_standard_lssd_176,
    #[serde(rename = "c3d-highmem-lssd-8")]
    C3d_highmem_lssd_8,
    #[serde(rename = "c3d-highmem-lssd-16")]
    C3d_highmem_lssd_16,
    #[serde(rename = "c3d-highmem-lssd-30")]
    C3d_highmem_lssd_30,
    #[serde(rename = "c3d-highmem-lssd-60")]
    C3d_highmem_lssd_60,
    #[serde(rename = "c3d-highmem-lssd-90")]
    C3d_highmem_lssd_90,
    #[serde(rename = "c3d-highmem-lssd-180")]
    C3d_highmem_lssd_180,
    #[serde(rename = "c3d-highmem-lssd-360")]
    C3d_highmem_lssd_360,
    #[serde(rename = "c3d-standard-lssd-8")]
    C3d_standard_lssd_8,
    #[serde(rename = "c3d-standard-lssd-16")]
    C3d_standard_lssd_16,
    #[serde(rename = "c3d-standard-lssd-30")]
    C3d_standard_lssd_30,
    #[serde(rename = "c3d-standard-lssd-60")]
    C3d_standard_lssd_60,
    #[serde(rename = "c3d-standard-lssd-90")]
    C3d_standard_lssd_90,
    #[serde(rename = "c3d-standard-lssd-180")]
    C3d_standard_lssd_180,
    #[serde(rename = "c3d-standard-lssd-360")]
    C3d_standard_lssd_360,
    #[serde(rename = "z3-highmem-highlssd-8")]
    Z3_highmem_highlssd_8,
    #[serde(rename = "z3-highmem-highlssd-16")]
    Z3_highmem_highlssd_16,
    #[serde(rename = "z3-highmem-highlssd-22")]
    Z3_highmem_highlssd_22,
    #[serde(rename = "z3-highmem-highlssd-32")]
    Z3_highmem_highlssd_32,
    #[serde(rename = "z3-highmem-highlssd-44")]
    Z3_highmem_highlssd_44,
    #[serde(rename = "z3-highmem-highlssd-88")]
    Z3_highmem_highlssd_88,
    #[serde(rename = "z3-highmem-standardlssd-14")]
    Z3_highmem_standardlssd_14,
    #[serde(rename = "z3-highmem-standardlssd-22")]
    Z3_highmem_standardlssd_22,
    #[serde(rename = "z3-highmem-standardlssd-44")]
    Z3_highmem_standardlssd_44,
    #[serde(rename = "z3-highmem-standardlssd-88")]
    Z3_highmem_standardlssd_88,
    #[serde(rename = "z3-highmem-standardlssd-176")]
    Z3_highmem_standardlssd_176,
    #[serde(rename = "n2-highmem-2xlssd-4")]
    N2_highmem_2xlssd_4,
    #[serde(rename = "n2-highmem-2xlssd-8")]
    N2_highmem_2xlssd_8,
    #[serde(rename = "n2-highmem-2xlssd-16")]
    N2_highmem_2xlssd_16,
    #[serde(rename = "n2-highmem-2xlssd-32")]
    N2_highmem_2xlssd_32,
    #[serde(rename = "n2-highmem-2xlssd-48")]
    N2_highmem_2xlssd_48,
    #[serde(rename = "n2-highmem-2xlssd-64")]
    N2_highmem_2xlssd_64,
    #[serde(rename = "n2-highmem-2xlssd-96")]
    N2_highmem_2xlssd_96,
    #[serde(rename = "n2-standard-2xlssd-4")]
    N2_standard_2xlssd_4,
    #[serde(rename = "n2-standard-2xlssd-8")]
    N2_standard_2xlssd_8,
    #[serde(rename = "n2-standard-2xlssd-16")]
    N2_standard_2xlssd_16,
    #[serde(rename = "n2-standard-2xlssd-32")]
    N2_standard_2xlssd_32,
    #[serde(rename = "n2-standard-2xlssd-48")]
    N2_standard_2xlssd_48,
    #[serde(rename = "n2-standard-2xlssd-64")]
    N2_standard_2xlssd_64,
    #[serde(rename = "n2-standard-2xlssd-96")]
    N2_standard_2xlssd_96,
    #[serde(rename = "n2-highmem-4xlssd-2")]
    N2_highmem_4xlssd_2,
    #[serde(rename = "n2-highmem-4xlssd-4")]
    N2_highmem_4xlssd_4,
    #[serde(rename = "n2-highmem-4xlssd-8")]
    N2_highmem_4xlssd_8,
    #[serde(rename = "n2-highmem-4xlssd-16")]
    N2_highmem_4xlssd_16,
    #[serde(rename = "n2-highmem-4xlssd-32")]
    N2_highmem_4xlssd_32,
    #[serde(rename = "n2-highmem-4xlssd-48")]
    N2_highmem_4xlssd_48,
    #[serde(rename = "n2-highmem-8xlssd-2")]
    N2_highmem_8xlssd_2,
    #[serde(rename = "n2-highmem-8xlssd-4")]
    N2_highmem_8xlssd_4,
    #[serde(rename = "n2-highmem-8xlssd-8")]
    N2_highmem_8xlssd_8,
    #[serde(rename = "n2-highmem-8xlssd-16")]
    N2_highmem_8xlssd_16,
    #[serde(rename = "n2-highmem-8xlssd-32")]
    N2_highmem_8xlssd_32,
    #[serde(rename = "n2-highmem-16xlssd-2")]
    N2_highmem_16xlssd_2,
    #[serde(rename = "n2-highmem-16xlssd-4")]
    N2_highmem_16xlssd_4,
    #[serde(rename = "n2-highmem-16xlssd-8")]
    N2_highmem_16xlssd_8,
    #[serde(rename = "n2-highmem-16xlssd-16")]
    N2_highmem_16xlssd_16,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::C6gd_large => write!(f, "c6gd.large"),
            Self::C6gd_xlarge => write!(f, "c6gd.xlarge"),
            Self::C6gd_2xlarge => write!(f, "c6gd.2xlarge"),
            Self::C6gd_4xlarge => write!(f, "c6gd.4xlarge"),
            Self::C6gd_8xlarge => write!(f, "c6gd.8xlarge"),
            Self::C6gd_16xlarge => write!(f, "c6gd.16xlarge"),
            Self::I7i_large => write!(f, "i7i.large"),
            Self::I7i_xlarge => write!(f, "i7i.xlarge"),
            Self::I7i_2xlarge => write!(f, "i7i.2xlarge"),
            Self::I7i_4xlarge => write!(f, "i7i.4xlarge"),
            Self::I7i_8xlarge => write!(f, "i7i.8xlarge"),
            Self::I7i_12xlarge => write!(f, "i7i.12xlarge"),
            Self::I7i_16xlarge => write!(f, "i7i.16xlarge"),
            Self::I7i_24xlarge => write!(f, "i7i.24xlarge"),
            Self::I7ie_large => write!(f, "i7ie.large"),
            Self::I7ie_xlarge => write!(f, "i7ie.xlarge"),
            Self::I7ie_2xlarge => write!(f, "i7ie.2xlarge"),
            Self::I7ie_3xlarge => write!(f, "i7ie.3xlarge"),
            Self::I7ie_6xlarge => write!(f, "i7ie.6xlarge"),
            Self::I7ie_12xlarge => write!(f, "i7ie.12xlarge"),
            Self::I7ie_18xlarge => write!(f, "i7ie.18xlarge"),
            Self::I7ie_24xlarge => write!(f, "i7ie.24xlarge"),
            Self::I8g_large => write!(f, "i8g.large"),
            Self::I8g_xlarge => write!(f, "i8g.xlarge"),
            Self::I8g_2xlarge => write!(f, "i8g.2xlarge"),
            Self::I8g_4xlarge => write!(f, "i8g.4xlarge"),
            Self::I8g_8xlarge => write!(f, "i8g.8xlarge"),
            Self::I8g_16xlarge => write!(f, "i8g.16xlarge"),
            Self::I8g_24xlarge => write!(f, "i8g.24xlarge"),
            Self::I8ge_large => write!(f, "i8ge.large"),
            Self::I8ge_xlarge => write!(f, "i8ge.xlarge"),
            Self::I8ge_2xlarge => write!(f, "i8ge.2xlarge"),
            Self::I8ge_3xlarge => write!(f, "i8ge.3xlarge"),
            Self::I8ge_6xlarge => write!(f, "i8ge.6xlarge"),
            Self::I8ge_12xlarge => write!(f, "i8ge.12xlarge"),
            Self::I8ge_18xlarge => write!(f, "i8ge.18xlarge"),
            Self::I8ge_24xlarge => write!(f, "i8ge.24xlarge"),
            Self::M6gd_large => write!(f, "m6gd.large"),
            Self::M6gd_xlarge => write!(f, "m6gd.xlarge"),
            Self::M6gd_2xlarge => write!(f, "m6gd.2xlarge"),
            Self::M6gd_4xlarge => write!(f, "m6gd.4xlarge"),
            Self::M6gd_8xlarge => write!(f, "m6gd.8xlarge"),
            Self::M6gd_16xlarge => write!(f, "m6gd.16xlarge"),
            Self::M6id_large => write!(f, "m6id.large"),
            Self::M6id_xlarge => write!(f, "m6id.xlarge"),
            Self::M6id_2xlarge => write!(f, "m6id.2xlarge"),
            Self::M6id_4xlarge => write!(f, "m6id.4xlarge"),
            Self::M6id_8xlarge => write!(f, "m6id.8xlarge"),
            Self::M6id_16xlarge => write!(f, "m6id.16xlarge"),
            Self::M8gd_large => write!(f, "m8gd.large"),
            Self::M8gd_xlarge => write!(f, "m8gd.xlarge"),
            Self::M8gd_2xlarge => write!(f, "m8gd.2xlarge"),
            Self::M8gd_4xlarge => write!(f, "m8gd.4xlarge"),
            Self::M8gd_8xlarge => write!(f, "m8gd.8xlarge"),
            Self::M8gd_16xlarge => write!(f, "m8gd.16xlarge"),
            Self::R6gd_medium => write!(f, "r6gd.medium"),
            Self::R6gd_large => write!(f, "r6gd.large"),
            Self::R6gd_xlarge => write!(f, "r6gd.xlarge"),
            Self::R6gd_2xlarge => write!(f, "r6gd.2xlarge"),
            Self::R6gd_4xlarge => write!(f, "r6gd.4xlarge"),
            Self::R6gd_8xlarge => write!(f, "r6gd.8xlarge"),
            Self::R6gd_12xlarge => write!(f, "r6gd.12xlarge"),
            Self::R6gd_16xlarge => write!(f, "r6gd.16xlarge"),
            Self::R6id_large => write!(f, "r6id.large"),
            Self::R6id_xlarge => write!(f, "r6id.xlarge"),
            Self::R6id_2xlarge => write!(f, "r6id.2xlarge"),
            Self::R6id_4xlarge => write!(f, "r6id.4xlarge"),
            Self::R6id_8xlarge => write!(f, "r6id.8xlarge"),
            Self::R6id_12xlarge => write!(f, "r6id.12xlarge"),
            Self::R6id_16xlarge => write!(f, "r6id.16xlarge"),
            Self::R6id_24xlarge => write!(f, "r6id.24xlarge"),
            Self::R6id_32xlarge => write!(f, "r6id.32xlarge"),
            Self::R8gd_medium => write!(f, "r8gd.medium"),
            Self::R8gd_large => write!(f, "r8gd.large"),
            Self::R8gd_xlarge => write!(f, "r8gd.xlarge"),
            Self::R8gd_2xlarge => write!(f, "r8gd.2xlarge"),
            Self::R8gd_4xlarge => write!(f, "r8gd.4xlarge"),
            Self::R8gd_8xlarge => write!(f, "r8gd.8xlarge"),
            Self::R8gd_12xlarge => write!(f, "r8gd.12xlarge"),
            Self::R8gd_16xlarge => write!(f, "r8gd.16xlarge"),
            Self::R8gd_24xlarge => write!(f, "r8gd.24xlarge"),
            Self::R8gd_48xlarge => write!(f, "r8gd.48xlarge"),
            Self::C4a_highmem_lssd_4 => write!(f, "c4a-highmem-lssd-4"),
            Self::C4a_highmem_lssd_8 => write!(f, "c4a-highmem-lssd-8"),
            Self::C4a_highmem_lssd_16 => write!(f, "c4a-highmem-lssd-16"),
            Self::C4a_highmem_lssd_32 => write!(f, "c4a-highmem-lssd-32"),
            Self::C4a_highmem_lssd_48 => write!(f, "c4a-highmem-lssd-48"),
            Self::C4a_highmem_lssd_64 => write!(f, "c4a-highmem-lssd-64"),
            Self::C4a_highmem_lssd_72 => write!(f, "c4a-highmem-lssd-72"),
            Self::C4a_standard_lssd_4 => write!(f, "c4a-standard-lssd-4"),
            Self::C4a_standard_lssd_8 => write!(f, "c4a-standard-lssd-8"),
            Self::C4a_standard_lssd_16 => write!(f, "c4a-standard-lssd-16"),
            Self::C4a_standard_lssd_32 => write!(f, "c4a-standard-lssd-32"),
            Self::C4a_standard_lssd_48 => write!(f, "c4a-standard-lssd-48"),
            Self::C4a_standard_lssd_64 => write!(f, "c4a-standard-lssd-64"),
            Self::C4a_standard_lssd_72 => write!(f, "c4a-standard-lssd-72"),
            Self::C4_highmem_lssd_4 => write!(f, "c4-highmem-lssd-4"),
            Self::C4_highmem_lssd_8 => write!(f, "c4-highmem-lssd-8"),
            Self::C4_highmem_lssd_16 => write!(f, "c4-highmem-lssd-16"),
            Self::C4_highmem_lssd_24 => write!(f, "c4-highmem-lssd-24"),
            Self::C4_highmem_lssd_32 => write!(f, "c4-highmem-lssd-32"),
            Self::C4_highmem_lssd_48 => write!(f, "c4-highmem-lssd-48"),
            Self::C4_highmem_lssd_96 => write!(f, "c4-highmem-lssd-96"),
            Self::C4_highmem_lssd_144 => write!(f, "c4-highmem-lssd-144"),
            Self::C4_highmem_lssd_192 => write!(f, "c4-highmem-lssd-192"),
            Self::C4_highmem_lssd_288 => write!(f, "c4-highmem-lssd-288"),
            Self::C4_standard_lssd_4 => write!(f, "c4-standard-lssd-4"),
            Self::C4_standard_lssd_8 => write!(f, "c4-standard-lssd-8"),
            Self::C4_standard_lssd_16 => write!(f, "c4-standard-lssd-16"),
            Self::C4_standard_lssd_24 => write!(f, "c4-standard-lssd-24"),
            Self::C4_standard_lssd_32 => write!(f, "c4-standard-lssd-32"),
            Self::C4_standard_lssd_48 => write!(f, "c4-standard-lssd-48"),
            Self::C4_standard_lssd_96 => write!(f, "c4-standard-lssd-96"),
            Self::C4_standard_lssd_144 => write!(f, "c4-standard-lssd-144"),
            Self::C4_standard_lssd_192 => write!(f, "c4-standard-lssd-192"),
            Self::C4_standard_lssd_288 => write!(f, "c4-standard-lssd-288"),
            Self::C4d_highmem_lssd_8 => write!(f, "c4d-highmem-lssd-8"),
            Self::C4d_highmem_lssd_16 => write!(f, "c4d-highmem-lssd-16"),
            Self::C4d_highmem_lssd_32 => write!(f, "c4d-highmem-lssd-32"),
            Self::C4d_highmem_lssd_48 => write!(f, "c4d-highmem-lssd-48"),
            Self::C4d_highmem_lssd_64 => write!(f, "c4d-highmem-lssd-64"),
            Self::C4d_highmem_lssd_96 => write!(f, "c4d-highmem-lssd-96"),
            Self::C4d_highmem_lssd_192 => write!(f, "c4d-highmem-lssd-192"),
            Self::C4d_highmem_lssd_384 => write!(f, "c4d-highmem-lssd-384"),
            Self::C4d_standard_lssd_8 => write!(f, "c4d-standard-lssd-8"),
            Self::C4d_standard_lssd_16 => write!(f, "c4d-standard-lssd-16"),
            Self::C4d_standard_lssd_32 => write!(f, "c4d-standard-lssd-32"),
            Self::C4d_standard_lssd_48 => write!(f, "c4d-standard-lssd-48"),
            Self::C4d_standard_lssd_64 => write!(f, "c4d-standard-lssd-64"),
            Self::C4d_standard_lssd_96 => write!(f, "c4d-standard-lssd-96"),
            Self::C4d_standard_lssd_192 => write!(f, "c4d-standard-lssd-192"),
            Self::C4d_standard_lssd_384 => write!(f, "c4d-standard-lssd-384"),
            Self::C3_standard_lssd_4 => write!(f, "c3-standard-lssd-4"),
            Self::C3_standard_lssd_8 => write!(f, "c3-standard-lssd-8"),
            Self::C3_standard_lssd_22 => write!(f, "c3-standard-lssd-22"),
            Self::C3_standard_lssd_44 => write!(f, "c3-standard-lssd-44"),
            Self::C3_standard_lssd_88 => write!(f, "c3-standard-lssd-88"),
            Self::C3_standard_lssd_176 => write!(f, "c3-standard-lssd-176"),
            Self::C3d_highmem_lssd_8 => write!(f, "c3d-highmem-lssd-8"),
            Self::C3d_highmem_lssd_16 => write!(f, "c3d-highmem-lssd-16"),
            Self::C3d_highmem_lssd_30 => write!(f, "c3d-highmem-lssd-30"),
            Self::C3d_highmem_lssd_60 => write!(f, "c3d-highmem-lssd-60"),
            Self::C3d_highmem_lssd_90 => write!(f, "c3d-highmem-lssd-90"),
            Self::C3d_highmem_lssd_180 => write!(f, "c3d-highmem-lssd-180"),
            Self::C3d_highmem_lssd_360 => write!(f, "c3d-highmem-lssd-360"),
            Self::C3d_standard_lssd_8 => write!(f, "c3d-standard-lssd-8"),
            Self::C3d_standard_lssd_16 => write!(f, "c3d-standard-lssd-16"),
            Self::C3d_standard_lssd_30 => write!(f, "c3d-standard-lssd-30"),
            Self::C3d_standard_lssd_60 => write!(f, "c3d-standard-lssd-60"),
            Self::C3d_standard_lssd_90 => write!(f, "c3d-standard-lssd-90"),
            Self::C3d_standard_lssd_180 => write!(f, "c3d-standard-lssd-180"),
            Self::C3d_standard_lssd_360 => write!(f, "c3d-standard-lssd-360"),
            Self::Z3_highmem_highlssd_8 => write!(f, "z3-highmem-highlssd-8"),
            Self::Z3_highmem_highlssd_16 => write!(f, "z3-highmem-highlssd-16"),
            Self::Z3_highmem_highlssd_22 => write!(f, "z3-highmem-highlssd-22"),
            Self::Z3_highmem_highlssd_32 => write!(f, "z3-highmem-highlssd-32"),
            Self::Z3_highmem_highlssd_44 => write!(f, "z3-highmem-highlssd-44"),
            Self::Z3_highmem_highlssd_88 => write!(f, "z3-highmem-highlssd-88"),
            Self::Z3_highmem_standardlssd_14 => write!(f, "z3-highmem-standardlssd-14"),
            Self::Z3_highmem_standardlssd_22 => write!(f, "z3-highmem-standardlssd-22"),
            Self::Z3_highmem_standardlssd_44 => write!(f, "z3-highmem-standardlssd-44"),
            Self::Z3_highmem_standardlssd_88 => write!(f, "z3-highmem-standardlssd-88"),
            Self::Z3_highmem_standardlssd_176 => write!(f, "z3-highmem-standardlssd-176"),
            Self::N2_highmem_2xlssd_4 => write!(f, "n2-highmem-2xlssd-4"),
            Self::N2_highmem_2xlssd_8 => write!(f, "n2-highmem-2xlssd-8"),
            Self::N2_highmem_2xlssd_16 => write!(f, "n2-highmem-2xlssd-16"),
            Self::N2_highmem_2xlssd_32 => write!(f, "n2-highmem-2xlssd-32"),
            Self::N2_highmem_2xlssd_48 => write!(f, "n2-highmem-2xlssd-48"),
            Self::N2_highmem_2xlssd_64 => write!(f, "n2-highmem-2xlssd-64"),
            Self::N2_highmem_2xlssd_96 => write!(f, "n2-highmem-2xlssd-96"),
            Self::N2_standard_2xlssd_4 => write!(f, "n2-standard-2xlssd-4"),
            Self::N2_standard_2xlssd_8 => write!(f, "n2-standard-2xlssd-8"),
            Self::N2_standard_2xlssd_16 => write!(f, "n2-standard-2xlssd-16"),
            Self::N2_standard_2xlssd_32 => write!(f, "n2-standard-2xlssd-32"),
            Self::N2_standard_2xlssd_48 => write!(f, "n2-standard-2xlssd-48"),
            Self::N2_standard_2xlssd_64 => write!(f, "n2-standard-2xlssd-64"),
            Self::N2_standard_2xlssd_96 => write!(f, "n2-standard-2xlssd-96"),
            Self::N2_highmem_4xlssd_2 => write!(f, "n2-highmem-4xlssd-2"),
            Self::N2_highmem_4xlssd_4 => write!(f, "n2-highmem-4xlssd-4"),
            Self::N2_highmem_4xlssd_8 => write!(f, "n2-highmem-4xlssd-8"),
            Self::N2_highmem_4xlssd_16 => write!(f, "n2-highmem-4xlssd-16"),
            Self::N2_highmem_4xlssd_32 => write!(f, "n2-highmem-4xlssd-32"),
            Self::N2_highmem_4xlssd_48 => write!(f, "n2-highmem-4xlssd-48"),
            Self::N2_highmem_8xlssd_2 => write!(f, "n2-highmem-8xlssd-2"),
            Self::N2_highmem_8xlssd_4 => write!(f, "n2-highmem-8xlssd-4"),
            Self::N2_highmem_8xlssd_8 => write!(f, "n2-highmem-8xlssd-8"),
            Self::N2_highmem_8xlssd_16 => write!(f, "n2-highmem-8xlssd-16"),
            Self::N2_highmem_8xlssd_32 => write!(f, "n2-highmem-8xlssd-32"),
            Self::N2_highmem_16xlssd_2 => write!(f, "n2-highmem-16xlssd-2"),
            Self::N2_highmem_16xlssd_4 => write!(f, "n2-highmem-16xlssd-4"),
            Self::N2_highmem_16xlssd_8 => write!(f, "n2-highmem-16xlssd-8"),
            Self::N2_highmem_16xlssd_16 => write!(f, "n2-highmem-16xlssd-16"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// `pgStateProperty` enum from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgStateProperty {
    #[serde(rename = "creating")]
    #[default]
    Creating,
    #[serde(rename = "restarting")]
    Restarting,
    #[serde(rename = "running")]
    Running,
    #[serde(rename = "replaying_wal")]
    Replaying_wal,
    #[serde(rename = "restoring_backup")]
    Restoring_backup,
    #[serde(rename = "finalizing_restore")]
    Finalizing_restore,
    #[serde(rename = "unavailable")]
    Unavailable,
    #[serde(rename = "stopped")]
    Stopped,
    #[serde(rename = "deleting")]
    Deleting,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgStateProperty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Creating => write!(f, "creating"),
            Self::Restarting => write!(f, "restarting"),
            Self::Running => write!(f, "running"),
            Self::Replaying_wal => write!(f, "replaying_wal"),
            Self::Restoring_backup => write!(f, "restoring_backup"),
            Self::Finalizing_restore => write!(f, "finalizing_restore"),
            Self::Unavailable => write!(f, "unavailable"),
            Self::Stopped => write!(f, "stopped"),
            Self::Deleting => write!(f, "deleting"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// `pgVersion` enum from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgVersion {
    #[serde(rename = "19")]
    _19,
    #[serde(rename = "18")]
    #[default]
    _18,
    #[serde(rename = "17")]
    _17,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::_19 => write!(f, "19"),
            Self::_18 => write!(f, "18"),
            Self::_17 => write!(f, "17"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgVersion {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["19", "18", "17"];
}

/// Inline enum for `PostgresServiceSetState.command`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PostgresServiceSetStateCommand {
    #[serde(rename = "restart")]
    Restart,
    #[serde(rename = "promote")]
    Promote,
    #[serde(rename = "switchover")]
    Switchover,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PostgresServiceSetStateCommand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Restart => write!(f, "restart"),
            Self::Promote => write!(f, "promote"),
            Self::Switchover => write!(f, "switchover"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

/// Inline enum for `pgConfig.default_transaction_isolation`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgConfigDefaultTransactionIsolation {
    #[serde(rename = "read committed")]
    #[default]
    Read_committed,
    #[serde(rename = "repeatable read")]
    Repeatable_read,
    #[serde(rename = "serializable")]
    Serializable,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgConfigDefaultTransactionIsolation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Read_committed => write!(f, "read committed"),
            Self::Repeatable_read => write!(f, "repeatable read"),
            Self::Serializable => write!(f, "serializable"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgConfigDefaultTransactionIsolation {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] =
        &["read committed", "repeatable read", "serializable"];
}

/// Inline enum for `pgConfig.ssl_min_protocol_version`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgConfigSslMinProtocolVersion {
    #[serde(rename = "TLSv1")]
    #[default]
    TlsV1,
    #[serde(rename = "TLSv1.1")]
    TlsV1_1,
    #[serde(rename = "TLSv1.2")]
    TlsV1_2,
    #[serde(rename = "TLSv1.3")]
    TlsV1_3,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgConfigSslMinProtocolVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TlsV1 => write!(f, "TLSv1"),
            Self::TlsV1_1 => write!(f, "TLSv1.1"),
            Self::TlsV1_2 => write!(f, "TLSv1.2"),
            Self::TlsV1_3 => write!(f, "TLSv1.3"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgConfigSslMinProtocolVersion {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["TLSv1", "TLSv1.1", "TLSv1.2", "TLSv1.3"];
}

/// Inline enum for `pgConfig.wal_compression`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgConfigWalCompression {
    #[serde(rename = "off")]
    #[default]
    Off,
    #[serde(rename = "on")]
    On,
    #[serde(rename = "lz4")]
    Lz4,
    #[serde(rename = "zstd")]
    Zstd,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgConfigWalCompression {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Off => write!(f, "off"),
            Self::On => write!(f, "on"),
            Self::Lz4 => write!(f, "lz4"),
            Self::Zstd => write!(f, "zstd"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgConfigWalCompression {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["off", "on", "lz4", "zstd"];
}

/// Inline enum for `pgConfig.default_toast_compression`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgConfigDefaultToastCompression {
    #[serde(rename = "pglz")]
    #[default]
    Pglz,
    #[serde(rename = "lz4")]
    Lz4,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgConfigDefaultToastCompression {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Pglz => write!(f, "pglz"),
            Self::Lz4 => write!(f, "lz4"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgConfigDefaultToastCompression {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["pglz", "lz4"];
}

/// Inline enum for `pgConfig.enable_parallel_hash`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgConfigEnableParallelHash {
    #[serde(rename = "on")]
    #[default]
    On,
    #[serde(rename = "off")]
    Off,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgConfigEnableParallelHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::On => write!(f, "on"),
            Self::Off => write!(f, "off"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgConfigEnableParallelHash {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["on", "off"];
}

/// Inline enum for `pgConfig.io_method`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgConfigIoMethod {
    #[serde(rename = "sync")]
    #[default]
    Sync,
    #[serde(rename = "worker")]
    Worker,
    #[serde(rename = "io_uring")]
    Io_uring,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgConfigIoMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Sync => write!(f, "sync"),
            Self::Worker => write!(f, "worker"),
            Self::Io_uring => write!(f, "io_uring"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgConfigIoMethod {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["sync", "worker", "io_uring"];
}

/// Inline enum for `pgConfig.log_lock_waits`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub enum PgConfigLogLockWaits {
    #[serde(rename = "on")]
    #[default]
    On,
    #[serde(rename = "off")]
    Off,
    /// Catch-all for unknown or newly-added values.
    #[serde(untagged)]
    Unknown(String),
}

impl std::fmt::Display for PgConfigLogLockWaits {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::On => write!(f, "on"),
            Self::Off => write!(f, "off"),
            Self::Unknown(s) => write!(f, "{s}"),
        }
    }
}

impl PgConfigLogLockWaits {
    /// Wire values accepted by the API, excluding the catch-all.
    pub const VALUES: &'static [&'static str] = &["on", "off"];
}

/// Type alias for `pgCreatedAtProperty`.
pub type PgCreatedAtProperty = jiff::Timestamp;

/// Type alias for `pgDeletionProtectionProperty`.
pub type PgDeletionProtectionProperty = bool;

/// Type alias for `pgIdProperty`.
pub type PgIdProperty = uuid::Uuid;

/// Type alias for `pgIsPrimaryProperty`.
pub type PgIsPrimaryProperty = bool;

/// Type alias for `pgNameProperty`.
pub type PgNameProperty = String;

/// Type alias for `pgPassword`.
pub type PgPassword = String;

/// Type alias for `pgPitrRestoreTargetProperty`.
pub type PgPitrRestoreTargetProperty = jiff::Timestamp;

/// Type alias for `pgRegion`.
pub type PgRegion = String;

/// Type alias for `pgStorageSize`.
pub type PgStorageSize = i64;

/// `PostgresServiceMcpEnabled` from the ClickHouse Cloud API: `true` if
/// remote MCP clients can reach the service. MCP requests to a service with
/// this off are refused with 403. A read replica reports its primary's value
/// and cannot be changed itself.
pub type PostgresServiceMcpEnabled = bool;

/// Type alias for `pgTags`.
pub type PgTags = Vec<ResourceTagsV1>;

/// Type alias for `pgTags` in response position, over
/// [`ResourceTagsV1Response`].
pub type PgTagsResponse = Vec<ResourceTagsV1Response>;

/// `BasePostgresService` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BasePostgresService {
    #[serde(rename = "haType")]
    pub ha_type: PgHaType,
    pub name: PgNameProperty,
    #[serde(rename = "postgresVersion")]
    pub postgres_version: PgVersion,
    pub provider: PgProvider,
    pub region: PgRegion,
    pub size: PgSize,
    /// Number of hot standby instances; see [`PgStandbyCount`] for the values
    /// each `haType` accepts.
    #[serde(rename = "standbyCount")]
    pub standby_count: PgStandbyCount,
    pub tags: PgTags,
}

/// `PostgresService` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresService {
    #[serde(rename = "connectionString", skip_serializing_if = "Option::is_none")]
    pub connection_string: Option<String>,
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<PgCreatedAtProperty>,
    /// When `true`, the service cannot be deleted until deletion protection is
    /// turned off. Only available for organizations with deletion protection
    /// enabled.
    #[serde(rename = "deletionProtection", skip_serializing_if = "Option::is_none")]
    pub deletion_protection: Option<PgDeletionProtectionProperty>,
    /// Earliest point in time the service can be restored to with
    /// `postgres_instance_restore`. Only present for a primary service once its
    /// first backup has completed.
    #[serde(
        rename = "earliestRestoreTime",
        skip_serializing_if = "Option::is_none"
    )]
    pub earliest_restore_time: Option<jiff::Timestamp>,
    #[serde(rename = "haType", skip_serializing_if = "Option::is_none")]
    pub ha_type: Option<PgHaType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<PgIdProperty>,
    /// IPv4 access rules shown in the console; IPv6 rules are not included.
    /// Returned when reading or configuring access, omitted from other service
    /// updates.
    #[serde(rename = "ipAccessList", skip_serializing_if = "Option::is_none")]
    pub ip_access_list: Option<Vec<PostgresIpAccessListEntryResponse>>,
    #[serde(rename = "isPrimary", skip_serializing_if = "Option::is_none")]
    pub is_primary: Option<PgIsPrimaryProperty>,
    /// Whether remote MCP clients can reach the service.
    #[serde(rename = "mcpEnabled", skip_serializing_if = "Option::is_none")]
    pub mcp_enabled: Option<PostgresServiceMcpEnabled>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<PgNameProperty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(rename = "postgresVersion", skip_serializing_if = "Option::is_none")]
    pub postgres_version: Option<PgVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<PgProvider>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<PgRegion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<PgSize>,
    /// Number of hot standby instances; see [`PgStandbyCount`] for the values
    /// each `haType` accepts.
    #[serde(rename = "standbyCount", skip_serializing_if = "Option::is_none")]
    pub standby_count: Option<PgStandbyCount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<PgStateProperty>,
    #[serde(rename = "storageSize", skip_serializing_if = "Option::is_none")]
    pub storage_size: Option<PgStorageSize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<PgTagsResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
}

/// `PostgresIpAccessListEntry` from the ClickHouse Cloud API: one IPv4 TCP
/// access rule of a Postgres service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresIpAccessListEntry {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Rule ID returned by the service. Set it to edit an existing rule; leave it
    /// `None` to create one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Port or inclusive range from 1 to 65535: `"5432"` for Postgres, `"6432"`
    /// for PgBouncer, or a range such as `"5432..6432"`.
    #[serde(rename = "portRange")]
    pub port_range: String,
    /// IPv4 address or CIDR allowed to connect.
    pub source: String,
}

/// `PostgresIpAccessListEntry` from the ClickHouse Cloud API, in response
/// position.
///
/// Response variant of [`PostgresIpAccessListEntry`]: every field is
/// `Option<T>`, so a field the API drops or sends as `null` deserializes to
/// `None` instead of failing. Writing a fetched rule back to the API goes
/// through `TryFrom<PostgresIpAccessListEntryResponse>` (see
/// [`crate::convert`]).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresIpAccessListEntryResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Rule ID assigned by the service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(rename = "portRange", skip_serializing_if = "Option::is_none")]
    pub port_range: Option<String>,
    /// IPv4 address or CIDR allowed to connect, as a canonical CIDR.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// `PostgresIpAccessListPatch` from the ClickHouse Cloud API: changes to a
/// Postgres service's access rules.
///
/// The API applies `remove` before `add`. Updates can partially succeed, so
/// read the current list before retrying. Both lists are sent, like
/// [`crate::models::IpAccessListPatch`]; leave the side you do not need
/// empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresIpAccessListPatch {
    /// Rules to create (no `id`) or edit (the returned `id`).
    pub add: Vec<PostgresIpAccessListEntry>,
    /// Rules to remove by their returned IDs.
    pub remove: Vec<PostgresIpAccessListRuleReference>,
}

/// `PostgresIpAccessListRuleReference` from the ClickHouse Cloud API: an
/// existing access rule, by the ID the service returned for it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresIpAccessListRuleReference {
    pub id: String,
}

/// `PostgresServiceListItem` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresServiceListItem {
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<PgCreatedAtProperty>,
    /// When `true`, the service cannot be deleted until deletion protection is
    /// turned off. Only available for organizations with deletion protection
    /// enabled.
    #[serde(rename = "deletionProtection", skip_serializing_if = "Option::is_none")]
    pub deletion_protection: Option<PgDeletionProtectionProperty>,
    #[serde(rename = "haType", skip_serializing_if = "Option::is_none")]
    pub ha_type: Option<PgHaType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<PgIdProperty>,
    #[serde(rename = "isPrimary", skip_serializing_if = "Option::is_none")]
    pub is_primary: Option<PgIsPrimaryProperty>,
    /// Whether remote MCP clients can reach the service.
    #[serde(rename = "mcpEnabled", skip_serializing_if = "Option::is_none")]
    pub mcp_enabled: Option<PostgresServiceMcpEnabled>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<PgNameProperty>,
    #[serde(rename = "postgresVersion", skip_serializing_if = "Option::is_none")]
    pub postgres_version: Option<PgVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<PgProvider>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<PgRegion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<PgSize>,
    /// Number of hot standby instances; see [`PgStandbyCount`] for the values
    /// each `haType` accepts.
    #[serde(rename = "standbyCount", skip_serializing_if = "Option::is_none")]
    pub standby_count: Option<PgStandbyCount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<PgStateProperty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<PgTagsResponse>,
}

/// `PostgresServicePasswordResource` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresServicePasswordResource {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// `PostgresServicePatchRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresServicePatchRequest {
    /// `Some(true)` blocks deletion until it is turned off again with
    /// `Some(false)`. Only available for organizations with deletion
    /// protection enabled.
    #[serde(rename = "deletionProtection", skip_serializing_if = "Option::is_none")]
    pub deletion_protection: Option<PgDeletionProtectionProperty>,
    #[serde(rename = "haType", skip_serializing_if = "Option::is_none")]
    pub ha_type: Option<PgHaType>,
    /// Access-rule changes: removals by ID, then additions and edits.
    #[serde(rename = "ipAccessList", skip_serializing_if = "Option::is_none")]
    pub ip_access_list: Option<PostgresIpAccessListPatch>,
    /// `Some(true)` lets remote MCP clients reach the service; `Some(false)`
    /// refuses them. Cannot be set on a read replica.
    #[serde(rename = "mcpEnabled", skip_serializing_if = "Option::is_none")]
    pub mcp_enabled: Option<PostgresServiceMcpEnabled>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<PgNameProperty>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<PgSize>,
    /// Number of hot standby instances; see [`PgStandbyCount`] for the values
    /// each `haType` accepts.
    #[serde(rename = "standbyCount", skip_serializing_if = "Option::is_none")]
    pub standby_count: Option<PgStandbyCount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<PgTags>,
}

/// `PostgresServicePostRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresServicePostRequest {
    #[serde(rename = "haType", skip_serializing_if = "Option::is_none")]
    pub ha_type: Option<PgHaType>,
    /// IPv4 TCP access rules to apply at creation. `None` omits the field, which
    /// allows all IPv4 and IPv6 addresses on Postgres (5432) and PgBouncer
    /// (6432); `Some(vec![])` is sent as `[]` and blocks public access. When
    /// provided, only these rules are allowed, so include a rule for each port.
    #[serde(rename = "ipAccessList", skip_serializing_if = "Option::is_none")]
    pub ip_access_list: Option<Vec<PostgresIpAccessListEntry>>,
    pub name: PgNameProperty,
    #[serde(rename = "pgBouncerConfig", skip_serializing_if = "Option::is_none")]
    pub pg_bouncer_config: Option<PgBouncerConfig>,
    #[serde(rename = "pgConfig", skip_serializing_if = "Option::is_none")]
    pub pg_config: Option<PgConfig>,
    #[serde(rename = "postgresVersion", skip_serializing_if = "Option::is_none")]
    pub postgres_version: Option<PgVersion>,
    pub provider: PgProvider,
    pub region: PgRegion,
    pub size: PgSize,
    /// Number of hot standby instances; see [`PgStandbyCount`] for the values
    /// each `haType` accepts.
    #[serde(rename = "standbyCount", skip_serializing_if = "Option::is_none")]
    pub standby_count: Option<PgStandbyCount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<PgTags>,
}

/// `PostgresServiceReadReplicaRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresServiceReadReplicaRequest {
    pub name: PgNameProperty,
    #[serde(rename = "pgBouncerConfig", skip_serializing_if = "Option::is_none")]
    pub pg_bouncer_config: Option<PgBouncerConfig>,
    #[serde(rename = "pgConfig", skip_serializing_if = "Option::is_none")]
    pub pg_config: Option<PgConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<PgTags>,
}

/// `PostgresServiceRestoreRequest` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresServiceRestoreRequest {
    pub name: PgNameProperty,
    #[serde(rename = "pgBouncerConfig", skip_serializing_if = "Option::is_none")]
    pub pg_bouncer_config: Option<PgBouncerConfig>,
    #[serde(rename = "pgConfig", skip_serializing_if = "Option::is_none")]
    pub pg_config: Option<PgConfig>,
    #[serde(rename = "restoreTarget")]
    pub restore_target: PgPitrRestoreTargetProperty,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<PgTags>,
}

/// `PostgresServiceSetPassword` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresServiceSetPassword {
    pub password: PgPassword,
}

/// `PostgresServiceSetState` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresServiceSetState {
    pub command: PostgresServiceSetStateCommand,
}

/// `PostgresLogEntry` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresLogEntry {
    #[serde(rename = "timestamp", skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<jiff::Timestamp>,
    #[serde(rename = "severity", skip_serializing_if = "Option::is_none")]
    pub severity: Option<String>,
    #[serde(rename = "body", skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

/// `PostgresMetricDataPoint` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresMetricDataPoint {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
}

/// `PostgresMetricSeries` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresMetricSeries {
    #[serde(rename = "dataPoints", skip_serializing_if = "Option::is_none")]
    pub data_points: Option<Vec<PostgresMetricDataPoint>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `PostgresMetric` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresMetric {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<Vec<PostgresMetricSeries>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// `PostgresMetrics` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresMetrics {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metrics: Option<Vec<PostgresMetric>>,
}

/// `PostgresQueryExecution` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresQueryExecution {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(rename = "cpuSysTimeUs", skip_serializing_if = "Option::is_none")]
    pub cpu_sys_time_us: Option<i64>,
    #[serde(rename = "cpuUserTimeUs", skip_serializing_if = "Option::is_none")]
    pub cpu_user_time_us: Option<i64>,
    #[serde(rename = "dbName", skip_serializing_if = "Option::is_none")]
    pub db_name: Option<String>,
    #[serde(rename = "dbOperation", skip_serializing_if = "Option::is_none")]
    pub db_operation: Option<String>,
    #[serde(rename = "dbUser", skip_serializing_if = "Option::is_none")]
    pub db_user: Option<String>,
    #[serde(rename = "durationUs", skip_serializing_if = "Option::is_none")]
    pub duration_us: Option<f64>,
    #[serde(rename = "errElevel", skip_serializing_if = "Option::is_none")]
    pub err_elevel: Option<i64>,
    #[serde(rename = "errMessage", skip_serializing_if = "Option::is_none")]
    pub err_message: Option<String>,
    #[serde(rename = "errSqlstate", skip_serializing_if = "Option::is_none")]
    pub err_sqlstate: Option<String>,
    #[serde(rename = "jitDeformTimeUs", skip_serializing_if = "Option::is_none")]
    pub jit_deform_time_us: Option<i64>,
    #[serde(rename = "jitEmissionTimeUs", skip_serializing_if = "Option::is_none")]
    pub jit_emission_time_us: Option<i64>,
    #[serde(rename = "jitFunctions", skip_serializing_if = "Option::is_none")]
    pub jit_functions: Option<i64>,
    #[serde(
        rename = "jitGenerationTimeUs",
        skip_serializing_if = "Option::is_none"
    )]
    pub jit_generation_time_us: Option<i64>,
    #[serde(rename = "jitInliningTimeUs", skip_serializing_if = "Option::is_none")]
    pub jit_inlining_time_us: Option<i64>,
    #[serde(
        rename = "jitOptimizationTimeUs",
        skip_serializing_if = "Option::is_none"
    )]
    pub jit_optimization_time_us: Option<i64>,
    #[serde(rename = "localBlksDirtied", skip_serializing_if = "Option::is_none")]
    pub local_blks_dirtied: Option<i64>,
    #[serde(rename = "localBlksHit", skip_serializing_if = "Option::is_none")]
    pub local_blks_hit: Option<i64>,
    #[serde(rename = "localBlksRead", skip_serializing_if = "Option::is_none")]
    pub local_blks_read: Option<i64>,
    #[serde(rename = "localBlksWritten", skip_serializing_if = "Option::is_none")]
    pub local_blks_written: Option<i64>,
    #[serde(
        rename = "parallelWorkersLaunched",
        skip_serializing_if = "Option::is_none"
    )]
    pub parallel_workers_launched: Option<i64>,
    #[serde(
        rename = "parallelWorkersPlanned",
        skip_serializing_if = "Option::is_none"
    )]
    pub parallel_workers_planned: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<String>,
    #[serde(rename = "queryId", skip_serializing_if = "Option::is_none")]
    pub query_id: Option<String>,
    #[serde(rename = "queryText", skip_serializing_if = "Option::is_none")]
    pub query_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rows: Option<i64>,
    #[serde(rename = "serverRole", skip_serializing_if = "Option::is_none")]
    pub server_role: Option<String>,
    #[serde(
        rename = "sharedBlkReadTimeUs",
        skip_serializing_if = "Option::is_none"
    )]
    pub shared_blk_read_time_us: Option<i64>,
    #[serde(
        rename = "sharedBlkWriteTimeUs",
        skip_serializing_if = "Option::is_none"
    )]
    pub shared_blk_write_time_us: Option<i64>,
    #[serde(rename = "sharedBlksDirtied", skip_serializing_if = "Option::is_none")]
    pub shared_blks_dirtied: Option<i64>,
    #[serde(rename = "sharedBlksHit", skip_serializing_if = "Option::is_none")]
    pub shared_blks_hit: Option<i64>,
    #[serde(rename = "sharedBlksRead", skip_serializing_if = "Option::is_none")]
    pub shared_blks_read: Option<i64>,
    #[serde(rename = "sharedBlksWritten", skip_serializing_if = "Option::is_none")]
    pub shared_blks_written: Option<i64>,
    #[serde(rename = "spanId", skip_serializing_if = "Option::is_none")]
    pub span_id: Option<String>,
    #[serde(rename = "tempBlkReadTimeUs", skip_serializing_if = "Option::is_none")]
    pub temp_blk_read_time_us: Option<i64>,
    #[serde(rename = "tempBlkWriteTimeUs", skip_serializing_if = "Option::is_none")]
    pub temp_blk_write_time_us: Option<i64>,
    #[serde(rename = "tempBlksRead", skip_serializing_if = "Option::is_none")]
    pub temp_blks_read: Option<i64>,
    #[serde(rename = "tempBlksWritten", skip_serializing_if = "Option::is_none")]
    pub temp_blks_written: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timestamp: Option<String>,
    #[serde(rename = "traceId", skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    #[serde(rename = "walBytes", skip_serializing_if = "Option::is_none")]
    pub wal_bytes: Option<i64>,
    #[serde(rename = "walFpi", skip_serializing_if = "Option::is_none")]
    pub wal_fpi: Option<i64>,
    #[serde(rename = "walRecords", skip_serializing_if = "Option::is_none")]
    pub wal_records: Option<i64>,
}

/// `PostgresSlowQueryPattern` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresSlowQueryPattern {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(rename = "avgDurationUs", skip_serializing_if = "Option::is_none")]
    pub avg_duration_us: Option<f64>,
    #[serde(rename = "callCount", skip_serializing_if = "Option::is_none")]
    pub call_count: Option<i64>,
    #[serde(rename = "dbName", skip_serializing_if = "Option::is_none")]
    pub db_name: Option<String>,
    #[serde(rename = "dbOperation", skip_serializing_if = "Option::is_none")]
    pub db_operation: Option<String>,
    #[serde(rename = "dbUser", skip_serializing_if = "Option::is_none")]
    pub db_user: Option<String>,
    #[serde(rename = "errorCount", skip_serializing_if = "Option::is_none")]
    pub error_count: Option<i64>,
    #[serde(rename = "maxDurationUs", skip_serializing_if = "Option::is_none")]
    pub max_duration_us: Option<f64>,
    #[serde(rename = "p50DurationUs", skip_serializing_if = "Option::is_none")]
    pub p50_duration_us: Option<f64>,
    #[serde(rename = "p95DurationUs", skip_serializing_if = "Option::is_none")]
    pub p95_duration_us: Option<f64>,
    #[serde(rename = "p99DurationUs", skip_serializing_if = "Option::is_none")]
    pub p99_duration_us: Option<f64>,
    #[serde(rename = "queryId", skip_serializing_if = "Option::is_none")]
    pub query_id: Option<String>,
    #[serde(rename = "queryText", skip_serializing_if = "Option::is_none")]
    pub query_text: Option<String>,
    #[serde(rename = "totalCpuTimeUs", skip_serializing_if = "Option::is_none")]
    pub total_cpu_time_us: Option<i64>,
    #[serde(rename = "totalDurationUs", skip_serializing_if = "Option::is_none")]
    pub total_duration_us: Option<f64>,
    #[serde(rename = "totalRows", skip_serializing_if = "Option::is_none")]
    pub total_rows: Option<i64>,
    #[serde(rename = "totalSharedBlksHit", skip_serializing_if = "Option::is_none")]
    pub total_shared_blks_hit: Option<i64>,
    #[serde(
        rename = "totalSharedBlksRead",
        skip_serializing_if = "Option::is_none"
    )]
    pub total_shared_blks_read: Option<i64>,
    #[serde(rename = "totalWalBytes", skip_serializing_if = "Option::is_none")]
    pub total_wal_bytes: Option<i64>,
}

/// `PostgresSlowQueryPatternDetail` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresSlowQueryPatternDetail {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aggregate: Option<PostgresSlowQueryPattern>,
    #[serde(rename = "recentExecutions", skip_serializing_if = "Option::is_none")]
    pub recent_executions: Option<Vec<PostgresQueryExecution>>,
}

/// `PostgresBlockingQuery` from the ClickHouse Cloud API: one waiting query
/// grouped with one direct blocker.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes as `None`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresBlockingQuery {
    /// Non-empty `application_name` values of the waiting sessions (up to 10).
    #[serde(rename = "blockedApps", skip_serializing_if = "Option::is_none")]
    pub blocked_apps: Option<Vec<String>>,
    /// Lock mode requested by the waiting session at the latest sample, such as `ShareLock`.
    #[serde(rename = "blockedMode", skip_serializing_if = "Option::is_none")]
    pub blocked_mode: Option<String>,
    /// Process IDs of the waiting sessions, most recently seen first (up to 10).
    #[serde(rename = "blockedPids", skip_serializing_if = "Option::is_none")]
    pub blocked_pids: Option<Vec<i64>>,
    /// Normalized text of the waiting statement from Query Insights. Empty when no
    /// text is available.
    #[serde(rename = "blockedQuery", skip_serializing_if = "Option::is_none")]
    pub blocked_query: Option<String>,
    /// Query ID of the waiting statement, as in slow query patterns. Empty when
    /// Postgres had none yet; the group is then a single waiting session.
    #[serde(rename = "blockedQueryId", skip_serializing_if = "Option::is_none")]
    pub blocked_query_id: Option<String>,
    /// Database users of the waiting sessions (up to 10).
    #[serde(rename = "blockedUsers", skip_serializing_if = "Option::is_none")]
    pub blocked_users: Option<Vec<String>>,
    /// Non-empty `application_name` values of the blocking sessions (up to 10).
    #[serde(rename = "blockingApps", skip_serializing_if = "Option::is_none")]
    pub blocking_apps: Option<Vec<String>>,
    /// Database of the blocking session. Empty for a prepared transaction.
    #[serde(rename = "blockingDatabase", skip_serializing_if = "Option::is_none")]
    pub blocking_database: Option<String>,
    /// True when the blocker is a session the service uses internally, such as for
    /// monitoring or replication. Its query text is not returned.
    #[serde(rename = "blockingInternal", skip_serializing_if = "Option::is_none")]
    pub blocking_internal: Option<bool>,
    /// Process IDs of the blocking sessions, most recently seen first (up to 10).
    /// A prepared transaction reports 0.
    #[serde(rename = "blockingPids", skip_serializing_if = "Option::is_none")]
    pub blocking_pids: Option<Vec<i64>>,
    /// True when the blocker is a prepared transaction, which has no session.
    #[serde(rename = "blockingPrepared", skip_serializing_if = "Option::is_none")]
    pub blocking_prepared: Option<bool>,
    /// Normalized text of the blocking statement from Query Insights. Empty when
    /// no text is available.
    #[serde(rename = "blockingQuery", skip_serializing_if = "Option::is_none")]
    pub blocking_query: Option<String>,
    /// Query ID of the blocking statement. Empty when the blocker had none; the
    /// group is then a single blocking session.
    #[serde(rename = "blockingQueryId", skip_serializing_if = "Option::is_none")]
    pub blocking_query_id: Option<String>,
    /// True when the blocker was itself waiting on a lock in at least one sample.
    #[serde(
        rename = "blockingSeenWaiting",
        skip_serializing_if = "Option::is_none"
    )]
    pub blocking_seen_waiting: Option<bool>,
    /// Database users of the blocking sessions (up to 10).
    #[serde(rename = "blockingUsers", skip_serializing_if = "Option::is_none")]
    pub blocking_users: Option<Vec<String>>,
    /// Database of the waiting sessions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    /// Time of the latest sample.
    #[serde(rename = "lastSeen", skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<jiff::Timestamp>,
    /// Postgres backend type of the blocker at the latest sample, such as
    /// `client backend` or `autovacuum worker`.
    #[serde(
        rename = "latestBlockingBackendType",
        skip_serializing_if = "Option::is_none"
    )]
    pub latest_blocking_backend_type: Option<String>,
    /// State of the blocking session at the latest sample, such as `active` or
    /// `idle in transaction`.
    #[serde(
        rename = "latestBlockingState",
        skip_serializing_if = "Option::is_none"
    )]
    pub latest_blocking_state: Option<String>,
    /// Age of the blocking transaction at the latest sample, in seconds. `None`
    /// when not reported, as for a prepared transaction.
    #[serde(
        rename = "latestBlockingXactSeconds",
        skip_serializing_if = "Option::is_none"
    )]
    pub latest_blocking_xact_seconds: Option<f64>,
    /// Postgres lock type waited on at the latest sample, such as `relation`,
    /// `tuple`, `transactionid` or `advisory`.
    #[serde(rename = "lockType", skip_serializing_if = "Option::is_none")]
    pub lock_type: Option<String>,
    /// Longest observed wait of a waiting session, in seconds. `None` when no
    /// sample reported how long the session had waited.
    #[serde(rename = "longestWaitSeconds", skip_serializing_if = "Option::is_none")]
    pub longest_wait_seconds: Option<f64>,
    /// Number of samples in which the group was seen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub samples: Option<i64>,
    /// Number of distinct waiting sessions in the group.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sessions: Option<i64>,
}

/// PgBouncer configuration parameters, with string values as required by the API.
///
/// Keys are open-ended: newly supported PgBouncer parameters are preserved.
pub type PgBouncerConfig = std::collections::BTreeMap<String, String>;

/// PgBouncer configuration returned by the API.
///
/// Parent response fields are optional, preserving missing and null sections.
/// Present map entries retain their wire string values for lossless write-back.
pub type PgBouncerConfigResponse = PgBouncerConfig;

/// `pgConfig` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PgConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_analyze_scale_factor: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_analyze_threshold: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_freeze_max_age: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_max_parallel_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_max_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_naptime: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_cost_delay: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_cost_limit: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_insert_scale_factor: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_insert_threshold: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_scale_factor: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_threshold: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_work_mem: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bgwriter_delay: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bgwriter_flush_after: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bgwriter_lru_maxpages: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bgwriter_lru_multiplier: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_toast_compression: Option<PgConfigDefaultToastCompression>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_transaction_isolation: Option<PgConfigDefaultTransactionIsolation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_cache_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_io_concurrency: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_parallel_hash: Option<PgConfigEnableParallelHash>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash_mem_multiplier: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_in_transaction_session_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_session_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_max_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_method: Option<PgConfigIoMethod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_min_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_lock_waits: Option<PgConfigLogLockWaits>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_min_duration_statement: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_parameter_max_length: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_temp_files: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logical_decoding_work_mem: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maintenance_io_concurrency: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maintenance_work_mem: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_connections: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_logical_replication_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_parallel_maintenance_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_parallel_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_parallel_workers_per_gather: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_repack_replication_slots: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_replication_slots: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_slot_wal_keep_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_sync_workers_per_subscription: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_wal_senders: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_wal_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_worker_processes: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_wal_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub random_page_cost: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_memory_percent: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssl_min_protocol_version: Option<PgConfigSslMinProtocolVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statement_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_buffers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_activity_query_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transaction_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vacuum_cost_delay: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wal_buffers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wal_compression: Option<PgConfigWalCompression>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wal_keep_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wal_sender_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_mem: Option<serde_json::Value>,
}

/// `pgConfig` from the ClickHouse Cloud API, in response position.
///
/// Response variant of [`PgConfig`]: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PgConfigResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_analyze_scale_factor: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_analyze_threshold: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_freeze_max_age: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_max_parallel_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_max_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_naptime: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_cost_delay: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_cost_limit: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_insert_scale_factor: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_insert_threshold: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_scale_factor: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_vacuum_threshold: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub autovacuum_work_mem: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bgwriter_delay: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bgwriter_flush_after: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bgwriter_lru_maxpages: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bgwriter_lru_multiplier: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_toast_compression: Option<PgConfigDefaultToastCompression>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_transaction_isolation: Option<PgConfigDefaultTransactionIsolation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_cache_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effective_io_concurrency: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enable_parallel_hash: Option<PgConfigEnableParallelHash>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash_mem_multiplier: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_in_transaction_session_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_session_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_max_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_method: Option<PgConfigIoMethod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_min_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lock_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_lock_waits: Option<PgConfigLogLockWaits>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_min_duration_statement: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_parameter_max_length: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub log_temp_files: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logical_decoding_work_mem: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maintenance_io_concurrency: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maintenance_work_mem: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_connections: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_logical_replication_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_parallel_maintenance_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_parallel_workers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_parallel_workers_per_gather: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_repack_replication_slots: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_replication_slots: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_slot_wal_keep_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_sync_workers_per_subscription: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_wal_senders: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_wal_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_worker_processes: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_wal_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub random_page_cost: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shared_memory_percent: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssl_min_protocol_version: Option<PgConfigSslMinProtocolVersion>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub statement_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp_buffers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_activity_query_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transaction_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vacuum_cost_delay: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wal_buffers: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wal_compression: Option<PgConfigWalCompression>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wal_keep_size: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wal_sender_timeout: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub work_mem: Option<serde_json::Value>,
}

/// `postgresInstanceConfig` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresInstanceConfig {
    #[serde(rename = "pgBouncerConfig")]
    pub pg_bouncer_config: PgBouncerConfig,
    #[serde(rename = "pgConfig")]
    pub pg_config: PgConfig,
}

/// `postgresInstanceConfig` from the ClickHouse Cloud API, in response
/// position.
///
/// Response variant of [`PostgresInstanceConfig`]: every field is `Option<T>`,
/// so a field the API drops or sends as `null` deserializes to `None` instead
/// of failing. Writing a fetched configuration back to the API goes through
/// `TryFrom<PostgresInstanceConfigResponse>` (see [`crate::convert`]), which
/// forces every absent required field to be resolved explicitly.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresInstanceConfigResponse {
    #[serde(rename = "pgBouncerConfig", skip_serializing_if = "Option::is_none")]
    pub pg_bouncer_config: Option<PgBouncerConfigResponse>,
    #[serde(rename = "pgConfig", skip_serializing_if = "Option::is_none")]
    pub pg_config: Option<PgConfigResponse>,
}

/// `postgresInstanceUpdateConfigResponse` from the ClickHouse Cloud API.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresInstanceUpdateConfigResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(rename = "pgBouncerConfig", skip_serializing_if = "Option::is_none")]
    pub pg_bouncer_config: Option<PgBouncerConfigResponse>,
    #[serde(rename = "pgConfig", skip_serializing_if = "Option::is_none")]
    pub pg_config: Option<PgConfigResponse>,
}

/// `PostgresBackup` from the ClickHouse Cloud API: one retained base backup of
/// a Postgres service.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes to `None` instead of failing.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresBackup {
    /// Identifier of the base backup.
    #[serde(rename = "key", skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Time the backup was last written to.
    #[serde(rename = "lastModified", skip_serializing_if = "Option::is_none")]
    pub last_modified: Option<jiff::Timestamp>,
    /// Status of the backup. Only completed backups are listed, so the API
    /// documents this as always `ready`; the spec does not constrain it to an
    /// enum.
    #[serde(rename = "status", skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// `PostgresPrivateEndpoint` from the ClickHouse Cloud API: the AWS private
/// endpoint service of a Postgres service.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes as `None`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresPrivateEndpoint {
    /// VPC endpoints approved to connect.
    #[serde(
        rename = "allowedVpcEndpoints",
        skip_serializing_if = "Option::is_none"
    )]
    pub allowed_vpc_endpoints: Option<Vec<PostgresPrivateEndpointVpcEndpointResponse>>,
    /// ID of the AWS endpoint service. Absent until the service is created.
    #[serde(rename = "endpointServiceId", skip_serializing_if = "Option::is_none")]
    pub endpoint_service_id: Option<String>,
    /// Name of the AWS endpoint service: the service name to use when creating
    /// a VPC endpoint. Absent until the service is created.
    #[serde(
        rename = "endpointServiceName",
        skip_serializing_if = "Option::is_none"
    )]
    pub endpoint_service_name: Option<String>,
    /// IP address type of the endpoint service, such as `dual`.
    #[serde(rename = "ipAddressType", skip_serializing_if = "Option::is_none")]
    pub ip_address_type: Option<String>,
    /// Ports the endpoint service forwards.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ports: Option<Vec<PostgresPrivateEndpointPort>>,
    /// Private DNS name of the endpoint service. Absent until it is assigned.
    #[serde(rename = "privateDnsName", skip_serializing_if = "Option::is_none")]
    pub private_dns_name: Option<String>,
    /// Verification state of the private DNS name. Absent until it is assigned.
    #[serde(
        rename = "privateDnsVerificationState",
        skip_serializing_if = "Option::is_none"
    )]
    pub private_dns_verification_state: Option<String>,
    /// Hostname that resolves to the Postgres service from an approved VPC
    /// endpoint. Absent until the service is available.
    #[serde(rename = "privateHostname", skip_serializing_if = "Option::is_none")]
    pub private_hostname: Option<String>,
    /// `creating`, `available` or `deleting`; the API may add more states. It
    /// is `creating` for about 5 to 10 minutes after creation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// AWS region IDs, other than the service region, from which VPC endpoints
    /// can connect.
    #[serde(rename = "supportedRegions", skip_serializing_if = "Option::is_none")]
    pub supported_regions: Option<Vec<String>>,
}

/// `PostgresPrivateEndpointPort` from the ClickHouse Cloud API: one port the
/// endpoint service forwards. Used in response position only.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresPrivateEndpointPort {
    /// Port exposed by the endpoint service.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<i64>,
    /// Port on the Postgres service it forwards to.
    #[serde(rename = "targetPort", skip_serializing_if = "Option::is_none")]
    pub target_port: Option<i64>,
}

/// `PostgresPrivateEndpointVpcEndpoint` from the ClickHouse Cloud API: one VPC
/// endpoint approved to connect, as sent in
/// [`PostgresPrivateEndpointPatchRequest`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresPrivateEndpointVpcEndpoint {
    /// Optional description, at most 255 characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// ID of the AWS VPC endpoint, such as `vpce-0123456789abcdef0`.
    #[serde(rename = "vpcEndpointId")]
    pub vpc_endpoint_id: String,
}

/// `PostgresPrivateEndpointVpcEndpoint` in response position: one approved VPC
/// endpoint of [`PostgresPrivateEndpoint`]. Every field is `Option<T>`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresPrivateEndpointVpcEndpointResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(rename = "vpcEndpointId", skip_serializing_if = "Option::is_none")]
    pub vpc_endpoint_id: Option<String>,
}

/// `PostgresPrivateEndpointPostRequest` from the ClickHouse Cloud API: the body
/// that creates a Postgres private endpoint service.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresPrivateEndpointPostRequest {
    /// AWS region IDs, other than the service region, from which VPC endpoints
    /// can connect, such as `us-west-2`. Requires cross-region private
    /// endpoints to be enabled for the organization.
    #[serde(rename = "supportedRegions", skip_serializing_if = "Option::is_none")]
    pub supported_regions: Option<Vec<String>>,
}

/// `PostgresPrivateEndpointPatchRequest` from the ClickHouse Cloud API.
///
/// Set at least one field. Each one set replaces the existing list in full, so
/// include every entry to keep; `None` leaves that list unchanged.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresPrivateEndpointPatchRequest {
    /// Every VPC endpoint approved to connect, at most 50, each ID once.
    /// Endpoints not listed can no longer connect.
    #[serde(
        rename = "allowedVpcEndpoints",
        skip_serializing_if = "Option::is_none"
    )]
    pub allowed_vpc_endpoints: Option<Vec<PostgresPrivateEndpointVpcEndpoint>>,
    /// Every supported region, other than the service region.
    #[serde(rename = "supportedRegions", skip_serializing_if = "Option::is_none")]
    pub supported_regions: Option<Vec<String>>,
}

/// `PostgresDataApi` from the ClickHouse Cloud API: the Data API of a Postgres
/// service.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes as `None`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresDataApi {
    /// Audience (`aud`) that tokens must carry: the project, client or API ID
    /// the login provider issues them for. When unset, the audience is not
    /// checked, and any token from the issuer is accepted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
    /// When the Data API was turned on, in ISO-8601 format.
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    /// Database the Data API serves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub database: Option<String>,
    /// Issuer (`iss`) that tokens must carry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    /// HTTPS URL of the login provider's public keys (JWKS), on port 443 and
    /// without credentials or a fragment.
    #[serde(rename = "keysUrl", skip_serializing_if = "Option::is_none")]
    pub keys_url: Option<String>,
    /// Path of the token claim that names the Postgres role, such as `.role` or
    /// `.app."role"`.
    #[serde(rename = "roleClaim", skip_serializing_if = "Option::is_none")]
    pub role_claim: Option<String>,
    /// `provisioning`, `ready`, `failed`, or `deleting`; the API may add more
    /// states. It is `provisioning` for a few minutes after it is turned on,
    /// then `ready` once it serves requests, or `failed` if it can't.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// Base URL of the Data API. Tables, views and functions are under it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// `PostgresDataApiPostRequest` from the ClickHouse Cloud API: the body that
/// turns on the Data API for one database of a Postgres service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresDataApiPostRequest {
    /// Audience (`aud`) that tokens must carry. When unset, the audience is not
    /// checked, and any token from the issuer is accepted. Required when every
    /// app that uses the login provider shares the issuer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
    /// Database to serve. Must start with a letter or underscore and contain
    /// only letters, numbers and underscores; can't be `ubi_admin` or a
    /// template database.
    pub database: String,
    /// Issuer (`iss`) that tokens must carry.
    pub issuer: String,
    /// HTTPS URL of the login provider's public keys (JWKS), on port 443 and
    /// without credentials or a fragment.
    #[serde(rename = "keysUrl")]
    pub keys_url: String,
    /// Path of the token claim that names the Postgres role, such as `.role` or
    /// `.app."role"`. Defaults to `.role` when omitted.
    #[serde(rename = "roleClaim", skip_serializing_if = "Option::is_none")]
    pub role_claim: Option<String>,
}

/// `PostgresDataApiPatchRequest` from the ClickHouse Cloud API: changes the
/// login provider of a Postgres service's Data API.
///
/// Set at least one field; fields not sent keep their value.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresDataApiPatchRequest {
    /// Audience (`aud`) that tokens must carry. Send an empty string (`Some("")`)
    /// to stop checking audience when the provider allows it; `None` leaves it
    /// unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
    /// Issuer (`iss`) that tokens must carry. It can't be cleared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    /// HTTPS URL of the login provider's public keys (JWKS), on port 443 and
    /// without credentials or a fragment.
    #[serde(rename = "keysUrl", skip_serializing_if = "Option::is_none")]
    pub keys_url: Option<String>,
    /// Path of the token claim that names the Postgres role, such as `.role` or
    /// `.app."role"`.
    #[serde(rename = "roleClaim", skip_serializing_if = "Option::is_none")]
    pub role_claim: Option<String>,
}

/// `PostgresJwtProviderSubjects` from the ClickHouse Cloud API: token subject
/// (the `sub` claim) to the database role it logs in as.
///
/// A subject that is not listed is denied. At most 100 subjects; each role
/// must be a member of `chpg_jwt`.
pub type PostgresJwtProviderSubjects = std::collections::BTreeMap<String, String>;

/// `PostgresJwtProvider` from the ClickHouse Cloud API: a JWT authentication
/// provider of a Postgres service.
///
/// Used in response position only: every field is `Option<T>`, so a field the
/// API drops or sends as `null` deserializes as `None`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PostgresJwtProvider {
    /// Expected `aud` claim of the tokens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
    /// When the provider was created.
    #[serde(rename = "createdAt", skip_serializing_if = "Option::is_none")]
    pub created_at: Option<jiff::Timestamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<uuid::Uuid>,
    /// Expected `iss` claim of the tokens, matched exactly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub issuer: Option<String>,
    /// Public `https://` JSON Web Key Set URL used to verify token signatures.
    #[serde(rename = "jwksUrl", skip_serializing_if = "Option::is_none")]
    pub jwks_url: Option<String>,
    /// Subject-to-role map. Absent when the token subject must be the role
    /// name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subjects: Option<PostgresJwtProviderSubjects>,
}

/// `PostgresJwtProviderPostRequest` from the ClickHouse Cloud API: the body
/// that adds a JWT authentication provider to a Postgres service.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PostgresJwtProviderPostRequest {
    /// Expected `aud` claim of the tokens, at most 255 printable ASCII
    /// characters. Use the Postgres service ID unless the identity provider
    /// cannot issue tokens with a custom audience.
    pub audience: String,
    /// Expected `iss` claim of the tokens, matched exactly (including any
    /// trailing slash), at most 255 printable ASCII characters. Cannot be
    /// changed after creation.
    pub issuer: String,
    /// Public `https://` JSON Web Key Set URL, at most 2048 characters, with an
    /// RS256, ES256 or ES384 signing key. Fetched and validated on create.
    #[serde(rename = "jwksUrl")]
    pub jwks_url: String,
    /// Subject-to-role map. `None` requires the token subject to be the role
    /// name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subjects: Option<PostgresJwtProviderSubjects>,
}

/// `PostgresJwtProviderPatchRequest` from the ClickHouse Cloud API: changes to
/// a JWT authentication provider of a Postgres service.
///
/// Set at least one field; fields not sent keep their value. The issuer cannot
/// be changed.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct PostgresJwtProviderPatchRequest {
    /// Expected `aud` claim of the tokens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audience: Option<String>,
    /// Public `https://` JSON Web Key Set URL. Fetched and validated when
    /// changed.
    #[serde(rename = "jwksUrl", skip_serializing_if = "Option::is_none")]
    pub jwks_url: Option<String>,
    /// `None` keeps the subject map, `Some(Some(map))` replaces the whole map,
    /// and `Some(None)` sends `null` to remove it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subjects: Option<Option<PostgresJwtProviderSubjects>>,
}

// Derived nested-Option deserialization loses the distinction between an omitted
// field and explicit null. Preserve key presence without inventing field defaults.
impl<'de> Deserialize<'de> for PostgresJwtProviderPatchRequest {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let mut fields = serde_json::Map::<String, serde_json::Value>::deserialize(deserializer)?;
        fn take<T: serde::de::DeserializeOwned, E: serde::de::Error>(
            fields: &mut serde_json::Map<String, serde_json::Value>,
            name: &str,
        ) -> Result<Option<T>, E> {
            fields
                .remove(name)
                .map(serde_json::from_value)
                .transpose()
                .map_err(E::custom)
        }

        Ok(Self {
            audience: take::<Option<_>, D::Error>(&mut fields, "audience")?.flatten(),
            jwks_url: take::<Option<_>, D::Error>(&mut fields, "jwksUrl")?.flatten(),
            subjects: take::<Option<_>, D::Error>(&mut fields, "subjects")?,
        })
    }
}
