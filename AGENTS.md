# AGENTS.md

`CLAUDE.md` is a symlink to this file; edit `AGENTS.md` only.

clickhousectl (`chctl`) is the CLI for ClickHouse and Postgres, local and in ClickHouse Cloud. Use `--help` for the current command surface. Documentation placement and writing conventions live in `CONTRIBUTING.md`; do not duplicate user docs here.

## Commands

- Format: `cargo fmt --all` (`fmt.yml` runs `--check`; add bulk-format squash SHAs on `main` to `.git-blame-ignore-revs` in a follow-up).
- CLI:
  - `cargo clippy -p clickhousectl --all-targets -- -D warnings`
  - `cargo test -p clickhousectl`
  - `cargo check -p clickhousectl --no-default-features && cargo clippy -p clickhousectl --all-targets --no-default-features -- -D warnings` (`telemetry` and `feedback` compiled out)
  - When touching feature-gated code: also run `clippy --all-targets` and `test` for `-p clickhousectl --features debug-log` (`debug_log` test) and `--features experimental`.
- API / analyzer / scripts:
  - `cargo clippy -p clickhouse-cloud-api -p clickhouse-openapi-analyzer --all-targets -- -D warnings`
  - `cargo test -p clickhouse-cloud-api -p clickhouse-openapi-analyzer`
  - `python3 -m unittest discover -s scripts/tests -p 'test_*.py'`
  - When touching `deprecated-fields`: `cargo clippy --workspace --all-targets --all-features -- -D warnings` and `cargo test -p clickhouse-cloud-api --features deprecated-fields`.
  - When touching `npm/` or manifests: `node --test npm/test/*.test.js` and `python3 scripts/check-release-versions.py`.

Done: `cargo fmt --all`, relevant clippy/test configurations clean, path classifiers updated if files were added or renamed, user docs updated for user-visible changes, on a branch tied to an issue and PR.

## Workspace and state

- `crates/clickhousectl/`: CLI (all local logic; wraps `clickhouse-cloud-api` for Cloud).
- `crates/clickhouse-cloud-api/`: typed Cloud API client published to crates.io.
- `crates/clickhouse-openapi-analyzer/`: private OpenAPI/Rust drift tooling.
- Read `crates/clickhouse-cloud-api/AGENTS.md` before editing either library crate. Land API-library changes and CLI exposure in separate PRs; CLI coverage is intentional, not 100%.
- Project-local data lives in `.clickhouse/` (local servers/configs, saved project API key `credentials.json`, `cloud use` org and service pins `context.json`). Global data lives in `~/.clickhouse/` (installed ClickHouse binaries, global configs, OAuth `tokens.json`).
- Project root discovery (`init::project_root`) walks up to the nearest user-owned `.clickhouse/`, stopping before `$HOME`; `local init` uses cwd. `CLICKHOUSECTL_PROJECT_DIR` overrides discovery and `local init`'s cwd.

## Skills

Follow the matching repository skill before editing in its area:

- Add or change a CLI command or flag: `.agents/skills/add-cli-command/SKILL.md`
- Write or review `--help` text: `.agents/skills/cli-help-text/SKILL.md`
- Remediate OpenAPI drift: `.agents/skills/openapi-drift-remediation/SKILL.md`
- Cut or troubleshoot a release: `.agents/skills/release/SKILL.md`

## CLI invariants

- **CloudClient wrappers:** Cloud handlers call `CloudClient` methods co-located in their domain module, never `client.api()` directly. `src/cloud/client.rs` owns client construction, credential precedence, error conversion, and response unwrapping. Sole exception: `run_service_query{,_bearer}` in `src/cloud/services/client.rs` return the raw library error and unread `reqwest::Response` so query paths can stream and classify errors before `convert_query_error`; do not copy that shape.
- **Cloud selectors (`src/cloud/selectors.rs`):** Cloud commands take no positionals (only `clickhouse client`'s trailing args). A parent service is `ClickHouseSelector`/`PostgresSelector` (flag, else the `cloud use` pin, never auto-detected); destructive or disruptive commands use `Explicit*Selector` (flag required, pin ignored). A named child is `--<resource> <ID_OR_NAME>` via `ResourceFlag` + `IdPattern`, an ID-only child `--<resource>-id`, a natural key a plain flag; `--name` only names a new resource. Declare name lookups with `CLICKHOUSE_BY_NAME`/`POSTGRES_BY_NAME`/`Conditional::name_lookup`.
- **Auth boundaries:** OAuth login is read-only; write commands fail before any HTTP call unless API-key auth is active, as do the reads whose API refuses OAuth users (`CloudCommands::is_api_key_only`: `cloud clickstack`, `org notifications`, `org byoc`, `member notification-settings`). `cloud access` is the deliberate exception: it uses OAuth directly to request and inspect scoped project API keys.
- **Output mode:** Cloud and local commands support `--json` unless there is good reason not to. `json_output()` in `main.rs` (`--json` or `is_ai_agent::detect()`, disabled by `CLICKHOUSECTL_AUTO_JSON=0`) is the only output-mode decision.
- **Async waits (`src/cloud/wait.rs`):** An async Cloud command describes completion as a `NextStep` (`next`); `--wait` runs that same value (`WaitArgs`, `Completion`, `Waiter::settle`; the module docs are the recipe). Never add a per-command poll loop or classifier for a single-field wait; one `Waiter::deadline` covers every phase of a command.
- **Errors and exit codes:** `0` success, `1` error, `2` usage (clap), `3` cancelled, `4` auth required, `ChildExit(code)` passthrough (`Error::exit_code()`). `CloudError.kind` maps `Auth` (401 or missing/expired credentials; not 403) to exit 4 and `Usage` (runtime input validation) to clap-rendered exit 2. JSON mode renders every Cloud runtime failure (including auth and cancellation) via `cloud::output::print_error`; usage errors keep clap text. Output mode never changes exit codes or human messages.
- **Streams:** Use crate-scoped `print!`/`println!` and `stdout::stdout()` (`src/stdout.rs`) so only typed `BrokenPipe` is suppressed; use crate-scoped `eprint!`/`eprintln!` for stderr (`#![deny(clippy::print_stdout, clippy::print_stderr)]` blocks `std::` print macros). Never suppress API/command failures or child exits.
- **Single exit:** Every invocation exits through `main`'s telemetry and debug-log tail, except shell completion (`CHCTL_COMPLETE`, the first thing `main` runs: no network, writes, telemetry, or update checks) and the hidden `telemetry send` child. Read-only `telemetry status` skips telemetry recording and update checks. Completion candidates read local state only.
- **Telemetry failure classification (`src/failure.rs`):** `CloudError.failure` comes only from `failure::classify_api_error` (via `CloudClient::convert_error*`) or explicit `FailureKind` values, never derived from message text (keeps SQL, identifiers, bodies, and secrets out of telemetry). Tag the owning boundary with `error.at_stage(FailureStage::...)` (first write wins); preserve `failure` when rewriting messages (`..error` or `with_failure`).
- **Windows compile-out seam (`#[cfg(unix)]`):** `local`, `version_manager`, `cloud clickhouse client`, and Unix-only crates (`bollard`, `indicatif`, `libc`) compile out on `not(unix)`; hidden stubs return `unsupported_platform` (exit 1). Keep non-`local` code and Cloud tests portable (use `paths::home_dir()`, `dunce::canonicalize()`, and `isolated_home()`).

## Tests

Test coverage is required. Test each behaviour once, in the cheapest layer (unit by default; drop subprocess overlap with unit tests).

- **Clap parsing:** `Cli::try_parse_from` beside the command definition (`src/cli.rs`, `src/local/cli.rs`, `src/cloud/cli.rs`, or the owning Cloud domain). Cover defaults, custom parsers, ranges, repeats, and conflicts; skip derive-only flags.
- **Request builders:** unit tests on `build_*_request` helpers beside the domain code (minimal + maximal inputs).
- **Cloud subprocess + wiremock (`tests/cloud/`, one module per domain):** only for handler behaviour unit tests cannot reach: one wiring test per command family, multi-call or read-modify-write flows, distinct error paths (exit code or JSON envelope), process behaviour (pipes, files, env, credentials), or auth-mode wiring once (not per command). Not for clap rejections, field-by-field bodies, or repeating shared behaviour (`convert_error`, OAuth write check).
- **Local subprocess (`tests/local_*_test.rs`, one binary per concern):** real-binary behaviour (files, processes, locks, signals, exit codes, JSON envelopes). Start every `tests/local_*_test.rs` with `#![cfg(unix)]`; never add local tests to `tests/cloud/`.
- **Live Cloud (`#[ignore]` `tests/live_*_test.rs`):** behaviour only real Cloud shows; reuses `clickhouse-cloud-api`'s harness via `#[path]` and runs in `cloud-integration.yml` (`docs/development.md`).
- **Pure logic:** inline `mod tests` in `src/`.
- **No wording pins:** never assert on prose in help, README, error messages, or human output. Assert exit codes, error codes/kinds, streams, JSON fields, and required identifiers (offending flag/value, ID, suggested command re-parsed through clap); asserting absence of secrets is fine.
- **Skip noise:** do not test clap/serde/std on its own or wait out production timeouts in subprocess tests (use overrides in `src/timing.rs`).

## CI gates and dependencies

- Pin GitHub Actions to commit SHAs. Never expose secrets to workflows triggered by external PRs.
- `audit.yml` runs `cargo audit --deny warnings`; fix or upgrade advisories rather than ignoring them.
- **Path classifiers:**
  - Add/rename under `crates/clickhouse-cloud-api/`: update `scripts/classify-cloud-integration.py` (unclassified paths select all live suites).
  - Add/rename `crates/clickhousectl/src/**/*.rs` outside `src/cloud/`, or any file under `crates/clickhousectl/tests/`: update `scripts/classify-install-integration.py` and `scripts/tests/test_classify_install_integration.py` (plus `.github/workflows/test-install.yml` `paths:` if install-relevant).
- Affected live Cloud suites run only with the `run-cloud-integration` label (`.github/CLOUD_INTEGRATION.md`).
- Add deps with `cargo add -p <crate> <dep>`. MSRV is `rust-version` in root `[workspace.package]` (`msrv.yml` reads it); update both `README.md` and `crates/clickhouse-cloud-api/README.md` when raising it.
- Keep `AGENTS.md` current when repository invariants change.
