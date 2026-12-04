//! Internal OpenAPI drift analyzer used by tests and repository automation.
//!
//! # Direction-aware checking
//!
//! Spec schemas are classified as request-position (reachable from a request
//! body or parameter) and/or response-position (reachable from a response).
//! Requiredness and optionality rules apply only in request position; response
//! fields are `Option<T>` by policy so server-dropped or `null` fields never
//! fail deserialization, leaving field presence and enum values as the signals
//! checked in both directions.
//!
//! A bidirectional schema maps to `{Name}` for requests and `{Name}Response`
//! for responses when that split type exists (falling back to `{Name}` when
//! unsplit).

mod compare;
mod openapi;
mod permissions;
mod responses;

pub use permissions::generate_operation_metadata;
mod rust_inventory;

pub mod config;
pub mod report;

use std::collections::BTreeSet;
use std::path::Path;

use config::AnalyzerConfig;
use openapi::OpenApiInventory;
use report::DriftReport;
use rust_inventory::RustInventory;
pub use rust_inventory::{DeprecatedFieldConstructors, StrictModelDefaults};
use thiserror::Error;

#[derive(Debug, Clone, Copy)]
pub struct AnalysisInput<'a> {
    pub spec_json: &'a str,
    pub snapshot_json: &'a str,
    /// Directory containing `client`, `models`, `meta`, and optional `error`
    /// root modules (`<name>.rs` or `<name>/mod.rs`).
    pub rust_source_root: &'a Path,
}

#[derive(Debug, Error)]
pub enum AnalyzeError {
    #[error("failed to parse target OpenAPI JSON: {0}")]
    SpecJson(#[source] serde_json::Error),
    #[error("failed to parse snapshot OpenAPI JSON: {0}")]
    SnapshotJson(#[source] serde_json::Error),
    // Covers module loading, syn parse failures, and source-policy rejections
    // such as a banned `rename_all`.
    #[error("invalid Rust source tree: {0}")]
    RustSource(String),
    #[error("invalid target OpenAPI document: {0}")]
    SpecInventory(String),
    #[error("invalid snapshot OpenAPI document: {0}")]
    SnapshotInventory(String),
}

pub fn analyze(
    input: AnalysisInput<'_>,
    config: &AnalyzerConfig,
) -> Result<DriftReport, AnalyzeError> {
    let spec = serde_json::from_str(input.spec_json).map_err(AnalyzeError::SpecJson)?;
    let snapshot = serde_json::from_str(input.snapshot_json).map_err(AnalyzeError::SnapshotJson)?;
    let rust = load_rust_inventory(input.rust_source_root)?;
    let spec = OpenApiInventory::build(&spec, config).map_err(AnalyzeError::SpecInventory)?;
    let snapshot =
        OpenApiInventory::build(&snapshot, config).map_err(AnalyzeError::SnapshotInventory)?;
    Ok(compare::compare(&rust, &spec, &snapshot, config))
}

/// Model types reachable from `Client` method return types, used to enforce
/// response-tree serialization and all-`Option<T>` policies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseTree {
    /// Model type names transitively reachable from `Client` method return
    /// types via struct fields, enum payloads, type aliases, and error payloads.
    pub types: BTreeSet<String>,
    /// `(type name, wire field name)` pairs in the response tree not typed as `Option<T>`.
    pub non_option_fields: BTreeSet<(String, String)>,
    /// `(type name, wire field name)` pairs for response-tree `Option<T>` fields
    /// lacking `#[serde(skip_serializing_if = "...")]` (absent fields must be
    /// omitted rather than serialized as `null`).
    pub option_fields_missing_skip_serializing_if: BTreeSet<(String, String)>,
}

pub fn response_tree(rust_source_root: &Path) -> Result<ResponseTree, AnalyzeError> {
    let rust = load_rust_inventory(rust_source_root)?;
    let types = rust.response_reachable_types();
    let mut non_option_fields = BTreeSet::new();
    let mut option_fields_missing_skip_serializing_if = BTreeSet::new();
    for type_name in &types {
        let Some(struct_info) = rust.structs.get(type_name) else {
            continue;
        };
        for (spec_name, field) in &struct_info.fields {
            if !field.rust_type.is_option() {
                non_option_fields.insert((type_name.clone(), spec_name.clone()));
            } else if !field.skip_serializing_if {
                option_fields_missing_skip_serializing_if
                    .insert((type_name.clone(), spec_name.clone()));
            }
        }
    }
    Ok(ResponseTree {
        types,
        non_option_fields,
        option_fields_missing_skip_serializing_if,
    })
}

/// Lists direct OpenAPI `integer` properties represented as `f64` in a request
/// model or a wired `Client` response model (excluding response-only entries in
/// `fractional_response_exemptions`). Response targets are constrained to the
/// Rust response tree so unused schemas do not expand the policy surface.
pub fn integer_model_fields_typed_as_float(
    spec_json: &str,
    rust_source_root: &Path,
    config: &AnalyzerConfig,
) -> Result<BTreeSet<(String, String)>, AnalyzeError> {
    let spec = serde_json::from_str(spec_json).map_err(AnalyzeError::SpecJson)?;
    let spec = OpenApiInventory::build(&spec, config).map_err(AnalyzeError::SpecInventory)?;
    let rust = load_rust_inventory(rust_source_root)?;
    let mut fields = compare::integer_float_fields(&rust, &spec);
    for key in config
        .fractional_response_exemptions
        .intersection(&fields.response_only)
    {
        fields.all.remove(key);
    }

    Ok(fields.all)
}

/// Lists public model struct fields carrying `#[serde(default)]` (a
/// container-level attribute reports every field of its struct), as
/// `StructName.rust_field_name`.
///
/// Repository-policy helper (not an OpenAPI drift finding), kept in this crate
/// so `syn` stays out of `clickhouse-cloud-api`.
pub fn model_fields_with_serde_default(
    rust_source_root: &Path,
) -> Result<Vec<String>, AnalyzeError> {
    Ok(load_rust_inventory(rust_source_root)?.model_fields_with_serde_default())
}

/// Lists public model structs with at least one non-`Option` field, and the
/// subset implementing `Default` (derived or hand-written).
pub fn model_structs_with_default_and_required_fields(
    rust_source_root: &Path,
) -> Result<StrictModelDefaults, AnalyzeError> {
    Ok(load_rust_inventory(rust_source_root)?.strict_model_defaults())
}

/// Lists public model structs without `Default` that have a
/// `#[cfg(feature = "deprecated-fields")]` field, and the subset defining an
/// inherent `pub fn new` (keeps the feature additive under Cargo unification).
pub fn model_structs_with_deprecated_fields_and_constructors(
    rust_source_root: &Path,
) -> Result<DeprecatedFieldConstructors, AnalyzeError> {
    Ok(load_rust_inventory(rust_source_root)?.deprecated_field_constructors())
}

/// Lists every public struct, enum, and type alias in the model module tree.
pub fn model_types(rust_source_root: &Path) -> Result<BTreeSet<String>, AnalyzeError> {
    Ok(load_rust_inventory(rust_source_root)?.model_types)
}

/// Lists model types with a hand-written `impl Default for` block, sorted by name.
pub fn model_types_with_manual_default_impl(
    rust_source_root: &Path,
) -> Result<Vec<String>, AnalyzeError> {
    Ok(load_rust_inventory(rust_source_root)?
        .manual_default_impls
        .into_iter()
        .collect())
}

/// Generates `BETA_OPERATIONS` and `DEPRECATED_FIELDS` for `meta.rs` using the
/// same inventory as drift analysis (including split `{Name}Response` types,
/// excluding configured exemptions).
pub fn generate_stability_lists(
    spec_json: &str,
    rust_source_root: &Path,
    config: &AnalyzerConfig,
) -> Result<String, AnalyzeError> {
    use std::fmt::Write as _;

    let spec = serde_json::from_str(spec_json).map_err(AnalyzeError::SpecJson)?;
    let spec = OpenApiInventory::build(&spec, config).map_err(AnalyzeError::SpecInventory)?;
    let rust = load_rust_inventory(rust_source_root)?;
    let (deprecated, _) = compare::expected_deprecated_fields(&rust, &spec, config);

    let mut source = String::from("pub const BETA_OPERATIONS: &[&str] = &[\n");
    for operation in spec.beta_operations.keys() {
        writeln!(source, "    {operation:?},").unwrap();
    }
    source.push_str("];\n\npub const DEPRECATED_FIELDS: &[(&str, &str)] = &[\n");
    for (struct_name, field) in deprecated.keys() {
        writeln!(source, "    ({struct_name:?}, {field:?}),").unwrap();
    }
    source.push_str("];\n");
    Ok(source)
}

fn load_rust_inventory(rust_source_root: &Path) -> Result<RustInventory, AnalyzeError> {
    RustInventory::load(rust_source_root)
        .map_err(|error| AnalyzeError::RustSource(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn source_tree(client: &str, models: &str) -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("client.rs"), client).unwrap();
        fs::write(directory.path().join("models.rs"), models).unwrap();
        fs::write(directory.path().join("meta.rs"), "").unwrap();
        directory
    }

    #[test]
    fn response_tree_reports_membership_and_non_option_fields() {
        let client = r#"
            pub struct Client;
            impl Client {
                pub async fn get_widget(&self) -> Result<Widget, Error> { unimplemented!() }
                pub async fn create_widget(&self, body: WidgetPostRequest) {}
            }
        "#;
        let models = r#"
            pub struct Widget {
                #[serde(skip_serializing_if = "Option::is_none")]
                pub name: Option<String>,
                #[serde(rename = "strictLeaf")]
                pub strict_leaf: WidgetLeaf,
            }
            pub struct WidgetLeaf { pub value: Option<String> }
            pub struct WidgetPostRequest { pub name: String, pub note: Option<String> }
        "#;
        let source = source_tree(client, models);
        let tree = response_tree(source.path()).unwrap();
        assert_eq!(
            tree.types,
            BTreeSet::from(["Widget".to_string(), "WidgetLeaf".to_string()])
        );
        assert_eq!(
            tree.non_option_fields,
            BTreeSet::from([("Widget".to_string(), "strictLeaf".to_string())]),
            "request-only strictness (WidgetPostRequest.name) must not be reported"
        );
        assert_eq!(
            tree.option_fields_missing_skip_serializing_if,
            BTreeSet::from([("WidgetLeaf".to_string(), "value".to_string())]),
            "request-only fields (WidgetPostRequest.note) must not be reported, \
             and Option fields with skip_serializing_if (Widget.name) are compliant"
        );
    }

    #[test]
    fn inline_error_responses_are_checked_and_reachable_through_error_payloads() {
        let source = source_tree(
            "pub struct Client; impl Client { pub async fn attach_widget(&self) -> Result<(), Error> {} }",
            r#"
                pub struct AttachWidgetResponse424 {
                    #[serde(skip_serializing_if = "Option::is_none")]
                    pub code: Option<Code>,
                    #[serde(rename = "canWake", skip_serializing_if = "Option::is_none")]
                    pub can_wake: Option<bool>,
                }
                pub enum Code { #[serde(rename = "IDLE")] Idle, #[serde(untagged)] Unknown(String) }
                pub struct UnusedResponse { pub strict: String }
            "#,
        );
        fs::write(
            source.path().join("error.rs"),
            r#"
            pub enum Error { Dependency(Box<Dependency>), Other(String) }
            pub struct Dependency { pub response: AttachWidgetResponse424 }
            pub enum UnusedError { Unused(UnusedResponse) }
        "#,
        )
        .unwrap();
        let tree = response_tree(source.path()).unwrap();
        assert_eq!(
            tree.types,
            BTreeSet::from(["AttachWidgetResponse424".into(), "Code".into()])
        );
        assert!(tree.non_option_fields.is_empty());
        assert!(tree.option_fields_missing_skip_serializing_if.is_empty());
        let mut spec = serde_json::json!({
            "paths": {"/widgets/{id}": {"put": {
                "operationId": "attachWidget", "responses": {"424": {"content": {"application/json": {"schema": {
                    "type": "object", "properties": {"code": {"type": "string", "enum": ["IDLE"]}, "canWake": {"type": "boolean"}},
                    "required": ["code", "canWake"]
                }}}}}
            }}}, "components": {"schemas": {}}
        });
        let baseline = spec.to_string();
        let config = AnalyzerConfig::default();
        let check = |document: &serde_json::Value| {
            analyze(
                AnalysisInput {
                    spec_json: &document.to_string(),
                    snapshot_json: &baseline,
                    rust_source_root: source.path(),
                },
                &config,
            )
            .unwrap()
        };
        assert!(!check(&spec).has_drift());
        let schema_pointer =
            "/paths/~1widgets~1{id}/put/responses/424/content/application~1json/schema";
        let schema = spec.pointer_mut(schema_pointer).unwrap();
        schema["properties"]["code"]["enum"] = serde_json::json!(["STOPPED"]);
        schema["properties"]
            .as_object_mut()
            .unwrap()
            .remove("canWake");
        schema["properties"]["requestId"] = serde_json::json!({"type": "string"});
        let report = check(&spec);
        for kind in [
            report::FindingKind::MissingEnumValue,
            report::FindingKind::ExtraEnumValue,
            report::FindingKind::MissingStructField,
            report::FindingKind::ExtraStructField,
        ] {
            assert!(
                report.findings.iter().any(|finding| finding.kind == kind),
                "{}",
                report.render_text()
            );
        }
        assert!(report.findings.iter().all(|finding| {
            finding
                .spec_pointer
                .as_ref()
                .unwrap()
                .starts_with(schema_pointer)
        }));
        fs::write(
            source.path().join("error.rs"),
            "pub enum Error { Other(String) }",
        )
        .unwrap();
        let report = check(&spec);
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.kind == report::FindingKind::MissingModelType)
        );
        assert!(
            report
                .unsupported_enum_constraints
                .iter()
                .all(|constraint| !constraint.acknowledged)
        );
        assert_eq!(report.unsupported_enum_constraints.len(), 1);
    }

    #[test]
    fn integer_float_inventory_resolves_split_models_and_ignores_number_fields() {
        let spec = r##"{
            "paths": {
                "/widgets": {
                    "get": {
                        "operationId": "getWidgets",
                        "responses": {
                            "200": {
                                "content": {
                                    "application/json": {
                                        "schema": {"$ref": "#/components/schemas/Widget"}
                                    }
                                }
                            }
                        }
                    },
                    "post": {
                        "operationId": "createWidget",
                        "requestBody": {
                            "content": {
                                "application/json": {
                                    "schema": {"$ref": "#/components/schemas/Widget"}
                                }
                            }
                        },
                        "responses": {}
                    }
                }
            },
            "components": {
                "schemas": {
                    "Widget": {
                        "type": "object",
                        "properties": {
                            "count": {"type": "integer"},
                            "nullableCount": {"type": ["integer", "null"]},
                            "ratio": {"type": "number"}
                        }
                    }
                }
            }
        }"##;
        let client = r#"
            pub struct Client;
            impl Client {
                pub async fn get_widgets(&self) -> Result<WidgetResponse, Error> {
                    unimplemented!()
                }
            }
        "#;
        let models = r#"
            pub struct Widget {
                pub count: f64,
                #[serde(rename = "nullableCount")]
                pub nullable_count: Option<f64>,
                pub ratio: f64,
            }
            pub struct WidgetResponse {
                pub count: Option<f64>,
                #[serde(rename = "nullableCount")]
                pub nullable_count: Option<f64>,
                pub ratio: Option<f64>,
            }
        "#;

        let source = source_tree(client, models);
        assert_eq!(
            integer_model_fields_typed_as_float(spec, source.path(), &AnalyzerConfig::default())
                .unwrap(),
            BTreeSet::from([
                ("Widget".to_string(), "count".to_string()),
                ("Widget".to_string(), "nullableCount".to_string()),
                ("WidgetResponse".to_string(), "count".to_string()),
                ("WidgetResponse".to_string(), "nullableCount".to_string()),
            ])
        );
    }
    #[test]
    fn fractional_response_exemptions_are_narrow_and_report_staleness() {
        let spec = serde_json::json!({
            "paths": {"/widgets": {"get": {
                "operationId": "getWidget",
                "responses": {"200": {"content": {"application/json": {
                    "schema": {"$ref": "#/components/schemas/Widget"}
                }}}}
            }}},
            "components": {"schemas": {"Widget": {
                "type": "object", "properties": {
                    "duration": {"type": "integer"}, "count": {"type": "integer"}
                }
            }}}
        });
        let client = "pub struct Client; impl Client { pub async fn get_widget(&self) -> Result<Widget, Error> { unimplemented!() } }";
        let models = "pub struct Widget { pub duration: Option<f64>, pub count: Option<f64> }";
        let key = ("Widget".to_string(), "duration".to_string());
        let config = AnalyzerConfig {
            fractional_response_exemptions: BTreeSet::from([key.clone()]),
            ..AnalyzerConfig::default()
        };
        for scenario in [
            "active",
            "number",
            "field_removed",
            "integer_rust",
            "rust_field_removed",
            "unwired",
            "request",
            "shared_request",
        ] {
            let mut spec = spec.clone();
            let mut client = client;
            let mut models = models;
            match scenario {
                "number" => {
                    spec["components"]["schemas"]["Widget"]["properties"]["duration"]["type"] =
                        serde_json::json!("number")
                }
                "field_removed" => {
                    spec["components"]["schemas"]["Widget"]["properties"]
                        .as_object_mut()
                        .unwrap()
                        .remove("duration");
                }
                "integer_rust" => {
                    models =
                        "pub struct Widget { pub duration: Option<i64>, pub count: Option<f64> }"
                }
                "rust_field_removed" => models = "pub struct Widget { pub count: Option<f64> }",
                "unwired" => client = "pub struct Client;",
                "shared_request" => {
                    spec["paths"]["/widgets"]["post"] = serde_json::json!({
                        "operationId": "createWidget",
                        "requestBody": {"content": {"application/json": {
                            "schema": {"$ref": "#/components/schemas/Widget"}
                        }}}, "responses": {}
                    });
                }
                "request" => {
                    spec["paths"] = serde_json::json!({});
                }
                _ => {}
            }
            let source = source_tree(client, models);
            let spec = spec.to_string();
            let offenders =
                integer_model_fields_typed_as_float(&spec, source.path(), &config).unwrap();
            if scenario == "active" {
                assert_eq!(
                    offenders,
                    BTreeSet::from([("Widget".to_string(), "count".to_string())])
                );
            }
            if matches!(scenario, "request" | "shared_request") {
                assert!(offenders.contains(&key));
            }
            let report = analyze(
                AnalysisInput {
                    spec_json: &spec,
                    snapshot_json: &spec,
                    rust_source_root: source.path(),
                },
                &config,
            )
            .unwrap();
            let stale: Vec<_> = report
                .findings
                .iter()
                .filter(|finding| finding.kind == report::FindingKind::StaleExemption)
                .collect();
            assert_eq!(
                stale.len(),
                usize::from(scenario != "active"),
                "{scenario}: {report:?}"
            );
            if let Some(finding) = stale.first() {
                assert_eq!(finding.details["exemption_kind"], "fractional_response");
                assert_eq!(finding.details["left"], "Widget");
                assert_eq!(finding.details["right"], "duration");
            }
            let repeated = analyze(
                AnalysisInput {
                    spec_json: &spec,
                    snapshot_json: &spec,
                    rust_source_root: source.path(),
                },
                &config,
            )
            .unwrap();
            assert_eq!(
                serde_json::to_string(&report).unwrap(),
                serde_json::to_string(&repeated).unwrap()
            );
        }
    }
}
