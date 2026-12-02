# Local command

Local commands run on this machine and never call the Cloud API.

1. **Definition:** Add the variant to its enum in `src/local/cli.rs`: `LocalCommands`, `ServerCommands`, `PostgresCommands`, or `UdfCommands`.
2. **Dispatch:** Add the match arm in `src/local/mod.rs` (`run()` for `LocalCommands`, `run_server_commands()` for `ServerCommands`), `src/local/postgres.rs::run()` (`PostgresCommands`), or `src/local/udf.rs::run()` (`UdfCommands`).
3. **Handler:** Put logic in the owning module under `src/local/` (`server.rs`, `postgres.rs`, `docker.rs`, `udf.rs`, ...), never in `main.rs`.
4. **Output:** Support `--json`. Add a struct in `src/local/output.rs` deriving `Serialize` and implementing `Display`, and render via `output::print_output(&out, json)`.
5. **Errors:** Return `crate::error::Error` and map any new variant in `LocalErrorOutput::from_error` (`src/local/output.rs`, exhaustive match). Use `Mapping::parity` (verbatim human message) by default, and `Mapping::redacted` when the message can include external text (subprocess stderr, Docker/OS errors, download bodies) that might leak paths, SQL, or credentials.
6. **Tests:** Test real-binary behaviour (files, processes, exit codes, JSON on stdout/stderr) in `tests/local_<area>_<concern>_test.rs` (never in `tests/cloud/`). Keep pure logic and clap rejections in inline `mod tests` (root `AGENTS.md` `## Tests`).
