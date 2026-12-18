# Create and operate a Cloud service

[All documentation](../README.md)

Read commands support browser OAuth; creating or modifying resources requires an API key (request a short-lived scoped key with `clickhousectl cloud access request --purpose "..."` or configure an API key; see [authentication and access](../reference/authentication.md)). Every command needs an organization: pass `--org <ID_OR_NAME>` (from `clickhousectl cloud org list`), or pin one (and optionally a service) for the project with `clickhousectl cloud use --org <ID_OR_NAME> [--clickhouse <ID_OR_NAME>]` so later commands need no `--org` (or `--clickhouse` where a command takes it); see [select an organization and services](../reference/authentication.md#select-an-organization-and-services).

Aliases: `cloud ch` (`cloud clickhouse`), `cloud pg` (`cloud postgres`), and legacy `cloud service` (`cloud clickhouse`).

## Create and connect

```bash
clickhousectl cloud clickhouse list
clickhousectl cloud clickhouse create --name analytics \
  --provider aws --region us-east-1 --ip-allow 203.0.113.10/32
clickhousectl cloud clickhouse get --clickhouse <ID_OR_NAME>
```

- **Defaults:** Omitting `--provider` selects `aws`, omitting `--region` selects `us-east-1`, and **omitting `--ip-allow` allows all IPs (`0.0.0.0/0`)**. Entries accept IPv4 `IP_OR_CIDR[=DESCRIPTION]` (quote descriptions with spaces).
- **Regions:** `--region` accepts any region ID (including private regions) and Cloud validates it; typos close to a known region suggest the match.
- **Initial password:** Returned only once at creation. If you lose it, rotate with `clickhousectl cloud clickhouse reset-password --clickhouse <ID_OR_NAME>` (omit `--new-password-hash` to generate a new password, also printed once).
- **Filtering and warehouses:** Filter `list` with `--filter tag:KEY=VALUE`. Create a read-only replica in an existing warehouse with `create --data-warehouse-id <DATA_WAREHOUSE_ID> --readonly`. A new service otherwise starts its own warehouse; name it with `create --data-warehouse-name <NAME>` (defaults to `<service name> warehouse`).

Creation returns before provisioning finishes. Pass `--wait` to block until `state=running` (the password is printed, or written by `--dotenv`, before the wait begins), or poll `get` yourself, then query:

```bash
clickhousectl cloud clickhouse query --clickhouse <ID_OR_NAME> --query "SELECT version()"
```

OAuth gives read-only SQL; API-key queries can bind the caller's key to the service's Query API endpoint on first use (`--no-auto-enable` requires an existing binding). See [SQL and Query API behavior](../reference/query-api.md) before automating writes or retrying timeouts.

### Open an interactive client

`cloud clickhouse client` launches `clickhouse client` over native TLS and signs in through a browser as your Cloud user (no service password needed, so not for CI/agents):

```bash
clickhousectl local install latest
clickhousectl cloud clickhouse client --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse client --clickhouse analytics -q "SELECT version()" -- --format CSV
```

Requires an installed ClickHouse `25.12` or newer (`--version`, default, or sole installed version). CLI credentials only look up the service host and port; arguments after `--` go to `clickhouse client` unchanged. Direct connections must satisfy the service IP allowlist.

### Write connection settings to `.env`

Write the initial password straight to a dotenv file at creation (the password is not printed to stdout or JSON):

```bash
clickhousectl cloud clickhouse create --name analytics \
  --ip-allow 203.0.113.10/32 --dotenv .env.local
clickhousectl cloud clickhouse dotenv --clickhouse <ID_OR_NAME> --local
```

Both write `CLICKHOUSE_HOST`, `CLICKHOUSE_PORT` (native TLS), `CLICKHOUSE_HTTP_PORT`, `CLICKHOUSE_USER` (`default`), and `CLICKHOUSE_SECURE=true`; `create --dotenv` adds `CLICKHOUSE_PASSWORD`. Existing files are edited in place so a saved password survives a later `clickhouse dotenv`. Keep `.env` files out of version control.

## Update, scale, and configure

Update IP allowlists, name, tags, or endpoints on an existing service:

```bash
clickhousectl cloud clickhouse update --clickhouse <ID_OR_NAME> \
  --add-ip-allow '198.51.100.7/32=CI' --remove-ip-allow '203.0.113.10/32'
clickhousectl cloud clickhouse update --clickhouse <ID_OR_NAME> --add-tag env=prod
```

Add and remove tags in separate calls; unmatched removals exit 0 with a warning, so inspect `get` afterward.

### Scaling, profiles, and schedules

```bash
clickhousectl cloud clickhouse profile list --region us-east-1
clickhousectl cloud clickhouse scale --clickhouse <ID_OR_NAME> \
  --min-replica-memory-gb 8 --max-replica-memory-gb 32 --num-replicas 2
clickhousectl cloud clickhouse scale --clickhouse <ID_OR_NAME> --profile v1-highmem-s
```

- Horizontal autoscaling requires its organization feature (see `scale --help`).
- BYOC services use `profile list --byoc-id <BYOC_ID>` and require `--min-replica-memory-gb` and `--max-replica-memory-gb` matching the profile memory size. Standard profiles on Enterprise organizations are passed without memory flags. While a scaling-schedule window is active, a new profile applies once the window ends.
- `scaling-schedule set --file` replaces the entire entry list. Copy writable fields from `scaling-schedule get --json`, removing response-only `id`, `isActiveNow`, `activeEntryId`, and `baseConfig` (`{"entries":[]}` clears it). Hours are UTC (start-inclusive, end-exclusive; `24` is midnight); weekdays are `0` (Sunday) through `6` (Saturday).

### Settings, upgrade windows, routing, and endpoints

```bash
clickhousectl cloud clickhouse settings schema --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse settings set --clickhouse <ID_OR_NAME> --setting 'enable_analyzer=1'
clickhousectl cloud clickhouse settings get --clickhouse <ID_OR_NAME> --setting enable_analyzer
clickhousectl cloud clickhouse upgrade-window set --clickhouse <ID_OR_NAME> --weekday 0 --start-hour 6
clickhousectl cloud clickhouse replica-aware-routing update --clickhouse <ID_OR_NAME> --native-enabled true
clickhousectl cloud clickhouse private-endpoint get-config --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse private-endpoint create --clickhouse <ID_OR_NAME> --endpoint-id <ENDPOINT_ID>
clickhousectl cloud clickhouse prometheus --clickhouse <ID_OR_NAME>
```

- **Settings:** `--setting NAME=JSON_VALUE` requires JSON quotes for strings and integers for numeric literals; `--file` (`-` for stdin) accepts the settings map directly without a `settings` wrapper. Pass repeatable `--reset NAME` on `settings set` (alone or alongside updates) or use `settings unset` to restore platform defaults.
- **Upgrade windows:** Six-hour windows starting at UTC hour `0`, `6`, `12`, or `18` (`--weekday` `0` through `6`). Primary services only; secondaries inherit the window.
- **Replica-aware routing:** Requires the organization feature. Omitted protocol flags stay unchanged. Once HTTP routing is enabled, every HTTP client must send `X-ClickHouse-Replica-Tag`, so update clients first.
- **Private endpoints:** Use the cloud provider endpoint ID (AWS VPC endpoint ID, GCP PSC connection ID, or Azure resource ID/GUID), not an endpoint-service name or ARN. Registration also affects organization-level allowlists; see [organization and BYOC](../reference/organization.md#bring-your-own-cloud-byoc).

### JWT providers (Beta)

Enterprise tier only; up to five providers per service. Token holders sign in as `default` with the roles in their roles claim. Cloud validates the public `https://` JWKS URL (RS256, or ES256/ES384/ES512 on ClickHouse 26.8+) on create and update:

```bash
clickhousectl cloud clickhouse jwt-provider create --clickhouse <ID_OR_NAME> --name corp-sso \
  --issuer https://auth.example.com --audience analytics \
  --jwks-url https://auth.example.com/.well-known/jwks.json --roles-claim clickhouse:roles
```

**`jwt-provider update` replaces the complete provider configuration**, including `--roles-claim` (omitting it removes the stored claim). Read `jwt-provider get` first; run `jwt-provider create --help` for full constraints.

### Query Advisor and Schema Advisor (Beta)

Inspect query recommendations and run the Schema Advisor optimization lifecycle on a service. Every `query-advisor` and `schema-advisor` command, `list` and `get` included, requires an [API key](../reference/authentication.md): the advisor APIs do not accept the OAuth login, so under OAuth the CLI exits 4 before sending a request.

```bash
clickhousectl cloud clickhouse query-advisor list --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse query-advisor get --clickhouse <ID_OR_NAME> --recommendation-id <ID>
clickhousectl cloud clickhouse query-advisor dismiss --clickhouse <ID_OR_NAME> --recommendation-id <ID>

clickhousectl cloud clickhouse schema-advisor recommendation list --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse schema-advisor recommendation generate-plan \
  --clickhouse <ID_OR_NAME> --recommendation-id <ID> --wait
clickhousectl cloud clickhouse schema-advisor plan generate \
  --clickhouse <ID_OR_NAME> --table events --prompt "Optimize primary key for user_id filters" --wait
clickhousectl cloud clickhouse schema-advisor plan approve --clickhouse <ID_OR_NAME> --plan-id <ID>
clickhousectl cloud clickhouse schema-advisor benchmark start \
  --clickhouse <ID_OR_NAME> --plan-id <ID> --target ephemeral --wait
clickhousectl cloud clickhouse schema-advisor promotion start \
  --clickhouse <ID_OR_NAME> --plan-id <ID> --wait
clickhousectl cloud clickhouse schema-advisor finalization get --clickhouse <ID_OR_NAME> --plan-id <ID>
clickhousectl cloud clickhouse schema-advisor finalization apply \
  --clickhouse <ID_OR_NAME> --plan-id <ID> --expected-sql "<applySql>"
```

- **Pagination:** All advisor `list` commands drain every page automatically. Filter `query-advisor list` with `--normalized-query-hash` and `schema-advisor recommendation list` with `--table-name`. Dismissed recommendations are hidden from `list` but still returned by `get`.
- **Asynchronous steps:** `schema-advisor recommendation generate-plan`, `plan generate`, `benchmark start`, and `promotion start` return upon acceptance; pass `--wait` (bounded by `--wait-timeout`) or poll `next`. Plans that finish in `plan_waiting_for_approval` need `plan approve` before benchmarking or promotion. Only cutover plans are promoted; apply in-place plans with `finalization apply` directly, then run `finalization materialize`.
- **Finalization safety:** Always read `finalization get` first and pass its exact `applySql`, `materializeSql`, or `cleanupSql` via `--expected-sql` (stale SQL is rejected with `FINALIZATION_SQL_CHANGED`). `finalization apply` and `finalization cleanup` modify or drop tables, so they require `--clickhouse` and ignore the `cloud use` service pin. On an already-applied cutover plan, `finalization apply` swaps the tables back.

## Back up and restore

```bash
clickhousectl cloud backup list --clickhouse <ID_OR_NAME>
clickhousectl cloud backup get --clickhouse <ID_OR_NAME> --backup-id <ID>
clickhousectl cloud clickhouse create --name restored-analytics \
  --provider aws --region us-east-1 --ip-allow 203.0.113.10/32 --backup-id <ID>
```

- `backup`, `backup bucket`, `clickhouse snapshot` and `clickhouse backup-config` commands select the service with `--clickhouse <ID_OR_NAME>`, else the `cloud use` pin; `backup bucket delete` requires `--clickhouse` and ignores the pin. Restoration creates a new service.
- Service snapshots (`cloud clickhouse snapshot list|get` and `snapshot config get|update`) are a separate Beta feature.
- `cloud clickhouse backup-config` manages retention (`24` to `1080` hours in whole days) and start time (requires a 24- or 48-hour period; `--clear-backup-start-time` clears it).
- For bring-your-own backup buckets (`cloud backup bucket get|create|update|delete`), pass `--file` (`-` for stdin) with `bucketProvider` set to `AWS`, `GCP`, or `AZURE` and all required fields for that provider (including credentials on update):

| Provider | Required fields alongside `bucketProvider` |
| --- | --- |
| `AWS` | `bucketPath`, `iamRoleArn`, `iamRoleSessionName` (optional on update); optional `iamRoleExternalId` |
| `GCP` | `bucketPath`, `accessKeyId`, `secretAccessKey` |
| `AZURE` | `containerName`, `connectionString` |

Only send `iamRoleExternalId` if your organization has the external-ID feature enabled (on update: omit to preserve, string to replace, `null` to clear). For private-preview TDE restoration, pass `--backup-encryption-config` (`-` for stdin).

## Stop, wake, and delete

```bash
clickhousectl cloud clickhouse stop --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse get --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse delete --clickhouse <ID_OR_NAME>
```

- `start`, `wake` (for idle services), `stop` and `delete` return when accepted; poll `get` for the target state, or pass `--wait` to block until it is reached (`running`, or `idle` when `start` is run on an idle service; `stopped` or `idle`; gone, `terminated` or `softdeleted`). `--wait-timeout <SECONDS>` bounds the wait (600 s by default). If the wait times out or the service reaches a failure state, the command prints what it would have printed without `--wait` (including `next`) and exits 1 with error code `timeout` or `operation_failed`. See [waiting for asynchronous operations](../reference/automation.md#asynchronous-operations).
- **Deletion permanently removes the service and its data.** Services must be stopped first unless `--force` is passed.
- `delete`, `stop` and `reset-password` require `--clickhouse` and ignore the `cloud use` pin ([full list](../reference/authentication.md#select-an-organization-and-services)).
- `delete --force` stops a running service and waits for the stop before deleting, for up to `--wait-timeout` (600 s by default; with `--wait`, the same deadline also covers the deletion); if the wait times out or the service enters `failed`/`softdeleted`, nothing is deleted (check `get` and rerun). A rate-limited (429) status check, or a brief run of network or 5xx failures, backs off and keeps waiting; five such failures in a row end the wait.
- If an earlier CLI version stored a legacy per-service Query API key locally, deletion removes the local record and prints the `cloud key delete` command to remove the key from the organization. See [Query API keys from earlier versions](../reference/query-api.md#keys-stored-by-earlier-versions).

### Deletion protection

```bash
clickhousectl cloud clickhouse create --name prod --deletion-protection
clickhousectl cloud clickhouse update --clickhouse <ID_OR_NAME> --deletion-protection false
clickhousectl cloud clickhouse delete --clickhouse <ID_OR_NAME>
```

Turning deletion protection on at create requires `control-plane:service:delete` across all services in the organization in addition to the service-create permissions; changing it on an existing service requires `control-plane:service:delete` on that service. Protected services reject `delete` (including `--force`, before stopping) with error code `deletion_protected`. ClickStack services must change deletion protection in the Cloud console.
