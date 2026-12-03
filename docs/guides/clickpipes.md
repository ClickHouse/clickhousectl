# Ingest and verify data with ClickPipes

[All documentation](../README.md)

ClickPipes ingests from object storage, Kafka, Kinesis, Pub/Sub, Postgres, MySQL, MongoDB, and BigQuery. Run `clickhousectl cloud clickpipe create <source> --help` for full flags, and see [ClickPipe configuration](../reference/clickpipe-configuration.md) for mappings, source auth, scaling, updates, and private connectivity.

## Prepare the destination

Creation, updates, and schema discovery require [API-key authentication](../reference/authentication.md). Wait for the destination ClickHouse Cloud service to reach `running`:

```bash
clickhousectl cloud use --org <ID_OR_NAME>
clickhousectl cloud clickhouse list
clickhousectl cloud clickhouse get --clickhouse <ID_OR_NAME>
clickhousectl cloud use --clickhouse <ID_OR_NAME>
```

Every `clickpipe` command takes the destination service as `--clickhouse <ID_OR_NAME>`; the examples below rely on the `cloud use` pin instead, and an explicit `--clickhouse` overrides it. The CLI configures ingestion but never grants source IAM permissions or network reachability; set those up first. Existing-pipe commands (`get`, `update`, `delete`, `start`, `stop`, `resync`, `scale`, `settings get|update`) select the pipe with `--clickpipe <ID_OR_NAME>` (an ID or exact name from `clickpipe list`). For GCP workload identity on GCP-hosted services, see [source credentials](../reference/clickpipe-configuration.md#source-credentials-and-connectivity).

## Discover and load object storage

This example loads JSONEachRow files from a private S3 bucket using an IAM role. Keep source secrets out of committed scripts (command-line arguments can appear in process listings).

```bash
clickhousectl cloud clickpipe schema-discover object-storage \
  --storage-type s3 --source-url 'https://example-bucket.s3.amazonaws.com/events/**' \
  --format JSONEachRow --iam-role "$S3_IAM_ROLE_ARN" --json > discovery.json
```

`schema-discover` (Beta) probes the source without creating a pipe:

- `Virtual` (`isVirtual`) marks ClickPipes metadata columns (such as `_path` or `_topic`); `Disabled By Default` (`isVirtualDisabledDefault`) marks metadata omitted by default.
- `--columns-from discovery.json` (`-` reads stdin; only one flag per command can read stdin) imports every source field and non-disabled metadata field with its inferred `type`. Edit the file first to drop unwanted columns.
- Object storage, Kafka, Kinesis, and Pub/Sub creates require `--columns-from`, at least one `--column name:type`, or both; duplicate column names fail locally.

```bash
clickhousectl cloud clickpipe create object-storage \
  --name events-snapshot --storage-type s3 \
  --source-url 'https://example-bucket.s3.amazonaws.com/events/**' \
  --format JSONEachRow --iam-role "$S3_IAM_ROLE_ARN" \
  --database default --table events \
  --columns-from discovery.json --start-paused
clickhousectl cloud clickpipe get --clickpipe events-snapshot
clickhousectl cloud clickpipe start --clickpipe events-snapshot
```

`--start-paused` creates the pipe `Stopped` for review (omission starts ingestion immediately). For continuous S3 loads, configure the SQS flags in `create object-storage --help`; for existing ClickHouse tables or extra destination roles, see [create-time ingestion controls](../reference/clickpipe-configuration.md#choose-create-time-ingestion-controls).

`create`, `start`, `stop` and `resync` return when accepted. Pass `--wait` to block until the pipe is `Running`, `Snapshot` (a CDC pipe's initial load) or `Completed` (`Stopped`, `Paused` or `Completed` for `stop`), bounded by `--wait-timeout <SECONDS>` (600 s by default); `create --wait` cannot be combined with `--start-paused`. A timeout or a `Failed`/`InternalError` pipe exits 1 (`timeout` or `operation_failed`) after printing the accepted pipe with `next` (`start`, `stop` and `resync` on a `Failed` pipe keep waiting until the pipe leaves `Failed`); see [waiting for asynchronous operations](../reference/automation.md#asynchronous-operations). `resync --wait` only counts `Running`, `Snapshot` or `Completed` once the pipe has left the state the resync was accepted in.

Verify both the pipe state and destination rows (a `Running` pipe has not necessarily finished ingesting):

```bash
clickhousectl cloud clickpipe get --clickpipe events-snapshot
clickhousectl cloud clickhouse query --clickhouse <ID_OR_NAME> --query "SELECT count() FROM default.events"
```

## Replicate Postgres changes

Before creating a Postgres CDC pipe:

- Allow [ClickPipes egress IPs](https://clickhouse.com/docs/integrations/clickpipes/networking/static-ips) or configure [private connectivity](../reference/clickpipe-configuration.md#connect-a-private-source).
- Enable logical replication (`wal_level=logical`) with enough WAL senders and replication slots.
- Create a publication covering every mapped table (each needs a primary key or replica identity) and grant `USAGE`, `SELECT`, and `REPLICATION`.

Follow the [PostgreSQL source setup guide](https://clickhouse.com/docs/integrations/clickpipes/postgres/source/generic). For ClickHouse Managed Postgres, export its CA first:

```bash
clickhousectl cloud postgres certs get --postgres <ID_OR_NAME> --output postgres-ca.pem
clickhousectl cloud clickpipe create postgres \
  --name app-cdc --host <postgres-host> --pg-database postgres \
  --username "$POSTGRES_USERNAME" --password "$POSTGRES_PASSWORD" \
  --ca-certificate postgres-ca.pem --publication-name clickpipes \
  --destination-database default --table-mapping public.orders:orders
clickhousectl cloud clickpipe get --clickpipe app-cdc
```

TLS verification is on by default; omit `--ca-certificate` for publicly trusted CAs (see [TLS overrides](../reference/clickpipe-configuration.md#source-credentials-and-connectivity)).

Simple Postgres mappings use `ReplacingMergeTree`, so raw counts include versions and delete markers. Query current state with `FINAL`:

```bash
clickhousectl cloud clickhouse query --clickhouse <ID_OR_NAME> \
  --query "SELECT count() FROM default.orders FINAL WHERE _peerdb_is_deleted = 0"
```

See [table mappings](../reference/clickpipe-configuration.md#choose-table-mappings) before changing engines, sorting keys, or partitions.

## Monitor and diagnose

```bash
clickhousectl cloud clickhouse prometheus --clickhouse <ID_OR_NAME> --filtered-metrics true | \
  grep 'clickpipe_id="<clickpipe-id>"'
```

- Streaming and object-storage operational errors appear in `system.clickpipes_log` (7-day retention); malformed-record/schema errors appear in `<destination_table_name>_clickpipes_error`.
- Postgres, MySQL, and MongoDB operational/error logs are viewed in the Cloud console. See [error reporting](https://clickhouse.com/docs/integrations/clickpipes/home#error-reporting).

## Pause, update, and resume CDC

Postgres, MySQL, and MongoDB CDC pipes must be `Paused` before updating. Save a minimal patch such as `{"name":"app-cdc-v2"}` as `patch.json`:

```bash
clickhousectl cloud clickpipe stop --clickpipe app-cdc --wait   # until Paused, not Pausing
clickhousectl cloud clickpipe update --clickpipe app-cdc --file patch.json
clickhousectl cloud clickpipe start --clickpipe app-cdc-v2
clickhousectl cloud clickpipe get --clickpipe app-cdc-v2
```

- Sending `start` while `Pausing` (or immediately after reaching `Paused`) is not applied: `start` exits 1 and names the command to retry (`get` while `Pausing`; wait a few seconds and rerun `start` when `Paused`). This happens before any `--wait`, which never retries the start.
- `update` never stops, waits, or restarts automatically. See [update rules, scaling, and settings](../reference/clickpipe-configuration.md#update-a-pipe) for partial-patch semantics and `clickpipe scale` / `cdc-scaling`.
- `start` re-runs a `Failed` pipe, but on a `Completed` pipe it exits 1 with nothing to retry. `resync` re-ingests data (check `clickpipe resync --help` first). **Deletion removes the pipeline permanently**; verify the pipe ID before deleting.
