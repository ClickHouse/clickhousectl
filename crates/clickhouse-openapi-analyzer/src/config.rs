use std::collections::BTreeSet;

#[derive(Debug, Clone, Default)]
pub struct AnalyzerConfig {
    /// Enforce ClickHouse Cloud's basicAuth permission convention and the public
    /// operation catalog. Generic OpenAPI analysis leaves this disabled.
    pub check_operation_permissions: bool,
    /// Intentional helpers without an OpenAPI operation. Removed helpers and
    /// helpers that gain a matching operation are reported as stale.
    pub non_openapi_client_methods: BTreeSet<String>,
    /// Request-position fields deliberately kept optional despite the resolved
    /// spec. Response-only entries are never hit and surface as stale exemptions.
    pub optionality_exemptions: BTreeSet<(String, String)>,
    /// Response-only integer properties whose verified runtime values require f64.
    /// Entries become stale when the spec, Rust type, or response reachability changes.
    pub fractional_response_exemptions: BTreeSet<(String, String)>,
    /// Request-position fields, as (Rust type, wire name), whose Rust type
    /// deliberately differs from the property schema's shape. Entries become
    /// stale when the field's shape check no longer reports a finding.
    pub request_shape_exemptions: BTreeSet<(String, String)>,
    pub extra_field_exemptions: BTreeSet<(String, String)>,
    pub deprecated_field_exemptions: BTreeSet<(String, String)>,
    pub extra_enum_value_exemptions: BTreeSet<(String, String)>,
    /// Request-position schemas whose upstream `required[]` is non-exhaustive;
    /// unions `required[]` with the description heuristic. Entries become stale
    /// when the schema is removed, response-only, or unaffected by the override.
    pub partial_required_schemas: BTreeSet<String>,
    /// Request-position schemas (by spec name) without `required[]` whose fields
    /// are all optional despite the description heuristic. Stale when removed,
    /// response-only, given `required[]`, or unaffected. Disjoint from
    /// `partial_required_schemas`.
    pub optional_request_schemas: BTreeSet<String>,
    /// Unsupported locations whose value sets are acknowledged in the snapshot.
    /// Changes to those sets still produce actionable drift.
    pub acknowledged_unsupported_enum_pointers: BTreeSet<String>,
}

fn strings(values: &[&str]) -> BTreeSet<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

fn pairs(values: &[(&str, &str)]) -> BTreeSet<(String, String)> {
    values
        .iter()
        .map(|(left, right)| ((*left).to_string(), (*right).to_string()))
        .collect()
}

/// Canonical comparison policy for the ClickHouse Cloud API library.
pub fn clickhouse_cloud_config() -> AnalyzerConfig {
    AnalyzerConfig {
        check_operation_permissions: true,
        // These query-host routes are implemented by the SQL console service,
        // independently of the management API's published OpenAPI specification.
        non_openapi_client_methods: strings(&[
            "run_query",
            "run_query_bearer",
            "run_postgres_query_bearer",
            // Explicit verified-CLI auth lane of organizationRolesGetList; the
            // administrative method keeps its legacy RBACRole response contract.
            "organization_assignable_roles_get_list",
        ]),
        optionality_exemptions: pairs(OPTIONALITY_EXEMPTIONS),
        fractional_response_exemptions: pairs(FRACTIONAL_RESPONSE_EXEMPTIONS),
        request_shape_exemptions: pairs(REQUEST_SHAPE_EXEMPTIONS),
        extra_field_exemptions: BTreeSet::new(),
        deprecated_field_exemptions: BTreeSet::new(),
        extra_enum_value_exemptions: BTreeSet::new(),
        partial_required_schemas: BTreeSet::new(),
        optional_request_schemas: strings(OPTIONAL_REQUEST_SCHEMAS),
        acknowledged_unsupported_enum_pointers: strings(ACKNOWLEDGED_UNSUPPORTED_ENUM_POINTERS),
    }
}

const REQUEST_SHAPE_EXEMPTIONS: &[(&str, &str)] = &[
    // The spec types `level` as a number with 0.5/0.9/0.95/0.99 only in prose,
    // while the inline enum serializes them as strings.
    ("ClickStackSelectItem", "level"),
    // `settings` defaults to a JSON-value map for existing callers; the typed
    // spec contract is opt-in as `ServiceClickhouseSettingsPatchRequest<
    // ServiceClickhouseSettingsMap>`, so the default type argument is wider.
    ("ServiceClickhouseSettingsPatchRequest", "settings"),
];

// Live slow-query responses return fractional microsecond durations even though
// the spec types these duration fields as integers; widening avoids truncating
// live data. Counts and CPU/JIT counters remain i64.
const FRACTIONAL_RESPONSE_EXEMPTIONS: &[(&str, &str)] = &[
    ("PostgresSlowQueryPattern", "maxDurationUs"),
    ("PostgresSlowQueryPattern", "totalDurationUs"),
    ("PostgresQueryExecution", "durationUs"),
];

const OPTIONAL_REQUEST_SCHEMAS: &[&str] = &[
    // Source wrappers carry mutually exclusive source-kind arms plus optional
    // `validateSamples` (omission differs from explicit false), with no `required[]`.
    "ClickPipePatchSource",
    "ClickPipePostSource",
    "ClickPipeSchemaDiscoverySource",
    // Settings keys are partial and source-specific: `kafka_read_committed` is
    // rejected for non-Kafka pipes and `object_storage_max_file_size` is
    // private-preview, so callers must be able to omit inapplicable keys.
    "ClickPipeSettingsPutRequest",
    // Used only by PATCH; the operation states all fields are optional even
    // though the schema lacks `required[]` and "Optional" prefixes.
    "RoleUpdateRequest",
    // Postgres configuration is partial: zero-value defaults fail, and omission
    // selects the server default.
    "pgConfig",
    // Optional request body with one feature-gated property (`supportedRegions`)
    // that orgs without cross-region private endpoints must omit.
    "PostgresPrivateEndpointPostRequest",
    // Optional request body with one property (`ttlSeconds`) that defaults to
    // four hours on the server when omitted.
    "ByocInfrastructureEnrollmentTokenPostRequest",
    // `proofOfWork` is sent only after the server asks for one; the generated
    // spec drops descriptions on `$ref` fields, so no "Optional" prefix shows.
    "ClaimableOrganizationPostRequest",
    // Schema has no `required[]`: both `candidate` (default `auto`) and
    // `verification` (default `rowCount`) are optional on the wire.
    "SchemaAdvisorStartPromotionBody",
];

const OPTIONALITY_EXEMPTIONS: &[(&str, &str)] = &[
    // Feature-gated per org; passing any value (including "") fails when
    // disabled, so omission must remain possible despite missing `required[]`.
    ("AwsBackupBucketPostRequestV1", "iamRoleExternalId"),
    // Create-only and feature-gated per org; omitting avoids sending `false`
    // from orgs without the feature.
    ("ClickPipePostgresPipeSettings", "useJsonNativeFormat"),
    // Valid only for Protobuf format and rejected for others; missing
    // `required[]` causes the description fallback to mark it required.
    ("ClickPipePostKinesisSource", "protobufSchema"),
    // Applies only to TabSeparated and TabSeparatedWithNames formats; callers
    // for other formats must omit it.
    ("ClickPipePostObjectStorageSource", "skipFirstLines"),
    // Mapping-only Postgres PATCHes omit credentials/settings and send only the
    // non-empty add/remove/resync delta.
    ("ClickPipePatchPostgresSource", "credentials"),
    ("ClickPipePatchPostgresSource", "settings"),
    ("ClickPipePatchPostgresSource", "tableMappingsToAdd"),
    ("ClickPipePatchPostgresSource", "tableMappingsToRemove"),
    ("ClickPipePatchPostgresSource", "tableMappingsToResync"),
    // CDC mode and numeric ranges require absence unless meaningful values exist.
    ("ClickPipePostgresPipeSettings", "publicationName"),
    ("ClickPipePostgresPipeSettings", "replicationSlotName"),
    ("ClickPipePostgresPipeSettings", "syncIntervalSeconds"),
    ("ClickPipePostgresPipeSettings", "pullBatchSize"),
    ("ClickPipePostgresPipeSettings", "initialLoadParallelism"),
    (
        "ClickPipePostgresPipeSettings",
        "snapshotNumRowsPerPartition",
    ),
    (
        "ClickPipePostgresPipeSettings",
        "snapshotNumberOfParallelTables",
    ),
    // Kafka updates may omit unchanged credentials and reversePrivateEndpointIds;
    // IAM_ROLE and workload-identity auth also have no credentials union arm.
    ("ClickPipePatchKafkaSource", "credentials"),
    ("ClickPipePatchKafkaSource", "reversePrivateEndpointIds"),
    // Empty TLS/IAM strings fail validation for sources that do not use them.
    ("ClickPipeMutatePostgresSource", "caCertificate"),
    ("ClickPipeMutatePostgresSource", "iamRole"),
    ("ClickPipeMutatePostgresSource", "tlsHost"),
    // Mutual TLS is opt-in (the schema has no `required[]`); PATCH rejects it
    // alongside SERVICE_ACCOUNT_WORKLOAD_IDENTITY auth or disabled TLS.
    ("ClickPipeMutatePostgresSource", "mutualTls"),
    // IAM_ROLE auth uses `iamRole` with no username/password; matches sibling
    // ClickPipeMutateMySQLSource, which omits `credentials` from `required[]`.
    ("ClickPipeMutatePostgresSource", "credentials"),
    // `allOf` mixin composed into alert chart configs rather than used
    // standalone; `where` is rejected on raw-SQL variants, so its fields stay
    // optional.
    ("ClickStackAlertChartConfigOverlay", "name"),
    ("ClickStackAlertChartConfigOverlay", "where"),
    ("ClickStackAlertChartConfigOverlay", "whereLanguage"),
];

// The deprecated API-key `roles` fields are feature-gated, frozen legacy API
// replaced by assigned role IDs. They deliberately remain strings to avoid a
// source-breaking change for deprecated-fields consumers.
const ACKNOWLEDGED_UNSUPPORTED_ENUM_POINTERS: &[&str] = &[
    "/components/schemas/ApiKey/properties/roles/items",
    "/components/schemas/ApiKeyPatchRequest/properties/roles/items",
    "/components/schemas/ApiKeyPostRequest/properties/roles/items",
];
