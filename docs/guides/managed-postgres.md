# Operate ClickHouse Managed Postgres

[All documentation](../README.md)

Use an [API key](../reference/authentication.md) for writes; read-only SQL via `cloud postgres query` uses an OAuth-only route. Commands on an existing service select it with `--postgres <ID_OR_NAME>` (an ID or exact name), else the project's `cloud use --postgres <ID_OR_NAME>` pin ([select an organization and services](../reference/authentication.md#select-an-organization-and-services)). `delete`, `reset-password`, `restart`, `switchover`, `promote` and `private-endpoint delete` require `--postgres` and ignore the pin. On `restore` and `read-replica create`, `--postgres` is the source and `--name` names the new service.

## Create and connect with verified TLS

```bash
clickhousectl cloud postgres create --name app-db \
  --provider aws --region us-east-1 --size c6gd.xlarge --pg-version 18
clickhousectl cloud postgres get --postgres <postgres-id>
clickhousectl cloud postgres certs get --postgres <postgres-id> --output ca.pem
```

- Save the initial password and connection string: later `get` calls omit credentials. If creation omits them, run `clickhousectl cloud postgres reset-password --postgres <postgres-id> --generate`.
- Creation is asynchronous; poll `get` until `state=running`. In JSON mode without `--output`, `certs get` wraps the PEM in `{"certificate": "..."}`.
- GCP is in private preview (`--provider gcp`; run `postgres create --help` for options).

Connect with `psql` using `sslmode=verify-full` (if embedding credentials in a URI, percent-encode username and password as URI components):

```bash
psql "host=<host> port=5432 dbname=postgres user=<username> sslmode=verify-full sslrootcert=ca.pem" \
  --command "SELECT version()"
```

## Restrict network access

**Omitting access flags on create allows all IPv4 and IPv6 addresses on Postgres (5432) and PgBouncer (6432).** Pass one `--ip-allow IP_OR_CIDR:PORTS[=DESCRIPTION]` per IPv4 rule (no default port; e.g. `5432..6432`), or `--block-public-access` for no rules:

```bash
clickhousectl cloud postgres create --name app-db \
  --provider aws --region us-east-1 --size c6gd.xlarge \
  --ip-allow '203.0.113.0/24:5432=office' --ip-allow '203.0.113.0/24:6432=office'
```

`get` lists IPv4 rules with IDs (IPv6 rules are not shown). On `update`, `--remove-ip-allow <rule-id>` runs before `--add-ip-allow`. Rule updates can partially succeed: after a failure, inspect `get` before retrying.

## Connect privately over AWS PrivateLink (Beta)

For AWS services in private-endpoint-enabled organizations (takes 5 to 10 minutes; poll `get` until `available` for `endpointServiceName`):

```bash
clickhousectl cloud postgres private-endpoint create --postgres <postgres-id>
clickhousectl cloud postgres private-endpoint get --postgres <postgres-id>
clickhousectl cloud postgres private-endpoint update --postgres <postgres-id> \
  --add-vpc-endpoint 'vpce-0123456789abcdef0=Production VPC'
```

Create the interface VPC endpoint in AWS using `endpointServiceName`, approve its ID above, then connect to `privateHostname`. `--remove-vpc-endpoint` and `--add-region`/`--remove-region` change only what they name. `private-endpoint delete` breaks existing connections and a recreated endpoint gets a new `endpointServiceName`.

## Run read-only SQL with OAuth

`cloud postgres query` needs no password or `psql`, but accepts **OAuth only** (remove higher-priority API key flags, `.clickhouse/credentials.json`, env vars, and `.env` keys first):

```bash
clickhousectl cloud auth login
clickhousectl cloud postgres query --postgres <postgres-id> --query "SELECT version()"
```

- Input: `--query`, `--queries-file PATH`, or stdin (`--queries-file -`), nonempty UTF-8. `--database` defaults to `postgres`. Multi-statement scripts return only the final statement's result. Queries are never retried automatically; use `psql` for writes.
- Output: tab-separated with header in human mode; in JSON mode, a newline-delimited stream of arrays (column names, types, then rows), not a single JSON document. Success can be empty and errors can follow partial rows; always check the exit status.

## Change configuration and verify it took effect

```bash
clickhousectl cloud postgres config get --postgres <postgres-id> --json
clickhousectl cloud postgres config patch --postgres <postgres-id> --set log_min_duration_statement=1000
clickhousectl cloud postgres restart --postgres <postgres-id>
```

- Exit 0 means accepted, not active. When a change requires a restart, record `SELECT pg_postmaster_start_time()` in `psql`, run `restart`, wait for connections to recover, confirm a later timestamp, and verify with `SHOW <setting>`.
- `config replace --file` replaces the entire config (start from `config get --json`; `--file -` reads stdin). Both `patch` and `replace` files require both `pgConfig` and `pgBouncerConfig` keys (even if `{}`), and all `pgBouncerConfig` values must be strings:
  ```json
  {"pgConfig": {}, "pgBouncerConfig": {"default_pool_size": "16"}}
  ```
- Unknown `pgConfig` GUC names, `null`, or out-of-set values fail locally. On `create`, `restore`, and `read-replica create`, `--pg-config-file` and `--pg-bouncer-config-file` take their unwrapped objects directly without the two-section wrapper.

## Scale, HA, and update metadata

- **Rename warning:** `update --new-name` **changes the service hostname**; re-read `cloud postgres get` and update connection strings.
- **Resize and HA:** `--size`, `--ha-type`, and `--standby-count` apply asynchronously over several minutes (see `create --help` for valid standby counts). After a resize without HA changes, poll `get` until `size` matches (JSON `next` names the poll). After HA/standby changes, `haType`/`standbyCount` update immediately while standbys provision, so verify replication in `pg_stat_replication` via `psql`.
- **Tags:** Every `postgres update` without `--clear-tags` fetches and resends the full tag snapshot so the API does not wipe existing tags. Avoid concurrent updates.

## Monitor and recover

```bash
clickhousectl cloud postgres logs --postgres <postgres-id> --from-date <RFC3339-start> --to-date <RFC3339-end> --limit 100
clickhousectl cloud postgres metrics --postgres <postgres-id> --from-date <RFC3339-start> --to-date <RFC3339-end>
clickhousectl cloud postgres blocking-queries list --postgres <postgres-id> --from-date <RFC3339-start> --to-date <RFC3339-end>
clickhousectl cloud postgres backup list --postgres <postgres-id>
```

- **`logs`:** Strictly ordered window (`--to-date` after `--from-date`, max 30 days), `--limit`/`--offset` pagination, exact `--severity` match (case-insensitive).
- **`metrics` and `slow-queries`:** Ordered RFC 3339 bounds with at most millisecond precision (`slow-queries list` end bound is inclusive at minute granularity). Pass the pattern's `--query-id` and dimensions from `slow-queries list` into `slow-queries get`; `--timestamp` is validated as UTC milliseconds, though recent executions cover the last 24 hours.
- **`blocking-queries list` (Beta):** Requires enabling blocking-query collection in the Cloud console; strictly ordered window with at most millisecond precision (max 31 days). Filter waiting sessions with `--db-name`, `--db-user`, `--app` (`--app ""` matches empty app names).
- **`prometheus service|org`:** Emits Prometheus exposition text (encoded as one JSON string in JSON mode).

### Restore, read replicas, promote, and switchover

```bash
clickhousectl cloud postgres restore --postgres <postgres-id> --name restored-app --restore-target <RFC3339-time>
clickhousectl cloud postgres read-replica create --postgres <postgres-id> --name app-db-ro
```

- **Point-in-time restore:** Targets an RFC 3339 time within retention (check `get` for earliest restorable time). **Because the restore API initializes allow-all IPv4 rules on 5432 and 6432**, `restore` replaces them with the source's current IPv4 rules (or your `--ip-allow`/`--block-public-access` flags). If post-restore rule replacement fails, the restored service still exists with allow-all IPv4 rules: remove them with `update --remove-ip-allow`. Check IPv6 rules in the console.
- **Passwords:** Neither `restore` nor `read-replica create` returns a password. A restored service inherits the source password at restore request time; a read replica follows the primary's password and later resets (run `reset-password` on the primary; replicas reject it with 400).
- **Promote and switchover:** Both are asynchronous. `promote` turns a read replica into an independent primary (poll `isPrimary: true`). `switchover` replaces the primary server (works with or without HA, may wait for the maintenance window, reconnects clients); no `get` field confirms switchover completion.

## Delete a service

**Deletion permanently removes the service and its data, even while running (no stop required).**

```bash
clickhousectl cloud postgres delete --postgres <postgres-id>
```

Enable or disable deletion protection (when enabled for the organization) with `clickhousectl cloud postgres update --postgres <postgres-id> --deletion-protection true|false`.
