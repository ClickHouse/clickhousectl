<div align="center">
<p>
<a href="https://clickhouse.com">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://clickhouse.design/images/brand/logos/full-logo-white.svg">
    <source media="(prefers-color-scheme: light)" srcset="https://clickhouse.design/images/brand/logos/full-logo-black.svg">
    <img alt="ClickHouse" src="https://clickhouse.design/images/brand/logos/full-logo-black.svg" width="300">
  </picture>
</a>
</p>
<h1>clickhousectl</h1>
</div>

[![Slack community](https://img.shields.io/badge/Slack-Join_the_community-4A154B)](https://clickhouse.com/slack)
[![Follow on X](https://img.shields.io/badge/X-Follow_ClickHouseDB-000000)](https://x.com/ClickHouseDB)
[![YouTube videos](https://img.shields.io/badge/YouTube-Watch_ClickHouseDB-FF0000)](https://www.youtube.com/@ClickHouseDB)

`clickhousectl` (`chctl`) is the official CLI for ClickHouse and Postgres, from local development to ClickHouse Cloud.

## What can the CLI do?

- **[ClickHouse](https://clickhouse.com/clickhouse)**: install and switch local versions, run isolated servers, deploy local UDFs, and execute SQL.
- **[ClickHouse Cloud](https://clickhouse.com/cloud)**: create, configure, scale, back up, and query managed services on AWS, GCP, and Azure.
- **[ClickHouse Managed Postgres](https://clickhouse.com/cloud/postgres)**: run Docker-backed Postgres locally, then create, monitor, configure, and restore managed services in Cloud.
- **[ClickPipes](https://clickhouse.com/cloud/clickpipes)**: ingest data into ClickHouse Cloud from object storage, streams, and databases through change data capture.
- **[ClickStack](https://clickhouse.com/clickstack)**: manage sources, roles, saved searches, dashboards, alerts, and webhooks for an existing [Managed ClickStack](https://clickhouse.com/cloud/clickstack) service.

The CLI also manages organization access, BYOC infrastructure, activity logs, and official ClickHouse skills for coding agents.

## Install

Supports macOS and Linux on Apple Silicon/ARM64 and x86_64, and Windows on x64 and ARM64 for Cloud commands ([Windows](#windows)).

```bash
curl -fsSL https://clickhouse.com/cli | sh
```

The script installs to `~/.local/bin/clickhousectl` and creates the `chctl` alias. Ensure `~/.local/bin` is on your `PATH`.

Other installation options:

| Tool | Command |
| --- | --- |
| npm | `npm install -g clickhousectl` or `npx clickhousectl` |
| uv | `uv tool install clickhousectl` |
| pipx | `pipx install clickhousectl` |
| pip | `pip install clickhousectl` |
| cargo-binstall | `cargo binstall clickhousectl` |
| Cargo, from source (Rust 1.94.1+) | `cargo install clickhousectl` |

The `chctl` alias is created by the install script and npm; PyPI and Cargo installs provide `clickhousectl` only.

Check for or install a CLI update:

```bash
clickhousectl update --check
clickhousectl update
```

`update` replaces binaries installed by the script, a download, or Cargo; npm, uv, pipx, and pip installs are upgraded with their package manager, and `update` prints that command. The install script and `update` verify each downloaded archive against the release `SHA256SUMS`; see [Release verification](docs/reference/install-verification.md) to verify a download or build attestation yourself.

### Windows

The Windows build has every command except `local` commands and `cloud clickhouse client`: run SQL with `cloud clickhouse query`, or run the Linux build in WSL to get every command.

Install it with `cargo binstall clickhousectl` or `cargo install clickhousectl`, or download `clickhousectl-x86_64-pc-windows-msvc-vX.Y.Z.zip` (or `aarch64-pc-windows-msvc` for ARM64) from the [GitHub release](https://github.com/ClickHouse/clickhousectl/releases) or `https://builds.clickhouse.com/clickhousectl/clickhousectl-<target>-vX.Y.Z.zip`, extract `clickhousectl.exe`, and put its folder on your `PATH`. `clickhousectl update` then replaces it in place. The install script, npm, and PyPI packages (uv, pipx, pip) do not support Windows yet.

### Shell completions and command search

Find any command or flag by keyword with `clickhousectl search <words>`, and run `<command> --help` for full flags and Cloud permission requirements.

To complete commands, flags, local server names, and installed versions with Tab (registers both `clickhousectl` and `chctl`):

```bash
eval "$(clickhousectl completions bash)"   # ~/.bashrc
eval "$(clickhousectl completions zsh)"    # ~/.zshrc, after compinit
clickhousectl completions fish | source    # ~/.config/fish/config.fish
```

Completion runs the installed CLI offline on each Tab press, stays current after `update`, and records no telemetry.

## Start locally

Use the `latest` channel for the rolling master build of ClickHouse. A bare server start installs `latest` if no version or default is available.

```bash
clickhousectl local init
clickhousectl local clickhouse start dev --version latest
clickhousectl local client dev --query "SELECT version()"
clickhousectl local clickhouse stop dev
```

`local init` marks the directory as a project; later commands work from it or any subdirectory, as Git does. Each named server keeps isolated data under `.clickhouse/`; stopping preserves it for the next start.

For local Postgres, start Docker first:

```bash
clickhousectl local postgres start dev
clickhousectl local postgres client dev --query "SELECT version()"
clickhousectl local postgres stop dev
```

Continue with [local development](docs/guides/local-development.md) for SQL files, version management, custom configs, and cleanup.

## Connect to ClickHouse Cloud

Create a [ClickHouse Cloud](https://clickhouse.com/cloud) account if needed ($300 in free trial credits), then sign in:

```bash
clickhousectl cloud auth signup
clickhousectl cloud auth login
```

Cloud commands act on an organization you choose. Pin one for the project, or pass `--org <ID_OR_NAME>` on each command:

```bash
clickhousectl cloud org list
clickhousectl cloud use --org <ID_OR_NAME>
```

Browser OAuth is **read-only**. Creating or changing resources requires an API key with the appropriate roles:

- **Short-lived scoped key (interactive):** run `clickhousectl cloud access roles` to inspect assignable roles, then request browser approval for a scoped key saved to `.clickhouse/credentials.json`:
  ```bash
  clickhousectl cloud access request --purpose "Create analytics service"
  ```
- **Existing API key (interactive):** run `clickhousectl cloud auth login --interactive` to save a key without placing its secret in shell history.
- **CI or `.env`:** set `CLICKHOUSE_CLOUD_API_KEY` and `CLICKHOUSE_CLOUD_API_SECRET` in your environment (or a git-ignored `.env` file in the project root).

OAuth tokens are global (`~/.clickhouse/tokens.json`); saved API keys and organization and service pins (`clickhousectl cloud use --org <ID_OR_NAME>`) belong to the project (`.clickhouse/`). See [authentication and access](docs/reference/authentication.md) for precedence, organization selection, and logout.

### Create and query ClickHouse

Provision a ClickHouse Cloud service, run SQL directly over the Query API, or open an interactive `clickhouse client` session:

```bash
clickhousectl cloud clickhouse create --name analytics --provider aws --region us-east-1
clickhousectl cloud clickhouse get --clickhouse <ID_OR_NAME>
clickhousectl cloud clickhouse query --clickhouse <ID_OR_NAME> --query "SELECT version()"
clickhousectl cloud clickhouse client --clickhouse <ID_OR_NAME>
```

From there you can scale replicas and profiles, tune settings, manage IP allowlists and backups, or write connection details to `.env` with `cloud clickhouse dotenv`. See [Cloud services](docs/guides/cloud-service.md) and [SQL and Query API behavior](docs/reference/query-api.md).

### Create ClickHouse Managed Postgres

Provision a managed Postgres service, download its CA certificate for `psql`, or run read-only SQL directly from the CLI:

```bash
clickhousectl cloud postgres create --name app-db \
  --provider aws --region us-east-1 --size c6gd.xlarge --pg-version 18
clickhousectl cloud postgres get --postgres <ID_OR_NAME>
clickhousectl cloud postgres certs get --postgres <ID_OR_NAME> --output ca.pem
clickhousectl cloud postgres query --postgres <ID_OR_NAME> --query "SELECT version()"
```

Manage network access, AWS PrivateLink, Postgres/PgBouncer config, HA standbys, read replicas, logs, metrics, and point-in-time recovery. See the [ClickHouse Managed Postgres guide](docs/guides/managed-postgres.md).

### Ingest with ClickPipes

Ingest from object storage, streams (Kafka, Kinesis, Pub/Sub), or databases (Postgres, MySQL, MongoDB, BigQuery) using API-key authentication and a running ClickHouse destination:

```bash
S3_URL="https://example-bucket.s3.amazonaws.com/events/**"
clickhousectl cloud clickpipe schema-discover object-storage --clickhouse <ID_OR_NAME> \
  --storage-type s3 --source-url "$S3_URL" --format JSONEachRow \
  --iam-role "$S3_IAM_ROLE_ARN" --json > discovery.json

clickhousectl cloud clickpipe create object-storage --clickhouse <ID_OR_NAME> \
  --name s3-events --storage-type s3 --source-url "$S3_URL" \
  --format JSONEachRow --iam-role "$S3_IAM_ROLE_ARN" \
  --database default --table s3_events --columns-from discovery.json
clickhousectl cloud clickpipe get --clickhouse <ID_OR_NAME> --clickpipe s3-events
```

See the [ClickPipes guide](docs/guides/clickpipes.md) for Managed Postgres CDC setup, monitoring, and safe updates, and [ClickPipe configuration](docs/reference/clickpipe-configuration.md) for mappings, credentials, scaling, and private connectivity.

### Configure ClickStack

Manage sources, roles, saved searches, dashboards, alerts, and webhooks for an existing Managed ClickStack service:

```bash
clickhousectl cloud clickstack source list --clickhouse <ID_OR_NAME>
clickhousectl cloud clickstack dashboard validate --clickhouse <ID_OR_NAME> --file dashboard.json
clickhousectl cloud clickstack dashboard create --clickhouse <ID_OR_NAME> --file dashboard.json
```

See the [ClickStack guide](docs/guides/clickstack.md) for JSON templates, webhooks, alerting, silencing, and safe updates.

## Use with coding agents and scripts

Install [official ClickHouse skills](https://github.com/ClickHouse/agent-skills) into the current project, or add `--global` for your home directory:

```bash
clickhousectl skills --agent claude --agent codex
```

The common `.agents/skills/` directory is always included. Run `skills` without flags for interactive selection; unattended installs require `--agent`, `--all`, or `--detected-only`.

Structured commands support `--json` and select it automatically for detected coding agents (`CLICKHOUSECTL_AUTO_JSON=0` opts out). SQL and native clients retain command-specific formats. Check exit codes and distinguish an accepted async request from completion; see [automation and output contracts](docs/reference/automation.md).

## Documentation

Browse the full [documentation index](docs/README.md), or jump directly to a guide or reference:

| Documentation | Covers |
| --- | --- |
| [Local development](docs/guides/local-development.md) | Local ClickHouse and Postgres, versions, configuration, and cleanup |
| [ClickHouse Cloud services](docs/guides/cloud-service.md) | Create, query, scale, configure, back up, and remove services |
| [ClickHouse Managed Postgres](docs/guides/managed-postgres.md) | Connect, restrict access, query, configure, monitor, and recover |
| [ClickPipes](docs/guides/clickpipes.md) | Load object storage, replicate Postgres CDC, monitor, and update pipelines |
| [ClickStack](docs/guides/clickstack.md) | Sources, dashboards, webhooks, alerts, silencing, and safe updates |
| [User-defined functions](docs/guides/user-defined-functions.md) | Scaffold and test executable UDFs locally, then deploy to Cloud |
| [Authentication and access](docs/reference/authentication.md) | OAuth, `cloud access`, API keys, precedence, org pins, roles, and logout |
| [Organization, BYOC, and activity](docs/reference/organization.md) | Org settings, quotas, billing, notifications, activity log, and BYOC |
| [SQL and Query API](docs/reference/query-api.md) | Key binding, SQL input/output, timeouts, named endpoints, and saved queries |
| [ClickPipe configuration](docs/reference/clickpipe-configuration.md) | Source auth, mappings, scaling, partial updates, and private connectivity |
| [Automation and output contracts](docs/reference/automation.md) | JSON shapes, exit codes, error codes, async `next` polling, and update checks |
| [Release verification](docs/reference/install-verification.md) | Install-path checks, `SHA256SUMS`, and GitHub build attestations |
| [Telemetry](docs/reference/telemetry.md) | Recorded fields, opt-out, and local payload inspection |
| [Feedback](docs/reference/feedback.md) | What `feedback` sends, length limit, and errors |
| [Contributing](CONTRIBUTING.md) & [Development](docs/development.md) | Build, test gates, code layout, live integration suites, and [release signing](docs/release-signing.md) |
| [Rust API library](crates/clickhouse-cloud-api/README.md) | Typed Cloud API client, examples, and [changelog](crates/clickhouse-cloud-api/CHANGELOG.md) |

## Telemetry and feedback

The CLI collects anonymous command usage and bounded failure categories, never argument values, SQL, credentials, or an installation/device ID. The first-run notice sends nothing; collection starts on a following run unless disabled (`clickhousectl telemetry disable` or `DO_NOT_TRACK=1`). See [telemetry details](docs/reference/telemetry.md).

Report gaps or unexpected CLI behavior with `clickhousectl feedback "<message>"`; see [what feedback sends](docs/reference/feedback.md).
