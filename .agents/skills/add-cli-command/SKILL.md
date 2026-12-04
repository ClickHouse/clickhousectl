---
name: add-cli-command
description: Adds or changes a clickhousectl command, subcommand or flag, for local commands (`local ...`) or ClickHouse Cloud commands (`cloud ...`). Covers the clap definition, dispatch, handler, output, Cloud permissions, tests and help. Use when adding a command or flag, exposing a `clickhouse-cloud-api` method in the CLI, or changing what a command sends or prints.
---

# Add a CLI command

Paths are relative to `crates/clickhousectl/`.

1. Follow the procedure for the command kind:
   - Local (`local ...`, runs locally): [references/local.md](references/local.md)
   - Cloud (`cloud ...`, calls the Cloud API): [references/cloud.md](references/cloud.md)
2. Write or update help text with `.agents/skills/cli-help-text/SKILL.md`.
3. Finish:
   - Add `Cli::try_parse_from` tests beside the clap definition for flags with defaults, custom parsers, ranges, repetition, or conflicts/requirements (skip derive-only flags).
   - If you added or renamed a `src/**/*.rs` file outside `src/cloud/`, or any file under `tests/`, update `scripts/classify-install-integration.py` and `scripts/tests/test_classify_install_integration.py` (plus `.github/workflows/test-install.yml` `paths:` if install-relevant). Add a `scripts/classify-cloud-integration.py` entry only if a CLI file should trigger a live Cloud suite.
   - Update affected user guides/references under `docs/` (and `README.md` only if its capability overview or examples change) per `CONTRIBUTING.md`. Verify doc links, anchors, and examples against this branch's `--help` and request definitions.
   - Run the CLI gates from root `AGENTS.md` (format, default + `--no-default-features` clippy, tests).
