# Cloud authentication and access

[All documentation](../README.md) · [Organization, BYOC, and activity](organization.md)

## Choose credentials

| Mode | Scope and capabilities | Storage (mode `0600`, atomic write) |
| --- | --- | --- |
| Browser OAuth | User identity, read-only Cloud operations (except [API-key-only routes](#authentication-precedence)) and SQL | `~/.clickhouse/tokens.json` (global) |
| Scoped API key (`cloud access request`) | Short-lived, browser-approved, organization-scoped writes/reads | `.clickhouse/credentials.json` in project root |
| Static API key | Organization-scoped; writes/reads depend on assigned roles | `.clickhouse/credentials.json`, env vars, `.env`, or flags |

```bash
clickhousectl cloud auth signup
clickhousectl cloud auth login
clickhousectl cloud auth login --interactive
clickhousectl cloud auth whoami
clickhousectl cloud auth status
```

- `login` opens the OAuth device flow (in JSON mode, device code and URL go to stderr). `--interactive` prompts on a TTY for an API key and secret (conflicts with `--api-key`/`--api-secret`, exit 2), verifies identity (rejected key exits 4 and is not saved), and saves with a warning if the API is unreachable.
- `auth status` prints credential sources in priority order, active source (`active`), `summary`, `write_access`, and a 5-second identity check. It can exit 0 even when credentials are missing or rejected; test access with `whoami` or the target command.
  - For active OAuth, `write_access` is `"none: OAuth is read-only. ..."`.
  - For a key saved by `cloud access request`, `write_access` reports `"API key from cloud access request: <roles>[; expires|expired <RFC 3339>]"` without an extra lookup.
  - For a verified regular API key, `auth status` reads its roles (needs `control-plane:organization:view-api-keys`) and sets `write_access` to `"API key: <roles>[; expires <RFC 3339>]"`, `"API key: no roles"`, or `"API key: role unknown"` if lookup is refused or unavailable.
  - An unreadable or incomplete `~/.clickhouse/tokens.json` shows `Login required` (`oauth_warning` in JSON) and leaves the file untouched; run `cloud auth login` again.
- For CI, set `CLICKHOUSE_CLOUD_API_KEY` and `CLICKHOUSE_CLOUD_API_SECRET` via your secret manager. Locally, `.env` in cwd (else project root; never merged) is also read. Avoid passing secrets on command lines (visible in shell history/process lists).
- `cloud clickhouse client` uses CLI credentials only to look up the service, then runs `clickhouse client --login` through a browser as your Cloud user; see [open an interactive client](../guides/cloud-service.md#open-an-interactive-client).

## Authentication precedence

The first applicable source wins:

1. `--api-key` and `--api-secret` flags.
2. `.clickhouse/credentials.json` in the project root.
3. Exported environment variables (`CLICKHOUSE_CLOUD_API_KEY`, `CLICKHOUSE_CLOUD_API_SECRET`).
4. `.env` in the current directory, else in the project root.
5. Global OAuth tokens (`~/.clickhouse/tokens.json`).

Key precedence and failure rules:

- **No silent fallback on broken higher-priority sources:** Supplying only one flag, or having an unreadable/corrupt `.clickhouse/credentials.json` (exits 1; `credentials_warning` in `auth status --json`), blocks fallback. Fix or remove the file with `cloud auth logout --api-keys`.
- **OAuth refresh:** Ordinary Cloud commands skip OAuth refresh when an API key wins; `cloud auth status`, `cloud access`, and saved-key 401/expiry diagnostics still refresh quietly. When OAuth is active and refresh fails or is unavailable, tokens stay on disk (`Expired` in `auth status`) and commands exit 4 (`auth_required`).
- **Rejected saved API key (HTTP 401):** Never falls back to OAuth. Exits 4 (`auth_required`), shows the API message, names the credentials file, reports whether OAuth is valid, and gives commands to replace or clear the key.
- **API URL pinning (`--url`):** Keys saved against a non-production `--url` store `api_url`. Later commands without `--url` use that API, print a note to stderr in human mode, and derive the Query API host unless `CLICKHOUSE_CLOUD_QUERY_HOST` is set. Passing a different `--url` exits 4 without fallback.
- **Special routes:** `cloud access` always uses OAuth (even when API keys exist; `--debug` prints the OAuth source and API URL). `cloud postgres query` accepts **OAuth only**; clear all higher-priority API key sources first. A few APIs accept **API keys only**, reads included: `cloud clickstack`, `cloud clickhouse query-advisor`, `cloud clickhouse schema-advisor`, `cloud org notifications`, `cloud org byoc`, and `cloud member notification-settings`. Under OAuth these commands exit 4 (`auth_required`) before sending a request.
- Every executable Cloud command's `--help` lists its bundled API-key permission requirements offline.

## Select an organization and services

Organization-scoped commands resolve the organization in order: `--org <ID_OR_NAME>`, then the project's pinned organization. With neither they exit 2 before any request, naming `--org`, the `cloud use --org <ID_OR_NAME>` command that pins one, and `cloud org list`, which shows the organizations your credentials can use. The organization is never chosen for you, even when your credentials can see only one. A UUID is used as the organization ID; any other value must match exactly one organization name, and an ambiguous name exits 1 with the matching IDs to pass to `--org`.

Commands that take `--clickhouse <ID_OR_NAME>` or `--postgres <ID_OR_NAME>` resolve the service by the flag, then the project's pinned service. A service is never auto-detected either: with neither they exit 2 naming the flag and the `cloud use` command that pins one. A flag always overrides its pin for that invocation.

Destructive and disruptive commands require the service flag and ignore the service pin (the organization pin still applies):

- ClickHouse: `clickhouse delete`, `clickhouse stop`, `clickhouse reset-password`, `clickhouse query-endpoint delete`, `clickhouse scaling-schedule delete`, `clickhouse upgrade-window delete`, `clickhouse schema-advisor finalization apply`, `clickhouse schema-advisor finalization cleanup`, `backup bucket delete`.
- Postgres: `postgres delete`, `postgres reset-password`, `postgres restart`, `postgres switchover`, `postgres promote`, `postgres private-endpoint delete`.

Deletes of a named child (such as `clickpipe delete --clickpipe <ID_OR_NAME>`) may use the pinned parent service, since the child is always explicit.

```bash
clickhousectl cloud use --org <ID_OR_NAME>                       # pin the organization
clickhousectl cloud use --clickhouse <ID_OR_NAME>                # pin a ClickHouse service (needs an org pin)
clickhousectl cloud use --org acme --postgres <ID_OR_NAME>       # pin both in one command
clickhousectl cloud use                                          # show the pins
clickhousectl cloud use --clear [org|clickhouse|postgres]        # unpin one slot, or everything
```

- `cloud use` verifies each value (a GET for an ID, a list for a name) and saves only the resolved IDs to `.clickhouse/context.json` in the project root (refused in `$HOME`; written atomically).
- A service pin belongs to the pinned organization: pinning a service needs an organization pin (or `--org` in the same command), and pinning a different organization clears the service pins not set in that command. The output (and JSON `cleared`) names what was cleared. `--clear org` clears everything; `--clear` cannot be combined with `--org`, `--clickhouse` or `--postgres` (exit 2).
- Commands using a pin print one note per pin to stderr without changing stdout/JSON. If a pinned service no longer exists, the not-found error names the pin and how to clear or replace it.
- Pins are scoped to the API URL they were set against and ignored with a warning on another API (or if written by a newer CLI version). Showing and clearing need no credentials. JSON output carries `org`, `clickhouse`, `postgres` (each `{id}` or `null`), `api_url`, `path`, and `cleared` after a change.
- A name passed to any selector is looked up in the parent's list (which needs list permission; each command's `--help` shows it as `When --<flag> is a name`) and must match exactly one resource; an ambiguous name exits 1 with the matching IDs to pass instead.

### Selector flags

Cloud commands take no positional arguments: every existing resource is selected by a flag. `--name` only names a new resource (`create`, `restore`, `read-replica create`), and `--new-name` renames one.

| Resource | Flag | Accepts |
| --- | --- | --- |
| Organization | `--org` (on every `cloud` command) | UUID, else exact name |
| ClickHouse service | `--clickhouse` | UUID, else exact name |
| Postgres service | `--postgres` (the source on `restore` and `read-replica create`) | UUID, else exact name |
| ClickPipe | `--clickpipe` | UUID, else exact name |
| Query API endpoint | `--endpoint` | UUID, else exact name |
| Saved query | `--saved-query` | UUID, else exact name |
| API key | `--key` | UUID, else exact name |
| Organization role | `--role` (on `org role`) | UUID, else exact name |
| BYOC infrastructure | `--byoc` | UUID, else exact display name |
| ClickStack source, role, dashboard, alert, webhook, saved search, app | `--source`, `--role`, `--dashboard`, `--alert`, `--webhook`, `--saved-search`, `--app` | 24-hex-character ID, else exact name (an alert matches its displayName or name template) |
| Member | `--user-id`, or `--email` | ID, or exact stored email (case-sensitive) |
| Invitation | `--invitation-id`, or `--email` | ID, or exact stored email (case-sensitive) |
| Backup, snapshot, activity, reverse private endpoint, preview feature, slow query, advisor recommendation/plan/benchmark, Postgres JWT provider | `--backup-id`, `--snapshot-id`, `--activity-id`, `--endpoint-id`, `--preview-id`, `--query-id`, `--recommendation-id`, `--plan-id`, `--benchmark-id`, `--jwt-provider-id` | ID only (the API has no name) |
| ClickHouse setting, ClickHouse JWT provider, quota, UDF | `--setting`, `--jwt-provider`, `--quota`, `--udf` (and `--version` for a UDF version) | Natural key (the API has no separate ID) |

A value with the resource's ID shape is always used as an ID, so a resource whose name looks like an ID must be selected by its ID.

## Request scoped write access

`cloud access` lets a human or coding agent obtain a short-lived, browser-approved scoped API key using OAuth, without handling long-lived secrets:

```bash
clickhousectl cloud use --org <ID_OR_NAME>
clickhousectl cloud access plan --for "clickhouse create --wait" --for "clickhouse query"
clickhousectl cloud access roles
clickhousectl cloud access roles --org <ID_OR_NAME> --policies --json
clickhousectl cloud access request --purpose "Create analytics service"
clickhousectl cloud access request --org <ID_OR_NAME> \
  --perms role:<role-uuid>,role:<another-role-uuid> \
  --key-name agent-key --purpose "CI deploy" --json
```

### Plan roles for intended commands (`cloud access plan`)

- Uses refreshed OAuth identity regardless of saved API keys.
- Pass each Cloud command the task will run with repeatable `--for <COMMAND>` (prefixes such as `clickhousectl cloud`, aliases such as `ch`/`pg`, and optional flags such as `--wait`, `--force`, or `--deletion-protection` are accepted).
- Resolves required permissions, non-flag conditionals (such as `clickhouse query` first-use endpoint creation), and passed flag/name conditionals against your caller-assignable roles, then prints the narrowest `clickhousectl cloud access request` command.
- JSON output returns `organizationId`, `status` (`ready`, `not_needed`, `uncovered`, or `ambiguous`), optional `command` and `requestedRoleIds`, `roles`, `commands`, `uncovered`, and `notes` (plus `candidates` when multiple resource-scoped role options tie).

### Discover assignable roles (`cloud access roles`)

- Uses refreshed OAuth identity regardless of saved API keys.
- By default, prints a **compact summary** sorted by fewest write permissions (JSON: `[{id, name, write, read, on, [denied]}]`). Pass **`--policies`** for full ALLOW/DENY policies, SQL tags, and the raw API role array (`[]` when empty).

### Request approval (`cloud access request`)

| Option / Behavior | Details |
| --- | --- |
| `--purpose <TEXT>` | **Required** (`1` to `200` chars), shown to the approver in the browser |
| `--key-name <NAME>` | Optional (`1` to `100` chars) |
| `--perms role:<UUID>` | Optional (repeatable or comma-separated, max 100 distinct UUIDs); omit for manual browser selection. Proposal is validated atomically; the approver may grant different roles |
| `--org <ID_OR_NAME>` | Else the project's `cloud use` organization pin; with neither, exit `2` as for [other Cloud commands](#select-an-organization-and-services). A name is matched against your OAuth memberships |
| `--timeout-seconds` / `CLICKHOUSE_CLOUD_ACCESS_TIMEOUT_SECONDS` | Local approval wait (default `120`s, positive integer `<= 4294967295`; not read from `.env`). Server pending deadline (10 min) still wins if earlier. Timeout message: `"access request approval wait timed out after N seconds"` or `"access request expired"` |

- **PKCE loopback handshake:** Starts a loopback server (`127.0.0.1` or `[::1]`), files the request, opens and prints the approval URL on stderr (even with `--json`), and exchanges the redirect code + PKCE verifier for the key. The browser must run on the same machine because the CLI never polls request status. Each HTTP call times out at 30s with no automatic retry.
- **Output and storage:** Saves key and secret to `.clickhouse/credentials.json` (never prints the secret). Human output prints `Approved. Key saved`, `Granted`, optional `Requested` (if the approver changed roles), `Expires`, and `Active in <dir> and below.`. JSON output includes `status`, `keyId`, `key`, `keyExpiresAt`, `keyExpiresAtUtc`, `credentialsPath`, `activeIn`, `requestId`, `organizationId`, `requestedRoleIds`, `grantedRoleIds`, and `grantedRoles` (`[{id, name}]`).
- **Expired or narrow grants:** Once expired, Cloud commands exit 4 (`auth_required`) before sending a request, reporting OAuth status and recovery commands; `cloud access`, `cloud auth status|login|logout|signup`, and `cloud use` (show/`--clear`) still run. On a bare `FORBIDDEN` response under a granted key, the CLI includes grant-aware diagnostics naming the active roles.

## Manage API keys, members, and invitations

```bash
clickhousectl cloud org role list
clickhousectl cloud key create --name ci-key --role-id <ROLE_ID> \
  --expires-at <future-RFC3339-time> --ip-allow '203.0.113.10/32=CI runner'
clickhousectl cloud key list --all --json
clickhousectl cloud key update --key ci-key --state disabled
```

- **API keys:** **Omitting `--ip-allow` on `key create` denies all network access** (use `0.0.0.0/0` only intentionally). The secret is shown once; `get`/`update`/`delete` select a key with `--key`, which takes its management `id` or exact name (the management `id`, also used for bindings, differs from authentication `keyId`/`keySecret`). `key list` is paginated (`--limit`, `--cursor`, or `--all`). On `key update`, omitted fields are preserved; `--clear-expiry`, `--clear-roles`, and `--clear-ip-allow` explicitly clear them.
- **Members and invitations:** Manage with `cloud member list|get|update|remove`, `cloud member notification-settings list|update` (Beta), and `cloud invitation list|create|get|delete`. Select a member with `--user-id` or `--email`, and an invitation with `--invitation-id` or `--email` (exact stored address; display names are not selectors). **`cloud member remove` is immediate with no confirmation.** Omitting member role flags preserves assignments (`--clear-roles` removes all). Member notification overrides (empty list = role defaults apply) apply atomically via flags or `--file` (`-` for stdin); `--effect inherit` removes an override.
- **Custom roles:** `cloud org role get|update|delete` select a role with `--role` (ID or exact name). `cloud org role create|update --file` (`-` for stdin; only custom roles can be updated/deleted). Root updates are partial, but supplied `actors` or `policies` replace their full list (`allowDeny`: `ALLOW`|`DENY`; SQL `roleV2`: `sql-console-readonly`|`sql-console-admin`).

For organization quotas, billing, notifications, activity logs, preview features, and BYOC infrastructure, see [Organization, BYOC, and activity](organization.md).

## Log out and clean up keys

```bash
clickhousectl cloud auth logout --oauth
clickhousectl cloud auth logout --api-keys
clickhousectl cloud auth logout
```

`logout` without flags clears both `~/.clickhouse/tokens.json` and `.clickhouse/credentials.json`, without unsetting environment variables or `.env`. Clearing `.clickhouse/credentials.json` does not delete keys in ClickHouse Cloud; for legacy per-service Query API keys created by older CLI versions, see [Query API keys from earlier versions](query-api.md#keys-stored-by-earlier-versions).
