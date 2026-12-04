# Analyzer policy and configuration

Companion to `crates/clickhouse-cloud-api/AGENTS.md` for drift remediation and edits to `crates/clickhouse-openapi-analyzer/`.

## `AnalyzerConfig` (`crates/clickhouse-openapi-analyzer/src/config.rs`)

Edit `clickhouse_cloud_config()` or its backing constants (introduce a named documented constant when an empty set gains its first entry). Keys use Rust type names and spec/wire field or enum values:

- `non_openapi_client_methods`: intentional `Client` helpers without an OpenAPI operation (`snake_case` method name).
- `optionality_exemptions`: `(RustStructName, specFieldName)` deliberately optional in request position (response-only entries are always stale).
- `fractional_response_exemptions`: `(RustStructName, specFieldName)` for response-only `f64` fields whose spec type is integer but verified runtime values are fractional (request fields cannot be exempted).
- `request_shape_exemptions`: `(RustStructName, specFieldName)` whose Rust request field type deliberately differs from the schema shape.
- `extra_field_exemptions`: `(RustStructName, specFieldName)` for deliberate code-only fields.
- `deprecated_field_exemptions`: `(RustStructName, specFieldName)` for spec-deprecated fields intentionally kept visible by default.
- `extra_enum_value_exemptions`: `(RustEnumName, wireValue)` for intentional Rust-only wire values.
- `partial_required_schemas`: spec schema names whose upstream `required[]` is non-exhaustive (request position only: unions `required[]` with the `"Optional"` description heuristic; mutually exclusive with `optional_request_schemas`).
- `optional_request_schemas`: spec schema names without `required[]` whose request fields are all optional on the wire (use instead of per-field `optionality_exemptions`; mutually exclusive with `partial_required_schemas`).
- `acknowledged_unsupported_enum_pointers`: exact RFC 6901 pointers the analyzer cannot map to a Rust value enum. Covers the snapshot's value set; additions/removals in the live spec (including numeric/mixed values) remain actionable.

Exemption bar: only for intentional, verified runtime behaviour, with a comment explaining why the spec cannot be followed. Never exempt missing API surface or ordinary drift. Pair new unsupported-enum acknowledgements with a tracking issue. Stale exemptions and acknowledgements are actionable findings and must be removed.

## Enum, union, and deprecation checking

- **Enums:** mapped structurally through Rust field/argument types and serde renames. Catch-alls are identified by `untagged`/`other` attributes, never variant names (a unit `Unknown` variant counts as a wire value). Numeric, mixed, and scalar-backed enum constraints surface explicitly as unsupported.
- **`VALUES` consts:** opt-in `pub const VALUES: &'static [&'static str]` on enums validated by the CLI; must equal the non-catch-all variant wire values as a set (`FindingKind::EnumValuesMismatch`).
- **Request `oneOf`/`anyOf` of `$ref`s:** needs an untagged union with one tuple arm per branch carrying that branch's request model, plus optional `serde_json::Value` catch-all (`FindingKind::RequestUnionArmMismatch`). Inline object branches keep inline-union checks.
- **Typed `additionalProperties` inline `oneOf`/`anyOf`:** untagged union with one tuple arm per branch (inline object branch -> struct with its exact properties). In response position, `serde_json::Value` is allowed instead (an undiscriminated union of all-`Option` arms would misroute unknown shapes to the first arm).
- **Deprecated fields:** every spec-deprecated field goes in `meta.rs::DEPRECATED_FIELDS` and gets `#[cfg(feature = "deprecated-fields")]` on each Rust type (`{Name}` and `{Name}Response`). If a gated request field resolves as required, type it `Option<T>` with a documented `optionality_exemptions` entry. Both CLI feature configurations must compile.

## Extending the analyzer

Add a typed `FindingKind`, pure comparison logic, inventory/comparison fixtures, deterministic JSON/text output tests, and Python issue rendering. Keep `spec_coverage_test.rs` a thin consumer. Bump `REPORT_SCHEMA_VERSION` (`src/report.rs`) when report fields or semantics change; never make Python reparse Rust or OpenAPI.

Repo-policy checks (Rust source vs repo rule, not spec) are narrow public functions rather than `FindingKind`s, keeping `syn` out of published crates: `model_fields_with_serde_default`, `model_structs_with_default_and_required_fields`, `model_structs_with_deprecated_fields_and_constructors`, and `model_types_with_manual_default_impl`.
