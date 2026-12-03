---
name: cli-help-text
description: Writes and reviews `clickhousectl` `--help` text (command `about` lines, flag help, option order, and `CONTEXT FOR AGENTS:` blocks) so people and coding agents can learn the CLI from help alone. Use when adding or changing a command or flag, editing clap `about`/`after_help`/arg doc comments, reviewing help in a PR, or fixing a help-structure test failure.
---

# CLI help text

People and coding agents learn the CLI from `--help`. Every line should help pick the right command, pass valid inputs, or avoid a surprise; cut anything else.

## Where help lives

Under `crates/clickhousectl/`:

- `#[command(about = ..., after_help = ...)]` and arg doc comments in `src/cli.rs`, `src/local/cli.rs`, `src/cloud/cli.rs`, and `src/cloud/<domain>.rs` (or `src/cloud/<domain>/cli.rs`, plus source-specific arg structs kept with their builders such as `src/cloud/clickpipes/sources/<kind>.rs`).
- `const INSTALL_AFTER_HELP` in `src/local/cli.rs`.
- `src/cloud/permissions.rs` appends API-key permission / authorization lines to executable Cloud commands from each domain's `PERMISSIONS` table; do not write those lines by hand.

## Screen shape

Enforced by `whole_command_tree_follows_help_structure` in `src/cli.rs`:

1. One-line `about`.
2. Standard clap `Usage:`, `Arguments:`/`Options:`, and `Commands:` headings (no custom headings).
3. Optional trailing `after_help` starting with `CONTEXT FOR AGENTS:`.

No `long_about`, `before_help`, `after_long_help`, or other `after_help` headers.

## `about`

- Imperative verb phrase, up to ~60 chars, no trailing period; state what the command does, not how.
- Keep siblings parallel ("List X", "Get X details", "Create X", "Delete X").
- Mark beta commands with `(Beta)`.

## Flags and arguments

- One line, up to ~70 chars; include units or format ("Interval in seconds", "RFC 3339 timestamp").
- Do not restate `[default: ...]` or `[possible values: ...]`.
- Put cross-flag constraints on the restricted flag ("Only with `--replication-mode cdc_only`"). Add a second doc paragraph (<= 3 lines) only for constraints the name and type cannot convey.
- Prefer `value_enum` over prose lists of allowed strings.
- Keep shared flags (`--org`, `--api-key`, `--api-secret`, `--url`, `--json`, `--debug`) worded identically everywhere (pinned by test).
- Cloud commands take no positionals: select resources with flags (`--clickhouse <ID_OR_NAME>`, `--<resource> <ID_OR_NAME>`, or ID-only `--<resource>-id <ID>`) from `src/cloud/selectors.rs`. Word a child selector "<Thing> ID or exact name (from `cloud <thing> list`)"; the flattened service selectors supply their own help. Compatibility aliases stay hidden.
- In help, hints and docs, a placeholder is the flag's value name: `--clickhouse <ID_OR_NAME>`, `--backup-id <ID>`, `--udf <NAME>`. A generated hint that knows the resolved ID prints the ID. Quote full command paths (`cloud clickhouse get ...`) or paths relative to the command or `cloud`; `commands_quoted_in_help_parse` (`src/cli.rs`) re-parses every quoted command.

## Option order

- Command-specific flags first (display ranks < 900), led by the resource selectors, parent service before child.
- Shared block last, in exact order: `--org`, `--api-key`, `--api-secret`, `--url`, `--json`, `--debug` using `help_order` ranks `900..=905` from `src/cli.rs` (clap puts `--help` at 999). Set ranks at every declaration, including local `--json`, so inherited flags keep the block contiguous.
- Both local clients (`local client`, `local postgres client`) keep common options ordered: `name` (positional), `host`, `port`, `version`, `query`, `queries-file`.
- Preserve release-only `--url` hiding.

## Subcommand order

clap lists subcommands in enum declaration order (order variants, not `display_order`):

- Entry points first (`local`, `cloud auth`, `local init`), then primary resources, secondary resources, then admin/rare commands.
- Within a resource: list, get, create, update, delete, lifecycle verbs, sub-resources.
- `top_level_subcommands_keep_their_help_order` in `src/cli.rs` pins top-level, `cloud`, and `local` order; place new commands deliberately and update the test.

## `CONTEXT FOR AGENTS:`

Enforced structural limits (tested on the decorated `Cli::command()` tree):

- **Line count:** 1 to 8 content lines (ideal 3 to 6; `clickhousectl cloud access` allows up to 10). **Permission and authorization lines appended by `permissions.rs` count toward the 8-line cap.**
- **Format:** every content line must be indented by at least 2 spaces (`  `) and at most 120 characters (132 for `  Authorization: `).
- **`--file` request bodies:** name the body's required JSON fields in `CONTEXT FOR AGENTS:` (`request_body_commands_name_their_required_fields` in `src/cli.rs`).

Include only facts that change what an agent does next:

- Auth requirements or preconditions, naming the command/flag to satisfy them ("stop first (`--force` or `cloud clickhouse stop`)").
- Non-obvious runtime behaviour: timeouts, stdin handling, irreversibility, async waits, retry safety.
- Output notes only when they affect downstream handling.
- `Typical flow:` listing likely follow-on commands.
- At most one docs URL, only when help cannot cover a needed detail.

Omit implementation details, crate/file names, HTTP mechanics, storage paths, history/compat notes, reassurance, or anything already in `about`, options, or `[default:]`. Put shared context on parent commands (`cloud clickhouse`, `local clickhouse`); give a leaf a block only for its own gotcha. Write plainly without caps/shouting emphasis.

```text
CONTEXT FOR AGENTS:
  Irreversible. Running service must be stopped first (--force or `cloud clickhouse stop`).
```

## Verification

Never add tests that pin help wording (root `AGENTS.md` `## Tests`). After editing:

1. Inspect rendered output for changed commands and their parents: `cargo run -q -p clickhousectl -- <command path> --help`.
2. Delete any `CONTEXT FOR AGENTS:` line that would not change what an agent does.
3. Run `cargo test -p clickhousectl` and the CLI gates in root `AGENTS.md`.
