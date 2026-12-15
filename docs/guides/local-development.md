# Run ClickHouse and Postgres locally

[All documentation](../README.md)

ClickHouse binaries are shared globally under `~/.clickhouse/`, while each project keeps isolated server data in `.clickhouse/`. Run `clickhousectl local init` once in your project root; later commands work from that directory or any subdirectory. Local commands run on macOS and Linux; on Windows, run the Linux build in WSL.

## Start ClickHouse and run SQL

```bash
clickhousectl local init
clickhousectl local clickhouse start dev --version latest
clickhousectl local client dev --query "SELECT version()"
clickhousectl local clickhouse dotenv dev --local
clickhousectl local clickhouse list
```

Aliases: `local ch` (`local clickhouse`), `local pg` (`local postgres`), and legacy `local server` (`local clickhouse`).

- **Initialization:** `local init` creates `.clickhouse/`, `clickhouse/` (for `config.d/` and `udfs/`), and `postgres/`. Running it inside an existing project creates a nested project and reports the enclosing one.
- **Startup and ports:** Named starts reuse existing data. Background starts wait up to 30 seconds for HTTP (default `8123`) and TCP (default `9000`) readiness; `--no-wait` returns after spawning, and `--foreground` (`--fg`, `-F`) runs attached to the terminal. Failures point to `.clickhouse/servers/<name>/server.log`. Free ports are chosen automatically when defaults are occupied; `--http-port` and `--tcp-port` must differ.
- **Server args passthrough:** Pass extra ClickHouse flags after `--` (for example `local clickhouse start dev -- --max-concurrent-queries=50`). Passing `--config`, `--config-file`, or `-C` after `--` is rejected; use [custom configuration](#apply-a-custom-clickhouse-configuration) instead.
- **Naming:** Omitting a name uses `default` (or generates a new name if `default` is running). Names ending in `-pg<digits>` (such as `dev-pg17`) are reserved for Postgres instances and rejected with exit 2 unless a ClickHouse server already has that name.

### Run SQL with `local client`

`local client` connects to a managed server using the server's ClickHouse binary and TCP port, or to an explicit `--host`/`--port`:

```bash
clickhousectl local client dev
clickhousectl local client dev --query "SELECT 1" --query "SELECT 2"
clickhousectl local client dev --queries-file schema.sql seed.sql
clickhousectl local client dev -q "SELECT version()" -- --format CSV
```

- `--query` (`-q`) and `--queries-file` cannot be combined. Repeated `--query` flags require ClickHouse 23.9.1.1854 or newer.
- Arguments after `--` pass directly to `clickhouse client`. Query output and exit status come from the client unchanged, even in `--json` or agent mode; set `FORMAT JSONEachRow` in SQL when scripting.
- `--host`/`--port` (defaults: `localhost:9000`) cannot combine with a server name. In direct mode, `--version` picks an already-installed version without downloading or changing the default.

## Manage versions and native binaries

| Selector | Meaning |
| --- | --- |
| `latest` | Rolling master build, checked remotely on each install/use/start |
| `stable` | Latest stable release |
| `lts` | Latest long-term support release |
| `26.8` / `26.8.1.1760` | Latest matching minor release or exact version |

```bash
clickhousectl local use stable
clickhousectl local which
clickhousectl local list --remote
clickhousectl local install 26.8
clickhousectl local install --binary ~/ClickHouse/build/programs/clickhouse --force
```

- `local use` installs if needed, sets the default for new servers, and updates `~/.local/bin/clickhouse` (preserving an existing regular file; `--no-global` skips the symlink). Add `~/.local/bin` to `PATH` to invoke `clickhouse` directly.
- `local install <version>` downloads a ClickHouse version (or `postgres@18` to pre-pull a Postgres Docker image) without changing the default.
- A bare server start installs `latest` when no version or default exists (without setting a default). Reusing `latest` requires a successful remote freshness check.
- Running servers keep their version; a stopped server restarts on the version it last ran successfully unless `--version` is passed to `local clickhouse start`.
- `local install --binary <path>` copies a custom binary into `~/.clickhouse/versions/`, runs `--version` (60-second timeout), and installs it under the reported version. Use `--force` to overwrite an existing build.

## Apply a custom ClickHouse configuration

Partial XML, YAML, or YML files override embedded defaults in merge order (later files win; managed data paths and ports always win):

| Location | Applies to | When |
| --- | --- | --- |
| `~/.clickhouse/config.d/` | Every server on this machine | Every start |
| `clickhouse/config.d/` in the project root | Every server in this project (safe to commit) | Every start |
| `~/.clickhouse/configs/<name>` | The started server | Only with `--config <name>` |

```bash
clickhousectl local clickhouse configs
clickhousectl local clickhouse stop dev
clickhousectl local clickhouse start dev --config analytics
```

- Hidden files, subdirectories, and other extensions are skipped. Use a `<clickhouse>` root in XML; `/etc/clickhouse-server/config.xml` and separate `users.xml` are not loaded automatically.
- Each start refreshes staged config copies, so edited or deleted files and dropped `--config` flags take effect on the next start. Referenced files (dictionaries, scripts) are not copied; use absolute paths or paths relative to `.clickhouse/servers/<name>/data/`. Inspect merged config in `preprocessed_configs/config.xml` there, but edit the source files.
- To deploy and test executable UDFs from `clickhouse/udfs/`, see [User-defined functions](user-defined-functions.md#scaffold-and-test-locally).

## Add Postgres

Requires a running Docker daemon (set `DOCKER_HOST` for rootless or non-default Docker contexts). Postgres 17 and 18 (including sub-tags) are supported; default is `18`. Pre-pull images with `clickhousectl local install postgres@18`.

```bash
clickhousectl local postgres start app --version 18
clickhousectl local postgres client app --query "SELECT version()"
clickhousectl local postgres client app --queries-file pg-schema.sql
clickhousectl local postgres dotenv app --local
clickhousectl local status
```

- Starts generate a random password unless `--password` is given and wait for `pg_isready` (default 60 seconds; `--wait-timeout` accepts 1 to 600). Pass extra container variables with `-e`/`--env`; `POSTGRES_USER`, `POSTGRES_DB`, and `PGDATA` are managed and rejected there (use `--user` and `--database`).
- `local postgres client` uses host `psql` or the container's `psql` (note: `\i`/`\copy` paths resolve inside the container in Docker mode). File and stdin input stop at the first error with exit 3 (`-- -v ON_ERROR_STOP=0` overrides). When both are passed, `--query` runs before `--queries-file`. `--json` does not change `psql` output.
- Instance names allow letters, digits, `_`, `.`, and `-`, and are scoped per project and major version (`--version` disambiguates when multiple majors share a name). Resuming reuses the original port, credentials, database, and env; if the port is now occupied, resume fails with `port_in_use`. Stop and remove to recreate.
- `local status` lists both ClickHouse and Postgres instances in the project; each engine's `list` and `stop-all` cover only that engine.
- Both `local clickhouse dotenv` and `local postgres dotenv` write `.env` (or `.env.local` with `--local`) containing credentials and print a preview; keep generated files out of version control and load them with your app's dotenv loader rather than `eval`.

## Choose a server by name

Commands acting on an existing server take its name: `local client`, `local postgres client`, `local udf` (via `--server`), and each engine's `stop` and `dotenv`.

- Without a name, they pick `default`, else the project's sole server of that engine (for Postgres, the sole instance name, with `--version` selecting its major).
- If multiple servers exist and none is named `default`, they fail with `server_selection_required` and list the names.
- `remove` deletes data and never guesses: without a name it removes only `default`. Scripts should pass names explicitly.

## Stop or remove data

```bash
clickhousectl local clickhouse stop dev
clickhousectl local postgres stop app --version 18
```

Stopping preserves data (stopping an already-stopped server succeeds with `already_stopped: true`). **Removing permanently deletes server data**, including Postgres volumes, and requires stopped servers:

```bash
clickhousectl local clickhouse remove dev
clickhousectl local postgres remove app --version 18
```

- Global ClickHouse commands (`clickhouse list --global`, `stop --global`, `stop-all --global`) span projects; use `--project <project-root>` to disambiguate matching names.
- `local remove <exact-version>` removes a shared ClickHouse binary (not server data). It refuses the default version or a version in use by running servers; `--force` stops those servers and removes the version.
- If metadata is corrupt, follow the reported recovery guidance and verify running processes (`clickhouse list --global`) or containers (`docker ps`) before moving metadata aside.

## Project roots and `CLICKHOUSECTL_PROJECT_DIR`

- The nearest parent directory holding `.clickhouse/` owned by your user (not a symlink) is the project root. `~/.clickhouse/` is the global directory and never acts as a project for subdirectories of `$HOME`.
- Because `.clickhouse/` is git-ignored, run `local init` once after cloning a repository. Outside any project, server starts create `.clickhouse/` in the current directory.
- Set `CLICKHOUSECTL_PROJECT_DIR` (environment only, not `.env`) to pin the project root explicitly in scripts, CI, or monorepos:

```bash
export CLICKHOUSECTL_PROJECT_DIR=~/code/app
clickhousectl local init
clickhousectl local clickhouse start
```

Discovery is bypassed: `CLICKHOUSECTL_PROJECT_DIR` must be an existing directory other than `$HOME`, or project-scoped commands (including Cloud saved-key lookups) fail with `invalid_project_dir`. See [automation and output contracts](../reference/automation.md#local-error-codes) for `project_scope` JSON fields.
