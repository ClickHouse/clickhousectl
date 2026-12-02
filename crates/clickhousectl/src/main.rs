// The crate's print macros (src/stdout.rs) shadow std's; these lints catch a
// path-qualified `std::println!`/`std::eprintln!` that would bypass them.
#![deny(clippy::print_stdout, clippy::print_stderr)]

#[macro_use]
mod stdout;

mod build_info;
mod cli;
#[cfg(any(feature = "telemetry", feature = "feedback"))]
mod client_facts;
mod cloud;
mod completions;
#[cfg(feature = "debug-log")]
mod debug_log;
mod dotenv;
mod error;
mod failure;
#[cfg(feature = "feedback")]
mod feedback;
mod http;
mod init;
#[cfg(unix)]
mod local;
mod paths;
mod search;
mod skills;
#[cfg(feature = "telemetry")]
mod telemetry;
mod timing;
mod udf;
mod update;
mod user_agent;
#[cfg(unix)]
mod version_manager;

use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches};
use cli::{Cli, Commands, SkillsArgs, UpdateArgs};

use error::{Error, Result};

fn main() {
    // A Tab press from the shell completion hook is answered here, before
    // `.env` loading, telemetry and the async runtime, and exits: it records
    // no telemetry event, refreshes no update cache and makes no network call.
    // It is one of the two sanctioned exemptions from the single exit below.
    completions::complete_if_requested();
    run_main();
}

#[tokio::main]
async fn run_main() {
    // Snapshot any project-local `.env` before anything else so credential
    // resolution can use it. Safe to call here even though tokio has worker
    // threads — we populate an in-process `OnceLock` rather than touching
    // libc's environ.
    dotenv::init();

    // Snapshot the executable path before the command runs: a successful
    // `clickhousectl update` replaces the binary on disk, after which a lazy
    // `current_exe()` lookup fails on Linux and the update's own telemetry
    // event would be dropped.
    #[cfg(feature = "telemetry")]
    telemetry::init();

    // Parse via ArgMatches (rather than `Cli::try_parse()`) so the telemetry
    // capture below can read the command path and passed-flag *names* from the
    // clap definitions — argument values are never consulted. Argv is
    // collected once so a failed parse can be re-walked by `capture_lossy`.
    let argv: Vec<std::ffi::OsString> = std::env::args_os().collect();
    #[cfg(feature = "debug-log")]
    debug_log::start(&argv);
    let mut cmd = Cli::command();

    // Single-exit invariant (#320): every invocation — bare, help, version,
    // typo, dispatched command — falls through to the common telemetry tail
    // below.
    // The two intended exemptions are the shell completion path in `main` and
    // the hidden `telemetry send` child inside `run_parsed`; the `exec()`
    // handoffs (`local client`, host psql) record their event via
    // `telemetry::finalize_before_exec` just before the process image is
    // replaced. Child-process exit codes are returned as
    // `Error::ChildExit` so they also flow through this tail. Do not add exit
    // paths.
    let outcome = match cmd.try_get_matches_from_mut(argv.iter()) {
        Ok(matches) => {
            #[cfg(feature = "telemetry")]
            let mut invocation = telemetry::capture(&cmd, &matches);
            // Stashed so the pre-exec hook can reach it from inside a
            // handler when `exec()` makes the tail below unreachable.
            #[cfg(all(feature = "telemetry", unix))]
            telemetry::stash_invocation(invocation.clone());
            #[cfg(not(feature = "telemetry"))]
            let invocation = ();
            // The matches were produced by this very `cmd`, so a mismatch is
            // a clap derive bug, not a user error.
            let cli = Cli::from_arg_matches(&matches)
                .expect("Cli::from_arg_matches must accept matches from Cli::command()");
            // The cloud command path, so errors can name what it declares.
            #[cfg(feature = "experimental-access-negotiation")]
            if let Some(("cloud", mut current)) = matches.subcommand() {
                let mut names = Vec::new();
                while let Some((name, sub)) = current.subcommand() {
                    names.push(name);
                    current = sub;
                }
                cloud::permissions::set_running_command(names.join(" "));
            }
            let read_only_telemetry_status = is_read_only_telemetry_status(&cli.command);
            #[cfg(feature = "experimental-access-negotiation")]
            let access_validation = match &cli.command {
                Commands::Cloud(args) => args.validate_access_selectors(&argv),
                _ => Ok(()),
            };
            #[cfg(not(feature = "experimental-access-negotiation"))]
            let access_validation = Ok::<(), clap::Error>(());
            let run_result =
                match access_validation.and_then(|()| validate_post_parse(&cli, &mut cmd)) {
                    Ok(()) => run_parsed(cli, read_only_telemetry_status).await,
                    Err(e) => {
                        stdout::record(e.print());
                        RunOutcome {
                            exit_code: e.exit_code(),
                            is_child_exit: false,
                            defer_telemetry_notice: false,
                            #[cfg(unix)]
                            local_failure: None,
                        }
                    }
                };
            let RunOutcome {
                exit_code,
                is_child_exit,
                defer_telemetry_notice,
                #[cfg(unix)]
                local_failure,
            } = run_result;
            #[cfg(feature = "telemetry")]
            {
                if is_child_exit {
                    invocation.mark_child_exit();
                }
                #[cfg(unix)]
                if let Some(code) = local_failure {
                    invocation.mark_local_failure(code);
                }
            }
            #[cfg(not(feature = "telemetry"))]
            {
                let _ = is_child_exit;
                #[cfg(unix)]
                let _ = local_failure;
            }
            (
                exit_code,
                invocation,
                defer_telemetry_notice,
                read_only_telemetry_status,
            )
        }
        Err(e) => {
            // clap keeps its own formatting and colors; help/version print to
            // stdout, usage errors to stderr. A closed pipe is harmless;
            // other output errors are handled by the common tail without
            // replacing an established usage-error status.
            stdout::record(e.print());
            match e.kind() {
                // --version does the same stale-gated refresh as any command,
                // awaited so its notice reflects it; a fresh cache means no
                // network at all.
                ErrorKind::DisplayVersion => {
                    update::refresh_update_cache().await;
                    update::print_cached_update_notice();
                }
                // --help shows the notice from cache (no blocking network call).
                ErrorKind::DisplayHelp => update::print_cached_update_notice(),
                // Usage errors do no update-cache work: a mistyped invocation
                // must not cause network activity beyond the consented
                // telemetry send.
                _ => {}
            }
            #[cfg(feature = "telemetry")]
            let invocation = telemetry::capture_lossy(&mut cmd, &argv, &e);
            #[cfg(not(feature = "telemetry"))]
            let invocation = ();
            // clap's own exit codes: 0 for help/version, 2 for usage errors.
            // Dispatched commands reserve 3 for cancellation, so 2 remains
            // unambiguous to shell callers.
            (e.exit_code(), invocation, false, false)
        }
    };
    let (exit_code, telemetry_invocation, defer_telemetry_notice, read_only_telemetry_status) =
        outcome;

    // Help/version are printed by clap outside run_parsed. Finish their output
    // too, preserving any established usage/command/child status.
    let exit_code = match stdout::finish(Ok(())) {
        Err(error) if exit_code == 0 => {
            eprintln!("Error: {error}");
            error.exit_code()
        }
        _ => exit_code,
    };

    // Consent is evaluated here, after the command ran, so `telemetry disable`
    // silences its own event and `telemetry enable` sends one.
    #[cfg(feature = "telemetry")]
    if !read_only_telemetry_status {
        telemetry::finalize(telemetry_invocation, exit_code, defer_telemetry_notice);
    }
    #[cfg(not(feature = "telemetry"))]
    {
        let () = telemetry_invocation;
        let _ = defer_telemetry_notice;
        let _ = read_only_telemetry_status;
    }

    #[cfg(feature = "debug-log")]
    debug_log::finish(exit_code);

    std::process::exit(exit_code);
}

fn validate_post_parse(cli: &Cli, cmd: &mut clap::Command) -> std::result::Result<(), clap::Error> {
    if let Commands::Skills(args) = &cli.command {
        use std::io::IsTerminal;
        if let Some(message) = args.selection_validation_error(
            std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
        ) {
            let skills = cmd
                .find_subcommand_mut("skills")
                .expect("skills command must exist");
            return Err(skills.error(ErrorKind::MissingRequiredArgument, message));
        }
        return Ok(());
    }

    #[cfg(unix)]
    if let Commands::Local(args) = &cli.command {
        let Some(message) = args.postgres_start_validation_error() else {
            return Ok(());
        };
        let start = cmd
            .find_subcommand_mut("local")
            .and_then(|local| local.find_subcommand_mut("postgres"))
            .and_then(|postgres| postgres.find_subcommand_mut("start"))
            .expect("local postgres start command must exist");
        return Err(start.error(ErrorKind::ArgumentConflict, message));
    }

    let Commands::Cloud(args) = &cli.command else {
        return Ok(());
    };
    if args.has_organization_selector_conflict() {
        let cloud = cmd
            .find_subcommand_mut("cloud")
            .expect("cloud command must exist");
        return Err(cloud.error(
            ErrorKind::ArgumentConflict,
            "--org-id cannot be used with --org-name",
        ));
    }
    if args.has_use_clear_selector_conflict() {
        let use_command = cmd
            .find_subcommand_mut("cloud")
            .and_then(|cloud| cloud.find_subcommand_mut("use"))
            .expect("cloud use command must exist");
        return Err(use_command.error(
            ErrorKind::ArgumentConflict,
            "--clear cannot be used with --org-name or --org-id",
        ));
    }

    #[cfg(feature = "experimental-access-negotiation")]
    if let cloud::cli::CloudCommands::Access {
        command: cloud::cli::AccessCommands::Request(request),
        ..
    } = &args.command
        && let Err(message) = request.requested_role_ids()
    {
        let command = cmd
            .find_subcommand_mut("cloud")
            .and_then(|cloud| cloud.find_subcommand_mut("access"))
            .and_then(|access| access.find_subcommand_mut("request"))
            .expect("cloud access request command must exist");
        return Err(command.error(ErrorKind::ValueValidation, message));
    }

    // Login's credentials are global arguments. Validate after propagation so
    // a pair split across command levels remains valid.
    if let cloud::cli::CloudCommands::Auth { command } = &args.command
        && let Some((kind, message)) = command.login_validation_error({
            use std::io::IsTerminal;
            std::io::stdin().is_terminal() && std::io::stdout().is_terminal()
        })
    {
        let login = cmd
            .find_subcommand_mut("cloud")
            .and_then(|cloud| cloud.find_subcommand_mut("auth"))
            .and_then(|auth| auth.find_subcommand_mut("login"))
            .expect("cloud auth login command must exist");
        return Err(login.error(kind, message));
    }

    if args.has_explicit_json_format_conflict() {
        // clap validates each subcommand before propagating values supplied for a
        // global argument at a parent level, so this cross-level conflict needs a
        // post-parse check. Format the error against the owning command.
        let query = cmd
            .find_subcommand_mut("cloud")
            .and_then(|cloud| cloud.find_subcommand_mut("clickhouse"))
            .and_then(|service| service.find_subcommand_mut("query"))
            .expect("service query command must exist");
        return Err(query.error(
            ErrorKind::ArgumentConflict,
            "the argument '--json' cannot be used with '--format <FORMAT>'",
        ));
    }

    // Limits clap cannot express, such as how often a flag may repeat.
    if let Some((path, message)) = args.clickstack_validation_error() {
        let mut owner = cmd
            .find_subcommand_mut("cloud")
            .and_then(|cloud| cloud.find_subcommand_mut("clickstack"))
            .expect("cloud clickstack command must exist");
        for name in path {
            owner = owner
                .find_subcommand_mut(name)
                .expect("clickstack validation path names an existing subcommand");
        }
        return Err(owner.error(ErrorKind::TooManyValues, message));
    }

    // Each reverse private endpoint type has its own required flags, and the
    // flags of the other types are meaningless for it; clap has no way to
    // forbid an argument based on another argument's value.
    if let Some(message) = args.reverse_private_endpoint_validation_error() {
        let endpoint = cmd
            .find_subcommand_mut("cloud")
            .and_then(|cloud| cloud.find_subcommand_mut("clickpipe"))
            .and_then(|clickpipe| clickpipe.find_subcommand_mut("reverse-private-endpoint"))
            .and_then(|endpoint| endpoint.find_subcommand_mut("create"))
            .expect("clickpipe reverse-private-endpoint create command must exist");
        return Err(endpoint.error(ErrorKind::ArgumentConflict, message));
    }

    // Source and request relationships that clap cannot express must be
    // rejected before credentials or network access for both operations.
    let (operation, source, message) =
        if let Some((source, message)) = args.clickpipe_create_validation_error() {
            ("create", source, message)
        } else if let Some((source, message)) = args.clickpipe_schema_discover_validation_error() {
            ("schema-discover", source, message)
        } else {
            return Ok(());
        };
    let operation_command = cmd
        .find_subcommand_mut("cloud")
        .and_then(|cloud| cloud.find_subcommand_mut("clickpipe"))
        .and_then(|clickpipe| clickpipe.find_subcommand_mut(operation))
        .expect("clickpipe operation command must exist");
    // The usage error belongs to the source subcommand. If the returned literal
    // ever drifts from a `#[command(name)]`, report it against the parent
    // operation instead of panicking on a valid invocation.
    let owner = if operation_command.find_subcommand(source).is_some() {
        operation_command
            .find_subcommand_mut(source)
            .expect("presence checked immediately above")
    } else {
        operation_command
    };
    // ArgumentConflict is intentional for invalid relationships between valid
    // values, matching existing CLI validation and preserving exit code 2.
    Err(owner.error(ErrorKind::ArgumentConflict, message))
}

/// Run a successfully parsed invocation to completion and report the exit
/// code for `main`'s single exit, whether it came from a child process, and
/// whether a structured error requires deferring the first-run telemetry notice.
/// The hidden `telemetry send` child is the one deliberate early exit after
/// parsing (shell completion exits earlier, in `main`): it does exactly one
/// POST — no update-cache refresh, no dispatch, and no telemetry hook of its
/// own, so a send can never trigger another send.
async fn run_parsed(cli: Cli, read_only_telemetry_status: bool) -> RunOutcome {
    #[cfg(feature = "telemetry")]
    if matches!(
        cli.command,
        Commands::Telemetry(cli::TelemetryArgs {
            command: cli::TelemetryCommands::Send,
            ..
        })
    ) {
        telemetry::run_child_send().await;
        std::process::exit(0);
    }

    // Spawn a background task to refresh the update cache for non-update
    // commands. The refresh is gated to one completed network call per 24h
    // (a failed one is retried after an hour) and is off entirely under
    // CLICKHOUSECTL_NO_UPDATE_CHECK; the notice below is driven off whatever
    // the cache currently holds.
    let cache_refresh = if !skips_update_check(&cli.command) && !read_only_telemetry_status {
        Some(tokio::spawn(update::refresh_update_cache()))
    } else {
        None
    };

    // Decide whether to surface the update notice before `run` consumes the
    // command. Shown on every command that does not emit machine-readable JSON.
    let show_notice = should_show_update_notice(&cli.command);
    #[cfg(feature = "debug-log")]
    debug_log::set_json_output(debug_log_json_flag(&cli.command).map(json_output));
    #[cfg(unix)]
    let is_local = matches!(cli.command, Commands::Local(_));
    #[cfg(unix)]
    let local_json = match &cli.command {
        Commands::Local(args) => json_output(args.json),
        _ => false,
    };
    let cloud_json = match &cli.command {
        Commands::Cloud(args) => json_output(args.wants_json()),
        _ => false,
    };
    let management_json = management_error_json(&cli.command);

    let result = stdout::finish(run(cli.command).await);

    // Give the cache refresh a brief window to finish so short-lived commands
    // don't always drop it before the write completes.
    if let Some(handle) = cache_refresh {
        let _ = tokio::time::timeout(update::BACKGROUND_JOIN_TIMEOUT, handle).await;
    }

    #[cfg(unix)]
    let (exit_code, is_child_exit, defer_telemetry_notice, local_failure) = match result {
        Ok(()) => (0, false, false, None),
        Err(e) => {
            let is_child_exit = matches!(&e, Error::ChildExit(_));
            // All Cloud runtime failures share one envelope, including auth
            // and cancellation. Usage failures keep clap formatting; child
            // output and exit statuses pass through intact.
            let is_usage_error = matches!(&e, Error::Usage(_));
            let structured_cloud_error =
                (cloud_json || management_json) && !is_child_exit && !is_usage_error;
            let mut printed_local_code = None;
            if !is_child_exit {
                match &e {
                    Error::Usage(error) => stdout::record(error.print()),
                    _ if local_json => printed_local_code = Some(local::output::print_error(&e)),
                    // `update` and `skills` share the Cloud envelope's generic
                    // codes (`transport`, `timeout`, `io`, `other`) (#1233).
                    _ if cloud_json || management_json => cloud::output::print_error(&e),
                    _ => eprintln!("Error: {e}"),
                }
            }
            // Recorded for exactly the failures that have a local error
            // object, whatever the output mode: usage errors keep clap's
            // rendering and child exits have no object at all (#1063). A
            // printed object's code is reused rather than classified again.
            let local_failure = printed_local_code.or_else(|| {
                (is_local && !is_child_exit && !is_usage_error)
                    .then(|| local::output::error_code(&e))
            });
            (
                e.exit_code(),
                is_child_exit,
                (local_json && !is_child_exit && !is_usage_error) || structured_cloud_error,
                local_failure,
            )
        }
    };
    #[cfg(not(unix))]
    let (exit_code, is_child_exit, defer_telemetry_notice) = match result {
        Ok(()) => (0, false, false),
        Err(e) => {
            let is_child_exit = matches!(&e, Error::ChildExit(_));
            // All Cloud runtime failures share one envelope, including auth
            // and cancellation. Usage failures keep clap formatting; child
            // output and exit statuses pass through intact.
            let is_usage_error = matches!(&e, Error::Usage(_));
            let structured_cloud_error =
                (cloud_json || management_json) && !is_child_exit && !is_usage_error;
            if !is_child_exit {
                match &e {
                    Error::Usage(error) => stdout::record(error.print()),
                    // `update`, `skills`, `search`, and the Windows `local` stub share
                    // the Cloud envelope's generic codes (#1233).
                    _ if cloud_json || management_json => cloud::output::print_error(&e),
                    _ => eprintln!("Error: {e}"),
                }
            }
            (e.exit_code(), is_child_exit, structured_cloud_error)
        }
    };

    // Always print the notice at the very end, after the command's own output
    // (stdout) and any error message.
    if show_notice {
        update::print_cached_update_notice();
    }

    RunOutcome {
        exit_code,
        is_child_exit,
        defer_telemetry_notice,
        #[cfg(unix)]
        local_failure,
    }
}

/// How a parsed invocation ended, as the telemetry tail needs it.
struct RunOutcome {
    exit_code: i32,
    is_child_exit: bool,
    defer_telemetry_notice: bool,
    /// The code of a local runtime failure, as its `--json` error carries it.
    #[cfg(unix)]
    local_failure: Option<local::output::LocalErrorCode>,
}

/// `telemetry status` reports persisted consent without changing any global
/// state itself: it neither records a telemetry event nor refreshes the update
/// cache. Keep this check on the parsed enum so aliases or argument text can
/// never accidentally select the exemption.
#[cfg(feature = "telemetry")]
fn is_read_only_telemetry_status(command: &Commands) -> bool {
    matches!(
        command,
        Commands::Telemetry(cli::TelemetryArgs {
            command: cli::TelemetryCommands::Status,
            ..
        })
    )
}

#[cfg(not(feature = "telemetry"))]
fn is_read_only_telemetry_status(_command: &Commands) -> bool {
    false
}

/// Commands that never refresh the update cache: `update` checks for itself,
/// and `completions` runs from shell startup, where a network call would slow
/// every new shell.
fn skips_update_check(cmd: &Commands) -> bool {
    matches!(cmd, Commands::Update(_) | Commands::Completions(_))
}

/// The explicit `--json` flag for a command, or `None` for commands that never
/// surface the update notice: `update` itself, and `completions`, whose output
/// is evaluated by the shell on every startup. Kept separate from
/// agent detection so the mapping is deterministic and unit-testable.
fn command_json_flag(cmd: &Commands) -> Option<bool> {
    match cmd {
        Commands::Update(_) | Commands::Completions(_) => None,
        #[cfg(unix)]
        Commands::Local(args) => Some(args.json),
        #[cfg(not(unix))]
        Commands::Local(args) => Some(args.wants_json()),
        Commands::Cloud(args) => Some(args.wants_json()),
        Commands::Skills(args) => Some(args.json),
        Commands::Search(args) => Some(args.json),
        #[cfg(feature = "telemetry")]
        Commands::Telemetry(args) => Some(args.json),
        #[cfg(feature = "feedback")]
        Commands::Feedback(args) => Some(args.json),
    }
}

/// The `--json` flag the debug log resolves into its `json_output` field.
/// Unlike [`command_json_flag`], which hides `update` to keep the notice off
/// it, this reports `update`'s real flag, since `update` emits JSON too. Only
/// `completions`, which has no JSON mode, stays `None`.
#[cfg(feature = "debug-log")]
fn debug_log_json_flag(cmd: &Commands) -> Option<bool> {
    match cmd {
        Commands::Update(args) => Some(args.json),
        _ => command_json_flag(cmd),
    }
}

/// Whether a runtime failure of this management command is reported as a JSON
/// error object. `telemetry` and `feedback` keep their text diagnostics.
fn management_error_json(cmd: &Commands) -> bool {
    match cmd {
        Commands::Update(args) => json_output(args.json),
        Commands::Skills(args) => json_output(args.json),
        Commands::Search(args) => json_output(args.json),
        #[cfg(not(unix))]
        Commands::Local(args) => json_output(args.wants_json()),
        // Local (Unix) and Cloud print their own envelopes; `telemetry` and
        // `feedback` keep their text diagnostics deliberately.
        #[cfg(unix)]
        Commands::Local(_) => false,
        Commands::Cloud(_) | Commands::Completions(_) => false,
        #[cfg(feature = "telemetry")]
        Commands::Telemetry(_) => false,
        #[cfg(feature = "feedback")]
        Commands::Feedback(_) => false,
    }
}

/// Whether to surface the cached update notice for this invocation. Shown for
/// every command that does not emit machine-readable JSON (`--json` or a
/// detected coding agent both suppress it), except the `update` command itself.
fn should_show_update_notice(cmd: &Commands) -> bool {
    match command_json_flag(cmd) {
        None => false,
        Some(flag) => !json_output(flag),
    }
}

/// Turns agent-detected JSON off when set to `0`, `false`, `no` or `off`.
const AUTO_JSON_ENV: &str = "CLICKHOUSECTL_AUTO_JSON";

/// Resolve whether to emit machine-readable JSON. True when `--json` was passed
/// or we're running under a known coding agent (same detection as the outbound
/// User-Agent in `user_agent.rs`), unless [`AUTO_JSON_ENV`] opts out of the
/// latter. Pipes/redirects stay human-readable unless `--json` is passed,
/// matching `gh`/`kubectl` norms. Every output-format decision goes through
/// here; the User-Agent and telemetry keep reading agent detection directly.
fn json_output(flag: bool) -> bool {
    let auto_json = std::env::var_os(AUTO_JSON_ENV).map(|v| v.to_string_lossy().into_owned());
    resolve_json(flag, auto_json.as_deref(), is_ai_agent::detect().is_some())
}

/// The pure output-mode rule: an explicit `--json` always wins; otherwise a
/// detected agent selects JSON unless `auto_json_env` is an off value
/// (case-insensitive `0`, `false`, `no`, `off`). Unset or any other value keeps
/// detection.
fn resolve_json(flag: bool, auto_json_env: Option<&str>, agent_detected: bool) -> bool {
    let opted_out = auto_json_env.is_some_and(|value| {
        ["0", "false", "no", "off"]
            .iter()
            .any(|off| value.eq_ignore_ascii_case(off))
    });
    flag || (agent_detected && !opted_out)
}

async fn run(cmd: Commands) -> Result<()> {
    match cmd {
        #[cfg(unix)]
        Commands::Local(args) => local::run(args.command, json_output(args.json)).await,
        #[cfg(not(unix))]
        Commands::Local(_) => Err(Error::LocalUnsupportedOnWindows),
        Commands::Skills(args) => run_skills(args).await,
        Commands::Search(args) => {
            let json = json_output(args.json);
            search::run(args, json)
        }
        Commands::Cloud(args) => {
            let json = json_output(args.wants_json());
            cloud::run(*args, json).await
        }
        Commands::Update(args) => run_update(args).await,
        Commands::Completions(args) => completions::run(args),
        #[cfg(feature = "telemetry")]
        Commands::Telemetry(args) => telemetry::run_command(args.command, json_output(args.json)),
        #[cfg(feature = "feedback")]
        Commands::Feedback(args) => {
            let json = json_output(args.json);
            feedback::run(args, json).await
        }
    }
}

async fn run_update(args: UpdateArgs) -> Result<()> {
    let json = json_output(args.json);
    let result = if args.check {
        update::check_for_update().await?
    } else {
        update::perform_update(json).await?
    };
    result.write(&mut stdout::stdout(), json)
}

async fn run_skills(args: SkillsArgs) -> Result<()> {
    let json = json_output(args.json);
    skills::install(args, json).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[test]
    fn login_rejects_empty_values_after_global_flag_propagation() {
        for (key, secret, invalid_flag) in [
            ("", "", "--api-key"),
            ("", "secret", "--api-key"),
            ("key", "", "--api-secret"),
        ] {
            for args in [
                vec![
                    "clickhousectl",
                    "cloud",
                    "auth",
                    "login",
                    "--api-key",
                    key,
                    "--api-secret",
                    secret,
                ],
                vec![
                    "clickhousectl",
                    "cloud",
                    "--api-key",
                    key,
                    "--api-secret",
                    secret,
                    "auth",
                    "login",
                ],
                vec![
                    "clickhousectl",
                    "cloud",
                    "--api-key",
                    key,
                    "auth",
                    "login",
                    "--api-secret",
                    secret,
                ],
            ] {
                let error = parse_and_validate(&args).err().expect("empty credential");
                assert_eq!(error.kind(), ErrorKind::InvalidValue);
                assert_eq!(error.exit_code(), 2);
                assert!(error.to_string().contains(invalid_flag));
            }
        }
    }

    #[test]
    fn login_credential_pairs_are_validated_after_global_flag_propagation() {
        for prefix in [
            vec!["clickhousectl", "cloud", "auth", "login"],
            vec!["clickhousectl", "cloud"],
        ] {
            for flag in ["--api-key", "--api-secret"] {
                let mut args = prefix.clone();
                args.extend([flag, "value"]);
                if prefix.len() == 2 {
                    args.extend(["auth", "login"]);
                }
                let error = parse_and_validate(&args).err().expect("partial pair");
                assert_eq!(error.kind(), ErrorKind::MissingRequiredArgument);
                assert_eq!(error.exit_code(), 2);
            }
        }
        for args in [
            vec!["clickhousectl", "cloud", "auth", "login"],
            vec![
                "clickhousectl",
                "cloud",
                "--api-key",
                "key",
                "auth",
                "login",
                "--api-secret",
                "secret",
            ],
            vec![
                "clickhousectl",
                "cloud",
                "--api-secret",
                "secret",
                "auth",
                "login",
                "--api-key",
                "key",
            ],
            vec![
                "clickhousectl",
                "cloud",
                "--api-key",
                "key",
                "--api-secret",
                "secret",
                "auth",
                "login",
            ],
            // A partial runtime credential override is outside login's contract.
            vec![
                "clickhousectl",
                "cloud",
                "--api-key",
                "key",
                "clickhouse",
                "list",
            ],
        ] {
            assert!(parse_and_validate(&args).is_ok(), "{args:?}");
        }
    }

    fn parse(args: &[&str]) -> Commands {
        Cli::try_parse_from(args).unwrap().command
    }

    fn parse_and_validate(args: &[&str]) -> std::result::Result<Cli, clap::Error> {
        let mut cmd = Cli::command();
        let matches = cmd.try_get_matches_from_mut(args)?;
        let cli = Cli::from_arg_matches(&matches)
            .expect("Cli::from_arg_matches must accept matches from Cli::command()");
        validate_post_parse(&cli, &mut cmd)?;
        Ok(cli)
    }

    #[test]
    fn clickstack_validation_errors_are_usage_errors_on_the_owning_command() {
        let mut args = vec![
            "clickhousectl".to_owned(),
            "cloud".to_owned(),
            "clickstack".to_owned(),
            "alert".to_owned(),
            "list".to_owned(),
            "svc-1".to_owned(),
        ];
        for index in 0..51 {
            args.extend(["--tag".to_owned(), format!("t{index}")]);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let error = parse_and_validate(&args)
            .err()
            .expect("more than 50 tags should be rejected");
        assert_eq!(error.exit_code(), 2);
        let message = error.to_string();
        assert!(message.contains("--tag"), "{message}");
        assert!(
            message.contains("clickhousectl cloud clickstack alert list"),
            "{message}"
        );
    }

    #[test]
    fn service_query_rejects_explicit_json_with_format_in_both_orders() {
        for args in [
            &[
                "clickhousectl",
                "cloud",
                "--json",
                "clickhouse",
                "query",
                "--id",
                "svc-1",
                "--query",
                "SELECT 1",
                "--format",
                "CSV",
            ][..],
            &[
                "clickhousectl",
                "cloud",
                "clickhouse",
                "query",
                "--id",
                "svc-1",
                "--query",
                "SELECT 1",
                "--json",
                "--format",
                "CSV",
            ][..],
        ] {
            let error = parse_and_validate(args)
                .err()
                .expect("explicit --json and --format should conflict");
            assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
            assert_eq!(error.exit_code(), 2);
            let message = error.to_string();
            assert!(message.contains("--json"), "{message}");
            assert!(message.contains("--format"), "{message}");
            assert!(
                message.contains("clickhousectl cloud clickhouse query"),
                "{message}"
            );
        }
    }

    #[test]
    fn postgres_clickpipe_relationship_errors_are_clap_usage_errors() {
        let base = [
            "clickhousectl",
            "cloud",
            "clickpipe",
            "create",
            "postgres",
            "svc-1",
            "--name",
            "pipe-1",
            "--host",
            "postgres.example",
            "--pg-database",
            "source-db",
            "--username",
            "user",
            "--password",
            "password",
            "--table-mapping",
            "public.events:events",
        ];
        // Each conflict names both flags and the value the other one needs.
        let cases = [
            (
                ["--iam-role", "arn:aws:iam::123456789012:role/clickpipe"].as_slice(),
                ["--iam-role", "--auth basic"],
            ),
            (
                ["--replication-slot-name", "existing_slot"].as_slice(),
                ["--replication-slot-name", "--replication-mode cdc_only"],
            ),
            (
                [
                    "--replication-mode",
                    "snapshot",
                    "--replication-slot-name",
                    "existing_slot",
                ]
                .as_slice(),
                ["--replication-slot-name", "--replication-mode cdc_only"],
            ),
        ];

        for (extra, identifiers) in cases {
            let args: Vec<&str> = base.iter().chain(extra).copied().collect();
            let error = parse_and_validate(&args)
                .err()
                .expect("invalid postgres relationship should fail validation");
            assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
            assert_eq!(error.exit_code(), 2);
            let message = error.to_string();
            for identifier in identifiers {
                assert!(message.contains(identifier), "{message}");
            }
            assert!(
                message.contains("clickhousectl cloud clickpipe create postgres"),
                "{message}"
            );
        }
    }

    /// Kinesis credential conflicts are usage errors for both create and
    /// schema discovery, whichever order the flags come in, and the rendered
    /// error never echoes a credential value.
    #[test]
    fn kinesis_auth_conflicts_are_secret_free_usage_errors() {
        let secrets = [
            "private-role-arn",
            "private-access-id",
            "private-secret-key",
        ];
        let conflicts: [&[&str]; 12] = [
            &[
                "--auth",
                "IAM_ROLE",
                "--access-key-id",
                "private-access-id",
                "--secret-key",
                "private-secret-key",
            ],
            &["--auth", "IAM_ROLE", "--access-key-id", "private-access-id"],
            &["--auth", "IAM_ROLE", "--secret-key", "private-secret-key"],
            &[
                "--iam-role",
                "private-role-arn",
                "--access-key-id",
                "private-access-id",
                "--secret-key",
                "private-secret-key",
            ],
            &[
                "--iam-role",
                "private-role-arn",
                "--access-key-id",
                "private-access-id",
            ],
            &[
                "--iam-role",
                "private-role-arn",
                "--secret-key",
                "private-secret-key",
            ],
            &["--auth", "IAM_USER", "--iam-role", "private-role-arn"],
            &[
                "--auth",
                "IAM_USER",
                "--iam-role",
                "private-role-arn",
                "--access-key-id",
                "private-access-id",
                "--secret-key",
                "private-secret-key",
            ],
            &["--access-key-id", "private-access-id"],
            &["--secret-key", "private-secret-key"],
            &["--auth", "IAM_USER", "--access-key-id", "private-access-id"],
            &["--auth", "IAM_USER", "--secret-key", "private-secret-key"],
        ];
        for operation in ["create", "schema-discover"] {
            let mut base = vec![
                "clickhousectl",
                "cloud",
                "clickpipe",
                operation,
                "kinesis",
                "svc-1",
                "--stream-name",
                "stream",
                "--region",
                "us-east-1",
                "--format",
                "JSONEachRow",
            ];
            if operation == "create" {
                base.extend([
                    "--name",
                    "pipe",
                    "--database",
                    "default",
                    "--table",
                    "events",
                    "--column",
                    "id:Int64",
                ]);
            }
            for flags in conflicts {
                // Reversed flag pairs: precedence must not silently pick a mode.
                let reversed: Vec<&str> = flags
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .rev()
                    .flatten()
                    .copied()
                    .collect();
                for ordered in [flags.to_vec(), reversed] {
                    let args: Vec<&str> = base.iter().chain(&ordered).copied().collect();
                    let error = parse_and_validate(&args)
                        .err()
                        .unwrap_or_else(|| panic!("{operation} {ordered:?} should fail"));
                    assert_eq!(error.exit_code(), 2, "{operation} {ordered:?}");
                    let message = error.to_string();
                    assert!(message.contains("--"), "{message}");
                    for secret in secrets {
                        assert!(!message.contains(secret), "credential leaked: {message}");
                    }
                }
            }
        }
    }

    /// Each reverse private endpoint type's flag relationships are checked
    /// after parsing and reported as usage errors against the create command.
    #[test]
    fn reverse_private_endpoint_create_relationship_errors_are_clap_usage_errors() {
        let base = [
            "clickhousectl",
            "cloud",
            "clickpipe",
            "reverse-private-endpoint",
            "create",
            "svc-1",
            "--description",
            "warehouse",
        ];
        let cases: [(&[&str], &str); 4] = [
            (
                &[
                    "--type",
                    "VPC_RESOURCE",
                    "--vpc-resource-configuration-id",
                    "rcfg-1",
                ],
                "--vpc-resource-share-arn",
            ),
            (
                &[
                    "--type",
                    "VPC_ENDPOINT_SERVICE",
                    "--vpc-endpoint-service-name",
                    "com.amazonaws.vpce.us-east-1.vpce-svc-1",
                    "--msk-cluster-arn",
                    "arn:aws:kafka:us-east-1:123456789012:cluster/my-cluster",
                ],
                "--msk-cluster-arn",
            ),
            (
                &[
                    "--type",
                    "MSK_MULTI_VPC",
                    "--msk-cluster-arn",
                    "arn:aws:kafka:us-east-1:123456789012:cluster/my-cluster",
                    "--msk-authentication",
                    "SASL_IAM",
                    "--custom-private-dns-mapping",
                    "db.example.com",
                ],
                "--custom-private-dns-mapping",
            ),
            (
                &[
                    "--type",
                    "GCP_PSC_SERVICE_ATTACHMENT",
                    "--gcp-service-attachment",
                    "projects/p/regions/us-central1/serviceAttachments/s",
                    "--custom-private-dns-mapping",
                    "db.example.com=rcfg-1",
                ],
                "--custom-private-dns-mapping",
            ),
        ];

        for (extra, flag) in cases {
            let args: Vec<&str> = base.iter().chain(extra).copied().collect();
            let error = parse_and_validate(&args)
                .err()
                .expect("invalid reverse private endpoint flags should fail validation");
            assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
            assert_eq!(error.exit_code(), 2);
            let message = error.to_string();
            assert!(message.contains(flag), "{message}");
            assert!(
                message.contains("clickhousectl cloud clickpipe reverse-private-endpoint create"),
                "{message}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn local_postgres_start_env_relationship_errors_are_clap_usage_errors() {
        for (extra, identifiers) in [
            (
                ["--env", "APP_MODE=dev", "--env", "APP_MODE=test"].as_slice(),
                &["APP_MODE"][..],
            ),
            (
                [
                    "--password",
                    "from-flag",
                    "--env",
                    "POSTGRES_PASSWORD=from-env",
                ]
                .as_slice(),
                &["--password", "--env"][..],
            ),
        ] {
            let args: Vec<&str> = ["clickhousectl", "local", "postgres", "start"]
                .iter()
                .chain(extra)
                .copied()
                .collect();
            let error = parse_and_validate(&args)
                .err()
                .expect("invalid environment relationship should fail validation");
            assert_eq!(error.kind(), ErrorKind::ArgumentConflict);
            assert_eq!(error.exit_code(), 2);
            let message = error.to_string();
            for identifier in identifiers {
                assert!(message.contains(identifier), "{message}");
            }
            assert!(
                message.contains("clickhousectl local postgres start"),
                "{message}"
            );
        }
    }

    #[cfg(feature = "debug-log")]
    #[test]
    fn debug_log_json_flag_reports_update_but_not_completions() {
        assert_eq!(
            debug_log_json_flag(&parse(&["clickhousectl", "update"])),
            Some(false)
        );
        assert_eq!(
            debug_log_json_flag(&parse(&["clickhousectl", "update", "--json"])),
            Some(true)
        );
        assert_eq!(
            debug_log_json_flag(&parse(&["clickhousectl", "completions", "zsh"])),
            None
        );
        assert_eq!(
            debug_log_json_flag(&parse(&["clickhousectl", "skills", "--json"])),
            Some(true)
        );
    }

    #[test]
    fn command_json_flag_tracks_each_command() {
        // Human-readable commands report an explicit `false` flag.
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "cloud", "clickhouse", "list"])),
            Some(false)
        );
        #[cfg(unix)]
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "local", "list"])),
            Some(false)
        );
        // --json is picked up on both cloud and local (global flag).
        assert_eq!(
            command_json_flag(&parse(&[
                "clickhousectl",
                "cloud",
                "--json",
                "clickhouse",
                "list"
            ])),
            Some(true)
        );
        #[cfg(unix)]
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "local", "--json", "list"])),
            Some(true)
        );
        #[cfg(not(unix))]
        {
            assert_eq!(
                command_json_flag(&parse(&["clickhousectl", "local", "status"])),
                Some(false)
            );
            assert_eq!(
                command_json_flag(&parse(&["clickhousectl", "local", "status", "--json"])),
                Some(true)
            );
            assert_eq!(
                command_json_flag(&parse(&[
                    "clickhousectl",
                    "local",
                    "status",
                    "--",
                    "--json"
                ])),
                Some(false)
            );
            assert_eq!(
                command_json_flag(&parse(&[
                    "clickhousectl",
                    "cloud",
                    "clickhouse",
                    "client",
                    "svc-1"
                ])),
                Some(false)
            );
            assert_eq!(
                command_json_flag(&parse(&[
                    "clickhousectl",
                    "cloud",
                    "--json",
                    "clickhouse",
                    "client",
                    "svc-1"
                ])),
                Some(true)
            );
            assert_eq!(
                command_json_flag(&parse(&[
                    "clickhousectl",
                    "cloud",
                    "clickhouse",
                    "client",
                    "svc-1",
                    "--json"
                ])),
                Some(true)
            );
            assert_eq!(
                command_json_flag(&parse(&[
                    "clickhousectl",
                    "cloud",
                    "clickhouse",
                    "client",
                    "svc-1",
                    "--",
                    "--json"
                ])),
                Some(false)
            );
        }
        // Management commands expose their explicit JSON flag.
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "skills"])),
            Some(false)
        );
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "skills", "--json"])),
            Some(true)
        );
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "search", "ip"])),
            Some(false)
        );
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "search", "ip", "--json"])),
            Some(true)
        );
        // The update command never surfaces the notice.
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "update"])),
            None
        );
        // Nor does `completions`, which shell startup evaluates.
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "completions", "zsh"])),
            None
        );
        // Neither refreshes the update cache; every other command may.
        assert!(skips_update_check(&parse(&["clickhousectl", "update"])));
        assert!(skips_update_check(&parse(&[
            "clickhousectl",
            "completions",
            "zsh"
        ])));
        #[cfg(unix)]
        assert!(!skips_update_check(&parse(&[
            "clickhousectl",
            "local",
            "list"
        ])));
        // Telemetry inherits --json on its subcommands.
        #[cfg(feature = "telemetry")]
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "telemetry", "status"])),
            Some(false)
        );
        #[cfg(feature = "telemetry")]
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "telemetry", "status", "--json"])),
            Some(true)
        );
        #[cfg(feature = "feedback")]
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "feedback", "hi"])),
            Some(false)
        );
        #[cfg(feature = "feedback")]
        assert_eq!(
            command_json_flag(&parse(&["clickhousectl", "feedback", "--json", "hi"])),
            Some(true)
        );
    }

    #[test]
    fn resolve_json_flag_wins_and_env_only_disables_detection() {
        // An explicit --json always wins, whatever the env and detection say.
        for env in [None, Some("0"), Some("off"), Some("1")] {
            for detected in [false, true] {
                assert!(resolve_json(true, env, detected), "{env:?} {detected}");
            }
        }
        // Each off value, in any case, turns agent-detected JSON off.
        for off in ["0", "false", "FALSE", "no", "No", "off", "OFF"] {
            assert!(!resolve_json(false, Some(off), true), "{off}");
        }
        // Unset or any other value keeps detection.
        for env in [
            None,
            Some(""),
            Some("1"),
            Some("true"),
            Some("yes"),
            Some(" 0"),
        ] {
            assert!(resolve_json(false, env, true), "{env:?}");
            assert!(!resolve_json(false, env, false), "{env:?}");
        }
    }

    #[test]
    fn update_notice_suppressed_for_json_and_update() {
        // --json suppresses the notice so machine output stays clean,
        // regardless of agent detection.
        assert!(!should_show_update_notice(&parse(&[
            "clickhousectl",
            "cloud",
            "--json",
            "clickhouse",
            "list"
        ])));
        #[cfg(unix)]
        assert!(!should_show_update_notice(&parse(&[
            "clickhousectl",
            "local",
            "--json",
            "list"
        ])));
        // The update command never nags about itself.
        assert!(!should_show_update_notice(&parse(&[
            "clickhousectl",
            "update"
        ])));
    }
}
