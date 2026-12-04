# Telemetry

[All documentation](../README.md)

The CLI collects anonymous usage data to guide development, sent asynchronously in a short-lived detached process (2-second timeout) to `https://chctl.clickhouse.com/v1/telemetry`. Telemetry requests send `User-Agent` only and never include `agent-session-id` or `traceparent` headers. There is no installation ID or device ID.

## What is sent

| Field | Contents |
| --- | --- |
| Command path | Canonical command path (aliases normalize: `local ch stop` -> `local clickhouse stop`, `cloud service list` -> `cloud clickhouse list`) |
| Argument names | Compiled-in names of explicitly supplied flags/positionals only, never values, defaults, env values, SQL, credentials, resource IDs, `--` passthrough args, or unrecognized tokens |
| `suggestion` | Re-anchored built-in command/flag name on failed parses (`null` otherwise) |
| Outcome & exit code | Result status and exit code (native-client handoffs record `exec_attempt` with code `0` before exec) |
| Environment | CLI version, OS, architecture, `CI` truthiness, detected coding-agent ID |
| Failure metadata (errors only) | Bounded vocabulary only: stage, failure kind (local commands use their [local error code](automation.md#local-error-codes); Cloud categories are defined in `crates/clickhousectl/src/failure.rs`), allowlisted HTTP status, retry/provisioning-state/duration buckets; never error text or response bodies |

## Opt out and debugging

The first ordinary run prints a notice, writes `~/.clickhouse/telemetry.json`, and sends nothing; collection starts on subsequent runs unless disabled. `telemetry enable` turns collection on immediately.

```bash
clickhousectl telemetry disable
clickhousectl telemetry status
export DO_NOT_TRACK=1
```

- **Opting out:** `telemetry disable` persists per machine (and emits no event itself). `DO_NOT_TRACK` (any truthy value other than empty, `0`, or lowercase `false`) overrides the saved preference, suppresses the first-run notice, and writes no file. A corrupt or unwritable `telemetry.json` fails closed to disabled.
- **No-event commands:** `telemetry status` (read-only; skips config creation and update checks), `telemetry disable`, and shell Tab completions emit no event.
- **Local inspection:** Inspect a payload on stderr without sending:
  ```bash
  CHCTL_TELEMETRY_DEBUG=1 clickhousectl local list
  ```
  `CHCTL_TELEMETRY_DEBUG=1` prints the payload only when telemetry is already enabled (after first-run setup or `telemetry enable`, without `DO_NOT_TRACK`) and is suppressed on structured JSON errors so stderr stays valid JSON.
- **Compile-time removal:** Packagers can remove telemetry and `feedback` with `cargo build -p clickhousectl --no-default-features`. For developer rules, see [telemetry changes](../development.md#telemetry-changes). For explicit user messages, see [feedback](feedback.md) (not blocked by telemetry opt-out).
