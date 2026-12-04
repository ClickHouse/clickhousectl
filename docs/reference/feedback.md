# Feedback

[All documentation](../README.md)

`clickhousectl feedback` sends a short free-text message to the clickhousectl team. Use it (or let coding agents use it) to report missing capabilities, misleading help/errors, or unexpected behavior.

```bash
clickhousectl feedback "cloud clickhouse create should accept a --wait flag"
clickhousectl feedback --json "postgres client should accept a database name"
```

Separate words join with single spaces, so quotes are optional. Every word from the first message word onward is message text (even flag-like tokens), so pass `--json` before the message. There are no other flags and no confirmation prompt.

## What is sent

One HTTP POST to `https://chctl.clickhouse.com/v1/feedback` containing:

- the trimmed message
- CLI version, OS, and architecture
- whether `CI` is set to a truthy value (anything other than empty, `0`, or `false`)
- whether a coding agent was detected, and which one
- `User-Agent: clickhousectl/<version>` (with `(agent=<id>)` when a coding agent is detected) plus, when exposed by the agent, `agent-session-id` and `traceparent`
- `cloud_auth` (`none`, `api_key`, or `oauth`) and `org_ids` (Cloud organization IDs)

The server records the timestamp, country, and Cloudflare edge location derived from the connection; it does not store your IP address.

Feedback never sends your name, email, user ID, API key/ID, organization names, credentials, command history, or an installation/device ID. Messages are kept permanently and are not linked to [telemetry](telemetry.md) events (which carry no session headers).

## Cloud organizations

Using standard credential precedence (project API key, env/`.env`, then `~/.clickhouse/tokens.json`), `feedback` queries the Cloud identity endpoint for up to 5 seconds (no retries, no prompts, never refreshes or modifies tokens) and keeps at most 100 deduplicated organization IDs:

| Credentials | `cloud_auth` | `org_ids` |
| --- | --- | --- |
| None, expired OAuth, or unreadable `.clickhouse/credentials.json` | `none` | Empty (no Cloud request) |
| API key | `api_key` | Owning organization ID |
| OAuth login | `oauth` | All organizations you belong to |

If the lookup fails for any reason, `org_ids` is empty and the feedback is still sent.

## What to write

Describe the gap and expected behavior, not your workload. Do not include credentials, passwords, SQL, hostnames, connection strings, service IDs, or personal data. Send one message per gap rather than one per retry.

## Limits and errors

Messages may contain at most 500 Unicode scalar values after trimming and Unicode NFC normalization. Control characters other than newline and tab are rejected.

| Result | Exit code | Output |
| --- | --- | --- |
| Sent | `0` | Confirmation; with `--json` (or detected agent), `{"sent": true, "length": N}` |
| Invalid message | `2` | Usage error on stderr; nothing sent |
| Not delivered | `1` | Error on stderr (rejected/refused, too large, rate limited, unavailable, or unreachable within 10s; not retried) |

Errors remain plain text even in `--json` mode (like `telemetry`; see [automation](automation.md#exit-codes-and-errors)).

## Telemetry settings

Because `feedback` is explicit, `clickhousectl telemetry disable` and `DO_NOT_TRACK` do not block it. When telemetry is enabled, `feedback` records an ordinary telemetry event with flags passed before the message and nothing from the message text. Packagers can compile out both `feedback` and `telemetry` with `cargo build -p clickhousectl --no-default-features`.
