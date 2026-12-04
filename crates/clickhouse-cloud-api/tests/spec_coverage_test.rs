use std::collections::BTreeSet;
use std::path::Path;

use clickhouse_openapi_analyzer::config::clickhouse_cloud_config;
use clickhouse_openapi_analyzer::{
    AnalysisInput, analyze, integer_model_fields_typed_as_float, model_fields_with_serde_default,
    model_structs_with_default_and_required_fields,
    model_structs_with_deprecated_fields_and_constructors, model_types, response_tree,
};

const SPEC_JSON: &str = include_str!("../clickhouse_cloud_openapi.json");
const RUST_SOURCE_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
const LIVE_SPEC_URL: &str = "https://api.clickhouse.cloud/v1";

#[test]
fn vendored_openapi_snapshot_matches_rust_api() {
    let config = clickhouse_cloud_config();
    assert!(
        config.check_operation_permissions,
        "snapshot must enforce permission coverage"
    );
    let report = analyze_spec(SPEC_JSON, &config);
    assert!(!report.has_drift(), "{}", report.render_text());
    assert!(
        report
            .unsupported_enum_constraints
            .iter()
            .all(|constraint| constraint.acknowledged),
        "the vendored snapshot contains an unacknowledged unsupported enum constraint"
    );
    let reported_pointers = report
        .unsupported_enum_constraints
        .iter()
        .map(|constraint| constraint.spec_pointer.clone())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        reported_pointers, config.acknowledged_unsupported_enum_pointers,
        "the snapshot's unsupported enum inventory must exactly match analyzer configuration"
    );
}

/// `(RustTypeName, specFieldName)` pairs deliberately kept non-`Option` in
/// response-tree types. Adding an entry requires verified runtime behavior
/// proving the API never omits or nulls the field.
const ALL_OPTION_EXCEPTIONS: &[(&str, &str)] = &[];

/// Response-reachable types (computed from client return types) must keep all
/// fields `Option<T>` so dropped or `null` server fields don't fail decoding.
/// Request bodies and unreferenced schemas stay strict to avoid `FieldOptionalityMismatch`.
#[test]
fn every_response_tree_field_is_option() {
    let tree = response_tree(Path::new(RUST_SOURCE_ROOT)).unwrap();
    assert!(
        tree.types.len() >= 300,
        "vacuous test: the response tree collapsed to {} types — did client.rs \
         return types or the analyzer's reachability change shape?",
        tree.types.len()
    );
    let strict_fields = tree
        .non_option_fields
        .iter()
        .filter(|(type_name, field)| {
            !ALL_OPTION_EXCEPTIONS.contains(&(type_name.as_str(), field.as_str()))
        })
        .collect::<Vec<_>>();
    assert!(
        strict_fields.is_empty(),
        "response-reachable fields must be Option<T> so a dropped or null field \
         cannot fail deserialization: {strict_fields:?}"
    );
}

/// Every `Option` field in the response tree must carry
/// `#[serde(skip_serializing_if = "Option::is_none")]` so absent fields aren't emitted as `null`.
#[test]
fn every_response_tree_option_field_omits_none_when_serialized() {
    let tree = response_tree(Path::new(RUST_SOURCE_ROOT)).unwrap();
    assert!(
        !tree.types.is_empty(),
        "vacuous test: the response tree is empty"
    );
    assert!(
        tree.option_fields_missing_skip_serializing_if.is_empty(),
        "response fields must omit None instead of serializing null; add \
         skip_serializing_if to: {:?}",
        tree.option_fields_missing_skip_serializing_if
    );
}

/// OpenAPI integer fields must use `i64`, not `f64`, so JSON serialization
/// preserves `3` instead of formatting `3.0`.
#[test]
fn integer_schema_fields_are_not_typed_as_float() {
    let offenders = integer_model_fields_typed_as_float(
        SPEC_JSON,
        Path::new(RUST_SOURCE_ROOT),
        &clickhouse_cloud_config(),
    )
    .unwrap();
    assert!(
        offenders.is_empty(),
        "OpenAPI integer fields must use i64, not f64: {offenders:?}"
    );
}

/// `#[serde(default)]` is banned in models: on required request fields it
/// fabricates default values (`""`/`0`/`false`) that read-modify-write callers
/// would silently persist, and on `Option<T>` response fields it is redundant.
#[test]
fn models_carry_no_serde_default() {
    let offenders = model_fields_with_serde_default(Path::new(RUST_SOURCE_ROOT)).unwrap();
    assert!(
        offenders.is_empty(),
        "remove #[serde(default)] from: {offenders:?}"
    );
}

/// Strict non-response structs deliberately allowed to implement `Default`.
const REQUIRED_FIELD_DEFAULT_EXCEPTIONS: &[&str] = &[];

/// Request structs with required fields must not implement `Default`, so callers
/// cannot bypass required fields via `..Default::default()` when new fields are
/// added. All-`Option` request structs and response types keep `Default`.
#[test]
fn strict_models_do_not_implement_default() {
    let defaults =
        model_structs_with_default_and_required_fields(Path::new(RUST_SOURCE_ROOT)).unwrap();
    let tree = response_tree(Path::new(RUST_SOURCE_ROOT)).unwrap();
    let strict_outside_tree = defaults
        .strict
        .iter()
        .filter(|name| !tree.types.contains(*name))
        .count();
    assert!(
        strict_outside_tree >= 150,
        "vacuous test: only {strict_outside_tree} strict structs outside the response tree"
    );
    let offenders = defaults
        .with_default
        .iter()
        .filter(|name| !tree.types.contains(*name))
        .filter(|name| !REQUIRED_FIELD_DEFAULT_EXCEPTIONS.contains(&name.as_str()))
        .collect::<Vec<_>>();
    assert!(
        offenders.is_empty(),
        "remove Default from structs with required fields: {offenders:?}"
    );
}

/// Strict structs (no `Default`) with `#[cfg(feature = "deprecated-fields")]`
/// fields must expose `pub fn new(<required fields>) -> Self` so enabling the
/// feature remains additive for callers.
#[test]
fn strict_models_with_deprecated_fields_define_new() {
    let constructors =
        model_structs_with_deprecated_fields_and_constructors(Path::new(RUST_SOURCE_ROOT)).unwrap();
    let tree = response_tree(Path::new(RUST_SOURCE_ROOT)).unwrap();
    let gated = constructors
        .gated
        .iter()
        .filter(|name| !tree.types.contains(*name))
        .collect::<Vec<_>>();
    assert!(
        gated.len() >= 6,
        "vacuous test: only {} strict structs carry a deprecated field",
        gated.len()
    );
    let offenders = gated
        .into_iter()
        .filter(|name| !constructors.with_new.contains(*name))
        .collect::<Vec<_>>();
    assert!(
        offenders.is_empty(),
        "add `pub fn new(<required fields>) -> Self` to: {offenders:?}"
    );
}

/// `Scim*` schemas have no paths in the spec, so no `Client` method references
/// them and the analyzer resolves them in request position (strict). If this
/// fails, SCIM operations were added to the client: split returned envelopes
/// into all-`Option` `{Name}Response` variants before wiring them up.
#[test]
fn scim_models_are_outside_the_response_tree() {
    let model_types = model_types(Path::new(RUST_SOURCE_ROOT)).unwrap();
    let scim_model_types = model_types
        .iter()
        .filter(|name| name.starts_with("Scim"))
        .collect::<Vec<_>>();
    assert!(
        scim_model_types.len() >= 40,
        "vacuous test: the SCIM model family collapsed to {} types",
        scim_model_types.len()
    );
    let tree = response_tree(Path::new(RUST_SOURCE_ROOT)).unwrap();
    let scim_response_types = tree
        .types
        .iter()
        .filter(|name| name.starts_with("Scim"))
        .collect::<Vec<_>>();
    assert!(
        scim_response_types.is_empty(),
        "SCIM types became response-reachable and must be split: {scim_response_types:?}"
    );
}

#[tokio::test]
#[ignore = "hits the live published ClickHouse OpenAPI spec"]
async fn live_openapi_spec_matches_rust_api() {
    let response = reqwest::Client::new()
        .get(
            std::env::var("CLICKHOUSE_OPENAPI_SPEC_URL")
                .unwrap_or_else(|_| LIVE_SPEC_URL.to_string()),
        )
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let live_spec = response.text().await.unwrap();
    let config = clickhouse_cloud_config();
    let report = analyze_spec(&live_spec, &config);
    assert!(!report.has_drift(), "{}", report.render_text());
}

fn analyze_spec(
    spec_json: &str,
    config: &clickhouse_openapi_analyzer::config::AnalyzerConfig,
) -> clickhouse_openapi_analyzer::report::DriftReport {
    analyze(
        AnalysisInput {
            spec_json,
            snapshot_json: SPEC_JSON,
            rust_source_root: Path::new(RUST_SOURCE_ROOT),
        },
        config,
    )
    .unwrap()
}
