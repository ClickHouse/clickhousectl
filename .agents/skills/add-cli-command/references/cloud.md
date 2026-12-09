# Cloud command

`clickhouse-cloud-api` must already have the endpoint and models; if not, update the library first in its own PR (`crates/clickhouse-cloud-api/AGENTS.md`).

Keep a domain's clap definitions, `PERMISSIONS`, dispatch, `CloudClient` wrappers, request builders, handlers, and tests in `src/cloud/<domain>.rs`, or `src/cloud/<domain>/` for large domains (`mod.rs` for `PERMISSIONS`/`run()`/re-exports, `cli.rs` for command enums and shared args, `client.rs` for `CloudClient` wrappers, one file per command family; source-specific arg structs may sit with their builders as in `src/cloud/clickpipes/sources/<kind>.rs`). Match `src/cloud/services/`, `src/cloud/postgres/`, `src/cloud/organizations/`, or `src/cloud/clickpipes/`. Handlers call `CloudClient` wrappers, never `client.api()` directly (see root `AGENTS.md` for the sole `run_service_query{,_bearer}` exception).

1. **Definition:** Add the variant and args struct to the domain's command enum. Cloud commands take no positionals (`no_cloud_command_takes_a_positional_argument` enforces it); select every existing resource with a flag from `src/cloud/selectors.rs`:
   - Parent service: flatten `ClickHouseSelector` / `PostgresSelector` (the flag, else the `cloud use` pin). Destructive or disruptive commands (delete, stop, restart, reset-password, singleton deletes) flatten `ExplicitClickHouseSelector` / `ExplicitPostgresSelector` instead: the flag is required and the pin ignored. Put the selectors first among the command's flags, parent before child.
   - Named child: a required `--<resource>` with `value_name = "ID_OR_NAME"` and `NonEmptyStringValueParser`, resolved through a `ResourceFlag` const (`ResourceFlag::new("<flag>", ResourceKind::<Kind>, IdPattern::UUID)`, or `IdPattern::new` for another ID shape) with `ResourceFlag::resolve` and a list call that returns every page. Help: "<Thing> ID or exact name (from `cloud <thing> list`)".
   - ID-only child: `--<resource>-id <ID>`; natural key (no separate ID): a plain flag such as `--setting <NAME>`. Add the flag to `SELECTOR_FLAGS` in `src/cloud/cli.rs` tests so the empty-value check covers it.
   - `--name` only names a new resource; `--new-name` renames. Never reuse `--name` as a selector.

   For a new command group, also:
   - Create `src/cloud/<domain>.rs` (or `src/cloud/<domain>/mod.rs`) and privately re-export its enum in `src/cloud/cli.rs`.
   - Add arms to `CloudCommands::is_write_command()` (`src/cloud/cli.rs`) and `dispatch()` (`src/cloud/mod.rs`).
   - Register the domain's `PERMISSIONS` slice in `src/cloud/permissions.rs`.
2. **Read or write:** Classify the variant in the enum's `is_write()` match (OAuth is read-only; write commands fail before any HTTP call; if the API refuses OAuth for reads too (no `jwtAuth` on the route, as with ClickStack), also classify it in `is_api_key_only()`) and add a read/write unit test beside the definition.
3. **Dispatch:** Add the arm to the domain's `run()`.
4. **Permissions:** Declare every API call the handler can make in the domain's `PERMISSIONS` table (including pre-write reads, polling, cleanup, name lookups, and confirming parent GETs on 404). Put conditional calls in `Conditional` groups (`Conditional::flag` also verifies the flag exists; `Conditional::tolerated` validates best-effort calls without listing them as required needs).

   ```rust
   Permission::api("clickhouse delete", &[&op::INSTANCE_DELETE]).when(&[
       CLICKHOUSE_BY_NAME,
       Conditional::flag("force", &[&op::INSTANCE_GET, &op::INSTANCE_STATE_UPDATE]),
       Conditional::new("Diagnosing a rejected delete", &[&op::INSTANCE_GET]),
   ])
   ```

   - A flag selector from `src/cloud/selectors.rs` (`--clickhouse`, `--postgres`, `--<resource> <ID_OR_NAME>`) lists only when given a name: declare it with `CLICKHOUSE_BY_NAME` / `POSTGRES_BY_NAME` or `Conditional::name_lookup("<flag>", &[&op::<LIST>])` (`every_id_or_name_selector_declares_its_name_lookup` enforces it). An `--email` selector always lists: use `Conditional::flag("email", ...)`.
   - `Permission::api` includes org discovery; add `.unscoped()` only if the handler never resolves an org.
   - Use `Permission::non_api(path, purpose)` when no API is called; add `.authorization(...)` for extra SQL/other auth; use `.oauth_only(...)` when API keys are refused before any call (hides `API key` lines in help).
   - Runnable parent commands (e.g., `org prometheus`) need their own entry.
   - Tests check coverage/uniqueness/freshness of declarations, not the Rust call graph; verify against the handler by reading it.
5. **Wrapper:** Add a method to the domain's `impl CloudClient` calling `self.api().<method>()`, converting errors via a `CloudClient` converter (which also classifies telemetry failures; do not hand-build `CloudError` for API errors), and unwrapping with `Self::unwrap_response`:
   - Under a ClickHouse service (default): `request_in_service(lookup, request)` for a resource inside the service (`ResourceLookup::in_service`), or `request_on_service(org_id, service_id, request)` for service-level lists/creates/updates/singletons. On 404 both confirm whether the service exists first.
   - Postgres subresource or Postgres request with body: `convert_postgres_by_id_result` in `src/cloud/postgres/client.rs` (same 404 parent confirmation).
   - Org-scoped resource/list where 404 unambiguously means missing: `convert_error_for_resource(e, lookup)`.
   - By-ID GET/DELETE of the resource itself with no other input (400 or 404 over well-formed IDs means missing): `convert_error_for_lookup(e, lookup)`.
   - Otherwise: `convert_error_for_organization(e, org_id)`, or `convert_error(e)` without an org.
   - Declare any confirming parent GET as a `Conditional` permission.
6. **Request builder:** For commands with a request body, write `build_<name>_request(...)` returning the library request struct and unit-test minimal + maximal inputs.
7. **Handler and output:** Call builder -> wrapper -> print:

   ```rust
   if json { println!("{}", serde_json::to_string_pretty(&data)?); } else { print_human(&data)?; }
   ```

   - Single resources use `print_human` (hides deprecated fields, summarizes certs/keys); lists use `tabled`; short confirmations use `println!`.
   - For async state changes or structured remediations, use `NextStep` / `json_with_next` and `CloudError::with_details` (`CloudErrorDetail`) in `src/cloud/output.rs`. Give an async command `--wait` by flattening `WaitArgs` and settling on its `NextStep`, as the module docs of `src/cloud/wait.rs` describe.
   - Response fields are all `Option`; never `unwrap()` them. Render absent values with `output::or_absent` (`-`), and treat absent values as non-matching in `--filter`.
8. **Tests:** Follow the one-layer rule in root `AGENTS.md` (`## Tests`): parse tests for validation, builder tests for body fields, and `tests/cloud/<domain>.rs` only for wiring (once per command family), multi-call / read-modify-write flows, distinct error paths, or handler-owned output contracts.
