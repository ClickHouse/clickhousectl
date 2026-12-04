---
name: openapi-drift-remediation
description: Remediates drift between the live ClickHouse Cloud OpenAPI spec and this repo: plans the split into API-library and CLI pull requests, fixes `clickhouse-cloud-api` against the spec, then exposes the change in `clickhousectl`. Use when working an OpenAPI drift issue, when `scripts/check-openapi-drift.py` or `spec_coverage_test` reports findings, or when the Cloud API spec has changed.
---

# OpenAPI drift remediation

Fix drift in two separate PR types, never combined:

- **API PR:** `clickhouse-cloud-api` (and analyzer config) only. May touch CLI code solely to keep it compiling after a breaking library type change, with zero new CLI surface and unchanged wire requests (pin with a test).
- **CLI PR:** `clickhousectl` exposure of new API surface (product decision on which commands/flags to expose). Never changes the library.

Read `crates/clickhouse-cloud-api/AGENTS.md` (model/split/write-back policy), [references/analyzer.md](references/analyzer.md) (exemptions, enums, analyzer rules), and root `AGENTS.md` before editing.

## 1. Reproduce and inventory

1. From the base branch (usually `main` or the head of an open drift stack), run `python3 scripts/check-openapi-drift.py --dry-run`. It prints `Actionable drift: <N>` on stderr and the rendered issue body on stdout without touching the snapshot (exits 0 even when drift exists; when running `openapi-drift-analyzer` directly, check `has_drift`/`actionable_count` in its JSON output).
2. Group typed findings (`spec_pointer` is RFC 6901 in the live spec; `rust_item` is the Rust target) by library domain (`src/client/<domain>.rs`, `src/models/<domain>.rs`) and CLI command group (`cloud clickhouse`, `cloud postgres`, `cloud clickpipe`, `cloud org`, ...). List cross-cutting items (enum values, deprecations, beta lists, stale exemptions, snapshot refresh) separately.

## 2. Plan the PR pairs

- One API + CLI pair when drift touches one CLI command group; one pair per command group when several groups or a new library module are affected.
- The first API PR refreshes the vendored snapshot and fixes cross-cutting findings.
- Land each API PR before its paired CLI PR. Until the final API PR lands, `spec_coverage_test` fails on remaining drift; run `cargo test -p clickhouse-cloud-api --no-fail-fast` so expected failures do not mask real ones.
- Issues: the final API PR closes the drift issue (earlier ones reference it). Open one issue per CLI PR listing planned commands and any library methods intentionally left unexposed.
- Write out the split plan first; confirm with the user if the split is non-obvious.

## 3. API PR

1. **Snapshot (first API PR only):** Replace `crates/clickhouse-cloud-api/clickhouse_cloud_openapi.json` with the exact live spec being remediated; never hand-edit it.
2. **Fix each finding at `(spec_pointer, rust_item)`:**
   - Missing/extra operations: add/remove the `Client` method in `src/client/<domain>.rs` (only intentional non-OpenAPI helpers go in `non_openapi_client_methods`).
   - Models/fields: update structs/enums/aliases with explicit `#[serde(rename = "...")]` literals (never `rename_all`) in `src/models/<domain>.rs`, and re-export from `src/models.rs`. Add `{Name}`, `{Name}Response`, or both according to direction. Do not invent models for undefined upstream `$ref`s (`missing_schema_definition`).
   - Optionality: follow `crates/clickhouse-cloud-api/AGENTS.md`.
   - Request shapes (`request_shape_mismatch`, `request_body_mismatch`, `unsupported_request_schema`): retype to the spec schema's request model. If a change alters wire payloads for valid input, confirm against live Cloud first or temporarily use `request_shape_exemptions`.
   - Request union arms (`request_union_arm_mismatch`): one tuple arm per `$ref` branch carrying its request model, plus optional `Unknown(serde_json::Value)` catch-all.
   - Enum values: update variant, wire rename, `Display`, and `pub const VALUES` (if present); keep data-carrying catch-alls.
   - Beta and deprecated fields: add any split `{Name}Response` type first, then regenerate `BETA_OPERATIONS` and `DEPRECATED_FIELDS` in `src/meta.rs` with:
     ```bash
     cargo run -p clickhouse-openapi-analyzer --bin openapi-drift-analyzer -- \
       --spec crates/clickhouse-cloud-api/clickhouse_cloud_openapi.json \
       --source-root crates/clickhouse-cloud-api/src --generate-stability-lists
     ```
     Add `#[cfg(feature = "deprecated-fields")]` on each affected Rust type (`{Name}` and `{Name}Response`) by hand.
   - Operation permissions: regenerate `src/meta/operations.rs` and format:
     ```bash
     cargo run -p clickhouse-openapi-analyzer --bin openapi-drift-analyzer -- \
       --spec crates/clickhouse-cloud-api/clickhouse_cloud_openapi.json \
       --generate-operations crates/clickhouse-cloud-api/src/meta/operations.rs
     cargo fmt --all
     ```
     Model unsupported security deliberately; never flatten it to an empty permission slice.
   - Stale exemptions: remove or narrow in `crates/clickhouse-openapi-analyzer/src/config.rs` (bar for new ones: `references/analyzer.md`).
   - Unsupported enum constraints: prefer typing the field as a concrete value enum; otherwise acknowledge the pointer in `acknowledged_unsupported_enum_pointers` with a tracking issue.
3. **Tests:** Add request-strictness and `TryFrom` write-back tests for split pairs, wiremock coverage for new methods, facade export checks, and live integration steps in the owning suite.
4. **Classifiers:** Map any added or renamed file under `crates/clickhouse-cloud-api/` in `scripts/classify-cloud-integration.py`.
5. **Changelog:** Record caller-facing changes and Rust migrations under `## Unreleased` in `crates/clickhouse-cloud-api/CHANGELOG.md` (no root `README.md` change in an API PR).
6. **Gates:** Run the API/analyzer/scripts gates from root `AGENTS.md`, `cargo check --workspace --all-features`, and both `clickhousectl` clippy configurations (library changes can break the CLI). Re-run `--dry-run`; the final API PR must report 0 actionable drift.

## 4. CLI PR

Follow `.agents/skills/add-cli-command/SKILL.md` for each new command or flag.
