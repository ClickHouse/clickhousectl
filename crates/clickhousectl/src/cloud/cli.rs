pub(crate) use crate::cloud::access::AccessCommands;
pub(crate) use crate::cloud::activity::ActivityCommands;
pub(crate) use crate::cloud::api_keys::KeyCommands;
pub(crate) use crate::cloud::auth::AuthCommands;
pub(crate) use crate::cloud::backups::BackupCommands;
pub(crate) use crate::cloud::clickpipes::ClickPipeCommands;
pub(crate) use crate::cloud::clickstack::ClickStackCommands;
pub(crate) use crate::cloud::context::UseArgs;
pub(crate) use crate::cloud::organizations::{InvitationCommands, MemberCommands, OrgCommands};
pub(crate) use crate::cloud::query_api_endpoints::QueryApiEndpointArgs;
pub(crate) use crate::cloud::saved_queries::SavedQueryArgs;
pub(crate) use crate::cloud::services::ServiceCommands;
use crate::cloud::udfs::UdfArgs;
use clap::{Args, Subcommand};

/// Blocks the cloud-wide credential and org flags on a command that uses
/// neither. clap propagates a global arg only to subcommands that do not
/// already define its id, so these hidden twins keep the globals out of the
/// command's help. Their values still reach `CloudArgs` from either position;
/// `CloudArgs::no_connection_flag_conflict` rejects them after parsing.
#[cfg(feature = "experimental-claimable")]
#[derive(Args, Debug, Default)]
pub struct NoCloudConnectionArgs {
    // Help matches the `CloudArgs` declarations (one wording per shared flag).
    /// Cloud API key (requires --api-secret for auth login)
    #[arg(long = "api-key", id = "api_key", hide = true, display_order = crate::cli::help_order::API_KEY)]
    api_key: Option<String>,
    /// Cloud API secret (requires --api-key for auth login)
    #[arg(long = "api-secret", id = "api_secret", hide = true, display_order = crate::cli::help_order::API_SECRET)]
    api_secret: Option<String>,
    /// Organization ID or exact name (else the `cloud use` pin)
    #[arg(
        long = "org",
        id = "org",
        value_name = "ID_OR_NAME",
        value_parser = clap::builder::NonEmptyStringValueParser::new(),
        hide = true,
        display_order = crate::cli::help_order::ORG
    )]
    org: Option<String>,
}

#[cfg(feature = "experimental-claimable")]
impl NoCloudConnectionArgs {
    /// The flags these args block, in help order.
    pub const FLAGS: [&'static str; 3] = ["--org", "--api-key", "--api-secret"];

    pub fn passed(&self) -> [bool; 3] {
        [
            self.org.is_some(),
            self.api_key.is_some(),
            self.api_secret.is_some(),
        ]
    }
}

#[cfg(feature = "experimental-claimable")]
#[derive(Args, Debug)]
pub struct TrialArgs {
    #[command(subcommand)]
    pub command: TrialCommands,

    // Hidden twins of the global --org/--api-key/--api-secret: they keep
    // those flags out of `trial --help`; `no_connection_flag_conflict` rejects them.
    #[command(flatten)]
    pub no_connection: NoCloudConnectionArgs,
}

#[cfg(feature = "experimental-claimable")]
impl TrialArgs {
    pub fn is_write(&self) -> bool {
        match self.command {
            TrialCommands::Start(_) | TrialCommands::Claim(_) => true,
            TrialCommands::Status(_) => false,
        }
    }
}

#[cfg(feature = "experimental-claimable")]
#[derive(Subcommand, Debug)]
pub enum TrialCommands {
    /// Start a temporary ClickHouse Cloud organization without an account
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Creates a temporary ClickHouse Cloud org with no account or sign-in required.
  Saves the org's API key and pins the org for this project (once per project).
  Query API (`cloud clickhouse query`) is unavailable until claimed: connect directly over HTTPS
  (`--dotenv` / `:8443`) to query before claiming, or run `cloud trial claim` (user opens browser)
  to lift restrictions and unlock $300 in credits.
  The server may ask for a proof of work first: `trial start` solves it, which can take a minute.
  Typical flow: `cloud trial start` -> `cloud clickhouse create --name X --dotenv --wait`.")]
    Start(crate::cloud::init::InitArgs),

    /// Check the trial organization's claim state and time remaining
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Reports `state`: `unclaimed` (no claim started yet), `pending` (link made, not used yet),
  `claimed` (`claimed_at` when known), or `denied` (the claim was refused).
  While not claimed, also reports `expires_at`, `remaining`, and `remaining_seconds`.
  Checks once and exits 0 in all four states, so read `state`, not the exit code.
  For `unclaimed` or `denied`, run `cloud trial claim` (user opens browser) to claim and unlock $300 in credits.")]
    Status(crate::cloud::claim::ClaimStatusArgs),

    /// Get a link to claim the trial organization into a Cloud account
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Prints a one-time link for a person to claim the org, lift trial restrictions, and unlock $300 in credits.
  Each run makes a new link (replacing any earlier one). Opens a browser only at a terminal.
  --wait blocks until claimed, printing the link first (with --json, as a `claim_link` event on stderr).
  It stops at `denied` or at expiry (`claim_expired`). Already claimed fails with `already_claimed`.
  After expiry, run `cloud trial start` in another directory.
  Typical flow: `cloud trial start` -> `cloud trial claim --wait` (or `cloud trial claim`, then `cloud trial status`).")]
    #[command(mut_arg("wait", |arg| arg.help("Wait until the organization is claimed (progress on stderr)")))]
    Claim(crate::cloud::claim::ClaimArgs),
}

#[derive(Args)]
pub struct CloudArgs {
    /// Cloud API key (requires --api-secret for auth login)
    #[arg(long, global = true, display_order = crate::cli::help_order::API_KEY)]
    pub api_key: Option<String>,

    /// Cloud API secret (requires --api-key for auth login)
    #[arg(long, global = true, display_order = crate::cli::help_order::API_SECRET)]
    pub api_secret: Option<String>,

    /// Organization ID or exact name (else the `cloud use` pin)
    #[arg(
        long,
        global = true,
        value_name = "ID_OR_NAME",
        value_parser = clap::builder::NonEmptyStringValueParser::new(),
        display_order = crate::cli::help_order::ORG
    )]
    pub org: Option<String>,

    /// Output as JSON
    #[arg(long, global = true, display_order = crate::cli::help_order::JSON)]
    pub json: bool,

    /// Print the resolved credential source and API URL to stderr
    #[arg(long, global = true, display_order = crate::cli::help_order::DEBUG)]
    pub debug: bool,

    /// Cloud API base URL override
    #[arg(display_order = crate::cli::help_order::URL)]
    #[cfg_attr(debug_assertions, arg(long, global = true))]
    #[cfg_attr(not(debug_assertions), arg(long, global = true, hide = true))]
    pub url: Option<String>,

    #[command(subcommand)]
    pub command: CloudCommands,
}

impl CloudArgs {
    /// `cloud use --clear` takes no organization selector. `--org` is global,
    /// so clap cannot see a clash given at another depth.
    pub fn has_use_clear_selector_conflict(&self) -> bool {
        matches!(&self.command, CloudCommands::Use(args) if args.clear.is_some())
            && self.org.is_some()
    }

    /// The first credential or org flag passed to a command that uses neither,
    /// with that command's path below `cloud`. The value reaches `CloudArgs` whether it was
    /// typed before or after the subcommand.
    #[cfg(feature = "experimental-claimable")]
    pub fn no_connection_flag_conflict(&self) -> Option<(&'static [&'static str], &'static str)> {
        let (command, group_nc, leaf_nc): (
            &'static [&'static str],
            &NoCloudConnectionArgs,
            &NoCloudConnectionArgs,
        ) = match &self.command {
            CloudCommands::Trial(trial) => match &trial.command {
                TrialCommands::Start(args) => (
                    &["trial", "start"],
                    &trial.no_connection,
                    &args.no_connection,
                ),
                TrialCommands::Status(args) => (
                    &["trial", "status"],
                    &trial.no_connection,
                    &args.no_connection,
                ),
                TrialCommands::Claim(args) => (
                    &["trial", "claim"],
                    &trial.no_connection,
                    &args.no_connection,
                ),
            },
            _ => return None,
        };
        let g = group_nc.passed();
        let l = leaf_nc.passed();
        let passed = [
            self.org.is_some() || g[0] || l[0],
            self.api_key.is_some() || g[1] || l[1],
            self.api_secret.is_some() || g[2] || l[2],
        ];
        NoCloudConnectionArgs::FLAGS
            .into_iter()
            .zip(passed)
            .find_map(|(flag, passed)| passed.then_some((command, flag)))
    }

    pub fn has_explicit_json_format_conflict(&self) -> bool {
        self.json
            && matches!(
                &self.command,
                CloudCommands::Service {
                    command: ServiceCommands::Query {
                        format: Some(_),
                        ..
                    }
                }
            )
    }

    pub fn clickpipe_schema_discover_validation_error(&self) -> Option<(&'static str, String)> {
        let CloudCommands::ClickPipe { command } = &self.command else {
            return None;
        };
        command.clickpipe_schema_discover_validation_error()
    }

    pub fn clickpipe_create_validation_error(&self) -> Option<(&'static str, String)> {
        let CloudCommands::ClickPipe { command } = &self.command else {
            return None;
        };
        command.clickpipe_create_validation_error()
    }

    pub fn clickstack_validation_error(&self) -> Option<(&'static [&'static str], String)> {
        let CloudCommands::ClickStack { command } = &self.command else {
            return None;
        };
        command.validation_error()
    }

    /// Post-parse check for `reverse-private-endpoint create` flags that clap cannot express per `--type`.
    pub fn reverse_private_endpoint_validation_error(&self) -> Option<String> {
        let CloudCommands::ClickPipe { command } = &self.command else {
            return None;
        };
        command.reverse_private_endpoint_create_validation_error()
    }
}

// Resource command groups naturally differ in size; clap owns their concrete layout.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
pub enum CloudCommands {
    /// Try out ClickHouse Cloud without creating an account
    #[cfg(feature = "experimental-claimable")]
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  `start`: create a temporary ClickHouse Cloud org with no account; saves API key and pins org here.
  `status`: check live claim state (`unclaimed`, `pending`, `claimed`, `denied`) and time remaining.
  `claim`: print a one-time link for the user to claim the org, lift restrictions, and unlock $300 in credits.
  Unclaimed orgs cannot use the Query API (`cloud clickhouse query`): connect directly over HTTPS (:8443)
  with credentials from `cloud clickhouse create --dotenv`, or claim the org first.
  Typical flow: `cloud trial start` -> `cloud clickhouse create --name X --dotenv --wait` -> `cloud trial claim`.")]
    Trial(TrialArgs),

    /// Manage authentication (OAuth login, API keys)
    Auth {
        #[command(subcommand)]
        command: AuthCommands,
    },

    /// Pin the organization and services this project uses
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Like `git switch`: `use --org X [--clickhouse Y] [--postgres Z]` pins IDs (names are resolved) for
    this checkout; a command's --org/--clickhouse/--postgres flag overrides its pin.
  A service pin needs an org pin, set first or in the same command; pinning another org clears them.
  Bare `use` shows the pins; `use --clear [SLOT]` removes them. A stderr note says when a pin is used.
  Destructive commands ignore service pins. Pins for another API are ignored with a warning.")]
    Use(UseArgs),

    /// Get write access: request a short-lived key that the user approves
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Write access: a short-lived API key the user approves in their browser.
  1. List the task's writes; each command's `--help` gives its `API key permission:` needs.
  2. `cloud access roles`: pick the role, or the few narrow roles together, that cover all of them with fewest extras.
  3. `cloud access request --perms role:<UUID> --purpose \"<what, why; max 200 chars>\"`: one request per task.
  Key is saved in the project's `.clickhouse/` (nearest up the tree, else here);
    found from that directory and below, not above.
  `cloud auth status`: roles held, expiry. On FORBIDDEN the error lists what the key lacks: request a role covering it.
  These commands always use OAuth credentials and ignore saved API keys. OAuth is required to send access requests.
  Check `cloud auth status`: if it shows no valid OAuth login, run `cloud auth login` (needs the user).
  Organization: --org <ID_OR_NAME>, else the `cloud use` pin.")]
    Access {
        #[command(subcommand)]
        command: AccessCommands,
    },

    /// Manage organizations
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  `org list` is the source of the org IDs and names that other cloud commands take as --org.
  BYOC infrastructure IDs and state are shown by `cloud org get --org <ID_OR_NAME>`.
  Next: `cloud clickhouse list`, `cloud member list`.")]
    Org {
        #[command(subcommand)]
        command: OrgCommands,
    },

    /// Manage ClickHouse services
    #[command(name = "clickhouse", visible_alias = "ch", alias = "service")]
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Service: --clickhouse <ID_OR_NAME> (from `cloud clickhouse list`), else the `cloud use` pin.
  OAuth reads: list, get, dotenv, profile list, settings list/get/schema, prometheus, query, client,
    query-endpoint get, private-endpoint get-config, backup-config get, snapshot list/get,
    snapshot config get, scaling-schedule get, upgrade-window get, replica-aware-routing get,
    jwt-provider list/get. Writes and query-advisor/schema-advisor need an API key (`cloud access request`).
  Async commands take --wait: create, start, wake, stop, delete, and schema-advisor
    recommendation generate-plan, plan generate, benchmark start, promotion start.
  Typical flow: `create --name X --wait` -> `query --clickhouse X --query 'SELECT 1'`.")]
    Service {
        #[command(subcommand)]
        command: ServiceCommands,
    },

    /// Manage ClickHouse Cloud Postgres services
    #[command(
        visible_alias = "pg",
        after_help = "\
CONTEXT FOR AGENTS:
  Write commands need API key auth.
  Service: --postgres <ID_OR_NAME> (from `cloud postgres list`), else the `cloud use` pin.
  Credentials come only from `create` and `reset-password`; treat `get` as never returning them.
  `get` shows host/user; connections use port 5432, database postgres and TLS.
  Async commands return on acceptance; create, restore, read-replica create, update --size, promote,
    delete, private-endpoint create and data-api create take --wait. Others: see each command's help.
  Typical flow: `create --name X --wait` -> `certs get --postgres X --output ca.pem`."
    )]
    Postgres {
        #[command(subcommand)]
        command: crate::cloud::postgres::PostgresCommands,
    },

    /// Manage Query API endpoints
    #[command(after_help = "CONTEXT FOR AGENTS:
  Writes require API key authentication; list/get support OAuth.
  Service: --clickhouse <ID_OR_NAME>, else the `cloud use` pin; API key IDs: `cloud key list`.
  Endpoints: `cloud query-api-endpoint list`; --endpoint takes an ID or exact name.
  User-owned endpoints can be read but cannot be updated or deleted.
  Typical flow: create -> get -> update -> delete.")]
    QueryApiEndpoint(QueryApiEndpointArgs),

    /// Manage saved queries
    #[command(after_help = "CONTEXT FOR AGENTS:
  Writes require API key authentication; list/get support OAuth.
  Service: --clickhouse <ID_OR_NAME>, else the `cloud use` pin.
  Saved queries: `cloud saved-query list`; --saved-query takes an ID or exact name.
  Typical flow: create -> get -> update -> delete.")]
    SavedQuery(SavedQueryArgs),

    /// Manage service backups and backup buckets
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Service: --clickhouse <ID_OR_NAME>, else the `cloud use` pin; backup IDs: `cloud backup list`.
  Backup list/get and bucket get support OAuth; bucket writes require API key auth.
  Bucket create/update read strict provider JSON from `--file`, with `-` for stdin.
  Restore a backup into a new service: `cloud clickhouse create --backup-id <ID>`.
  Change schedule or retention with `cloud clickhouse backup-config update`, not here.")]
    Backup {
        #[command(subcommand)]
        command: BackupCommands,
    },

    /// Manage ClickPipes for data ingestion
    #[command(
        name = "clickpipe",
        after_help = "\
CONTEXT FOR AGENTS:
  Service: --clickhouse <ID_OR_NAME>, else the `cloud use` pin.
  ClickPipes: `clickpipe list`; --clickpipe takes an ID or exact name.
  Everything except list/get is a write and needs API key auth, schema-discover included.
  Lifecycle requests return immediately; use `get` to observe the resulting transition.
  Metrics: `cloud clickhouse prometheus --clickhouse <ID_OR_NAME>`; filter samples by `clickpipe_id`.
  Streaming/object-storage errors: query `system.clickpipes_log` with `cloud clickhouse query`.
  Typical flow: `clickpipe schema-discover <source>` -> `clickpipe create <source>` -> `clickpipe get`."
    )]
    ClickPipe {
        #[command(subcommand)]
        command: Box<ClickPipeCommands>,
    },

    /// Manage ClickStack observability resources
    #[command(
        name = "clickstack",
        after_help = "\
CONTEXT FOR AGENTS:
  Service: --clickhouse <ID_OR_NAME>, else the `cloud use` pin.
  Resources take their ID (24 hex characters) or exact name, from their `list` commands.
  Every command needs API key auth, list/get included: the ClickStack API refuses the OAuth login.
  Create/update read complete JSON bodies from --file; `-` reads stdin.
  Updates replace the resource; supply the complete desired definition."
    )]
    ClickStack {
        #[command(subcommand)]
        command: ClickStackCommands,
    },

    /// Manage user-defined functions
    #[command(after_help = "CONTEXT FOR AGENTS:
  Writes require API key authentication; list/get support OAuth.
  UDFs: --udf <NAME> (from `cloud udf list`); service: --clickhouse <ID_OR_NAME>, else the `cloud use` pin.
  Create uploads a ZIP archive and starts an asynchronous build.
  Typical flow: deploy --udf NAME, or create -> get until ready -> attach -> attachment get.")]
    Udf(UdfArgs),

    /// Manage API keys
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  `create` prints a generated key secret exactly once — capture stdout or create a new key.
  Role IDs come from `cloud org role list` and must be UUIDs here.
  `update` replaces --role-id and --ip-allow wholesale; omitted flags are left as-is.
  Next: `cloud auth login --api-key <API_KEY> --api-secret <API_SECRET>` to use a new key.")]
    Key {
        #[command(subcommand)]
        command: KeyCommands,
    },

    /// Manage organization members
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Select a member with --user-id (from `cloud member list`) or its exact --email.
  Role IDs come from `cloud member list --json` or `cloud org role list`.
  `update` replaces the member's whole role set.
  `remove` takes effect immediately with no confirmation.
  Next: `cloud invitation create --email ...` to add someone who is not yet a member.")]
    Member {
        #[command(subcommand)]
        command: MemberCommands,
    },

    /// Manage organization invitations
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Role IDs come from `cloud org role list`.
  The invitee must accept from the email.
  Next: `cloud member list` once the invitation is accepted.")]
    Invitation {
        #[command(subcommand)]
        command: InvitationCommands,
    },

    /// View the organization activity log
    #[command(after_help = "\
CONTEXT FOR AGENTS:
  Audit log of org and service changes. `activity list` without --from-date covers the last 7 days;
  pass an earlier --from-date for older entries.
  Activity IDs for `activity get --activity-id` come from `activity list`.")]
    Activity {
        #[command(subcommand)]
        command: ActivityCommands,
    },
}

impl CloudCommands {
    /// Whether this command mutates Cloud state (blocked under read-only OAuth).
    /// Exhaustively matched with no wildcard so new commands must be classified.
    pub fn is_write_command(&self) -> bool {
        match self {
            #[cfg(feature = "experimental-claimable")]
            CloudCommands::Trial(args) => args.is_write(),
            CloudCommands::Auth { command } => command.is_write(),
            // Writes only the project's own pin file, never Cloud state.
            CloudCommands::Use(_) => false,
            CloudCommands::Access { command } => command.is_write(),
            CloudCommands::Org { command } => command.is_write(),
            CloudCommands::Service { command } => command.is_write(),
            CloudCommands::Backup { command } => command.is_write(),
            CloudCommands::Member { command } => command.is_write(),
            CloudCommands::Invitation { command } => command.is_write(),
            CloudCommands::Key { command } => command.is_write(),
            CloudCommands::Udf(args) => args.is_write(),
            CloudCommands::QueryApiEndpoint(args) => args.is_write(),
            CloudCommands::SavedQuery(args) => args.is_write(),
            CloudCommands::Activity { command } => command.is_write(),
            CloudCommands::Postgres { command } => command.is_write(),
            CloudCommands::ClickPipe { command } => command.is_write(),
            CloudCommands::ClickStack { command } => command.is_write(),
        }
    }

    /// Whether the Cloud API takes only API keys for this command, reads included.
    /// ClickStack handlers need the calling API key's name, so they answer an OAuth user
    /// with HTTP 400 "Incorrect Actor Type" (or 403 where the route takes no JWT at all).
    /// The other domains list their own JWT-less read routes.
    pub fn is_api_key_only(&self) -> bool {
        match self {
            CloudCommands::ClickStack { .. } => true,
            CloudCommands::Org { command } => command.is_api_key_only(),
            CloudCommands::Service { command } => command.is_api_key_only(),
            CloudCommands::Member { command } => command.is_api_key_only(),
            _ => false,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::cli::{Cli, Commands};
    use clap::{CommandFactory, Parser};

    pub(crate) fn assert_org_selector(cloud: &super::CloudArgs, args: &[&str]) {
        let expected = args
            .windows(2)
            .filter(|pair| pair[0] == "--org")
            .map(|pair| pair[1])
            .next_back();
        assert_eq!(cloud.org.as_deref(), expected, "{args:?}");
    }

    fn assert_write(args: &[&str], expected: bool) {
        let cli = Cli::try_parse_from(args).unwrap();
        let Commands::Cloud(cloud_args) = cli.command else {
            panic!("expected cloud command");
        };
        assert_eq!(
            cloud_args.command.is_write_command(),
            expected,
            "wrong classification for: {}",
            args.join(" ")
        );
    }

    #[test]
    fn url_override_visibility_matches_the_build_mode() {
        let mut command = Cli::command();
        command.build();
        let cloud = command.find_subcommand("cloud").unwrap();
        let url = cloud
            .get_arguments()
            .find(|arg| arg.get_id() == "url")
            .unwrap();

        assert_eq!(url.get_long(), Some("url"));
        assert!(url.is_global_set());
        assert_eq!(url.is_hide_set(), !cfg!(debug_assertions));
    }

    #[test]
    fn url_override_is_accepted_independently_of_help_visibility() {
        let cli = Cli::try_parse_from([
            "chctl",
            "cloud",
            "--url",
            "https://api.control-plane.example.com",
            "org",
            "get",
        ])
        .unwrap();
        let Commands::Cloud(cloud) = cli.command else {
            panic!("cloud")
        };

        assert_eq!(
            cloud.url.as_deref(),
            Some("https://api.control-plane.example.com")
        );
    }

    #[test]
    fn org_is_the_only_global_selector_and_visible_throughout_cloud_hierarchy() {
        fn walk(command: &clap::Command) {
            let selectors: Vec<_> = command
                .get_arguments()
                .filter(|arg| arg.get_id() == "org")
                .collect();
            assert_eq!(selectors.len(), 1, "{}", command.get_name());
            let selector = selectors[0];
            assert!(selector.is_global_set());
            assert!(!selector.is_hide_set());
            assert!(!selector.is_required_set());
            assert_eq!(selector.get_long(), Some("org"));
            for child in command
                .get_subcommands()
                // `trial` blocks the selector; its own tests cover it.
                .filter(|child| !matches!(child.get_name(), "help" | "trial"))
            {
                walk(child);
            }
        }
        /// Global selectors declared below `cloud`: a service or child selector
        /// is local to the commands that take it.
        fn globals_declared_below_cloud(command: &clap::Command, found: &mut Vec<String>) {
            for child in command.get_subcommands() {
                found.extend(
                    child
                        .get_arguments()
                        .filter(|arg| arg.is_global_set() && is_selector(arg))
                        .map(|arg| format!("{} --{}", child.get_name(), arg.get_id())),
                );
                globals_declared_below_cloud(child, found);
            }
        }
        // Before build() propagates them: only `cloud` itself declares globals.
        let raw = Cli::command();
        let cloud = raw.find_subcommand("cloud").unwrap();
        let mut declared: Vec<_> = cloud
            .get_arguments()
            .filter(|arg| arg.is_global_set())
            .map(|arg| arg.get_id().as_str())
            .collect();
        declared.sort_unstable();
        assert_eq!(
            declared,
            ["api_key", "api_secret", "debug", "json", "org", "url"]
        );
        let mut nested = Vec::new();
        globals_declared_below_cloud(cloud, &mut nested);
        assert!(nested.is_empty(), "{nested:?}");

        let mut command = Cli::command();
        command.build();
        assert!(!command.get_arguments().any(|arg| arg.get_id() == "org"));
        walk(command.find_subcommand("cloud").unwrap());
        assert!(Cli::try_parse_from(["chctl", "--org", "org-1", "cloud", "org", "get"]).is_err());
    }

    /// ID-only and natural-key selector flags (#1510's selector mapping). Every
    /// `--<resource> <ID_OR_NAME>` flag is a selector too.
    const SELECTOR_FLAGS: &[&str] = &[
        "activity-id",
        "backup-id",
        "benchmark-id",
        "email",
        "endpoint-id",
        "invitation-id",
        "jwt-provider",
        "jwt-provider-id",
        "plan-id",
        "preview-id",
        "query-id",
        "quota",
        "recommendation-id",
        "setting",
        "snapshot-id",
        "udf",
        "user-id",
        // A UDF version, with --udf.
        "version",
    ];

    /// Flags spelled like a selector that take something else: `(command path, flag)`.
    const NOT_SELECTORS: &[(&str, &str)] = &[
        // Repeatable KEY=VALUE pairs to set, not the setting to read.
        ("cloud clickhouse settings set", "setting"),
        // The address to invite, not an existing invitation.
        ("cloud invitation create", "email"),
    ];

    fn is_selector(arg: &clap::Arg) -> bool {
        let Some(long) = arg.get_long() else {
            return false;
        };
        SELECTOR_FLAGS.contains(&long)
            || arg
                .get_value_names()
                .is_some_and(|names| names.iter().any(|name| name == "ID_OR_NAME"))
    }

    #[test]
    fn every_cloud_selector_flag_rejects_an_empty_value_before_any_request() {
        use clap::error::ErrorKind;
        /// `None` when parsing `argv` fails on the empty value, else what happened.
        fn accepted(command: &clap::Command, argv: Vec<String>) -> Option<Option<ErrorKind>> {
            match command.clone().try_get_matches_from(argv) {
                Err(error)
                    if matches!(
                        error.kind(),
                        ErrorKind::InvalidValue | ErrorKind::ValueValidation
                    ) =>
                {
                    None
                }
                Err(error) => Some(Some(error.kind())),
                Ok(_) => Some(None),
            }
        }
        fn walk(command: &clap::Command, path: &str, checked: &mut usize) {
            let selectors = command.get_arguments().filter(|arg| {
                is_selector(arg) && !NOT_SELECTORS.contains(&(path, arg.get_long().unwrap()))
            });
            for arg in selectors {
                let flag = format!("--{}=", arg.get_long().unwrap());
                let failure = accepted(command, vec![command.get_name().to_string(), flag]);
                assert!(
                    failure.is_none(),
                    "{path} --{} accepted an empty value ({failure:?})",
                    arg.get_long().unwrap()
                );
                *checked += 1;
            }
            for child in command
                .get_subcommands()
                .filter(|child| child.get_name() != "help")
            {
                walk(child, &format!("{path} {}", child.get_name()), checked);
            }
        }
        let mut command = Cli::command();
        command.build();
        let mut checked = 0;
        walk(
            command.find_subcommand("cloud").unwrap(),
            "cloud",
            &mut checked,
        );
        assert!(checked > 0);
    }

    #[test]
    fn no_cloud_command_takes_a_positional_argument() {
        fn walk(command: &clap::Command, path: &str, found: &mut Vec<String>) {
            for arg in command.get_positionals() {
                // `clickhouse client -- <NATIVE_ARGS>...` passes arguments through.
                let trailing = path == "clickhouse client" && arg.is_last_set();
                if !trailing {
                    found.push(format!("cloud {path} <{}>", arg.get_id()));
                }
            }
            for child in command
                .get_subcommands()
                .filter(|child| child.get_name() != "help")
            {
                let child_path = if path.is_empty() {
                    child.get_name().to_string()
                } else {
                    format!("{path} {}", child.get_name())
                };
                walk(child, &child_path, found);
            }
        }
        let mut command = Cli::command();
        command.build();
        let mut found = Vec::new();
        walk(command.find_subcommand("cloud").unwrap(), "", &mut found);
        assert!(found.is_empty(), "positional arguments: {found:#?}");
    }

    #[test]
    fn org_reaches_cloud_args_at_every_command_and_positional_boundary() {
        let cases: &[&[&str]] = &[
            &["clickhouse", "get", "--clickhouse", "svc-1"],
            &[
                "clickhouse",
                "backup-config",
                "get",
                "--clickhouse",
                "svc-1",
            ],
            &["clickhouse", "settings", "get", "--setting", "setting"],
            &["member", "get", "--user-id", "user-1"],
            &["invitation", "get", "--email", "invitee@example.com"],
            &["key", "get", "--key", "key-1"],
            &["activity", "get", "--activity-id", "activity-1"],
            &[
                "backup",
                "get",
                "--clickhouse",
                "svc-1",
                "--backup-id",
                "b-1",
            ],
            &["postgres", "config", "get", "--postgres", "pg-1"],
            &["postgres", "backup", "list", "--postgres", "pg-1"],
            &[
                "clickstack",
                "dashboard",
                "get",
                "--clickhouse",
                "svc-1",
                "--dashboard",
                "dashboard-1",
            ],
            &[
                "clickpipe",
                "reverse-private-endpoint",
                "get",
                "--clickhouse",
                "svc-1",
                "--endpoint-id",
                "endpoint-1",
            ],
            &["udf", "version", "list", "--udf", "my_udf"],
            &[
                "udf",
                "attachment",
                "get",
                "--udf",
                "my_udf",
                "--clickhouse",
                "svc-1",
            ],
            &["udf", "deploy", "--udf", "my_udf", "--clickhouse", "svc-1"],
            &[
                "query-api-endpoint",
                "get",
                "--clickhouse",
                "svc-1",
                "--endpoint",
                "endpoint-1",
            ],
            &["saved-query", "get", "--saved-query", "query-1"],
            &["org", "get"],
            &["org", "update", "--new-name", "Renamed"],
            &[
                "org",
                "usage",
                "--from-date",
                "2026-09-01",
                "--to-date",
                "2026-09-15",
            ],
            &["org", "prometheus"],
            &["org", "prometheus", "discovery"],
            &["org", "role", "get", "--role", "role-1"],
            &["org", "list"],
            &["auth", "status"],
            &[
                "clickpipe",
                "schema-discover",
                "kafka",
                "--clickhouse",
                "svc-1",
                "--brokers",
                "broker:9092",
                "--topics",
                "events",
                "--format",
                "JSONEachRow",
                "--iam-role",
                "arn:role",
            ],
            &[
                "clickpipe",
                "schema-discover",
                "kinesis",
                "--clickhouse",
                "svc-1",
                "--stream-name",
                "events",
                "--region",
                "us-east-1",
                "--format",
                "JSONEachRow",
            ],
            &[
                "clickpipe",
                "schema-discover",
                "object-storage",
                "--clickhouse",
                "svc-1",
                "--source-url",
                "https://bucket.example/data",
                "--format",
                "JSONEachRow",
            ],
            &[
                "clickpipe",
                "schema-discover",
                "pubsub",
                "--clickhouse",
                "svc-1",
                "--project-id",
                "project",
                "--topic",
                "events",
                "--seek-type",
                "earliest",
                "--format",
                "JSONEachRow",
                "--service-account-file",
                "key.json",
            ],
        ];
        for case in cases {
            let first_flag = case
                .iter()
                .position(|arg| arg.starts_with("--"))
                .unwrap_or(case.len());
            for position in (0..=first_flag).chain(std::iter::once(case.len())) {
                let mut args = vec!["chctl", "cloud"];
                args.extend_from_slice(&case[..position]);
                args.extend(["--org", "org-shared"]);
                args.extend_from_slice(&case[position..]);
                let cli =
                    Cli::try_parse_from(&args).unwrap_or_else(|error| panic!("{args:?}: {error}"));
                let Commands::Cloud(cloud) = cli.command else {
                    panic!("cloud")
                };
                assert_eq!(cloud.org.as_deref(), Some("org-shared"), "{args:?}");
            }
        }
    }

    #[cfg(feature = "experimental-claimable")]
    #[test]
    fn trial_subcommands_classify_writes_and_keep_only_connection_free_globals_visible() {
        assert_write(&["chctl", "cloud", "trial", "start"], true);
        assert_write(&["chctl", "cloud", "trial", "status"], false);
        assert_write(&["chctl", "cloud", "trial", "claim"], true);
        assert!(Cli::try_parse_from(["chctl", "cloud", "trial"]).is_err());

        let mut command = Cli::command();
        command.build();
        let trial = command
            .find_subcommand("cloud")
            .and_then(|cloud| cloud.find_subcommand("trial"))
            .unwrap();
        let start = trial.find_subcommand("start").unwrap();
        let status = trial.find_subcommand("status").unwrap();
        let claim = trial.find_subcommand("claim").unwrap();
        for (name, sub) in [
            ("trial", trial),
            ("trial start", start),
            ("trial status", status),
            ("trial claim", claim),
        ] {
            for id in ["api_key", "api_secret", "org"] {
                let arg = sub.get_arguments().find(|arg| arg.get_id() == id).unwrap();
                assert!(arg.is_hide_set() && !arg.is_global_set(), "{name} {id}");
            }
            for id in ["url", "json", "debug"] {
                let arg = sub.get_arguments().find(|arg| arg.get_id() == id).unwrap();
                assert!(arg.is_global_set(), "{name} {id}");
            }
        }
    }

    #[test]
    fn org_repetition_matches_other_cloud_global_value_flags() {
        for flag in ["--org", "--api-key", "--url"] {
            let error = Cli::try_parse_from([
                "chctl", "cloud", flag, "first", flag, "second", "org", "get",
            ])
            .err()
            .unwrap();
            assert_eq!(error.kind(), clap::error::ErrorKind::ArgumentConflict);
            let cli = Cli::try_parse_from([
                "chctl",
                "cloud",
                flag,
                "ancestor",
                "org",
                "get",
                flag,
                "descendant",
            ])
            .unwrap();
            let Commands::Cloud(cloud) = cli.command else {
                panic!("cloud")
            };
            let value = match flag {
                "--org" => cloud.org,
                "--api-key" => cloud.api_key,
                "--url" => cloud.url,
                _ => unreachable!(),
            };
            assert_eq!(value.as_deref(), Some("descendant"));
        }
    }

    #[test]
    fn reads_whose_api_refuses_oauth_are_api_key_only() {
        for (args, expected) in [
            (&["clickstack", "source", "list"][..], true),
            (&["clickstack", "alert", "get", "--alert", "alert-1"], true),
            (&["org", "notifications"], true),
            (&["org", "byoc", "get", "--byoc", "byoc-1"], true),
            (&["org", "byoc", "access", "get", "--byoc", "byoc-1"], true),
            (
                &[
                    "member",
                    "notification-settings",
                    "list",
                    "--user-id",
                    "user-1",
                ],
                true,
            ),
            (&["clickhouse", "query-advisor", "list"], true),
            (
                &[
                    "clickhouse",
                    "query-advisor",
                    "get",
                    "--recommendation-id",
                    "rec-1",
                ],
                true,
            ),
            (
                &["clickhouse", "schema-advisor", "recommendation", "list"],
                true,
            ),
            (
                &[
                    "clickhouse",
                    "schema-advisor",
                    "recommendation",
                    "get",
                    "--recommendation-id",
                    "rec-1",
                ],
                true,
            ),
            (&["clickhouse", "schema-advisor", "plan", "list"], true),
            (
                &[
                    "clickhouse",
                    "schema-advisor",
                    "plan",
                    "get",
                    "--plan-id",
                    "plan-1",
                ],
                true,
            ),
            (
                &[
                    "clickhouse",
                    "schema-advisor",
                    "benchmark",
                    "list",
                    "--plan-id",
                    "plan-1",
                ],
                true,
            ),
            (
                &[
                    "clickhouse",
                    "schema-advisor",
                    "benchmark",
                    "get",
                    "--plan-id",
                    "plan-1",
                    "--benchmark-id",
                    "bench-1",
                ],
                true,
            ),
            (
                &[
                    "clickhouse",
                    "schema-advisor",
                    "promotion",
                    "get",
                    "--plan-id",
                    "plan-1",
                ],
                true,
            ),
            (
                &[
                    "clickhouse",
                    "schema-advisor",
                    "finalization",
                    "get",
                    "--plan-id",
                    "plan-1",
                ],
                true,
            ),
            (&["org", "get"], false),
            (&["org", "notification-types"], false),
            (&["org", "warehouse", "list"], false),
            (&["org", "warehouse", "get", "--warehouse", "wh-1"], false),
            (&["member", "list"], false),
            (&["clickhouse", "list"], false),
            (&["clickhouse", "get"], false),
            (&["clickpipe", "list"], false),
            (&["postgres", "list"], false),
        ] {
            let mut full = vec!["clickhousectl", "cloud"];
            full.extend_from_slice(args);
            let Commands::Cloud(cloud) = Cli::try_parse_from(&full).unwrap().command else {
                panic!("expected cloud command");
            };
            assert_eq!(cloud.command.is_api_key_only(), expected, "{args:?}");
        }
    }

    #[test]
    fn is_write_command_classifies_reads_and_writes_in_every_domain() {
        let cases: &[(&[&str], bool)] = &[
            (&["auth", "status"], false),
            (&["auth", "whoami"], false),
            (
                &["auth", "login", "--api-key", "k", "--api-secret", "s"],
                false,
            ),
            (&["use", "--org", "acme"], false),
            (&["use", "--clickhouse", "analytics"], false),
            (&["use", "--clear"], false),
            (&["org", "list"], false),
            (&["org", "get"], false),
            (&["org", "balance"], false),
            (&["org", "notifications"], false),
            (&["org", "prometheus"], false),
            (&["org", "prometheus", "discovery"], false),
            (&["org", "quota", "list"], false),
            (&["org", "quota", "get", "--quota", "q-1"], false),
            (&["org", "warehouse", "list"], false),
            (&["org", "warehouse", "get", "--warehouse", "wh-1"], false),
            (&["org", "role", "list"], false),
            (&["org", "update", "--new-name", "renamed"], true),
            (&["org", "role", "delete", "--role", "role-1"], true),
            (&["org", "byoc", "delete", "--byoc", "byoc-1"], true),
            (&["clickhouse", "list"], false),
            (&["clickhouse", "query", "--query", "SELECT 1"], false),
            (&["clickhouse", "delete", "--clickhouse", "svc-1"], true),
            (
                &[
                    "clickhouse",
                    "settings",
                    "unset",
                    "--setting",
                    "max_threads",
                ],
                true,
            ),
            (&["backup", "list"], false),
            (&["backup", "get", "--backup-id", "bk-1"], false),
            (
                &["backup", "bucket", "delete", "--clickhouse", "svc-1"],
                true,
            ),
            (&["member", "list"], false),
            (
                &[
                    "member",
                    "update",
                    "--user-id",
                    "user-1",
                    "--role-id",
                    "role-1",
                ],
                true,
            ),
            (&["invitation", "list"], false),
            (&["invitation", "delete", "--invitation-id", "inv-1"], true),
            (&["key", "list"], false),
            (&["key", "get", "--key", "key-1"], false),
            (&["key", "create", "--name", "k"], true),
            (
                &["key", "update", "--key", "key-1", "--new-name", "new"],
                true,
            ),
            (&["key", "delete", "--key", "key-1"], true),
            (&["udf", "list"], false),
            (&["udf", "delete", "--udf", "my_udf"], true),
            (&["query-api-endpoint", "list"], false),
            (
                &["query-api-endpoint", "delete", "--endpoint", "ep-1"],
                true,
            ),
            (&["saved-query", "list"], false),
            (&["saved-query", "delete", "--saved-query", "q-1"], true),
            (&["activity", "list"], false),
            (&["activity", "get", "--activity-id", "act-1"], false),
            (&["postgres", "list"], false),
            (&["postgres", "get", "--postgres", "pg-1"], false),
            (&["postgres", "certs", "get", "--postgres", "pg-1"], false),
            (&["postgres", "config", "get"], false),
            // Postgres has no exhaustive classification test of its own, so
            // every write is listed here.
            (
                &[
                    "postgres",
                    "create",
                    "--name",
                    "pg",
                    "--region",
                    "us-east-1",
                    "--size",
                    "m7i.2xlarge",
                ],
                true,
            ),
            (
                &[
                    "postgres",
                    "update",
                    "--postgres",
                    "pg-1",
                    "--size",
                    "c6gd.large",
                ],
                true,
            ),
            (&["postgres", "delete", "--postgres", "pg-1"], true),
            (&["postgres", "config", "replace", "--file", "c.json"], true),
            (
                &[
                    "postgres",
                    "config",
                    "patch",
                    "--postgres",
                    "pg-1",
                    "--set",
                    "max_connections=500",
                ],
                true,
            ),
            (
                &[
                    "postgres",
                    "reset-password",
                    "--postgres",
                    "pg-1",
                    "--generate",
                ],
                true,
            ),
            (
                &["postgres", "read-replica", "create", "--name", "r1"],
                true,
            ),
            (
                &[
                    "postgres",
                    "restore",
                    "--postgres",
                    "pg-1",
                    "--name",
                    "r",
                    "--restore-target",
                    "2026-04-16T12:00:00Z",
                ],
                true,
            ),
            (&["postgres", "restart", "--postgres", "pg-1"], true),
            (&["postgres", "promote", "--postgres", "pg-1"], true),
            (&["postgres", "switchover", "--postgres", "pg-1"], true),
            (
                &["postgres", "data-api", "get", "--postgres", "pg-1"],
                false,
            ),
            (
                &[
                    "postgres",
                    "data-api",
                    "create",
                    "--postgres",
                    "pg-1",
                    "--database",
                    "app",
                    "--keys-url",
                    "https://auth.example.com/.well-known/jwks.json",
                    "--issuer",
                    "https://auth.example.com/",
                ],
                true,
            ),
            (
                &[
                    "postgres",
                    "data-api",
                    "update",
                    "--postgres",
                    "pg-1",
                    "--issuer",
                    "https://auth.example.com/",
                ],
                true,
            ),
            (
                &["postgres", "data-api", "delete", "--postgres", "pg-1"],
                true,
            ),
            (&["clickpipe", "list"], false),
            (&["clickpipe", "reverse-private-endpoint", "list"], false),
            (&["clickpipe", "delete", "--clickpipe", "pipe-1"], true),
            (
                &[
                    "clickpipe",
                    "reverse-private-endpoint",
                    "delete",
                    "--endpoint-id",
                    "rpe-1",
                ],
                true,
            ),
            (&["clickstack", "source", "list"], false),
            (&["clickstack", "alert", "get", "--alert", "alert-1"], false),
            (
                &[
                    "clickstack",
                    "source",
                    "delete",
                    "--clickhouse",
                    "svc-1",
                    "--source",
                    "src-1",
                ],
                true,
            ),
            (
                &["clickstack", "webhook", "delete", "--webhook", "hook-1"],
                true,
            ),
        ];
        let mut domains = std::collections::BTreeSet::new();
        for (args, expected) in cases {
            let mut full = vec!["clickhousectl", "cloud"];
            full.extend_from_slice(args);
            assert_write(&full, *expected);
            domains.insert((args[0], *expected));
        }
        let reads: std::collections::BTreeSet<_> = domains
            .iter()
            .filter(|(_, write)| !write)
            .map(|(domain, _)| *domain)
            .collect();
        let writes: std::collections::BTreeSet<_> = domains
            .iter()
            .filter(|(_, write)| *write)
            .map(|(domain, _)| *domain)
            .collect();
        let all = [
            "activity",
            "auth",
            "backup",
            "clickhouse",
            "clickpipe",
            "clickstack",
            "invitation",
            "key",
            "member",
            "org",
            "postgres",
            "query-api-endpoint",
            "saved-query",
            "udf",
            "use",
        ];
        assert_eq!(reads, all.into_iter().collect());
        assert_eq!(
            writes,
            all.into_iter()
                .filter(|domain| !matches!(*domain, "activity" | "auth" | "use"))
                .collect()
        );
    }

    fn cloud_args(args: &[&str]) -> super::CloudArgs {
        let argv: Vec<_> = ["clickhousectl", "cloud"]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let Commands::Cloud(cloud) = Cli::try_parse_from(&argv).unwrap().command else {
            panic!("expected cloud command for {argv:?}");
        };
        *cloud
    }

    #[test]
    fn org_takes_an_id_or_a_name() {
        for value in ["acme", "11111111-2222-4333-8444-555555555555"] {
            assert_eq!(
                cloud_args(&["org", "get", "--org", value]).org.as_deref(),
                Some(value)
            );
            assert_eq!(
                cloud_args(&["use", "--org", value]).org.as_deref(),
                Some(value)
            );
        }
    }

    #[test]
    fn use_clear_conflicts_with_an_organization_selector_at_any_depth() {
        assert!(!cloud_args(&["use", "--clear"]).has_use_clear_selector_conflict());
        assert!(!cloud_args(&["use", "--org", "acme"]).has_use_clear_selector_conflict());
        for args in [
            &["use", "--clear", "--org", "acme"][..],
            &["--org", "org-1", "use", "--clear", "clickhouse"],
        ] {
            assert!(
                cloud_args(args).has_use_clear_selector_conflict(),
                "{args:?}"
            );
        }
    }

    fn cloud_command(args: &[&str]) -> super::CloudCommands {
        let argv: Vec<_> = ["clickhousectl", "cloud"]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let Commands::Cloud(cloud) = Cli::try_parse_from(&argv).unwrap().command else {
            panic!("expected cloud command for {argv:?}");
        };
        cloud.command
    }

    #[test]
    fn clickhouse_and_postgres_spellings_parse_identically() {
        use super::CloudCommands;
        use crate::cloud::postgres::PostgresCommands;
        use crate::cloud::services::ServiceCommands;
        for spelling in ["clickhouse", "ch", "service"] {
            assert!(
                matches!(
                    cloud_command(&[spelling, "list"]),
                    CloudCommands::Service {
                        command: ServiceCommands::List { .. }
                    }
                ),
                "{spelling}"
            );
            assert!(
                matches!(
                    cloud_command(&[spelling, "get", "--clickhouse", "svc-1"]),
                    CloudCommands::Service {
                        command: ServiceCommands::Get { service }
                    } if service.clickhouse.as_deref() == Some("svc-1")
                ),
                "{spelling}"
            );
            assert!(
                matches!(
                    cloud_command(&[spelling, "delete", "--clickhouse", "svc-1", "--force"]),
                    CloudCommands::Service {
                        command: ServiceCommands::Delete { force: true, .. }
                    }
                ),
                "{spelling}"
            );
        }
        for spelling in ["postgres", "pg"] {
            assert!(
                matches!(
                    cloud_command(&[spelling, "list"]),
                    CloudCommands::Postgres {
                        command: PostgresCommands::List { .. }
                    }
                ),
                "{spelling}"
            );
        }
    }

    #[test]
    fn cloud_help_shows_clickhouse_ch_and_pg_but_hides_service() {
        let cli = Cli::command();
        let cloud = cli.find_subcommand("cloud").unwrap();
        let clickhouse = cloud.find_subcommand("service").unwrap();
        assert_eq!(clickhouse.get_name(), "clickhouse");
        assert_eq!(clickhouse.get_visible_aliases().collect::<Vec<_>>(), ["ch"]);
        assert!(clickhouse.get_all_aliases().any(|alias| alias == "service"));
        let postgres = cloud.find_subcommand("pg").unwrap();
        assert_eq!(postgres.get_name(), "postgres");
        assert_eq!(postgres.get_visible_aliases().collect::<Vec<_>>(), ["pg"]);

        let help = Cli::try_parse_from(["clickhousectl", "cloud", "--help"])
            .err()
            .expect("--help should stop parsing")
            .to_string();
        let names = crate::local::cli::tests::listed_command_names(&help);
        for shown in ["clickhouse", "ch", "postgres", "pg"] {
            assert!(names.iter().any(|name| name == shown), "{shown}: {names:?}");
        }
        assert!(!names.iter().any(|name| name == "service"), "{names:?}");
    }

    #[test]
    fn service_alias_renders_the_clickhouse_help() {
        let help = |spelling: &str| {
            Cli::try_parse_from(["clickhousectl", "cloud", spelling, "get", "--help"])
                .err()
                .expect("--help should stop parsing")
                .to_string()
        };
        assert_eq!(help("service"), help("clickhouse"));
        assert_eq!(help("ch"), help("clickhouse"));
    }
}
