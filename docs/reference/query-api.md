# SQL and Query API behavior

[All documentation](../README.md)

`cloud clickhouse query` executes ClickHouse SQL over HTTP without a local binary or service password. For OAuth-only Postgres queries, see [ClickHouse Managed Postgres](../guides/managed-postgres.md#run-read-only-sql-with-oauth).

## Authentication and network access

- **OAuth:** Runs read-only SQL as your Cloud user without binding a key or creating a Query API endpoint. A write statement rejected with ClickHouse `READONLY` (code 164) prints a hint pointing to `cloud access request`.
- **API key:** Uses the active API key. If not yet bound, the CLI binds that key to the service's Query API endpoint, creating one with role `sql_console_admin` and `allowedOrigins: "*"` if none exists (existing roles, origins, and live key bindings are preserved; no new key is created). First-use bind retries key propagation up to 30 seconds and waits up to 120 seconds for endpoint readiness. Pass `--no-auto-enable` to require an existing binding.
- **Read-only keys and role errors:**
  - Binding is a write: an unbound read-only key exits 1 with `query_key_bind_forbidden` (carrying `api_key_id` and `command`) without changing anything. Bind it once with a write-capable key (adding `--allowed-origins '*'` if no endpoint exists):
    ```bash
    clickhousectl cloud clickhouse query-endpoint create --clickhouse <ID_OR_NAME> --role <ROLE> --open-api-key <key-id>
    ```
  - A key already listed in the endpoint is not rebound; if still rejected after the readiness window, the command exits 1 with `query_key_bound_rejected`.
  - If a statement returns HTTP 403 while a `SELECT 1` probe succeeds, the endpoint role lacks SQL grants; the CLI reports the failure (exit 1) without rebinding or retrying.
- **Endpoint management:** `query-endpoint create` merges key bindings and preserves origins, but `--role` replaces roles for **all** bound keys (`--replace-open-api-keys` replaces the entire key list). Avoid concurrent binds or endpoint edits.
- **Network and host:** Requests are proxied inside Cloud (bypassing the service IP allowlist, while still enforcing API-key IP allowlists, endpoint bindings, and roles). The Query API host is derived from `--url` or a saved key's `api_url`, or overridden with `CLICKHOUSE_CLOUD_QUERY_HOST`.

## SQL input and output

| Flag | Meaning |
| --- | --- |
| `--clickhouse <ID_OR_NAME>` | Target ClickHouse Cloud service (else the `cloud use` pin) |
| `--query` / `-q <SQL>` | Inline UTF-8 SQL statement (conflicts with `--queries-file`; never reads stdin) |
| `--queries-file <PATH\|->` | Read SQL from file or `-` for stdin |
| `--database <NAME>` | Target database |
| `--format <FORMAT>` | ClickHouse output format (overrides agent auto-JSON; conflicts with `--json`) |
| `--no-auto-enable` | Fail instead of creating/updating the service Query API endpoint |

(`--param` exists only on `cloud saved-query`, not `cloud clickhouse query`.)

- Send one UTF-8 statement per call (the Query API rejects multi-statement scripts; non-UTF-8 input fails with `io`).
- Because `--query` never reads stdin, stream `INSERT` plus data together:
  ```bash
  printf 'INSERT INTO trips FORMAT CSV\n' | cat - data.csv | \
    clickhousectl cloud clickhouse query --clickhouse <ID_OR_NAME>
  ```
- Format defaults: `PrettyCompact` (TTY), `TabSeparated` (piped), `JSONEachRow` (`--json` or auto-JSON). Statements returning 0 bytes (such as `CREATE TABLE`, `INSERT`, or empty `SELECT`) print `OK` to **stderr** (including in `--json` mode).

## Timeouts and long-running queries

- The gateway can time out after ~30 seconds (`error.code: query_timeout`, with optional `command`, `host`, `port`). **A timeout never proves SQL failed or did not run.** The CLI does not retry timed-out SQL; verify results before repeating writes.
- Idle services are woken automatically in either auth mode (stopped services fail with `service_stopped`; start with `cloud clickhouse start`). Always check the exit status even if stdout contains partial rows.
- For bulk loads, binary formats (`RowBinary`/`Native`), multi-statement scripts, or long queries, use `cloud clickhouse client` (ClickHouse 25.12+, browser login, requires service IP allowlist):
  ```bash
  clickhousectl cloud clickhouse client --clickhouse <ID_OR_NAME> -- --queries-file backfill.sql
  ```

Common JSON error codes: `query_timeout`, `query_key_bind_forbidden`, `query_key_bound_rejected`, `service_stopped`, `sql_error`.

## Keys stored by earlier versions

Earlier CLI versions created per-service keys (`clickhousectl-query-<service-name>`) under `service_query_keys` in `.clickhouse/credentials.json`. The CLI no longer uses them. The first `cloud clickhouse query` or `delete` on that service removes the local record and prints the key ID on stderr. Delete unused keys from the organization manually:

```bash
clickhousectl cloud key list
clickhousectl cloud key delete --key <ID_OR_NAME>
```

Once deleted, the next first-use bind prunes the stale endpoint binding.

## Named endpoints and saved queries

Both support OAuth reads and require API keys for writes.

### Named SQL endpoints (`cloud query-api-endpoint`)

Separate from the service-level Query API binding above. Define `name`, `sql`, `database`, `apiKeyIds` (management IDs), and `roles` (optional `parameters`, `allowedOrigins`):

```json
{
  "name": "Order count",
  "sql": "SELECT count() FROM orders WHERE status = {status:String}",
  "database": "default",
  "apiKeyIds": ["11111111-1111-4111-8111-111111111111"],
  "roles": ["sql_console_read_only"],
  "parameters": {"status": "paid"},
  "allowedOrigins": ["https://example.com"]
}
```

```bash
clickhousectl cloud query-api-endpoint create --clickhouse <ID_OR_NAME> --file endpoint.json
clickhousectl cloud query-api-endpoint get --clickhouse <ID_OR_NAME> --endpoint <ID_OR_NAME>
```

- `--clickhouse` falls back to the `cloud use` pin; `--endpoint` (on `get`, `update` and `delete`) takes the endpoint's ID or exact name (a name pages through the list first).
- `update` replaces the complete definition (omitted `parameters`/`allowedOrigins` become empty; do not resubmit raw `get` output). User-owned endpoints are read-only here.
- `list --json` returns `{items, pagination}`; continue with `pagination.nextCursor` via `--cursor` (`--limit` `1` to `100`).
- Call the returned `url` with the bound key's authentication `keyId:keySecret` (not management ID) and supply every SQL placeholder explicitly:
  ```bash
  curl --user "$QUERY_KEY_ID:$QUERY_KEY_SECRET" "$ENDPOINT_URL" \
    --header 'Content-Type: application/json' \
    --data '{"queryVariables":{"status":"paid"},"format":"JSONEachRow"}'
  ```
- `allowedOrigins` controls browser CORS only (`[]` denies cross-origin browsers; `["*"]` allows all).

### Saved queries (`cloud saved-query`)

```bash
clickhousectl cloud saved-query create --clickhouse <ID_OR_NAME> --name "Order count" \
  --sql 'SELECT count() FROM orders WHERE status = {status:String}' \
  --database default --param status=paid
clickhousectl cloud saved-query get --clickhouse <ID_OR_NAME> --saved-query <ID_OR_NAME>
```

`saved-query update` replaces the complete definition and **requires `--new-name <name>`** (even to keep the current name), `--database`, `--sql` or `--sql-file` (`-` reads stdin; max 4,194,304 chars), and every `--param` to retain (duplicate keys fail locally). `list` is paginated via `nextCursor`. `--clickhouse` falls back to the `cloud use` pin; `--saved-query` takes the query's ID or exact name (a name pages through the list first).
