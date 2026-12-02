# Development

[Contributing](../CONTRIBUTING.md) · [All documentation](README.md)

## Code layout

| Path | Responsibility |
| --- | --- |
| `crates/clickhousectl/src/main.rs`, `cli.rs` | Entrypoint, common CLI options, output mode |
| `crates/clickhousectl/src/local/` | Local command definitions, dispatch, servers, Postgres (`postgres.rs` chooses the runtime; `pg_binaries.rs` and `pg_native.rs` are the native one, `docker.rs` the Docker one), output |
| `crates/clickhousectl/src/cloud/<domain>.rs` | Cloud domain definitions, handlers, builders, wrappers, tests |
| `crates/clickhousectl/src/cloud/<domain>/` | A large Cloud domain: `PERMISSIONS` and dispatch in `mod.rs`, command enums and shared arg groups in `cli.rs` (a source-specific arg struct may sit with its builder, as in `clickpipes/sources/<kind>.rs`), `CloudClient` wrappers in `client.rs`, one file per command family, tests beside the code they test |
| `crates/clickhousectl/src/cloud/client.rs` | Credential resolution and shared Cloud client/error handling |
| `crates/clickhousectl/src/stdout.rs` | CLI-owned stdout and typed broken-pipe handling |
| `crates/clickhouse-cloud-api/` | Published typed API client |
| `crates/clickhouse-openapi-analyzer/` | Private OpenAPI/Rust drift tooling |

The API/analyzer crates share [crate-level instructions](../crates/clickhouse-cloud-api/AGENTS.md). For command work, follow [add-cli-command](../.agents/skills/add-cli-command/SKILL.md) and its local/Cloud references. [AGENTS.md](../AGENTS.md) owns the invariants; avoid duplicating them in each procedure.

## Experimental builds

Features that depend on unreleased ClickHouse Cloud capabilities can be merged behind Cargo feature flags and tested internally or with private-preview users without shipping in standard releases.

### Gating a feature

1. Define a feature in `crates/clickhousectl/Cargo.toml` (and in `crates/clickhouse-cloud-api/Cargo.toml` if the library crate also gates it) and add it to the `experimental` umbrella feature:
   ```toml
   experimental = ["my-feature"]
   my-feature = ["clickhouse-cloud-api/my-feature"]
   ```
   Never enable `experimental` in `default`, and never use `--all-features` to build experimental binaries (which would also enable `debug-log` and `deprecated-fields`).
2. Keep gated code building, linted, and tested with `cargo clippy -p clickhousectl --all-targets --features experimental -- -D warnings` and `cargo test -p clickhousectl --features experimental`.
3. When the feature is ready for general availability, remove its `#[cfg(feature = "...")]` gates and remove it from `experimental`.

### Triggering an experimental build

Maintainers with write access can trigger `.github/workflows/experimental-release.yml` from `main` or any repository branch (never forks):

```sh
gh workflow run experimental-release.yml -R ClickHouse/clickhousectl
# Or from a specific branch with an optional note:
gh workflow run experimental-release.yml -R ClickHouse/clickhousectl --ref my-branch -f note="Testing access requests"
```

The workflow builds all four release targets via `.github/workflows/_build-binaries.yml` with `--features experimental`, publishes a GitHub **Pre-release** tagged `experimental-YYYYMMDD-HHMMSS-<shortsha>` with `SHA256SUMS`, and prunes older experimental pre-releases to keep the 5 newest.

### Installing an experimental build

Install the latest experimental pre-release (replaces `~/.local/bin/clickhousectl` and `chctl`, verified against the release's `SHA256SUMS`):

```sh
curl -fsSL https://raw.githubusercontent.com/ClickHouse/clickhousectl/main/scripts/install-experimental.sh | sh
```

To pin a specific build from the GitHub Releases page:

```sh
curl -fsSL https://raw.githubusercontent.com/ClickHouse/clickhousectl/main/scripts/install-experimental.sh | sh -s -- --tag experimental-YYYYMMDD-HHMMSS-<shortsha>
```

To return to the latest stable release:

```sh
curl -fsSL https://clickhouse.com/cli | sh
```

### Isolation and runtime behaviour

- **Never served to normal users:** `experimental-release.yml` holds no OIDC (`id-token: write`), AWS, crates.io, npm, or PyPI credentials, never touches `builds.clickhouse.com` or `latest.txt`, uses non-`v*` tags (so `release.yml` never triggers and `clickhousectl update` / `install.sh` reject them), and publishes with `--prerelease --latest=false` (excluded from GitHub's `/releases/latest`).
- **Always identified as experimental:** Local (`cargo build --features experimental`) and CI experimental builds report `<version>-experimental...` in `--version`, `User-Agent`, telemetry, feedback, and debug logs.
- **Inert updater:** In experimental builds, `clickhousectl update`, `clickhousectl update --check`, and background update checks make no network calls and report the running experimental build as up to date so testers are never silently downgraded to stable.

## macOS build provenance

`release.yml` calls `macos-build.yml` by its full merged commit SHA, with no
inputs or secrets. Build jobs have no OIDC or AWS credentials. A separate job
attests the raw binaries and their receipt.

Source must be a pushed `vX.Y.Z` tag naming an exact reviewed PR merge into
`main` or a single-level `release/*` branch. The released tree must equal the
approved PR head. Source branches need active organization rules blocking
deletion/force-push and requiring fresh, last-push-separated approval.
Approval must come from a human writer other than the PR author or linked
commit contributors; missing linked identities are rejected.
Patch history must be linear, with every commit reviewed back to `main`
(maximum 200 commits). Use squash merges or single-commit rebases.

`main` history is a trusted baseline, not retrospectively checked. Review
permissions are current; linked Git identities do not prove actual authorship.
Audit organization-rule bypass access separately before enabling signing.

Caller permissions: `contents: read`, `pull-requests: read`, `actions: read`,
`id-token: write`, `attestations: write`. Verification needs source-repository
PR/reviewer, artifact and attestation read access; cross-repository
`GITHUB_TOKEN` access must be checked, not assumed.

The handoff is a flat directory containing exactly two raw Mach-O binaries
and one receipt. Download the exact workflow output IDs (`aarch64-artifact-id`,
`x86-artifact-id`, `receipt-artifact-id`), not name patterns, to preserve
failed-job reruns. Use the pinned download action or a REST stream;
`gh run download` 2.105.0 assumes ZIP. The two binaries can come from different
attempts, but the receipt must match the builder's `receipt-run-attempt`
output. Do not use the latest run attempt when the receipt job did not rerun.
The verifier requires `gh >= 2.102.0` and one signed statement naming exactly
the receipt and both binaries. It checks the pinned builder, the `release.yml`
caller at the tag ref, the exact receipt ID and attempt, and each artifact's
metadata and bytes.

`check-release-source.py` runs in the producer. It requires the `clickhousectl`
tag-push context and rejects a separate signing job's context. Before requesting
signing credentials, independently verify the originating release and workflow
run through GitHub, then verify the artifacts with the approved builder's helper
and the expected values from that evidence:

```bash
python3 builder/scripts/release_artifacts.py verify \
  --directory "$UNSIGNED_DIRECTORY" --source-sha "$SOURCE_SHA" \
  --ref "$RELEASE_REF" --run-id "$RUN_ID" \
  --run-attempt "$RECEIPT_RUN_ATTEMPT" --receipt-artifact-id "$RECEIPT_ARTIFACT_ID" \
  --approved-builder-sha "$APPROVED_BUILDER_SHA"
```

Before enabling signing, complete an authorized-tag build and receipt verification.
Do not bypass a failed check or publish unsigned as a fallback.

## First signed release

The standard release uses `_build-binaries.yml` for Linux archives and smoke
tests. Only the pinned `macos-build.yml` produces macOS signing inputs.

For an approved tag push, use the `macos-build` job's receipt artifact ID and
the release run ID to start the manual workflow in `ClickHouse/macos-signing`.
Leave the public run waiting at `signed-release-publish`. A source PR merge or
an uploaded unsigned artifact does not authorize publication.

After the private workflow accepts the Apple submission and both native
checks pass, a maintainer moves the exact `macos-release.zip` artifact to an
approved private S3 staging location. Set `MACOS_RELEASE_BUNDLE_URL` as a
temporary, GET-only presigned URL in the `signed-release-publish` environment.
This is access to one object, not a token for the private repository.

Set `MACOS_RELEASE_SIGNER_SHA` and `MACOS_RELEASE_LEAF_SHA256` from the
reviewed signer and certificate pins, not the bundle. Product Security
verifies the independent signing audit, matches it to the private
run, records that decision, and sets `MACOS_RELEASE_AUDITED_BUNDLE_SHA256`
from the private job before approving the protected environment. Require a
reviewer distinct from the trigger actor and disable admin bypass. Remove the
short-lived URL and audited bundle digest after use.

The gate checks the bundle, tag, source SHA, release run, actual receipt
attempt, signer, certificate, accepted notarization, and both native receipts.
The signing evidence stays private. The public Actions artifact and GitHub
release contain only the verified archives and `SHA256SUMS`. Every publisher
depends on the gate. S3 retries accept existing bytes only if identical.
On a failed-job rerun, reuse the approved artifact IDs and hashes. A full
rerun creates new build evidence and needs a fresh approval; it must not
overwrite a different existing S3 release.

npm platform packages and PyPI wheels repackage the exact binaries from the
approved release archives, including both macOS architectures. Neither
package job rebuilds the executables.

Do not push a proof tag through the legacy release workflow.

## Local tests

Run the standard CLI gates from [Contributing](../CONTRIBUTING.md#build-and-test). Pick focused checks during development:

- Clap parsing and request builders have tests beside command definitions.
- `crates/clickhousectl/tests/cloud/` (one test binary, one module per Cloud domain, shared helpers in `support.rs`) spawns the binary against wiremock for Cloud handler behaviour that the unit tests can't reach: multi-call flows, error paths, auth wiring, and output contracts. [AGENTS.md](../AGENTS.md#tests) holds the rule for what belongs there.
- Local subprocess tests use separate `local_*` binaries for each concern.
- `local_postgres_native_test` covers the native `local postgres` runtime with neither the network nor a real PostgreSQL: it points `CLICKHOUSECTL_POSTGRES_BUNDLES_URL` at a `file://` directory holding a manifest and a small bundle whose programs are shell scripts.
- `scripts/test-postgres-integration.sh` is an edge-case battery for the Docker runtime of `local postgres` (`start --docker`) against a real Docker daemon; `.github/workflows/test-postgres-integration.yml` runs it on PRs that touch `crates/clickhousectl/src/local/**`, and it can be run by hand with a built binary.
- Pure version/auth/output logic uses inline tests.
- Three local tests are `#[ignore]`d because they need a real server, and no workflow runs them; run one with `cargo test -p clickhousectl --test <file> -- --ignored`: `local_postgres_client_input_test` needs a running Docker daemon, `local_client_output_contract_test` needs `CHCTL_TEST_NATIVE_BINARY` and `CHCTL_TEST_NATIVE_PORT` for a disposable server, and `local_server_managed_config_test` needs `CLICKHOUSECTL_LIVE_CLICKHOUSE_VERSION` set to an installed version.

Subprocess tests must not wait out production timeouts. `crates/clickhousectl/src/timing.rs` reads hidden overrides, each a whole number of milliseconds; any other value keeps the shipped default. They are for tests only, so no help text or user guide mentions them. Set them on the spawned command, after any `env_clear`:

| Variable | Shortens |
| --- | --- |
| `CHCTL_UDF_LOAD_TIMEOUT_MS` | `local udf deploy` reload window (10 s) |
| `CHCTL_TERM_TIMEOUT_MS` | SIGTERM grace before SIGKILL on local stop (2.5 s) |
| `CHCTL_SERVICE_STOP_POLL_INTERVAL_MS` | `cloud clickhouse delete --force` stop poll interval (5 s) |
| `CHCTL_SERVICE_STOP_TIMEOUT_MS` | `cloud clickhouse delete --force` stop wait (600 s) |
| `CHCTL_UDF_POLL_INTERVAL_MS` | `cloud udf` service poll interval (5 s) |
| `CHCTL_QUERY_READINESS_TIMEOUT_MS` | Query API readiness window after a key bind (120 s) |
| `CHCTL_KEY_PROPAGATION_TIMEOUT_MS` | Retry window for a first-use key-binding upsert while the key propagates (30 s) |
| `CHCTL_UPDATE_CHECK_TIMEOUT_MS` | Implicit update check (400 ms), run in the background by commands and awaited by `--version`; `0` skips the request. `update` still makes its explicit check. Users turn the check off with `CLICKHOUSECTL_NO_UPDATE_CHECK=1` (see the automation reference) |
| `CHCTL_BINARY_VERSION_TIMEOUT_MS` | `local install --binary` wait for the file's `--version` (60 s) |
| `CHCTL_SKILLS_DOWNLOAD_TIMEOUT_MS` | `skills` archive download, body included (300 s; connecting is capped at 30 s) |
| `CHCTL_OAUTH_TIMEOUT_MS` | Each OAuth request: device login, its polls, and token refresh, body included (30 s; connecting is capped at 10 s) |
| `CHCTL_FEEDBACK_SEND_TIMEOUT_MS` | `feedback` send (10 s) |
| `CHCTL_FEEDBACK_WHOAMI_TIMEOUT_MS` | `feedback` Cloud organization lookup (5 s) |

Add a new override to that module rather than parsing an environment variable at the call site. Every subprocess test clears the inherited environment and sets `HOME` to a directory the test owns, so a developer's credentials, proxies and coding-agent variables never change the result. In `tests/cloud/`, use `isolated_env()` from `support.rs` in place of `env_clear()`: it clears the environment and turns the update check off.

The native `local postgres` runtime fetches PostgreSQL builds from one base URL: either `manifest.json` directly (with assets resolved relative to the final redirected URL) or `latest.txt` pointing to an immutable `<tag>/manifest.json` directory (`builds.clickhouse.com` layout), with the tarballs named by file next to the manifest and each `sha256` checked before extraction. `CLICKHOUSECTL_POSTGRES_BUNDLES_URL` replaces that base with another `https://` URL or with a `file:///absolute/directory`, for tests and for trying a build before it is published. Requests to it carry no credentials. The manifest has `"schema": 1` and a `bundles` array of `{postgres_version, postgres_major, extensions, target, file, sha256}`; targets are `aarch64-apple-darwin`, `x86_64-apple-darwin`, `aarch64-unknown-linux-musl` and `x86_64-unknown-linux-musl`. A tarball holds one top-level directory, named as the file without `.tar.gz`, with `bin/`, `lib/` and `share/`.

Structural help tests check the full command tree, descriptions, shared flags, and agent context limits. CI runs them with default features only, so run the second command yourself when a change depends on telemetry or feedback being compiled out:

```bash
cargo test -p clickhousectl --bin clickhousectl cli::tests::
cargo test -p clickhousectl --no-default-features --bin clickhousectl cli::tests::
python3 -m unittest discover -s scripts/tests -p 'test_*.py'
```

Never pin wording in help, README, error messages or human output; assert codes, fields and identifiers instead ([AGENTS.md](../AGENTS.md#tests)). Verify commands with `cargo run -q -p clickhousectl -- <command> --help` and inspect the parent screen too.

Each classifier fails closed for one set of paths, and a new or renamed file needs an entry only in the matching one:

- `scripts/classify-cloud-integration.py`: any file under `crates/clickhouse-cloud-api/` (`src/`, `tests/`, other `.rs`). An unmapped path selects all live Cloud suites, and a unit test requires every current file to be mapped. Keep entries for deleted or renamed paths so those diffs still select the right suites. Files elsewhere, including all of `crates/clickhousectl/` and the analyzer, select no suite by default; add a CLI path only when a change to it should select a live suite.
- `scripts/classify-install-integration.py`: a `crates/clickhousectl/src/**/*.rs` file outside `src/cloud/`, or any file under `crates/clickhousectl/tests/`, must be listed as install-relevant or not. A test requires every current file to be listed. Install-relevant entries must also be added to `.github/workflows/test-install.yml` `paths:`; a test checks the two match.

Documentation paths alone do not select live suites.

## Handoff diagnostic

Run the **Handoff diagnostic** workflow on `main` with `valid` to check the
diagnostic round trip. Run it again with `mismatched-attempt` to check that a
malformed request is rejected. Both scenarios succeed only after an authenticated
response for that run and attempt; a timeout or verification error fails the job.
The repository variable `HANDOFF_REPLY_APP_ID` identifies the trusted reply App.
This diagnostic is neither a required status check nor a signing result.

## Live Cloud integration

Use a dedicated test workspace: these tests create and change real Cloud resources. Maintainer labels, exact-SHA overrides, stacked-PR policy, and required checks are documented in [the CI guide](../.github/CLOUD_INTEGRATION.md). Affected suites run with `run-cloud-integration`; the decision check passes without the label when no suites are selected.

The library's suites cover services (`integration_test`), UDFs (`integration_udf_test`, run with the service suite), Postgres (`integration_postgres_test`), organization access (`integration_org_test`), and ClickPipes (`tests/clickpipes/`; only Postgres CDC runs in CI).

Provide API credentials through your secret manager and set the test scope:

```bash
export CLICKHOUSE_CLOUD_TEST_ORG_ID=<test-org-id>
export CLICKHOUSE_CLOUD_TEST_PROVIDER=aws
export CLICKHOUSE_CLOUD_TEST_REGION=eu-west-1
```

`CLICKHOUSE_CLOUD_API_KEY` and `CLICKHOUSE_CLOUD_API_SECRET` are required. The organization suite also requires `CLICKHOUSE_CLOUD_TEST_SECONDARY_USER_ID` for a second user in the test organization.

```bash
cargo test -p clickhouse-cloud-api --test integration_test --test integration_udf_test -- --ignored --nocapture
cargo test -p clickhouse-cloud-api --test integration_postgres_test -- --ignored --nocapture
cargo test -p clickhouse-cloud-api --test integration_org_test -- --ignored --nocapture
```

Failures fail the run by default. `CONTINUE_ON_NON_BLOCKING_FAILURES=1` collects non-blocking capability failures for a final summary while continuing.

## Debugging endpoints

Cloud `--debug` prints the selected credential source and API URL. For a non-production control plane, `--url` overrides the Cloud API base URL; release builds accept it but hide it from help. `CLICKHOUSE_CLOUD_QUERY_HOST` separately overrides the Query API host. An API key saved by `cloud auth login --api-key … --url <API_URL>` remembers that API, so later commands need no `--url`, and a different `--url` is refused; see [saved API keys](reference/authentication.md#credential-precedence).

For OAuth login to an API host outside the built-in mappings, set `CLICKHOUSECTL_AUTH_URL` and `CLICKHOUSECTL_CLIENT_ID` when running `cloud auth login --url <API_URL>`; login saves the resolved configuration with the tokens, and refresh uses that saved configuration rather than the current environment. Built-in hosts ignore these overrides. Token files must include the complete configuration; older files without it require a new login, including for built-in hosts. Refresh never consults the built-in mappings or environment.

The authorization URL must use HTTPS; HTTP is allowed only for exact `localhost` or a loopback IP address (`127.0.0.0/8` or `::1`). Userinfo, query strings, and fragments are rejected. OAuth requests do not follow redirects, so configure the final authorization server URL. Saved authorization URLs are validated when loading tokens as well.

Keep tests isolated from real credentials and telemetry. Use the existing temporary-project and local-mock patterns in subprocess tests and set `DO_NOT_TRACK=1` for development checks.

## Invocation debug log

For agent-experience experiments, build with the internal `debug-log` feature and set `CLICKHOUSECTL_DEBUG_LOG` to a file path:

```bash
cargo build -p clickhousectl --features debug-log
CLICKHOUSECTL_DEBUG_LOG=/tmp/chctl.jsonl target/debug/clickhousectl local list
```

Each invocation appends one JSON line with `timestamp`, `pid`, `version`, raw `argv`, `cwd`, `env` (`CLICKHOUSE_*`, `CLICKHOUSECTL_*`, `CHCTL_*`, `CI`, `DO_NOT_TRACK`), the `.env` file and values read, the detected `agent`, the effective `json_output`, `outcome` (`exit`, or `exec` for a native-client handoff, whose `exit_code` is `null`), `exit_code` and `duration_ms`. A relative path resolves against the working directory. With the variable unset nothing is written. Shell completion and the hidden `telemetry send` child are not logged.

Nothing is redacted: credentials passed as flags, environment variables or `.env` values are written in plain text, so treat the log as secret. The feature is off by default and must never be enabled in a release; `release.yml` fails if a release binary contains it.

## Telemetry changes

The [user telemetry reference](reference/telemetry.md) describes what is recorded and how to disable it. `src/telemetry.rs` builds events from argument definitions, not raw values; `src/failure.rs` defines the bounded failure vocabulary. Paths here are relative to `crates/clickhousectl/`.

Classify library errors through `CloudClient::convert_error*`. Local failures need no extra call: `main` records `local::output::error_code`, the same classification as the `--json` error object, so a new local error variant is classified for telemetry when it is mapped in `LocalErrorOutput::from_error`. Add a stage only at the boundary that owns it; the first stage wins. Preserve the failure object when rewriting diagnostics. Never derive classification from free text or introduce arbitrary values into telemetry fields. Validate both default and telemetry-compiled-out configurations when changing this code.

## API library development

This section covers `clickhouse-cloud-api` and the private `clickhouse-openapi-analyzer`. The rules for model, client and analyzer changes are in the [crate instructions](../crates/clickhouse-cloud-api/AGENTS.md); caller-facing changes go in the [library changelog](../crates/clickhouse-cloud-api/CHANGELOG.md). Paths are relative to `crates/clickhouse-cloud-api/` and commands run from the repository root.

### Structure

| Path | Purpose |
|------|---------|
| `src/client.rs`, `src/client/*.rs` | `Client`, shared HTTP machinery, and per-domain endpoint methods |
| `src/models.rs`, `src/models/*.rs` | Public facade/macro and private per-domain request/response models (`src/models/clickpipes/` is split by source kind, `src/models/clickstack/` by resource) |
| `src/convert.rs`, `src/convert/*.rs` | Conversion error and per-domain response-to-request conversions |
| `src/error.rs` | `Error` and its variants (listed in the crate README) |
| `clickhouse_cloud_openapi.json` | Checked-in copy of the spec (used by tests) |
| `tests/spec_coverage_test.rs` | Thin snapshot/live-spec consumer of the shared drift analyzer |
| `../clickhouse-openapi-analyzer` | Canonical Rust/OpenAPI parsing, comparison, report, and exemptions |

### Field optionality

The OpenAPI spec uses two conventions for marking fields required vs optional:

- **Schemas with a `required` array** (newer/beta endpoints) use standard OpenAPI semantics.
- **Schemas without `required`** (GA/legacy endpoints) treat fields whose description starts with `"Optional"` as optional. Everything else is implicitly required.
- **Known partial `required` arrays** use the union of that array and the description heuristic, as configured by the analyzer.

Additional rules:

- **PATCH request schemas** (name contains `Patch` and ends with `Request`) are always all-optional.
- **Nullable fields** (`type: ["string", "null"]` or `oneOf` with null) are always `Option<T>`, even if required.

In `src/models/<domain>.rs`, request fields follow those rules: required non-nullable fields use `T`, while optional or nullable fields use `Option<T>`. Every response field uses `Option<T>` plus `skip_serializing_if`, so missing keys and explicit `null` deserialize natively to `None` and absent fields are omitted when serialized. `#[serde(default)]` is banned because it can fabricate required request values and is redundant for `Option` response fields. For the same reason, a struct with a required field does not implement `Default`.

API key PATCH expiry uses `Option<Option<DateTime<Utc>>>`: `None` leaves the current expiry unchanged, `Some(Some(time))` sets it, and `Some(None)` removes it. These three states survive serialization and deserialization. API key creation still uses `Option<DateTime<Utc>>`, where omission creates a key without an expiry.

### Generators and drift check

```bash
# Print the BETA_OPERATIONS and DEPRECATED_FIELDS declarations for src/meta.rs
cargo run -p clickhouse-openapi-analyzer --bin openapi-drift-analyzer -- \
  --spec crates/clickhouse-cloud-api/clickhouse_cloud_openapi.json \
  --source-root crates/clickhouse-cloud-api/src --generate-stability-lists

# Regenerate the operation catalog in src/meta/operations.rs (then cargo fmt --all)
cargo run -p clickhouse-openapi-analyzer --bin openapi-drift-analyzer -- \
  --spec crates/clickhouse-cloud-api/clickhouse_cloud_openapi.json \
  --generate-operations crates/clickhouse-cloud-api/src/meta/operations.rs

# Check for drift between the live spec and the library (dry run)
python3 scripts/check-openapi-drift.py --dry-run
```

Replace both `meta.rs` declarations with the printed output. Add a split `{Name}Response` type before generating, so its deprecated fields are listed too.

Field optionality is maintained by hand. Edit the owning model domain file when the drift check flags a mismatch, and add new domain types to the private module and facade re-exports in `models.rs`.

### Testing

```bash
cargo test -p clickhouse-cloud-api          # all tests
cargo test -p clickhouse-openapi-analyzer   # analyzer fixtures + executable parity
cargo test -p clickhouse-cloud-api --test spec_coverage_test # shared snapshot report
cargo test -p clickhouse-cloud-api --test client_test        # wiremock client tests
cargo test -p clickhouse-cloud-api --test models_test        # serde round trips
```

Live-API lifecycle suites are `#[ignore]`d by default (they provision real resources):

```bash
cargo test --test integration_test -- --ignored --nocapture           # ClickHouse service CRUD
cargo test --test integration_udf_test -- --ignored --nocapture       # UDF versions and lists
cargo test --test integration_postgres_test -- --ignored --nocapture  # Postgres service CRUD
```

ClickPipes E2E binaries live under `tests/clickpipes/` and are declared as named `[[test]]` entries in `Cargo.toml`. Each per-source binary provisions its own ClickHouse Cloud service and exercises one source; `clickpipe_e2e_test` runs every stage in parallel against a single shared service:

```bash
cargo test --test clickpipe_e2e_test -- --ignored --nocapture            # all sources, one CHC service
cargo test --test clickpipe_s3_test -- --ignored --nocapture             # per-source: S3
cargo test --test clickpipe_kafka_test -- --ignored --nocapture          # per-source: Kafka (Redpanda)
cargo test --test clickpipe_kinesis_test -- --ignored --nocapture        # per-source: Kinesis
cargo test --test clickpipe_mongo_test -- --ignored --nocapture          # per-source: MongoDB
cargo test --test clickpipe_mysql_test -- --ignored --nocapture          # per-source: MySQL
cargo test --test clickpipe_postgres_ec2_test -- --ignored --nocapture   # per-source: Postgres-on-EC2
cargo test --test clickpipe_smoke_test -- --ignored --nocapture          # create-only smoke against a shared service
```

The suites load AWS credentials through the default provider chain: environment variables, shared profiles, SSO, `aws login` sessions, or `credential_process`.

All require `CLICKHOUSE_CLOUD_API_KEY`, `CLICKHOUSE_CLOUD_API_SECRET`, `CLICKHOUSE_CLOUD_TEST_ORG_ID`, `CLICKHOUSE_CLOUD_TEST_PROVIDER`, and `CLICKHOUSE_CLOUD_TEST_REGION` in the environment, and are wired into the scheduled `Cloud Integration` GitHub Actions workflow. The ClickPipes E2E suites additionally need AWS credentials and an `eu-west-1` region quota; `clickpipe_smoke_test` reads a pre-provisioned service ID from `CLICKHOUSE_CLOUD_TEST_CLICKPIPE_SERVICE_ID`. The Postgres suite's private endpoint phase runs only on AWS with `CLICKHOUSE_CLOUD_POSTGRES_PRIVATE_ENDPOINT` set, because private endpoints need an organization with the feature enabled; creation adds 5 to 10 minutes.

Two live tests drive the real `clickhousectl` binary, so they live in the CLI crate as `crates/clickhousectl/tests/live_*_test.rs`. Cargo builds the binary for them, and they share the library's harness in `crates/clickhouse-cloud-api/tests/common/` through `#[path]`. They need the same Cloud environment variables, are `#[ignore]`d, and assert JSON error codes, exit codes and Cloud API state rather than CLI wording. The published `clickhousectl` crate ships only `src/**` (plus `LICENSE` and the root README), because those `#[path]` includes point outside the crate. The CLI sources each test drives also select its live suite: `services/query.rs` and `services/query_key.rs` select `service`, and the `clickpipe create postgres` path (`clickpipes/create.rs`, `destination.rs`, `table_mapping.rs`, `sources/mod.rs`, `sources/postgres.rs`) selects `clickpipes`:

```bash
cargo test -p clickhousectl --test live_service_query_bind_test -- --ignored --nocapture     # service query first-use bind
cargo test -p clickhousectl --test live_clickpipe_postgres_cdc_test -- --ignored --nocapture # CHC-managed Postgres CDC via CLI
```

The managed-Postgres target uses the CLI's default table mapping and compares exact source and destination IDs and values after snapshot, INSERT, UPDATE, and DELETE. Destination reads use `FINAL WHERE _peerdb_is_deleted = 0`.

The trusted planner runs automatically on every same-repository PR push and selects suites from that PR's merge-base-to-head diff; it is read-only and never receives Cloud secrets. When it selects no live suites, the `Cloud integration decision` check turns green with no action needed. When live suites are selected, the decision check names them and stays `action_required` until `run-cloud-integration` is applied — the labeled event is the one-shot, exact-SHA authorization that admits the environment-bearing job, so re-apply the label after any push. Unknown API source or test paths select all suites, and changes to the classifier, its tests, or the workflow also select all suites through an independent workflow guard. Manual `Cloud Integration` dispatches accept `scope=all`, `service`, `postgres`, `organization`, or `clickpipes`. The focused scopes run only their corresponding suite; `clickpipes` runs Postgres CDC plus the fixture-gated smoke test, while `all` runs all four mandatory suites plus that optional smoke test. Because stacked-PR diffs exclude inherited changes, manually run `scope=all` against the top stack branch for full-stack validation.

`spec_coverage_test` sends the checked-in sources and snapshot through the
private `clickhouse-openapi-analyzer` crate. The analyzer recursively traverses
the module trees rooted at `client.rs`, `models.rs`, and `meta.rs`, including
private per-domain files. That same analyzer powers the scheduled live-spec
issue, so operation, model, field, optionality, beta, deprecation, enum,
snapshot, and stale-exemption findings share one implementation. The single
ignored test runs the same report against the live spec. The analyzer also checks
inline union payload fields and request requiredness. Report schema version 10 also
compares effective operation parameters against the snapshot (additions, removals,
requiredness, and schema constraints), resolving local references and ignoring
prose/example changes. Missing Rust arguments and incompatible optionality or
scalar/array shapes remain actionable even after a snapshot refresh. Array
arguments may use a pluralized name and represent omission with an empty slice.

Successful JSON envelopes are checked against the method's actual returned
struct, including generic `ApiResponse<T>`, aliases, and flattened structs. Missing
envelope fields retain exact definition pointers through response/schema refs
and `allOf`; unmappable envelopes and unsupported inline unions are actionable.
These checks cover envelope field presence, not generic payload type substitution
or HTTP serialization behavior. Parameter defaults, bounds, and other constraints
are snapshot comparisons; scalar/array shape checks compare Rust argument types.
External or unresolved contract references fail analysis rather than report clean.

`integration_udf_test` creates two disposable UDFs, multiple versions, and a disposable
service. It checks empty/nonempty lists, real continuation pages at `limit=1`, and
attachment/deletion visibility, then cleans up on both success and failure. UDF client,
model, and CLI paths select the service integration suite, which runs this test.

### Optionality exemptions

Occasionally the spec cannot be followed literally because verified API
behavior differs. All such policy lives in
`crates/clickhouse-openapi-analyzer/src/config.rs`, including optionality,
extra-field, deprecated-field, extra-enum-value, non-OpenAPI-method, partial
required-schema, all-optional request-schema, and unsupported-enum configuration.

Add an exemption only for a deliberate runtime behavior and document why the
spec cannot be followed. New unsupported-enum acknowledgements also require a
tracking issue. The analyzer reports stale field/enum exemptions and vanished
unsupported locations so obsolete entries are removed during normal drift
remediation. Acknowledged locations also report changed enum values against
the snapshot, including numeric and mixed values; unchanged sets remain
acknowledged. See the repository `AGENTS.md` for exact key formats and the full
remediation and verification procedure.

### Postgres Query API smoke test

The ignored smoke test checks a read and an empty result against an existing
service without creating resources. Supply
`CLICKHOUSE_CLOUD_TEST_BEARER_TOKEN` (a `clickhousectl` audience OAuth token),
`CLICKHOUSE_CLOUD_TEST_ORG_ID`, and `CLICKHOUSE_CLOUD_TEST_POSTGRES_SERVICE_ID`.
Optionally set `CLICKHOUSE_CLOUD_TEST_POSTGRES_DATABASE`,
`CLICKHOUSE_CLOUD_API_BASE_URL`, or `CLICKHOUSE_CLOUD_QUERY_HOST` for another database
or environment. Run:

```bash
cargo test -p clickhouse-cloud-api --test run_query_test live_postgres_query_bearer_smoke -- --ignored --nocapture
```

For additional live coverage, verify that the route rejects write statements,
invalid tokens, and tokens without access to the requested organization or service,
and repeat the smoke test with an explicit non-default database.

### OpenAPI response coverage

The OpenAPI analyzer checks inline union payload fields and request requiredness, plus inline JSON response objects named `{PascalizedOperationId}Response{Status}` and reachable through client return types or error payloads. It reports obsolete helper exclusions and requiredness overrides as stale exemptions. Acknowledged unsupported enum locations are checked against the snapshot: changed value sets are actionable, while reordering is ignored. Deprecated API-key `roles` fields remain strings behind `deprecated-fields` for source compatibility. Its report format is version 12.


Success response checking follows each operation's actual Rust return type. Generic
applications and aliases retain their type arguments, which are substituted through
response fields, flattened wrappers, arrays, and typed maps. An incompatible payload
kind or referenced element model produces `response_shape_mismatch` with an operation,
Rust field, and exact specification pointer. These checks use the target specification
independently of the snapshot; removing a component and refreshing the snapshot cannot
hide an obsolete return type. Response `Option` fields remain legitimate regardless of
specification requiredness. Nullable 3.0 and 3.1 forms are supported.

The same shape checker runs in request position. Every request-position model field is
checked against its property schema (`request_shape_mismatch`; generic models use their
default type arguments), and every operation with a JSON `requestBody` must take exactly
one argument that no parameter accounts for, typed as the body schema's request model
(`request_body_mismatch` when the argument is missing, ambiguous or has no request body;
an untyped `serde_json::Value` body is `unsupported_request_schema`). An inline object
body may instead be passed as one argument per property. A request property whose schema
is a `oneOf`/`anyOf` of component `$ref`s must be an untagged union with exactly one
tuple arm per branch carrying that branch's request model, plus at most the lossless
`Unknown(serde_json::Value)` catch-all; a missing, extra or wrongly typed arm is
`request_union_arm_mismatch` (report schema version 13). Deliberate request-field
divergences, including their union arms, are listed in `request_shape_exemptions`.

Resolved JSON success contracts are also compared between specifications, including
referenced schemas. Added, removed, and changed contracts have separate snapshot
findings with the previous/current contracts and locations. Prose, examples, and
ordering of property/required sets do not cause contract drift. These findings describe
specification changes, not necessarily a Rust incompatibility or a backend rollout.

A typed `additionalProperties` map whose value is an inline `oneOf`/`anyOf` must use an
untagged union whose tuple arms pair one-to-one with the branches; an inline object branch
pairs with a struct carrying exactly its properties, strict where required in request
position. A response map value may instead be `serde_json::Value`, the lossless form for an
undiscriminated composition.

This is structural coverage, not a proof of every possible live value: arbitrary JSON
payloads remain lossless catch-alls, existing union checks own named/inline variant
coverage, and numeric ranges, string patterns, custom deserializers, non-JSON responses,
and undocumented backend behavior are not validated by the shape checker. Unsupported
compositions, unresolved generic bindings, alias cycles, and analysis depth limits are
reported explicitly rather than counted as successful analysis.

### Operation metadata generation

The committed catalog is generated by the shared analyzer, without runtime parsing or network access:

```sh
cargo run -p clickhouse-openapi-analyzer --bin openapi-drift-analyzer -- \
  --spec crates/clickhouse-cloud-api/clickhouse_cloud_openapi.json \
  --generate-operations crates/clickhouse-cloud-api/src/meta/operations.rs
cargo fmt --all
```

The analyzer's `clickhouse_cloud_config()` enables `check_operation_permissions`; generic `AnalyzerConfig::default()` leaves this Cloud-specific convention disabled. Enabled analysis resolves operation security overrides and root inheritance, normalizes permission sets, and reports unknown, malformed, anonymous, alternative, or multiple-scheme requirements as actionable findings. Generation refuses these unsupported forms. Permission changes are compared both against the snapshot and against the Rust descriptors, so refreshing the snapshot alone cannot hide stale permissions. Descriptor identity, matching client methods, coverage, and the complete sorted catalog are checked too.
