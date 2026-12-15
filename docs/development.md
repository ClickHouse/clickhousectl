# Development

[Contributing](../CONTRIBUTING.md) · [All documentation](README.md)

## Code layout

| Path | Responsibility |
| --- | --- |
| `crates/clickhousectl/src/main.rs`, `cli.rs` | Entrypoint, common CLI options, output mode |
| `crates/clickhousectl/src/local/` | Local command definitions, dispatch, servers, Docker/Postgres, output |
| `crates/clickhousectl/src/version_manager/` | ClickHouse binary discovery, download, install, and symlinks |
| `crates/clickhousectl/src/cloud/<domain>.rs` or `<domain>/` | Cloud domain definitions, handlers, builders, wrappers, and tests (`mod.rs` owns `PERMISSIONS` and dispatch; `cli.rs` owns command enums; `client.rs` wraps `CloudClient`) |
| `crates/clickhousectl/src/cloud/client.rs` | Credential resolution and shared Cloud client/error handling |
| `crates/clickhousectl/src/update.rs`, `skills.rs`, `completions.rs`, `search.rs`, `timing.rs`, `stdout.rs` | Self-update, agent skills, shell completions, command search, test timing overrides, and broken-pipe-safe stdout |
| `crates/clickhouse-cloud-api/` | Published typed Cloud API client |
| `crates/clickhouse-openapi-analyzer/` | Private OpenAPI/Rust drift analyzer |
| `npm/`, `pypi/`, `scripts/` | npm shim/packaging, PyPI wheel metadata, release/CI helpers and tests |

The API and analyzer crates share [crate-level instructions](../crates/clickhouse-cloud-api/AGENTS.md). For command work, follow [add-cli-command](../.agents/skills/add-cli-command/SKILL.md). [AGENTS.md](../AGENTS.md) owns repository invariants; avoid duplicating them here.

## Local tests

Run the standard CLI gates from [Contributing](../CONTRIBUTING.md#build-and-test). Focused suites during development:

- Unit tests live beside command definitions, builders, and pure version/auth/output logic.
- `crates/clickhousectl/tests/cloud/` (one binary, one module per domain, shared helpers in `support.rs`) spawns the CLI against wiremock for multi-call flows, auth wiring, and output contracts.
- Separate binaries under `crates/clickhousectl/tests/` cover local behavior (`local_*`) and cross-cutting CLI features (`debug_log_test`, `feedback_test`, `management_json_errors_test`, `skills_usage_test`, `telemetry_test`).
- `scripts/test-postgres-integration.sh` tests `local postgres` against a real Docker daemon (`.github/workflows/test-postgres-integration.yml` runs it on PRs touching `crates/clickhousectl/src/local/**`).
- Windows builds compile out `local` and `cloud clickhouse client` (`#[cfg(unix)]`). The `test-windows` job in `.github/workflows/test-cli.yml` runs the same clippy and test feature sets as the Linux job on `windows-latest` (x64). To catch a missing `cfg` gate before CI, lint the Windows configuration from Linux or macOS with `cargo clippy -p clickhousectl --all-targets --target x86_64-pc-windows-gnu -- -D warnings` (needs `rustup target add x86_64-pc-windows-gnu` and a MinGW-w64 C compiler for the TLS crates); the GNU target shares the Windows code paths but not the MSVC linkage, so `test-windows` stays the gate.
- Windows MSVC builds link the C runtime statically (`.cargo/config.toml`, which a `RUSTFLAGS` environment variable overrides). `_build-binaries.yml` runs `scripts/check-pe-imports.sh` and fails a release `.exe` that imports a Visual C++ redistributable DLL such as `VCRUNTIME140.dll`.
- Three local tests are `#[ignore]`d and need a real server (`cargo test -p clickhousectl --test <file> -- --ignored`): `local_postgres_client_input_test` (Docker daemon), `local_client_output_contract_test` (`CHCTL_TEST_NATIVE_BINARY` and `CHCTL_TEST_NATIVE_PORT`), and `local_server_managed_config_test` (`CLICKHOUSECTL_LIVE_CLICKHOUSE_VERSION`).

Structural help, feature-flag, script, and npm checks:

```bash
cargo test -p clickhousectl --bin clickhousectl cli::tests::
cargo test -p clickhousectl --no-default-features --bin clickhousectl cli::tests::
cargo clippy -p clickhousectl --all-targets --features experimental -- -D warnings
cargo test -p clickhousectl --features debug-log --test debug_log_test
python3 -m unittest discover -s scripts/tests -p "test_*.py"
python3 scripts/check-release-versions.py
node --test npm/test/*.test.js
```

Never pin prose wording in help, README, or human output; assert codes, fields, and identifiers ([AGENTS.md](../AGENTS.md#tests)). Render help with `cargo run -q -p clickhousectl -- <command> --help` and inspect the parent screen too.

### Subprocess timing overrides

`crates/clickhousectl/src/timing.rs` reads hidden test-only millisecond overrides (invalid values fall back to the shipped default). Never document them in user help. Set them after `env_clear` (in `tests/cloud/`, use `isolated_env()` from `support.rs`):

| Variable | Shortens (shipped default) |
| --- | --- |
| `CHCTL_UDF_LOAD_TIMEOUT_MS` | `local udf deploy` reload window (10 s) |
| `CHCTL_TERM_TIMEOUT_MS` | SIGTERM grace before SIGKILL on local stop (2.5 s) |
| `CHCTL_WAIT_POLL_INTERVAL_MS` | Probe interval of every Cloud wait in `src/cloud/wait.rs` (`--wait`, `delete --force`, `udf deploy`, `udf attach --wake`; the `next` hint's `interval_seconds` for `--wait`, else 5 s); back-off after a failed probe is capped at 12 intervals (60 s) |
| `CHCTL_WAIT_TIMEOUT_MS` | Default bound of a Cloud wait when `--wait-timeout` is not given (`--wait`, `delete --force` stop, `udf attach --wake`, `udf deploy`; 600 s); a bound given on the command line (`--wait-timeout`) is used as given |
| `CHCTL_QUERY_READINESS_TIMEOUT_MS` | Query API readiness window after key bind (120 s) |
| `CHCTL_KEY_PROPAGATION_TIMEOUT_MS` | First-use key-bind propagation retry window (30 s) |
| `CHCTL_UPDATE_CHECK_TIMEOUT_MS` | Background/`--version` update check (400 ms; `0` skips; users set `CLICKHOUSECTL_NO_UPDATE_CHECK=1`, see [update check](reference/automation.md#update-check)) |
| `CHCTL_BINARY_VERSION_TIMEOUT_MS` | `local install --binary` `--version` probe (60 s) |
| `CHCTL_SKILLS_DOWNLOAD_TIMEOUT_MS` | `skills` archive download (300 s; connect 30 s) |
| `CHCTL_OAUTH_TIMEOUT_MS` | OAuth device login, polls, and refresh (30 s; connect 10 s) |
| `CHCTL_FEEDBACK_SEND_TIMEOUT_MS` | `feedback` send (10 s) |
| `CHCTL_FEEDBACK_WHOAMI_TIMEOUT_MS` | `feedback` organization lookup (5 s) |

### CI path classifiers

- `scripts/classify-cloud-integration.py` must map every file under `crates/clickhouse-cloud-api/` (keep entries for deleted/renamed paths); add CLI paths only when changes should trigger a live suite.
- `scripts/classify-install-integration.py` must map every `crates/clickhousectl/src/**/*.rs` file outside `src/cloud/` and every file under `crates/clickhousectl/tests/`. Install-relevant entries must match `.github/workflows/test-install.yml` `paths:`.
- Documentation-only paths select no live suites.

## Live Cloud integration

Use a dedicated test organization: these `#[ignore]`d suites create and modify real Cloud resources. Provide `CLICKHOUSE_CLOUD_API_KEY` and `CLICKHOUSE_CLOUD_API_SECRET` through your secret manager, then set scope variables:

```bash
export CLICKHOUSE_CLOUD_TEST_ORG_ID=<test-org-id>
export CLICKHOUSE_CLOUD_TEST_PROVIDER=aws
export CLICKHOUSE_CLOUD_TEST_REGION=eu-west-1
```

Additional variables: `CLICKHOUSE_CLOUD_TEST_SECONDARY_USER_ID` (organization suite), `CLICKHOUSE_CLOUD_POSTGRES_PRIVATE_ENDPOINT=1` (AWS private endpoint phase in Postgres suite, adds 5 to 10 min), `CLICKHOUSE_CLOUD_TEST_CLICKPIPE_SERVICE_ID` (`clickpipe_smoke_test`), AWS credentials via the default provider chain plus `eu-west-1` quota (ClickPipes E2E suites), and `CONTINUE_ON_NON_BLOCKING_FAILURES=1` (collect non-blocking failures instead of aborting).

Run from the repository root:

```bash
# Library suites (crates/clickhouse-cloud-api)
cargo test -p clickhouse-cloud-api --test integration_test --test integration_udf_test -- --ignored --nocapture
cargo test -p clickhouse-cloud-api --test integration_postgres_test -- --ignored --nocapture
cargo test -p clickhouse-cloud-api --test integration_org_test -- --ignored --nocapture

# CLI binary live suites (crates/clickhousectl)
cargo test -p clickhousectl --test live_service_query_bind_test -- --ignored --nocapture
cargo test -p clickhousectl --test live_clickpipe_postgres_cdc_test -- --ignored --nocapture

# Library ClickPipes E2E suites (crates/clickhouse-cloud-api/tests/clickpipes/)
cargo test -p clickhouse-cloud-api --test clickpipe_e2e_test -- --ignored --nocapture
cargo test -p clickhouse-cloud-api --test clickpipe_smoke_test -- --ignored --nocapture
# Per-source binaries: clickpipe_s3_test, clickpipe_kafka_test, clickpipe_kinesis_test,
# clickpipe_mongo_test, clickpipe_mysql_test, clickpipe_postgres_ec2_test
```

Notes on live suites and CI:

- `integration_udf_test` runs with the service suite and covers disposable UDFs, pagination at `limit=1`, and attachments.
- In CI, the `clickpipes` scope runs the CLI binary `live_clickpipe_postgres_cdc_test` plus optional fixture-gated `clickpipe_smoke_test` (not the per-source EC2/AWS binaries under `crates/clickhouse-cloud-api/tests/clickpipes/`).
- The read-only planner selects suites automatically on PRs; when suites are selected, apply `run-cloud-integration` to authorize the exact-SHA run (re-apply after pushes; run manual `scope=all` on the top of stacked PRs). See [the CI integration guide](../.github/CLOUD_INTEGRATION.md).

### Postgres Query API smoke test

Runs a read and an empty query against an existing Postgres service without creating resources. Set `CLICKHOUSE_CLOUD_TEST_BEARER_TOKEN` (`clickhousectl` audience OAuth token), `CLICKHOUSE_CLOUD_TEST_ORG_ID`, and `CLICKHOUSE_CLOUD_TEST_POSTGRES_SERVICE_ID` (optional: `CLICKHOUSE_CLOUD_TEST_POSTGRES_DATABASE`, `CLICKHOUSE_CLOUD_API_BASE_URL`, `CLICKHOUSE_CLOUD_QUERY_HOST`):

```bash
cargo test -p clickhouse-cloud-api --test run_query_test live_postgres_query_bearer_smoke -- --ignored --nocapture
```

## Debugging endpoints

- Cloud `--debug` prints the selected credential source and API URL to stderr.
- `--url` overrides the Cloud API base URL (accepted in release builds, hidden from help). `CLICKHOUSE_CLOUD_QUERY_HOST` overrides the Query API host separately. Saved API keys remember `--url` as `api_url`; see [authentication precedence](reference/authentication.md#authentication-precedence).
- For OAuth against an API host outside built-in mappings, set `CLICKHOUSECTL_AUTH_URL` and `CLICKHOUSECTL_CLIENT_ID` when running `cloud auth login --url <API_URL>`. Login saves the resolved config with the tokens, and refresh uses only that saved config (built-in hosts ignore the overrides). Authorization URLs must be HTTPS (HTTP allowed only for exact `localhost`, `127.0.0.0/8`, or `::1`), with no userinfo, query, or fragment; redirects are not followed.
- Set `DO_NOT_TRACK=1` for local development checks.

## Invocation debug log

Build with the internal `debug-log` feature and point `CLICKHOUSECTL_DEBUG_LOG` at a JSONL file (resolved relative to cwd; unset writes nothing; completions and `telemetry send` are excluded):

```bash
cargo build -p clickhousectl --features debug-log
CLICKHOUSECTL_DEBUG_LOG=/tmp/chctl.jsonl target/debug/clickhousectl local list
```

Each line records `timestamp`, `pid`, `version`, raw `argv`, `cwd`, `env` (`CLICKHOUSE_*`, `CLICKHOUSECTL_*`, `CHCTL_*`, `CI`, `DO_NOT_TRACK`), `.env` values read, detected `agent`, `json_output`, `outcome` (`exit` or `exec`), `exit_code`, and `duration_ms`. **Nothing is redacted**; treat the file as secret. Never enable `debug-log` in releases (`release.yml` rejects binaries containing it).

## Telemetry changes

`crates/clickhousectl/src/telemetry.rs` builds events from compiled-in argument definitions (`DefName`), never raw values; `src/failure.rs` defines the bounded failure vocabulary.

- Classify Cloud library errors through `CloudClient::convert_error*`; local failures automatically use `local::output::error_code` via `LocalErrorOutput::from_error`.
- Add a stage only at the owning boundary (first stage wins) and preserve the failure object when rewriting diagnostics.
- Never derive telemetry categories from free text; verify both default and `--no-default-features` builds.

## Experimental builds

Gate unreleased Cloud capabilities behind Cargo features in `crates/clickhousectl/Cargo.toml` under the `experimental` umbrella (currently empty when nothing is gated). Never enable `experimental` in `default`, and never use `--all-features` for experimental binaries (which would enable `debug-log` and `deprecated-fields`). Remove feature gates when promoting to GA.

Maintainers can build and publish a pre-release (`experimental-YYYYMMDD-HHMMSS-<shortsha>`, keeping the 5 newest):

```bash
gh workflow run experimental-release.yml -R ClickHouse/clickhousectl --ref my-branch -f note="Testing preview feature"
```

Install an experimental build (or pin `--tag`), then return to stable:

```bash
curl -fsSL https://raw.githubusercontent.com/ClickHouse/clickhousectl/main/scripts/install-experimental.sh | sh
curl -fsSL https://clickhouse.com/cli | sh
```

Experimental builds hold no publishing/AWS/OIDC credentials, never touch `builds.clickhouse.com`, report `<version>-experimental...` in `--version`/`User-Agent`/telemetry/feedback, and disable self-updates so testers are not silently downgraded.

For the macOS signing and build provenance design (on hold) and the signing handoff diagnostic, see [Release signing and provenance](release-signing.md).

## API library development

Covers `crates/clickhouse-cloud-api/` and the private `crates/clickhouse-openapi-analyzer/` crate. Follow [crate instructions](../crates/clickhouse-cloud-api/AGENTS.md) for model/client rules and record caller-facing changes in [CHANGELOG.md](../crates/clickhouse-cloud-api/CHANGELOG.md). All commands run from the repository root.

### Crate structure

| Path (under `crates/clickhouse-cloud-api/`) | Purpose |
| --- | --- |
| `src/client.rs`, `src/client/*.rs` | `Client`, HTTP machinery, and per-domain endpoint methods |
| `src/models.rs`, `src/models/*.rs` | Public facade and per-domain models (`clickpipes/` by source, `clickstack/` by resource) |
| `src/meta.rs`, `src/meta/operations.rs` | Stability lists (`BETA_OPERATIONS`, `DEPRECATED_FIELDS`) and generated operation permission catalog |
| `src/convert.rs`, `src/convert/*.rs`, `src/serde_helpers.rs` | Response-to-request conversions and serde helpers |
| `src/error.rs` | Public `Error` enum |
| `clickhouse_cloud_openapi.json`, `tests/spec_coverage_test.rs` | Checked-in OpenAPI snapshot and drift-analyzer test consumer |

Field optionality and serde rules live in [crates/clickhouse-cloud-api/AGENTS.md](../crates/clickhouse-cloud-api/AGENTS.md). Note on tri-state timestamps: API key PATCH expiry uses `Option<Option<jiff::Timestamp>>` (`None` unchanged, `Some(Some(t))` set, `Some(None)` clear), while API key creation uses `Option<jiff::Timestamp>`.

### Tests, generators, and OpenAPI drift analyzer

```bash
cargo test -p clickhouse-cloud-api
cargo test -p clickhouse-openapi-analyzer
python3 scripts/check-openapi-drift.py --dry-run

# Regenerate stability lists (paste into src/meta.rs)
cargo run -p clickhouse-openapi-analyzer --bin openapi-drift-analyzer -- \
  --spec crates/clickhouse-cloud-api/clickhouse_cloud_openapi.json \
  --source-root crates/clickhouse-cloud-api/src --generate-stability-lists

# Regenerate operation permission catalog in src/meta/operations.rs
cargo run -p clickhouse-openapi-analyzer --bin openapi-drift-analyzer -- \
  --spec crates/clickhouse-cloud-api/clickhouse_cloud_openapi.json \
  --generate-operations crates/clickhouse-cloud-api/src/meta/operations.rs
cargo fmt --all
```

`clickhouse-openapi-analyzer` (report schema version `13`, `REPORT_SCHEMA_VERSION`) recursively parses `client.rs`, `models.rs`, and `meta.rs` to verify operations, parameters, permissions (`check_operation_permissions`), stability lists, enums, and both response and request payload shapes (including generic type-argument substitution, flattened wrappers, typed maps, and `oneOf`/`anyOf` request union arms). Deliberate runtime divergences live in `crates/clickhouse-openapi-analyzer/src/config.rs`, and stale exemptions fail analysis.

For exact exemption key formats, finding codes, and the full remediation workflow, see [openapi-drift-remediation](../.agents/skills/openapi-drift-remediation/SKILL.md) and its [analyzer reference](../.agents/skills/openapi-drift-remediation/references/analyzer.md).
