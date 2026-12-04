# AGENTS.md: `clickhouse-cloud-api` and `clickhouse-openapi-analyzer`

Read with root `AGENTS.md`. Covers the published Cloud API library and the private drift analyzer (always kept in sync). Record caller-facing changes and Rust migrations under `## Unreleased` in `CHANGELOG.md`; library-only work needs no root `README.md` or CLI guide update.

## Layout

- `src/client.rs` + private per-domain `src/client/*.rs`: `Client` and endpoint methods. Query API (`run_query`, `run_query_bearer`, query-host resolution, `query_api_error`) lives in `src/client/query.rs`; `run_postgres_query_bearer` lives in `src/client/postgres.rs` and reuses `query_api_error`.
- `src/models.rs` + private per-domain `src/models/*.rs`: public model facade, `discriminated_union!` macro (its rustdoc owns the grammar), and re-exports preserving crate-root and `models::*` paths. Large domains are directories: `src/models/clickpipes/` (one file per source kind + `schema_discovery.rs`, `reverse_private_endpoints.rs`) and `src/models/clickstack/` (one file per resource + `enums.rs`).
- `src/convert.rs` + private per-domain `src/convert/*.rs`: `MissingRequiredFields` and explicit response-to-request conversions.
- `src/meta.rs` + `src/meta/operations.rs`: generated `BETA_OPERATIONS`, `DEPRECATED_FIELDS`, and `operations::*` permission descriptors.
- `src/error.rs`: `#[non_exhaustive]` `Error` is a structural contract. Any failure callers must distinguish gets its own variant (e.g., `Error::Sql`, `Error::UdfAttachmentUnavailable`, `Error::QueryTimeout`), never message sniffing. Keep `Display` text stable.
- `crates/clickhouse-openapi-analyzer/`: private (`publish = false`) dev-dependency owning OpenAPI/Rust inventory, comparison, policy config, and reports. Never let parser/tooling deps like `syn` enter a published crate's normal dependencies. It walks the module trees rooted at `client.rs`, `models.rs`, `meta.rs`, and `error.rs`; model declarations must stay literal source in `models` (declarations in `convert` are ignored).

## Request and response models

Responses must never fail to deserialize when the API drops a field, sends `null`, or adds a field. Tolerance lives in the type system, not serde attributes:

- **Requests are strict:** spec-required fields are `T`; optional/nullable fields are `Option<T>` + `#[serde(skip_serializing_if = "Option::is_none")]`.
- **No `Default` with required fields:** structs outside the response tree with any non-`Option` field must not implement `Default` (prevents `..Default::default()` from fabricating empty/zero/first-variant values). All-`Option` structs and response types keep `Default`; string enums used only as required request fields omit it.
- **Responses are all-`Option`:** every field of every type reachable from a `Client` return type is `Option<T>` + `skip_serializing_if`. Absent keys and `null` both land as `None`, and serialized output omits absent fields rather than emitting `null`.
- **No `#[serde(default)]`** anywhere in the model tree.
- **No `deny_unknown_fields`**; unknown fields are ignored.
- **Typed `additionalProperties` maps:** use typed string-keyed map aliases instead of empty structs; keep parent response fields optional.

### Naming and request/response splits

- Inline JSON response objects use `{PascalizedOperationId}Response{Status}` (e.g., `UdfAttachResponse424`). Reachability follows `Client` return types including `error.rs` payloads (error containers are traversal edges, not wire models; their payloads follow all-`Option`).
- Single-direction schemas keep their name (all-`Option` for response-only; strict for request-only or orphan schemas).
- Bidirectional schemas split into `{Name}` (strict request) and `{Name}Response` (all-`Option` response). The analyzer resolves pairs by that exact suffix.
- Splitting propagates to nested types and shared aliases (`pub type PgTagsResponse = Vec<ResourceTagsV1Response>`). Response fields must point at `*Response` variants whenever one exists.
- Object unions duplicate `discriminated_union!` for `{Name}Response` over `*Response` variants with identical discriminator and `none unless` guards. Because the macro emits only `Deserialize`, the enum declaration and derives stay literal source for `syn`.
- String enums keep `Unknown(String)` and unions keep `Unknown(serde_json::Value)` across splits.

### Write-back conversions

- Put `TryFrom<{Name}Response> for {Name}` (returning `MissingRequiredFields`, whose `.fields()` lists missing **wire** names) or total `From` in `src/convert/<domain>.rs`. Convert each nested object individually so missing fields report at their owning level.
- Add conversions only with their first write-back caller, never speculatively. Existing conversions are public API; do not remove them.

### Enforced policy tests (`tests/spec_coverage_test.rs`)

Driven by the analyzer's `response_tree()` from `Client` return types (so new operations are covered automatically; vacuity guards prevent silent collapse):

- `every_response_tree_field_is_option` (empty exception list)
- `every_response_tree_option_field_omits_none_when_serialized`
- `models_carry_no_serde_default`
- `strict_models_do_not_implement_default` (empty exception list)
- `strict_models_with_deprecated_fields_define_new`: strict structs with a `deprecated-fields` field must define `pub fn new(<required fields>) -> Self` so Cargo feature unification never breaks callers using struct literals
- `scim_models_are_outside_the_response_tree`: unreferenced `Scim*` schemas stay strict until a `Client` method returns them
- `integer_schema_fields_are_not_typed_as_float` (exemptions via `fractional_response_exemptions` only)

Keep enforcement scoped to the response tree, never "every model type": request-only and orphan schemas resolve in request position.

## OpenAPI drift

Spec: `https://api.clickhouse.cloud/v1`. Daily workflow: `.github/workflows/openapi-drift.yml` (`python3 scripts/check-openapi-drift.py --dry-run` reproduces without opening an issue).

- Use `.agents/skills/openapi-drift-remediation/SKILL.md` for drift remediation and its `references/analyzer.md` before editing `crates/clickhouse-openapi-analyzer/` or `config.rs`.
- The Rust analyzer is the single implementation of parsing, exemptions, and comparison (`spec_coverage_test.rs` and Python call it directly; never duplicate comparison logic in Python or tests). Module cfg evaluation uses the host target, excludes `test`, treats crate features as enabled, and retains unknown custom cfgs.
- Wire names must use explicit `#[serde(rename = "...")]` literals; the analyzer rejects `rename_all`.
- Checking is direction-aware: field presence and enum values check both directions; requiredness checks **request position only** (PATCH bodies are all-optional; nullable and `deprecated` fields are always `Option<T>`; schemas with `required[]` use it, otherwise the `"Optional"` description heuristic, overridden by `partial_required_schemas` or `optional_request_schemas`).
- Two rules on every model edit:
  - Enums with `pub const VALUES` must list exactly their non-catch-all wire values (update both variant and `VALUES`).
  - Spec-deprecated fields go in `meta.rs::DEPRECATED_FIELDS` and carry `#[cfg(feature = "deprecated-fields")]` once per Rust type (`{Name}` and `{Name}Response`), typed `Option<T>` + `skip_serializing_if` so the feature stays additive. Regenerate `BETA_OPERATIONS` and `DEPRECATED_FIELDS` with `--generate-stability-lists`; never hand-edit them.

## Tests

Real cloud integration tests and 100% OpenAPI spec coverage. Call `Client` directly from Rust; cost is not a reason to skip a test.

- `tests/common/support.rs`: shared infra (polling, provisioning/cleanup, HTTP query helper), also reused by CLI live tests via `#[path]`.
- `tests/integration_test.rs`, `tests/integration_postgres_test.rs`, `tests/integration_org_test.rs`, `tests/integration_udf_test.rs`: live Cloud service, Postgres, org, and UDF lifecycles.
- `tests/client/` (`client_test` binary: `main.rs` wiremock helpers, `client.rs` auth/errors, one module per `src/client/` domain) and `tests/models/` (`models_test` binary: one module per `src/models/` domain + `cross_domain.rs`), plus `tests/model_facade_test.rs` and `tests/run_query_test.rs`.
- `tests/clickpipes/`: ClickPipes E2E (third-party-service tests run manually; CI runs `clickpipe_smoke_test` when `CLICKHOUSE_CLOUD_TEST_CLICKPIPE_SERVICE_ID` is set).
- CLI-driven live tests (`cloud clickhouse query` bind, managed-Postgres ClickPipe CDC) live in `crates/clickhousectl/tests/live_*_test.rs`.
- `tests/spec_coverage_test.rs`: vendored snapshot (default) and live spec (`#[ignore]`).
