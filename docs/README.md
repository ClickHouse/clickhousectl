# Documentation

Start with the [README](../README.md) for installation and quickstarts. These docs match the CLI in this checkout. Run `clickhousectl search <words>` to find a command or flag by keyword, and `<command> --help` for full flags and Cloud authorization requirements.

## Task guides

| Task | Guide |
| --- | --- |
| Run ClickHouse and Postgres locally | [Local development](guides/local-development.md) |
| Create, query, scale, back up, and remove ClickHouse in Cloud | [Cloud services](guides/cloud-service.md) |
| Connect to and operate ClickHouse Managed Postgres | [ClickHouse Managed Postgres](guides/managed-postgres.md) |
| Load object storage or replicate Postgres, then verify ingestion | [ClickPipes](guides/clickpipes.md) |
| Create and safely replace ClickStack dashboards and alerts | [ClickStack](guides/clickstack.md) |
| Scaffold and test an executable UDF locally, then deploy it to Cloud | [User-defined functions](guides/user-defined-functions.md) |

## Reference

| Topic | Reference |
| --- | --- |
| OAuth, `cloud access`, API keys, precedence, org and service pins, [selector flags](reference/authentication.md#selector-flags), roles, logout | [Cloud authentication and access](reference/authentication.md) |
| Org settings, quotas, billing, notifications, activity log, BYOC | [Organization, BYOC, and activity](reference/organization.md) |
| Key binding, SQL input/output, timeouts, named endpoints, saved queries | [SQL and Query API behavior](reference/query-api.md) |
| Source auth, table mappings, scaling, partial updates, private connectivity | [ClickPipe configuration](reference/clickpipe-configuration.md) |
| JSON shapes, exit codes, error codes, async `next` polling, update checks | [Automation and output contracts](reference/automation.md) |
| Install-path checks, `SHA256SUMS`, and GitHub build attestations | [Release verification](reference/install-verification.md) |
| Recorded fields, notice, opt-out, local payload inspection | [Telemetry](reference/telemetry.md) |
| What `feedback` sends, length limit, errors | [Feedback](reference/feedback.md) |

## Development

- [Contributing](../CONTRIBUTING.md): build, checks, and where documentation belongs.
- [Development](development.md): code layout, local and live tests, debugging, experimental builds, and API library tooling.
- [Release signing and provenance](release-signing.md): macOS build provenance, signed release gate, and handoff diagnostic.
- [Repository invariants](../AGENTS.md): coding standards, test rules, and workspace gates.
- [API library](../crates/clickhouse-cloud-api/README.md) and [changelog](../crates/clickhouse-cloud-api/CHANGELOG.md): Rust Cloud API client docs and release history.
