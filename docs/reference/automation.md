# Automation and output contracts

[All documentation](../README.md)

## Output mode

Pass `--json` for structured output. Coding agents detected via `is-ai-agent` (such as Claude Code, Cursor, Codex, and Gemini CLI) select JSON automatically; scripts should pass `--json` explicitly rather than relying on detection.

Set `CLICKHOUSECTL_AUTO_JSON=0` (also `false`, `no`, or `off`, case-insensitive) to keep human output under a detected agent (`--json` still wins; `User-Agent`, correlation headers, and telemetry still report the detected agent).

Cloud JSON follows each endpoint's API shape (usually camelCase, sometimes snake_case; null/absent optional fields are generally omitted). Human detail views summarize PEM blocks while JSON returns raw contents (`postgres certs get` always outputs PEM unless `--output` is passed). Treat JSON outputs as potentially sensitive.

### Notable JSON output shapes

| Command | JSON stdout shape |
| --- | --- |
| `cloud clickhouse list` | Bare array |
| `cloud auth login` / `logout` / `signup` | Single object (`saved`/`identity`/`verification`, `oauth_tokens`/`api_keys`, `url`/`browser_opened`); OAuth device code/URL go to stderr |
| `cloud auth status` | Single object with `active`, `summary`, `write_access`, `sources`, and optional `oauth_warning`/`credentials_warning` |
| `cloud use` | Single object with `org`, `clickhouse`, `postgres` (`{id}` or `null`), `api_url`, `path`, and `cleared` after a change |
| `cloud access roles` / `request` | Compact role summary array (or full API array with `--policies`) / single grant object (`status`, `keyId`, `grantedRoles`, `activeIn`, etc.) |
| `cloud clickhouse create` | `service`, one-time `password` (omitted with `--dotenv`, replaced by `dotenv`), plus `next` (absent after a completed `--wait`) |
| `cloud clickhouse dotenv` | `{file, service, vars}` (never a password) |
| `cloud key list` / `cloud udf * list` | `{result, ...pagination}`; `cloud key list --all` returns a combined array |
| `cloud org list` / `cloud org role list` / `cloud clickhouse snapshot list` | `{result, limit?, nextCursor?}` (snapshots also `totalCount`); `--all` returns `{result}` |
| `cloud clickhouse settings list` / `cloud clickpipe settings get` | `{settings}` preserving types / snake_case settings object |
| `cloud clickhouse query` | ClickHouse format (default `JSONEachRow` in JSON mode; `--format` overrides auto-JSON and conflicts with `--json`); empty statements print `OK` to **stderr** |
| `cloud postgres query` | NDJSON stream of arrays (column names, types, rows); success may be empty |
| `cloud postgres metrics` | API metrics with epoch-second timestamps |
| `cloud postgres prometheus service\|org` | Prometheus text encoded as one JSON string |
| `cloud clickhouse prometheus`, legacy `cloud org prometheus` | Raw Prometheus text even in JSON mode |
| `local init` / `local status` / `local * list` | Object with `project_scope` (`kind`, `path`) and `servers` (or `paths` for `init`) |
| `local udf deploy` / `list` | Single object (`reloaded`, `loaded`, `ignored_fields`, `warnings` / `udfs[]` with `last_deploy_rejected`) |
| `cloud udf deploy` | `{action, udf, attachment}` |
| `local client`, `local postgres client` | Native client output and exit code, even in JSON mode |

**Pagination:** `cloud clickpipe list`, `cloud clickhouse query-advisor list`, `cloud clickhouse schema-advisor recommendation|plan|benchmark list`, and name lookups (`--name`, `--org`, `--clickhouse`, `--postgres`, `--role`, `--saved-query`, `--endpoint`, `--clickpipe`) drain all pages automatically. Other paginated commands return one page with `nextCursor` (or `pagination.nextCursor` on `cloud query-api-endpoint list`): pass the cursor unchanged (even if empty or starting with `-`) until it is absent. `cloud org list`, `cloud org role list`, `cloud clickhouse snapshot list` and `cloud key list` also take `--all` to read every page, with `--limit` setting each page's size. On these commands `--limit` is at least 1, `--all` conflicts with `--cursor`, and human output ends with the full `clickhousectl cloud ...` command for the next page, with resolved IDs for `--org` and `--clickhouse` and no credentials (`cloud key list` prints the flags to rerun with instead), or with `--json` guidance when a value cannot be shown safely in a shell.

**Non-interactive safety:** Destructive `cloud` and `local` commands never prompt for confirmation (there are no `--yes`/`--no-input` flags). Only `skills` (without `--agent`/`--all`/`--detected-only`) and `cloud auth login --interactive` prompt on a TTY and exit 2 without one.

## Exit codes and errors

Inspect state before acting with `clickhousectl cloud auth status --json` and `clickhousectl local status --json`.

| Exit code | Meaning |
| --- | --- |
| `0` | Success (may mean an asynchronous operation was accepted) |
| `1` | Runtime error (including HTTP 403 except on identity checks) |
| `2` | Usage error or local input validation failure (nothing sent) |
| `3` | Interactive prompt cancelled (`skills` picker); Ctrl-C elsewhere terminates by signal |
| `4` | Authentication required or rejected (HTTP 401, missing/expired credentials, writes or API-key-only commands under OAuth, or HTTP 403 on `auth login`/`whoami`/Query API key-bind identity checks) |

Spawned native clients (`local client`, `local postgres client`, `cloud clickhouse client`) propagate their own exit status.

In JSON mode, runtime errors for `local`, `cloud`, `update`, `skills`, and `search` write a structured object to stderr (preceded by any debug/progress diagnostics, so parse the final JSON object rather than assuming stderr is one document; `telemetry` and `feedback` keep text diagnostics, and clap usage errors remain text with exit 2):

```json
{"error":{"code":"server_not_found","message":"The selected server was not found"}}
```

- Always branch on `error.code`, not `message`. Optional fields include `command` (suggested recovery command), `details` (underlying program/API/parser text), `host`/`port`/`api_key_id`, and for local errors: `project_scope` (`kind`: `project_root` | `current_directory` | `env_override`, `path`), `path` (`server_metadata_invalid`), `server`, and ordered `guidance` steps (`{action, message, [command]}` where `action` is one of `list_project_servers`, `list_global_servers`, `return_to_project_root`, `stop_global_project_server`, `start_server`, `install_version`, `connect_directly`, `repair_project_state`, `repair_metadata`, `verify_postgres_container`).
- Streaming queries or partially committed multi-step commands may emit stdout or apply side effects before failing; never assume nonzero exit means zero side effects.

## Asynchronous operations

Async Cloud commands return upon acceptance. To know when the change has finished, **pass `--wait`, or poll `next`**. Commands that support `--wait` say what it waits for in `--help`; without it, nothing changes, and `--json` output includes a `next` object:

```json
"next": {
  "command": "clickhousectl cloud clickhouse get --clickhouse 1234-... --org 5678-... --json",
  "field": "state",
  "until": ["running"],
  "fail_on": ["failed"],
  "interval_seconds": 5
}
```

Run `next.command` as given (it carries resolved IDs and `--org`, never credentials) every `interval_seconds` until top-level `field` matches `until` (or `command` returns `until_error_code`, such as `resource_not_found` after delete). A value in `fail_on` means the operation failed.

### `--wait` and `--wait-timeout`

`--wait` runs that same `next`: it polls `command` at `interval_seconds` until `field` matches `until`, a value in `fail_on` appears, or the command fails with `until_error_code`. `--wait-timeout <SECONDS>` bounds the whole command (600 s by default), however many phases it waits through; it is a usage error without a wait to bound. A rate-limited (429) status check waits for `Retry-After` and keeps going; network, timeout or 5xx failures back off, and five in a row end the wait with that error.

| Case | stdout | stderr | Exit |
| --- | --- | --- | --- |
| No `--wait` | Unchanged, including `next` | Unchanged | Unchanged |
| `--wait`, completed | Same shape, with the final polled resource in place of the accepted one; no `next` | Progress | `0` |
| `--wait`, timed out | The accepted object with `next`, exactly as without `--wait` | Progress, then error code `timeout` | `1` |
| `--wait`, a `fail_on` state | The accepted object with `next` | Progress, then error code `operation_failed` | `1` |
| `--wait`, a status check fails (e.g. 401) | The accepted object with `next` | Progress, then that error | That error's |
| `--wait` when the accepted response already shows the final state | The accepted object, no `next` | None | `0` |
| `--wait` with flags that leave nothing to follow | Nothing sent | Usage error naming the flag | `2` |

The change has been made once a wait starts, so its result (which may hold a one-time password) is printed on any wait failure; poll `next` to keep following it. In JSON mode the one stdout object is printed when the wait ends, so a process killed mid-wait prints none: the first progress event names the resource and how to poll it. Human mode prints one-time credentials (`clickhouse create`, `postgres create`) before the wait begins, and `--dotenv` writes before it. Deletes keep the delete response on stdout.

Progress goes to stderr. In human mode: a line naming the change and its poll command, then one `state:` line per state change. In JSON mode: one JSON object per line (NDJSON), before any final error object:

```json
{"event":"wait_start","resource":"clickhouse","id":"1234-...","operation":"start","timeout_seconds":600,"next":{"command":"...","field":"state","until":["running","idle"],"fail_on":["failed","degraded"],"interval_seconds":5}}
{"event":"wait_state","resource":"clickhouse","id":"1234-...","state":"starting","elapsed_seconds":5}
{"event":"wait_state","resource":"clickhouse","id":"1234-...","state":"running","elapsed_seconds":41}
```

A command that waits in more than one phase (`clickhouse delete --force --wait`: the stop, then the deletion; `udf deploy`: the build, any wake, then the deployment) emits a `wait_start` per phase, under one deadline. A `wait_state` event may carry `note` when the state waits on someone else. Read the final stderr object, not the first, for the error.

| Command | Polls | `field` | `until` | `fail_on` |
| --- | --- | --- | --- | --- |
| `clickhouse create`, `wake` | `clickhouse get` | `state` | `running` | `failed`, `degraded` |
| `clickhouse start` | `clickhouse get` | `state` | `running`, `idle` (starting an idle service leaves it idle) | `failed`, `degraded` |
| `clickhouse stop` | `clickhouse get` | `state` | `stopped`, `idle` | `failed`, `terminated` |
| `clickhouse delete` | `clickhouse get` | `state` | `terminated`, `softdeleted` (or `resource_not_found`) | `failed` |
| `clickhouse schema-advisor recommendation generate-plan`, `plan generate` | `clickhouse schema-advisor plan get` | `status` | `ready`, `plan_waiting_for_approval` | `plan_failed`, `cancelled`, `dismissed` |
| `clickhouse schema-advisor benchmark start` | `clickhouse schema-advisor benchmark get` | `status` | `completed` | `failed`, `cancelled` |
| `clickhouse schema-advisor promotion start` | `clickhouse schema-advisor promotion get` | `status` | `completed` | `failed`, `cancelled` |
| `postgres create`, `restore`, `read-replica create` | `postgres get` | `state` | `running` | `deleting`, `stopped` |
| `postgres update --size` (without HA flags; with them `--wait` is a usage error) | `postgres get` | `size` | Requested size | None |
| `postgres promote` | `postgres get` | `isPrimary` | `true` | None |
| `postgres delete` | `postgres get` | `state` | (`resource_not_found`; `deleting` is pending) | None |
| `postgres private-endpoint create` | `postgres private-endpoint get` | `state` | `available` | `deleting` |
| `postgres data-api create` | `postgres data-api get` | `state` | `ready` | `failed`, `deleting` |
| `clickpipe start`, `resync` | `clickpipe get` | `state` | `Running`, `Snapshot`, `Completed` | `Failed`, `InternalError` (`Failed` in the accepted response is pending until the state changes) |
| `clickpipe stop` | `clickpipe get` | `state` | `Stopped`, `Paused`, `Completed` | `Failed`, `InternalError` (`Failed` in the accepted response is pending until the state changes) |
| `clickpipe create <source>` (`--wait` not with `--start-paused`) | `clickpipe get` | `state` | `Running`, `Snapshot`, `Completed` | `Failed`, `InternalError` |
| `clickpipe cdc-scaling update` | `clickpipe cdc-scaling get` | `replicaCpuMillicores` | Requested value | None |
| `clickpipe reverse-private-endpoint create` | `clickpipe reverse-private-endpoint get` | `status` | `Ready` | `Failed`, `Rejected`, `Expired` |
| `udf create`, `udf version create` | `udf get --version` (the version created) | `status` | `ready` | `error` |
| `udf attach` | `udf attachment get` | `status` | `deployed`, `standby` | `error`, `deprovisioning` |
| `trial claim` (`experimental-claimable` builds) | `trial status` | `state` | `claimed` | `denied` (and `claim_expired` once the saved `expires_at` passes) |

Operations without `next` (verify manually before retrying; never blindly retry creates, resyncs, password resets, or SQL writes):

- `postgres restart`: compare `pg_postmaster_start_time()` before and after, then `SHOW <setting>`.
- `postgres update --ha-type` / `--standby-count`: `haType`/`standbyCount` flip immediately; check `pg_stat_replication` on the primary.
- `postgres switchover`: no `get` field confirms completion; may wait for the maintenance window.
- `clickhouse query` timeout: SQL may have completed; inspect state before repeating writes.

## Management commands

| Command | JSON output fields |
| --- | --- |
| `skills` | `scope`, skill names, per-agent paths, and created/updated/unchanged counts (unattended requires `--agent`, `--all`, or `--detected-only`; `.agents/skills/` is always included) |
| `search <words>` | `results` (best match first, up to `--limit`, default `5`): `command`, `about`, and up to 3 matching `flags` (`flag`, `help`); empty match exits `0` with `[]` |
| `telemetry status\|enable\|disable` | `action`, `preference`, effective `enabled`, `reason`, `config_path` |
| `update` / `update --check` | `current_version`, `latest_version`, `action` (`up_to_date`, `update_available`, `updated`) |
| `feedback` | `sent` (`true`), `length` (character count) |
| `completions <bash\|zsh\|fish>` | Shell script on stdout (no JSON mode; Tab hook uses `CHCTL_COMPLETE` offline) |

## Update check

Every dispatched command except `update`, `completions`, and `telemetry status` (plus `--version`) refreshes `~/.clickhouse/last_update_check` when stale (400 ms budget; 24 h success TTL, 1 h failure TTL; reads `builds.clickhouse.com/clickhousectl/latest.txt` with GitHub fallback, sending `User-Agent` only). `--help` prints any cached notice without contacting the network; usage errors skip refresh. The one-line stderr notice is suppressed in JSON mode. Set `CLICKHOUSECTL_NO_UPDATE_CHECK=1` (any value other than `""`, `0`, or lowercase `false`) to disable both the check and notice.

## Cloud error codes

All 31 `CloudErrorCode` values (`update` and `skills` share the generic/update codes):

| Code | Meaning / Recovery |
| --- | --- |
| `auth_required` | Missing, expired, or rejected credentials (exit 4) |
| `cancelled` | Operation cancelled |
| `io` | Local file read/write or I/O failure |
| `transport` | Network/connection failure |
| `timeout` | HTTP or wait timeout (`--wait`, the `delete --force` stop wait, `udf attach --wake`, or `udf deploy`); after `--wait`, stdout holds the accepted object with `next` to keep polling |
| `rate_limited` | HTTP 429 rate limit |
| `http_4xx` / `http_5xx` | API 4xx or 5xx error not mapped to a specific code |
| `sql_error` | ClickHouse or Postgres SQL execution failure |
| `service_stopped` | Service is stopped (`command` gives `cloud clickhouse start`) |
| `service_idle` | `cloud udf attach` found service idle; rerun with `--wake` or run `command` |
| `service_not_running` | `cloud udf attach` found service starting or in another non-running state |
| `query_timeout` | Query API gateway timed out (~30s); optional `command`, `host`, `port`; SQL may still be running (see [query-api.md](query-api.md)) |
| `query_key_bound_rejected` | Bound API key kept being rejected for the readiness window; no rebind attempted |
| `query_key_bind_forbidden` | First-use Query API key bind returned 403 (e.g. read-only key); `api_key_id` and `command` included |
| `resource_not_found` | API 404 or unmatched `--name`/`--email`; `command` lists resources in that scope (check `command` targets the intended resource, not its parent, before treating delete 404 as gone) |
| `deletion_protected` | `cloud clickhouse delete` blocked by deletion protection (`command` turns it off) |
| `operation_failed` | `--wait` saw a `fail_on` state; stdout holds the accepted object with `next` |
| `udf_definition_invalid` | Invalid `udf.json` syntax or schema |
| `udf_source_invalid` | Missing `udf.json`/entrypoint or symlink inside UDF directory |
| `clickpipe_still_pausing` | `clickpipe start` hit `Pausing` CDC pipe; poll `command` (`clickpipe get`) until `Paused` |
| `clickpipe_start_not_applied` | `clickpipe start` returned `Paused`; wait a few seconds and rerun `command` |
| `clickpipe_start_no_effect` | `clickpipe start` hit `Completed` pipe; nothing to retry (no `command`) |
| `package_managed` | `update` detected npm/pip/uv/pipx install; `command` gives the package-manager upgrade command |
| `verification_failed` | `update` archive missing from `SHA256SUMS` or digest mismatch; binary untouched |
| `invalid_version`, `version_not_installed`, `version_selection_required`, `binary_not_launchable`, `unsupported_client_version` | Local ClickHouse client binary errors in `cloud clickhouse client` (same semantics and `command` recovery as `local client`) |
| `other` | Fallback for uncategorized runtime errors |

In builds with the `experimental-claimable` feature, `cloud trial start` exits 1 with a trial-start code. It reports `already_initialized` when the project already holds a key pair: use another project directory, or delete `.clickhouse/credentials.json` to start again. It reports `claimable_unavailable` when the API answers 503 because claimable organizations are turned off. It reports `claimable_response_incomplete`, with `command` set to `clickhousectl cloud trial start`, when the API created an organization but its response is missing the organization ID, the key ID, the key secret or the expiry, or could not be read. Nothing is saved, so running `command` again in the same directory creates a new organization; the unused one is never claimed and expires on its own. None of these errors include the key secret.

In builds with the `experimental-claimable` feature, `cloud trial start` may first have to solve a proof of work: when the server asks for one, it gets a challenge, solves it (up to about a minute, on one core) and sends the request again. A progress bar shows on stderr in human mode only. It sends the solution no earlier than the challenge's `notBefore`, waiting if it solved it sooner. It gets one new challenge when the first one expired or was already used, and waits and resends when the server still says the solution came too early (a clock ahead of the server's). It reports `proof_of_work_unsupported` when the server asks for an algorithm this build cannot solve (update clickhousectl), and `proof_of_work_rejected` when the server still rejects the solution; the message has the server's code. Neither writes credentials.

In builds with the `experimental-claimable` feature, `cloud trial claim` exits 1 with a claim code and no `command`. It reports `not_claimable` when the project has no key pair or `organization_id` saved by `cloud trial start`, or when the API refuses that key for the organization (`cloud trial status` reports the same refusal). It reports `already_claimed` when the API refuses the claim before the saved `expires_at`, or when there is no saved `expires_at`: the organization is already claimed. When the API refuses the claim after the saved `expires_at`, `cloud trial claim` reads the claim state once, as `cloud trial status` does. If that state is `claimed`, it reports `already_claimed` and removes the saved `expires_at`. Otherwise, or if that read fails, it reports `claim_expired`: the organization has expired and will be deleted. To start again, run `cloud trial start` in another project directory, because `cloud trial start` refuses to run in a project that already holds a key. The saved `expires_at` is compared with the local clock, which can disagree with the API's near the expiry, so check with `cloud trial status` when in doubt. Only a `claimed` state removes the saved `expires_at`; no other claim failure changes the credentials file, and none makes a claim link.

`cloud trial claim --wait` makes the link, prints it, then polls `cloud trial status` until the state is `claimed` (see the `--wait` table above). The link is printed before the wait starts: on stdout in human mode, and in JSON mode as a `{"event":"claim_link","organization_id":...,"claim_url":...,"expires_at":...}` line on stderr ahead of `wait_start`, so the person can be sent the link while the command waits. The one stdout object follows when the wait ends; after a completed wait it adds `state` and `claimed_at` and has no `next`. `unclaimed` and `pending` keep the wait going. `denied` ends it with `operation_failed`. Once the saved `expires_at` has passed and the org is still not claimed, the wait ends with `claim_expired` instead of running to `--wait-timeout`. A `claimed` state removes the saved `expires_at`, as `cloud trial status` does. The credentials lock is released once the link is saved, so other credential writes do not queue behind the wait.

## Local error codes

All 46 `LocalErrorCode` values:

| Code | Meaning |
| --- | --- |
| `server_not_found` | Selected local server does not exist |
| `server_selection_required` | Omitted name (or `--project` on `stop --global`) is ambiguous or unsafe for `remove` |
| `server_not_running` | Selected local server exists but is stopped |
| `server_running` | Operation requires a stopped server, or a running server uses the version |
| `invalid_server_name` | Stored server name has path separators or `..` (CLI args fail with exit 2) |
| `managed_client_server_not_found` | Managed client lookup did not find the server in the project |
| `managed_client_server_not_running` | Managed client server exists but is stopped |
| `managed_client_binary_not_found` | ClickHouse binary named in server metadata is not installed |
| `managed_client_project_state_unavailable` | Managed client could not read or lock project server state |
| `config_not_found` | Named `clickhouse start --config` file missing or ambiguous |
| `invalid_config_name` | Stored config name is a path rather than a file in `~/.clickhouse/configs/` |
| `udf_definition_invalid` | `udf.json` invalid JSON or failed validation (`details` carries parser text) |
| `udf_source_invalid` | Missing/invalid UDF directory, entrypoint, symlink, or single quote in staged path |
| `udf_runtime_unsupported` | `native` UDF requires Linux amd64/arm64 host |
| `udf_not_loaded` | Running server did not load deployed UDF (see log path in message) |
| `udf_rejected` | Server rejected function reload on deploy; broken UDF named when identified |
| `udf_reload_blocked` | `udf reload` or `udf remove` reload blocked by a broken deployed UDF |
| `udf_not_found` | Named UDF is not deployed on the selected server |
| `udf_interpreter_not_found` | No usable `--python`, `python3.11`, or `python3`, or path contains `'` |
| `udf_query_failed` | Local server rejected a UDF SQL statement (`details` has server text) |
| `udf_server_unreachable` | Local server HTTP port did not answer (`details` has client text) |
| `invalid_version` | Invalid version selector |
| `version_not_installed` | Requested or configured version is not installed locally |
| `binary_not_launchable` | Installed binary is missing, not a regular file, or not executable |
| `version_selection_required` | Multiple versions installed and no default set |
| `version_already_installed` | Requested version is already installed |
| `not_a_clickhouse_binary` | `local install --binary` file failed `--version` check (`details` has reason) |
| `version_unavailable` | Version could not be resolved or downloaded |
| `version_is_default` | Version is the current default and `--force` was not passed |
| `unsupported_client_version` | Installed client lacks required feature (e.g. repeated `--query` or `--login`) |
| `unsupported_platform` | No ClickHouse build exists for this OS/arch |
| `port_in_use` | Requested/stored port is occupied, Docker did not publish it, or none free |
| `startup_exit` | Managed server exited before readiness (`details` has output/log tail) |
| `startup_timeout` | Managed server did not become ready in time (`details` has log tail) |
| `download_failed` | Artifact/image download or extraction failed |
| `network_error` | HTTP request failed |
| `docker_unavailable` | Docker daemon could not be reached |
| `docker_error` | Docker operation failed (`details` has daemon text) |
| `container_name_conflict` | Container name is held by a container not managed by clickhousectl |
| `postgres_error` | Postgres validation or state error (message includes recovery guidance) |
| `sql_input_open_failed` | SQL input file could not be opened (`details` has OS error) |
| `sql_input_read_failed` | SQL input file or stdin could not be read (`details` has OS error) |
| `server_metadata_invalid` | Managed server metadata JSON is corrupt (`path` and `guidance` included) |
| `invalid_project_dir` | `CLICKHOUSECTL_PROJECT_DIR` is missing, not a directory, or `$HOME` |
| `io_error` | Local filesystem, metadata, or serialization failure |
| `local_error` | Fallback for other local failures such as a failed subprocess |
