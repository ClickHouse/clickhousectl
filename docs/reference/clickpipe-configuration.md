# ClickPipe configuration

[All documentation](../README.md) · [Ingestion guide](../guides/clickpipes.md)

Use `cloud clickpipe create <source> --help` for full flag bounds and defaults. This reference covers cross-flag interactions, table mappings, partial-update rules, scaling, and private connectivity. Every `clickpipe` command takes the destination service as `--clickhouse <ID_OR_NAME>`, else the `cloud use` pin. Existing-pipe commands (`get`, `update`, `delete`, `start`, `stop`, `resync`, `scale`, `settings get|update`) select the pipe with `--clickpipe <ID_OR_NAME>`.

## Source credentials and connectivity

| Source | Non-obvious setup and authentication rules |
| --- | --- |
| Kafka | Auth is required: pass `--auth`, or let it be inferred from one complete credential set (username/password, IAM access-key pair, IAM role, cert/key pair, or Event Hubs connection string); partial pairs fail. Confluent registries take username/password or OAuth client credentials (`--schema-registry-client-id`/`-secret`/`-token-url`); `get` never returns the secret. |
| Kinesis | Use an IAM role or a complete access-key pair, plus stream, region, and initial position/format. |
| Object storage | Grant read access via IAM role, access keys, Azure connection string, GCP service account, workload identity, or `PUBLIC` (S3, GCS, Cloudflare R2, OVH only; no credentials). `schema-discover` (Beta) requires a running destination service. |
| Postgres / MySQL | Basic auth requires both username and password; `IAM_ROLE` (supported RDS/Aurora) requires a role ARN and rejects username/password. MySQL CDC needs `ROW` binlogs with `FULL` row images (72+ h retention, or `--skip-binlog-retention-check` if you accept a resync when binlogs are purged early), `SELECT`/`REPLICATION CLIENT`/`REPLICATION SLAVE`, and default `GTID` (or `FILE_POS`). |
| MongoDB | CDC requires MongoDB 5.1+ replica set or sharded cluster with Change Streams and 24+ h oplog retention (72+ h for large snapshots), plus `readAnyDatabase` and `clusterMonitor`. Amazon DocumentDB takes `--mongodb-type documentdb` and either basic auth or `--auth IAM_ROLE --iam-role <ARN>` (DocumentDB only; register the role as a user in the `$external` database; rejects username/password). |
| BigQuery | Snapshot loads need a pre-created GCS staging bucket with read/export/staging permissions; CDC also needs a replication method and per-table CDC fields. |
| Pub/Sub | Service-account key or workload identity (limited preview); choose `earliest`, `latest`, or `timestamp` explicitly. |

- **GCP service accounts and workload identity:** `--service-account-file` reads a file (`-` reads stdin) and encodes its contents. On GCP-hosted Cloud services with workload identity enabled (private preview), run `clickhousectl cloud clickpipe context get --clickhouse <ID_OR_NAME>` to get the service principal, grant that principal source access, and pass `--auth SERVICE_ACCOUNT_WORKLOAD_IDENTITY` without credential flags (supported for GCS, GCMK Kafka, Pub/Sub, and BigQuery).
- **Database TLS:** Verification is enabled by default. `--ca-certificate` reads PEM contents; `--tls-host` overrides the verified hostname; `--skip-cert-verification` is for diagnosis only; Postgres mutual TLS takes `--client-certificate` and `--client-key` together (PEM paths; the key must not be passphrase protected); `get` shows only `mutualTls.configured`. `--disable-tls` removes encryption and conflicts with certificate/TLS flags.

## Choose table mappings

Database creates require at least one mapping (repeat or combine `--table-mapping` and `--table-mapping-json`):

| Source | Simple `--table-mapping` | Required JSON source fields (plus `targetTable`) |
| --- | --- | --- |
| Postgres / MySQL | `schema.table:target_table` | `sourceSchemaName`, `sourceTable` |
| MongoDB | `database.collection:target_table` | `sourceDatabaseName`, `sourceCollection` |
| BigQuery | `dataset.table:target_table` | `sourceDatasetName`, `sourceTable` |

```json
{
  "sourceSchemaName": "public",
  "sourceTable": "orders",
  "targetTable": "orders",
  "excludedColumns": ["private_note"],
  "sortingKeys": ["id"],
  "partitionByExpr": "toYYYYMM(created_at)",
  "tableEngine": "ReplacingMergeTree"
}
```

- Supported engines are `MergeTree`, `ReplacingMergeTree`, and `Null` (Postgres defaults to `ReplacingMergeTree`; see [CDC deduplication](../guides/clickpipes.md#replicate-postgres-changes)).
- Nonempty `sortingKeys` enables `useCustomSortingKey` automatically; explicit `false` with keys or `true` without keys fails locally. `partitionByExpr` sets destination `PARTITION BY`, whereas `partitionKey` picks a source column for parallel snapshotting (Postgres/MySQL support both). Table-shaping options are create-only.
- **MongoDB `structuredIngestion`:** Requires `enabled` (`true`/`false`); optional `columns` (omitted to infer; `_id` is always `String`), `excludedColumns` (unique), `sortingKeys` (unique, default `_id`), `partitionByExpr`, and `dropUnexpectedValues`.
- **MongoDB `mongoConfig`:** `{"persistDeletedDocuments": true}` (required when `mongoConfig` is present; default `false`) keeps the pre-delete document instead of only `_id` and requires `changeStreamPreAndPostImages` on the source collection.

## Choose create-time ingestion controls

- **Destination table and roles:** All 8 create sources accept repeatable `--role` to grant extra ClickHouse roles to the ClickPipes user (`clickpipes` and `clickpipes_system` are rejected). Streaming/object-storage pipes can target an existing table with `--managed-table false` or supply a custom table schema with `--table-definition-file <PATH|->`.
- **Initial pause and scaling:** Kafka, Kinesis, object storage, and Pub/Sub accept `--start-paused`, repeatable JSON `--field-mapping`, and initial scaling (all three of `--replicas`, `--cpu-millicores`, and `--memory-gb` must be supplied together at create time).
- **Post-create scaling:**
  - Streaming/object-storage pipes: `cloud clickpipe scale --clickpipe <ID_OR_NAME>` accepts any 1 to 3 of `--replicas`, `--cpu-millicores`, and `--memory-gb`.
  - Database CDC pipes: scaling is service-wide via `cloud clickpipe cdc-scaling get|update`. `update` requires both `--cpu-millicores` and `--memory-gb` with `memory_gb == cpu_millicores / 250` (for example `2000` and `8`), returns the old allocation, and applies asynchronously (poll `cdc-scaling get`, or pass `--wait` to block until it shows the requested `--cpu-millicores`; concurrent updates conflict).
- **Database create-time choices:**
  - Postgres: snapshot workers/partitions, nullability, failover slots, and delete-on-merge are create-only; only `syncIntervalSeconds` and `pullBatchSize` can be patched later (MySQL also allows patching `useCompression`; MongoDB matches Postgres). `--replication-slot-name` requires `--replication-mode cdc_only`; PG17+ failover slots apply only when ClickPipes creates the slot.
  - Native `JSON`: `--use-json-native-format true` (create-only, ClickHouse 25.3+ with org feature) stores JSON columns as ClickHouse `JSON` for **Postgres, MySQL, and MongoDB** (non-object values wrap as `{"_value": ...}`; Postgres `json[]`/`jsonb[]` become `Array(JSON)`).
  - MongoDB parallelism: `--initial-load-parallelism` is per collection; `--snapshot-parallel-collections` limits concurrent collections.
- **BigQuery CDC:** Defaults to one-time `snapshot` (which rejects all CDC flags and table fields). For `--replication-mode cdc|cdc_only`, pair `--replication-method query_based` with `queryCdcWatermarkColumn` (TIMESTAMP) in `--table-mapping-json`, or `events_based` with `eventsFunction` (`appends` or `changes`); each method rejects the other field. Use either `--sync-interval-seconds` or `--sync-cron` (never both; service validates the cron expression). BigQuery has no source PATCH arm.
- **Kafka/Kinesis/Object storage/Pub/Sub:** Protobuf `--protobuf-schema-file` (`-` for stdin, max 1 MiB encoded) accepts `.proto` or serialized `FileDescriptorSet` and conflicts with Kafka registry flags; Kafka `--exactly-once` is create-only. Object storage `--skip-initial-load` requires `--queue-url` and conflicts with `--start-after`; `--skip-first-lines` applies only to TabSeparated formats. Pub/Sub `timestamp` seek requires `--seek-timestamp`. `--validate-samples` has no effect on Postgres/MySQL.

## Update a pipe

Use `cloud clickpipe update --clickpipe <ID_OR_NAME> --file patch.json` (`--file -` reads stdin). For CDC pipes, [stop and wait for `Paused`](../guides/clickpipes.md#pause-update-and-resume-cdc) first. Omitted and `null` top-level fields are not sent (neither resets a value); explicit `false`, `0`, `""`, and `[]` are sent. Empty `{}`, unknown keys, and multiple source arms fail locally.

| Object | Writable fields (`*` = required locally whenever that source arm is present) |
| --- | --- |
| Root | `name`, `source`, `destination`, `fieldMappings` |
| `destination` | `columns` |
| `source.kafka` | `authentication`, `iamRole`, `caCertificate`, `reversePrivateEndpointIds`, `credentials` |
| `source.kinesis` | `authentication`, `iamRole`, `accessKey` |
| `source.objectStorage` | `authentication`, `iamRole`, `connectionString`, `accessKey`, `serviceAccountKey` |
| `source.pubsub` | `authentication`* , `ackDeadline`, `serviceAccountKey` |
| `source.postgres` | `credentials`, `host`, `port`, `database`, `authentication`, `iamRole`, `mutualTls`, TLS fields, `settings`, `tableMappingsToAdd`, `tableMappingsToRemove`, `tableMappingsToResync` |
| `source.mysql` | `credentials`, `host`* , `port`* , `authentication`, `iamRole`, TLS fields, `serverId`, `skipBinlogRetentionCheck`, `settings`, `tableMappingsToAdd`, `tableMappingsToRemove`, `tableMappingsToResync` |
| `source.mongodb` | `credentials`, `uri`* , `readPreference`* , `authentication`, `iamRole`, TLS fields, `settings`, `tableMappingsToAdd`, `tableMappingsToRemove`, `tableMappingsToResync` |

TLS fields are `tlsHost`, `caCertificate`, `disableTls`, and `skipCertVerification`; `source` also accepts `validateSamples`. Entries in `tableMappingsToRemove[]` require `sourceSchemaName`, `sourceTable`, `targetTable` (MySQL) or `sourceDatabaseName`, `sourceCollection`, `targetTable` (MongoDB).

- **Root `fieldMappings`:** Applies only to Kafka, Kinesis, Pub/Sub, and object storage (not database CDC pipes). Requires `destination.columns` in the same patch with a 1-to-1 mapping; send complete arrays (omission preserves; `[]` cannot clear). Remove `fieldMappings: []` returned by `get` on CDC pipes before reusing output. Never send `database`, `table`, `managedTable`, or `tableDefinition` inside `destination`.
- **Kafka, Postgres, and MongoDB source patches:** Kafka `credentials` must match `authentication` (IAM role sends `iamRole` without `credentials`; workload identity sends neither). Omitting a Postgres `port` preserves it. Postgres `mutualTls` takes `{"certificate": ..., "privateKey": ...}` (PEM strings) to set or replace the client certificate, or `null` to remove it. MongoDB `authentication` is `basic` (needs `credentials` with a password) or `IAM_ROLE` (DocumentDB only; needs `iamRole` and no `credentials`).
- **Ingestion settings (`clickpipe settings get|update`):** Applies to streaming and object-storage pipes (including Pub/Sub); `clickpipe update --file` rejects a root `settings` object. Database sources patch `source.<db>.settings` through `clickpipe update --file`. Neither omission nor `null` resets a setting to default: pass the default flag value explicitly. Pass `--kafka-read-committed` explicitly if `settings get` omits it. `--object-storage-max-file-size` (private preview) can only lower the default limit.

## Connect a private source

```bash
clickhousectl cloud clickpipe reverse-private-endpoint create --clickhouse <ID_OR_NAME> \
  --type VPC_ENDPOINT_SERVICE --description 'analytics source' \
  --vpc-endpoint-service-name com.amazonaws.vpce.us-east-1.vpce-svc-12345678901234567
clickhousectl cloud clickpipe reverse-private-endpoint get --clickhouse <ID_OR_NAME> --endpoint-id <ID>
```

- Wait for `Ready`, polling `get` or passing `--wait` to `create` (AWS `PendingAcceptance` requires accepting the connection in the source account; `--wait` keeps waiting through it, up to `--wait-timeout`, and its progress says so). Pass `--reverse-private-endpoint-id` (repeatable) for Kafka, or use the endpoint DNS name as `--host` for Postgres/MySQL.
- Other types: `VPC_RESOURCE`, `MSK_MULTI_VPC`, and private-preview `GCP_PSC_SERVICE_ATTACHMENT` (see `reverse-private-endpoint create --help`).
- Custom private DNS mappings (`NAME` or `NAME=TARGET_ID`; unsupported for MSK, support-enabled for AWS PrivateLink) are replaced wholesale on `update`: repeat every mapping to retain, or pass `--clear-custom-private-dns-mappings`. Inspect valid `TARGET_ID` values (resource-config ID for `VPC_RESOURCE`; AZ ID such as `use1-az1` for same-region `VPC_ENDPOINT_SERVICE`) in `get`'s `dnsTargets` and provider names in `privateDnsMappings`:

```bash
clickhousectl cloud clickpipe reverse-private-endpoint update --clickhouse <ID_OR_NAME> --endpoint-id <ID> \
  --custom-private-dns-mapping 'db.example.com=rcfg-097648d8068504966' \
  --custom-private-dns-mapping '*.example.com'
```
