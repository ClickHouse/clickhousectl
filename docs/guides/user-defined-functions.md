# Develop and deploy a user-defined function

[All documentation](../README.md)

`local udf` tests [executable UDFs](https://clickhouse.com/docs/sql-reference/functions/udf#executable-user-defined-functions) on a local ClickHouse server, and `cloud udf` deploys the same source directory (`clickhouse/udfs/<name>/`) to ClickHouse Cloud. Cloud commands need an organization (`--org <ID_OR_NAME>`, else the `cloud use` pin). Cloud reads support OAuth; Cloud writes require an [API key](../reference/authentication.md).

## Scaffold and test locally

```bash
clickhousectl local udf init my_udf
clickhousectl local clickhouse start
clickhousectl local udf deploy my_udf
clickhousectl local client --query "SELECT my_udf('hello')"
clickhousectl local udf list
clickhousectl local udf remove my_udf
```

- **Scaffold:** `local udf init <name>` creates `clickhouse/udfs/<name>/` with `udf.json` (default `python3.11`, `executable`, `String -> String`) and `main.py`. Pass `--runtime native` for `amd64/` and `arm64/` directories (build a Linux `main` binary in each), or `--type executable_pool` for pooled functions. Re-running keeps existing files.
- **Deploy flags:** Pass `--server <name>` to target a specific local server (default follows the [server selection rule](local-development.md#choose-a-server-by-name)), `--dir <path>` for a different parent directory, and `--python <path>` for a specific Python interpreter or virtualenv. `requirements.txt` is copied but not installed locally.
- **Validation and reloads:** `local udf deploy` validates `udf.json` identically to Cloud, rejects symlinks, and enforces a 235-character name limit. On a running server, it refuses names that clash with built-ins, aliases, or SQL functions (exit 2), then reloads ClickHouse functions:
  - A broken UDF exits 1 with `udf_rejected` or `udf_not_loaded` (pointing to the server log) and leaves the files on disk. `SYSTEM RELOAD FUNCTIONS` continues failing (`udf_reload_blocked`) until the broken UDF is fixed or removed; `local udf list` flags stale definitions (`last_deploy_rejected: true`).
  - Cloud-only fields (`memoryLimitMib`, `sandboxType`, `sandboxVersion`) and pool-only fields on `executable` are accepted and listed in `ignored_fields`.
  - Runtime `native` runs locally only on Linux amd64/arm64 hosts (copying only the host architecture directory). `python3.11` resolves `--python`, then `python3.11`, then `python3` to an absolute path (redeploy if you move the interpreter).

## Deploy to ClickHouse Cloud

`cloud udf deploy` packages the same `clickhouse/udfs/<name>/` directory, creates the UDF or adds a new version, waits for the build, attaches that version, and waits until the attachment finishes:

```bash
clickhousectl cloud udf deploy --udf my_udf --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse query --clickhouse <ID_OR_NAME> -q "SELECT my_udf('hello')"
```

- **Selecting:** `--udf` names the function (`create` takes `--name` for the new one). `--clickhouse` takes a service ID or exact name and, when omitted, falls back to the service pinned with `cloud use`.

- **Packaging:** Deterministic ZIP excluding `udf.json`, hidden files, and `__pycache__`; symlinks are rejected. Runtime `python3.11` requires `main.py` at the root. Runtime `native` uploads only the `amd64/` and `arm64/` directories (each must contain a Linux `main` binary).
- **Timeouts and service state:** Uploads time out after 5 minutes. `--wait-timeout <SECONDS>` bounds the build, wake and deployment waits together, as one deadline (default 600 s); attachments finish at `deployed` or `standby`. Service state is checked before uploading: stopped services fail immediately, and idle services are woken, within that same deadline, unless `--no-wake` is passed (`service_idle`, `service_stopped`, `service_not_running`). These waits ride out rate-limited (429) status checks and brief network or 5xx failures, backing off until five fail in a row. Progress goes to stderr ([NDJSON events](../reference/automation.md#asynchronous-operations) with `--json`).
- **Recovery and defaults:** Omitted fields use create defaults rather than inheriting the previous version. `sandboxVersion` is warned and stripped in Cloud. If the build wait times out or attach fails after build, resume with `cloud udf attach --udf <NAME> --clickhouse <ID_OR_NAME> --version <n> --wake`. JSON output contains `action` (`created` or `version_created`), `udf`, and `attachment`.

## List, detach, and remove

```bash
clickhousectl cloud udf list --limit 25
clickhousectl cloud udf version list --udf my_udf
clickhousectl cloud udf attachment list --udf my_udf
clickhousectl cloud udf detach --udf my_udf --clickhouse <ID_OR_NAME>
clickhousectl cloud udf version delete --udf my_udf --version 1
clickhousectl cloud udf delete --udf my_udf
```

- **Pagination:** All three list commands accept `--limit` (`1` to `100`) and `--cursor`. JSON emits flat `{"result": [...], "limit": 25, "totalCount": 0, "nextCursor": "..."}` with absent/null metadata omitted; keep passing `nextCursor` until it is absent.
- **Deletion rules:** Detach a version from every service before deleting it individually; the latest version and building versions cannot be deleted individually. **`cloud udf delete --udf <NAME>` deletes every version and detaches from all services** (wait for building versions to finish first).

## Manual steps and prebuilt ZIPs

`cloud udf deploy` always waits. The separate steps return once the request is accepted; pass `--wait` to block until the build is `ready` (`create`, `version create`) or the attachment is `deployed` or `standby` (`attach`), or poll the `next` command their `--json` output carries. `attach --wake` waits for an idle service to run before attaching, within `--wait-timeout`; with `--wait` the same deadline also covers the deployment. To run steps separately, or upload a prebuilt ZIP and standalone `udf.json` (`--file -` reads stdin):

```json
{
  "functionName": "my_udf",
  "type": "executable",
  "runtime": "python3.11",
  "arguments": [{"name": "value", "type": "String"}],
  "returnType": "String",
  "memoryLimitMib": 128,
  "deterministic": false
}
```

```bash
# From a directory (clickhouse/udfs/my_udf/)
clickhousectl cloud udf create --name my_udf
clickhousectl cloud udf version create --udf my_udf

# Or from explicit definition + ZIP archive
clickhousectl cloud udf create --file udf.json --artifact source.zip
clickhousectl cloud udf version create --udf my_udf --file udf.json --artifact source-v2.zip

# Or wait as part of each step
clickhousectl cloud udf version create --udf my_udf --wait
clickhousectl cloud udf attach --udf my_udf --clickhouse <ID_OR_NAME> --version 2 --wake --wait

# Without --wait, poll the version, then the attachment
clickhousectl cloud udf get --udf my_udf --version 2
clickhousectl cloud udf attachment get --udf my_udf --clickhouse <ID_OR_NAME>
```

Required fields are `type`, `runtime` (`python3.11` or `native`), `arguments`, and `returnType` (plus `functionName` on `create`; `version create` accepts and strips a matching `functionName`). Read/write timeouts are milliseconds; `maxCommandExecutionTime` is seconds. Do not resubmit raw `get --json` output as a request. If a failure happens after submission, inspect `udf get` / `version list` before retrying so you do not create a duplicate version.
