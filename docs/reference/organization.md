# Organization, BYOC, and activity

[All documentation](../README.md) · [Cloud authentication and access](authentication.md)

Use `clickhousectl cloud org --help` and `clickhousectl cloud activity --help` for full flags and permission requirements. Read commands support OAuth, except `org notifications`, `org byoc`, and `member notification-settings`, whose APIs accept API keys only; mutations and BYOC preflight `validate` require an API key.

Every command except `org list` acts on the organization chosen by `--org <ID_OR_NAME>`, else the project's `cloud use` pin, and exits 2 with neither; see [select an organization and services](authentication.md#select-an-organization-and-services).

## Organization details, quotas, and billing

```bash
clickhousectl cloud org list
clickhousectl cloud org get
clickhousectl cloud org update --new-name "Acme Analytics"
clickhousectl cloud org quota list
clickhousectl cloud org balance
clickhousectl cloud org usage --from-date 2026-01-01 --to-date 2026-01-31
clickhousectl cloud org inference-usage --from-date 2026-01-01 --to-date 2026-01-31
clickhousectl cloud org observability-usage --from-date 2026-01-01 --to-date 2026-01-31
```

- `org get` includes compliance fields (writable `isPciEnabled`, read-only `hipaaContractStatus`), read-only AI fields (`aiDataUseForProductImprovementEnabled`, `knowledgeBasedAiSupportEnabled`), and `byocConfig` infrastructure IDs.
- `org update` changes only the flags supplied (`--new-name`, `--enable-core-dumps`, `--is-pci-enabled`, `--remove-private-endpoint`). Removing an organization private endpoint requires both `cloud-provider` and `region`; add endpoints with `cloud clickhouse private-endpoint create` (see [Cloud services](../guides/cloud-service.md#update-scale-and-configure)).
- `org quota list`, `org quota get --quota <CODE>`, and `org balance` are Beta.
- `org usage`, `org inference-usage` (Beta), and `org observability-usage` (Beta) take inclusive UTC dates (`YYYY-MM-DD`, max 31 days) and report ClickHouse Credit (CHC) costs plus a grand total. `inference-usage` returns one row per day, provider, and model (`--json` adds per-metric token counts and prices); `observability-usage` returns one row per day and ClickStack service (`--json` adds per-signal breakdowns). Unlocked rows may still change.

## Notifications and activity

```bash
clickhousectl cloud org notification-types
clickhousectl cloud org notifications --severity warning --from-date 2026-10-01T00:00:00Z --limit 100 --json
clickhousectl cloud activity list --from-date 2026-11-01 --to-date 2026-11-07
clickhousectl cloud activity get --activity-id <ID>
```

- **Notifications (Beta):** Paginated (`--limit` `1` to `250`, default `100`; pass `nextCursor` unchanged until absent, keeping filters identical). Retained for 180 days, filtered to accessible resources. Filter with `--type` (from `notification-types`), `--severity`, `--resource-id` (a service ID also matches its ClickPipes unless narrowed by `--resource-type`), and inclusive RFC 3339 `--from-date`/`--to-date`.
- **Activity log:** `cloud activity list` takes inclusive UTC dates (`YYYY-MM-DD`). Omitting `--from-date` defaults to the 7 days ending on `--to-date` (or today). `cloud activity get --activity-id <ID>` returns full entry details.

## Preview features and Prometheus

```bash
clickhousectl cloud org preview list
clickhousectl cloud org preview update --preview-id <ID> --enabled true
clickhousectl cloud org prometheus discovery --service-type all
```

- `org preview list` (Beta) shows each preview feature ID, current state, and whether your organization can toggle it.
- `org prometheus discovery` returns Prometheus HTTP service-discovery target groups. `--service-type clickhouse|postgres|all` picks which services get targets (the API defaults to `clickhouse`); each target's `__meta_clickhouse_service_type` label names its type. Bare `cloud org prometheus` calls the legacy metrics endpoint and prints raw Prometheus exposition text (ignoring `--json`).

## Warehouses (Beta)

```bash
clickhousectl cloud org warehouse list
clickhousectl cloud org warehouse get --warehouse <ID_OR_NAME>
clickhousectl cloud org warehouse update --warehouse <ID_OR_NAME> --new-name <NAME>
```

- `org warehouse list` and `org warehouse get` are read-only Beta commands that support OAuth and API keys. `org warehouse update` (Beta) renames a warehouse and requires an API key with `control-plane:service:manage` on its primary service.
- `org warehouse list` follows all pages and lists warehouses that contain at least one service you can view (archived warehouses are excluded).
- `org warehouse get` takes a warehouse UUID or exact name via `--warehouse <ID_OR_NAME>` and prints warehouse details alongside its services summary table (primary flag, read-only flag, and state).
- `org warehouse update --new-name` takes 1 to 50 letters, digits, or spaces; the name must be unique in the organization ignoring case, otherwise the API rejects it. It prints the renamed warehouse like `get`.

## Bring your own cloud (BYOC)

BYOC infrastructure provisioning is asynchronous: run `byoc validate` (preflight only, requires API key), then `byoc create`, find infrastructure IDs in `org get`'s `byocConfig`, and poll `byoc get` / `byoc progress` before creating services with `cloud clickhouse profile list --byoc-id <BYOC_ID>`. Other BYOC commands select the infrastructure with `--byoc`, which takes its ID or exact display name.

```bash
clickhousectl cloud org byoc tags --byoc <ID_OR_NAME>
clickhousectl cloud org byoc update --byoc <ID_OR_NAME> --tag team=data --tag env=prod
clickhousectl cloud org byoc update --byoc <ID_OR_NAME> --enable-private-link true
clickhousectl cloud org byoc private-endpoint-config --byoc <ID_OR_NAME>
clickhousectl cloud org byoc delete --byoc <ID_OR_NAME>
```

- **`byoc update`:** Changes only supplied flags, except `--tag` replaces the entire tag set (read `byoc tags` first).
- **BYO-VPC:** `--vpc-id` requires `--private-subnet-id` and conflicts with `--vpc-cidr-range`.
- **Support access (`byoc access`, Beta):** Controls when ClickHouse personnel may access BYOC infrastructure (`--mode always`, `--mode never`, or `--mode window` requiring `--start` and `--duration` in seconds). `update` replaces the full setting; `allowed` reports the data-plane verdict at request time:
  ```bash
  clickhousectl cloud org byoc access get --byoc <ID_OR_NAME>
  clickhousectl cloud org byoc access update --byoc <ID_OR_NAME> --mode window \
    --start <RFC3339-time> --duration 14400
  ```
- **Restricted EKS access (Beta):** Pass `--access-model restricted --restricted-facts <PATH|->` to `byoc validate` and `byoc create`. The JSON facts file requires at least `backupBucket`, `clusterName`, `dataBucket`, `imageMode`, and `storageRoleArn` (unknown or missing keys exit 2). Once roles are admitted, issue a one-time connector enrollment token (printed once alongside its expiry and, when returned, `enrollEndpoint`; fails with 409 before admission; `--ttl-seconds` in whole minutes from `3600` to `86400`, default 4 hours):
  ```bash
  clickhousectl cloud org byoc validate --region us-east-1 --account-id <aws-account-id> \
    --access-model restricted --restricted-facts facts.json
  clickhousectl cloud org byoc create --region us-east-1 --account-id <aws-account-id> \
    --access-model restricted --restricted-facts facts.json
  clickhousectl cloud org byoc enrollment-token --byoc <ID_OR_NAME> --ttl-seconds 7200
  clickhousectl cloud org byoc get --byoc <ID_OR_NAME>
  ```
