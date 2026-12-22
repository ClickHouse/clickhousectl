pub mod access;
pub mod activity;
pub mod api_keys;
pub mod auth;
pub mod backups;
#[cfg(feature = "experimental-claimable")]
pub mod claim;
pub mod cli;
pub mod clickpipe_endpoints;
pub mod clickpipes;
pub mod clickstack;
pub mod client;
pub(crate) mod config;
pub mod context;
pub mod credentials;
pub(crate) mod grant;
#[cfg(feature = "experimental-claimable")]
pub mod init;
pub mod organizations;
pub mod output;
pub mod pagination;
pub(crate) mod permissions;
pub mod postgres;
pub mod query_api_endpoints;
pub(crate) mod saved_key;
pub mod saved_queries;
pub(crate) mod selectors;
pub mod services;
mod shared;
pub mod types;
pub mod udfs;
mod wait;

#[cfg(test)]
mod types_test;

use client::stored_api_url_notice;
pub use client::{
    AuthSource, CloudClient, CloudError, CloudErrorKind, EnvCredPresence, dotenv_env_provenance,
    env_cred_presence, resolve_active_auth_source,
};

use crate::error::{Error, Result};
use cli::{CloudArgs, CloudCommands, ServiceCommands};
use output::{CloudErrorCode, CloudErrorDetail};

fn ignored_env_credentials_notice(
    active: AuthSource,
    env_creds: EnvCredPresence,
) -> Option<String> {
    let configured = match (env_creds.key, env_creds.secret) {
        (true, true) => {
            "CLICKHOUSE_CLOUD_API_KEY and CLICKHOUSE_CLOUD_API_SECRET are set but ignored"
        }
        (true, false) => "CLICKHOUSE_CLOUD_API_KEY is set but ignored",
        (false, true) => "CLICKHOUSE_CLOUD_API_SECRET is set but ignored",
        (false, false) => return None,
    };
    let winner = match active {
        AuthSource::CliFlags => "CLI flags",
        AuthSource::CredentialsFile => "credentials file",
        AuthSource::EnvVars | AuthSource::OAuthTokens => return None,
    };

    Some(format!("note: {configured}; using {winner} — see --debug"))
}

pub async fn run(args: CloudArgs, json: bool) -> Result<()> {
    // `trial` manages claimable trial orgs (`start` is unauthenticated; `status`
    // and `claim` authenticate only with the project's saved key), so skip the
    // precedence ladder, OAuth refresh, trial notice, and OAuth write gate.
    #[cfg(feature = "experimental-claimable")]
    if let CloudCommands::Trial(trial_args) = args.command {
        return match trial_args.command {
            cli::TrialCommands::Start(init_args) => {
                init::run(init_args, args.url.as_deref(), args.debug, json).await
            }
            cli::TrialCommands::Status(_) => {
                claim::run_status(args.url.as_deref(), args.debug, json).await
            }
            cli::TrialCommands::Claim(claim_args) => {
                claim::run_claim(claim_args, args.url.as_deref(), args.debug, json).await
            }
        }
        .map_err(cloud_error_to_top_level);
    }

    let mut command = match args.command {
        CloudCommands::Auth { command } if !command.needs_client() => {
            return auth::run(
                command,
                args.api_key.as_deref(),
                args.api_secret.as_deref(),
                args.url.as_deref(),
                args.debug,
                json,
            )
            .await;
        }
        // Showing or clearing pins is local; pinning resolves what it pins.
        CloudCommands::Use(use_args) if args.org.is_none() && use_args.pins_no_service() => {
            return context::run_local(&use_args, json).map_err(cloud_error_to_top_level);
        }
        // Access negotiation refreshes and uses only the OAuth user identity,
        // bypassing normal API-key precedence and the ordinary OAuth write gate.
        CloudCommands::Access { command } => {
            return access::run(command, args.url.as_deref(), args.org, args.debug, json)
                .await
                .map_err(cloud_error_to_top_level);
        }
        command => command,
    };

    // Read invocation-defining input files before resolving credentials so usage
    // (exit 2) and I/O (exit 1) errors are not masked by missing auth.
    if let CloudCommands::ClickPipe { command } = &mut command {
        command
            .prepare_create_before_credentials()
            .map_err(cloud_error_to_top_level)?;
    }

    // Skip OAuth refresh when explicit key flags are given (even an incomplete
    // pair) or a higher-precedence credential tier wins. Include `None` because
    // expired OAuth tokens resolve to `None` before refresh.
    if args.api_key.is_none()
        && args.api_secret.is_none()
        && matches!(
            resolve_active_auth_source(None, None),
            None | Some(AuthSource::OAuthTokens)
        )
    {
        // Refresh failures return Ok and leave the expired login for CloudClient::new
        // to report; Err here indicates a local token-storage failure.
        auth::ensure_fresh_tokens(json)
            .await
            .map_err(cloud_error_to_top_level)?;
    }

    let client = CloudClient::new(
        args.api_key.as_deref(),
        args.api_secret.as_deref(),
        args.url.as_deref(),
    )
    .map_err(cloud_error_to_top_level)?
    .with_org(args.org);

    if !json
        && let Some(notice) =
            ignored_env_credentials_notice(client.auth_source(), env_cred_presence())
    {
        eprintln!("{notice}");
    }
    if !json
        && let Some(notice) =
            stored_api_url_notice(client.auth_source(), args.url.as_deref(), client.base_url())
    {
        eprintln!("{notice}");
    }

    #[cfg(feature = "experimental-claimable")]
    if let Some((_, expires_at)) = credentials::active_unclaimed_trial(client.auth_source()) {
        eprintln!(
            "{}",
            unclaimed_trial_notice(expires_at, jiff::Timestamp::now())
        );
    }

    if args.debug {
        print_client_diagnostics(&client);
    }

    grant::refuse_expired_saved_key(client.auth_source())
        .await
        .map_err(cloud_error_to_top_level)?;

    // OAuth bearer tokens are read-only, and some APIs take only API keys; refuse both
    // before making API calls.
    if client.is_bearer_auth() {
        let refusal = if command.is_write_command() {
            Some(OAUTH_WRITE_REFUSED)
        } else if command.is_api_key_only() {
            Some(OAUTH_API_KEY_ONLY_REFUSED)
        } else {
            None
        };
        if let Some(refusal) = refusal {
            return Err(Error::AuthRequired(oauth_refused(
                refusal,
                permissions::running_command(),
                credentials::no_key_search_dir().as_deref(),
            )));
        }
    }

    // `clickhouse client` execs the local binary and returns top-level local
    // errors directly instead of going through `CloudError`.
    if let CloudCommands::Service {
        command: ServiceCommands::Client(args),
    } = command
    {
        return services::service_client(&client, args).await;
    }

    match dispatch(&client, command, json).await {
        Ok(()) => Ok(()),
        Err(error) => {
            let error = client.explain_pinned_org_error(error).await;
            let error = grant::explain_forbidden(&client, error);
            let error = saved_key::explain_unauthorized(&client, error).await;
            Err(cloud_error_to_top_level(error))
        }
    }
}

const OAUTH_WRITE_REFUSED: &str = "Write refused: the OAuth login is read-only.";
const OAUTH_API_KEY_ONLY_REFUSED: &str =
    "Refused: this command needs an API key; its API does not accept the OAuth login.";

fn oauth_refused(refusal: &str, path: Option<&str>, searched: Option<&str>) -> String {
    let mut message = String::from(refusal);
    let known_path = path.filter(|path| permissions::declared_needs(path).is_some());
    if let Some(path) = known_path
        && let Some(needs) = permissions::declared_needs(path)
        && !needs.is_empty()
    {
        message.push_str(&format!("\n  `cloud {path}` needs: {}", needs.render()));
    }
    if let Some(dir) = searched {
        message.push_str(&format!(
            "\n  No API key in {dir} or above. A key you already requested is active only in \
             its project: cd there and rerun."
        ));
    }
    let plan_cmd = match known_path {
        Some(path) => format!(
            "clickhousectl cloud access plan --for \"{path}\"  # repeat --for for other commands in the task"
        ),
        None => "clickhousectl cloud access plan --for \"<command>\"".to_string(),
    };
    message.push_str(&format!(
        "\n  Get a key (user approves in browser):\n    {plan_cmd}\n    "
    ));
    message.push_str(grant::ACCESS_REQUEST);
    message
}

#[cfg(feature = "experimental-claimable")]
fn unclaimed_trial_notice(expires_at: jiff::Timestamp, now: jiff::Timestamp) -> String {
    if expires_at <= now {
        format!(
            "WARNING: unclaimed trial organization expired at {expires_at:.0} — this organization \
             and its services may be deleted. Run `clickhousectl cloud trial claim` or start a \
             new trial in another directory with `clickhousectl cloud trial start`."
        )
    } else {
        let remaining = credentials::trial_remaining(expires_at, now);
        if remaining.expiring_soon() {
            format!(
                "WARNING: unclaimed trial organization expires in {} ({expires_at:.0}) — this \
                 organization, its services, and all data will be permanently deleted unless \
                 claimed. Run `clickhousectl cloud trial claim` (user opens browser) to keep it, \
                 lift restrictions, and unlock $300 in credits.",
                remaining.human
            )
        } else {
            format!(
                "Note: using an unclaimed trial organization ({} left, expires {expires_at:.0}). \
                 Run `clickhousectl cloud trial claim` (user opens browser) to claim it, lift \
                 restrictions, and unlock $300 in credits.",
                remaining.human
            )
        }
    }
}

fn print_client_diagnostics(client: &CloudClient) {
    eprintln!("[debug] auth source: {}", client.auth_source().describe());
    eprintln!("[debug] api url: {}", client.base_url());
}

fn cloud_error_to_top_level(e: CloudError) -> Error {
    match (e.kind, e.details) {
        // Auth owns exit code 4 and its remediation text; never displaced by details.
        (CloudErrorKind::Auth, _) => Error::AuthRequired(e.message),
        // Post-parse validation still maps to clap usage errors (exit 2).
        (CloudErrorKind::Usage, _) => {
            Error::usage(clap::error::ErrorKind::ValueValidation, e.message)
        }
        (CloudErrorKind::Generic, Some(details)) => Error::CloudDetailed(details),
        (CloudErrorKind::Generic, None) => {
            let code = CloudErrorCode::from_failure(
                e.failure
                    .map_or(crate::failure::FailureKind::Other, |failure| failure.kind),
            );
            Error::CloudDetailed(Box::new(CloudErrorDetail::new(code, e.message)))
        }
    }
}

async fn dispatch(client: &CloudClient, command: CloudCommands, json: bool) -> client::Result<()> {
    match command {
        #[cfg(feature = "experimental-claimable")]
        CloudCommands::Trial(_) => unreachable!("`cloud trial` returns before client construction"),
        CloudCommands::Auth { command } => auth::run_with_client(client, command, json).await,
        CloudCommands::Use(args) => context::run(client, args, json).await,
        CloudCommands::Access { .. } => unreachable!("handled above"),
        CloudCommands::Org { command } => organizations::run_org(client, command, json).await,
        CloudCommands::Service { command } => services::run(client, command, json).await,
        CloudCommands::Member { command } => organizations::run_member(client, command, json).await,
        CloudCommands::Invitation { command } => {
            organizations::run_invitation(client, command, json).await
        }
        CloudCommands::Key { command } => api_keys::run(client, command, json).await,
        CloudCommands::Udf(args) => udfs::run(client, args, json).await,
        CloudCommands::QueryApiEndpoint(args) => query_api_endpoints::run(client, args, json).await,
        CloudCommands::SavedQuery(args) => saved_queries::run(client, args, json).await,
        CloudCommands::Activity { command } => activity::run(client, command, json).await,
        CloudCommands::Backup { command } => backups::run(client, command, json).await,
        CloudCommands::Postgres { command } => postgres::run(client, command, json).await,
        CloudCommands::ClickPipe { command } => clickpipes::run(client, *command, json).await,
        CloudCommands::ClickStack { command } => clickstack::run(client, command, json).await,
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::*;

    #[test]
    fn ignored_env_notice_names_the_overridden_variables_and_winner() {
        const KEY: &str = "CLICKHOUSE_CLOUD_API_KEY";
        const SECRET: &str = "CLICKHOUSE_CLOUD_API_SECRET";
        let notice = |active, key, secret| {
            ignored_env_credentials_notice(active, EnvCredPresence { key, secret }).unwrap()
        };

        for (key, secret) in [(true, true), (true, false), (false, true)] {
            let text = notice(AuthSource::CredentialsFile, key, secret);
            assert!(text.starts_with("note: "), "{text}");
            assert_eq!(text.contains(KEY), key, "{text}");
            assert_eq!(text.contains(SECRET), secret, "{text}");
            assert!(text.contains("--debug"), "{text}");
        }
        assert_ne!(
            notice(AuthSource::CredentialsFile, true, true),
            notice(AuthSource::CliFlags, true, true)
        );
    }

    #[test]
    fn ignored_env_notice_is_absent_when_env_wins_or_is_unset() {
        assert!(
            ignored_env_credentials_notice(
                AuthSource::EnvVars,
                EnvCredPresence {
                    key: true,
                    secret: true,
                },
            )
            .is_none()
        );
        assert!(
            ignored_env_credentials_notice(
                AuthSource::CredentialsFile,
                EnvCredPresence {
                    key: false,
                    secret: false,
                },
            )
            .is_none()
        );
    }

    #[test]
    fn cloud_error_kind_routes_to_top_level() {
        let auth = cloud_error_to_top_level(CloudError::auth("nope"));
        assert!(matches!(&auth, Error::AuthRequired(message) if message == "nope"));
        assert_eq!(auth.exit_code(), 4);

        let usage = cloud_error_to_top_level(CloudError::usage("invalid input"));
        assert!(
            matches!(&usage, Error::Usage(error) if error.kind() == clap::error::ErrorKind::ValueValidation)
        );
        assert_eq!(usage.exit_code(), 2);
        assert!(usage.to_string().ends_with('\n'), "{usage:?}");

        let generic = cloud_error_to_top_level(CloudError::new("boom"));
        assert!(
            matches!(&generic, Error::CloudDetailed(detail) if detail.message == "boom" && detail.code == CloudErrorCode::Other)
        );
        assert_eq!(generic.exit_code(), 1);
        assert_eq!(CloudError::new("x").kind, CloudErrorKind::Generic);
    }

    #[test]
    fn cloud_error_fallback_codes_preserve_typed_failure_classification() {
        use crate::failure::{ApiFailure, FailureKind};
        for kind in [
            FailureKind::Io,
            FailureKind::Transport,
            FailureKind::Http4xx,
            FailureKind::Http5xx,
            FailureKind::SqlError,
            FailureKind::ServiceStopped,
            FailureKind::Timeout,
            FailureKind::RateLimited,
            FailureKind::Other,
        ] {
            let error = cloud_error_to_top_level(
                CloudError::new("same text for every kind").with_failure(ApiFailure::new(kind)),
            );
            let Error::CloudDetailed(detail) = &error else {
                panic!("expected structured error: {error:?}");
            };
            assert_eq!(serde_json::to_value(detail.code).unwrap(), kind.as_str());
            assert_eq!(error.to_string(), "same text for every kind");
            assert_eq!(error.exit_code(), 1);
        }
    }

    #[test]
    fn cloud_error_details_reach_the_top_level_error() {
        let detail = crate::cloud::output::CloudErrorDetail {
            code: crate::cloud::output::CloudErrorCode::QueryTimeout,
            message: "timed out".into(),
            host: Some("demo.clickhouse.cloud".into()),
            port: Some(9440),
            command: Some("clickhouse client".into()),
            api_key_id: None,
        };
        let error = cloud_error_to_top_level(CloudError::new("timed out").with_details(detail));
        match &error {
            Error::CloudDetailed(details) => {
                assert_eq!(
                    details.code,
                    crate::cloud::output::CloudErrorCode::QueryTimeout
                );
                assert_eq!(details.host.as_deref(), Some("demo.clickhouse.cloud"));
            }
            other => panic!("expected CloudDetailed, got {other:?}"),
        }
        assert_eq!(error.to_string(), "timed out");
        assert_eq!(error.exit_code(), 1);
    }

    #[test]
    fn auth_errors_are_not_displaced_by_details() {
        let detail = crate::cloud::output::CloudErrorDetail {
            code: crate::cloud::output::CloudErrorCode::QueryTimeout,
            message: "nope".into(),
            host: None,
            port: None,
            command: None,
            api_key_id: None,
        };
        let error = cloud_error_to_top_level(CloudError::auth("nope").with_details(detail));
        assert!(matches!(&error, Error::AuthRequired(message) if message == "nope"));
        assert_eq!(error.exit_code(), 4);
    }

    #[test]
    fn oauth_write_block_names_the_declared_needs_and_the_access_commands() {
        let message = oauth_refused(
            OAUTH_WRITE_REFUSED,
            Some("clickhouse update"),
            Some("/work/dir"),
        );
        let lines: Vec<_> = message.lines().collect();
        assert_eq!(lines[0], "Write refused: the OAuth login is read-only.");
        assert_eq!(
            lines[2],
            "  No API key in /work/dir or above. A key you already requested is active only in \
             its project: cd there and rerun."
        );
        assert_eq!(lines[3], "  Get a key (user approves in browser):");
        assert!(
            lines[1].starts_with("  `cloud clickhouse update` needs: control-plane:service:manage"),
            "{message}"
        );
        assert!(
            lines[1].contains("(Removing IPs/endpoints/tags): control-plane:service:view"),
            "{message}"
        );
        assert!(message.contains(
            "    clickhousectl cloud access plan --for \"clickhouse update\"  # repeat --for for other commands in the task\n"
        ));
        assert!(message.contains(
            "    clickhousectl cloud access request --perms role:<UUID> --purpose \"<what, why; max 200 chars>\""
        ));
        assert!(!message.contains("--api-secret"), "{message}");
        for path in [None, Some("no such command")] {
            let message = oauth_refused(OAUTH_WRITE_REFUSED, path, Some("/work/dir"));
            assert!(!message.contains("needs:"), "{message}");
            assert!(message.contains("cloud access plan --for \"<command>\""));
            assert!(message.contains("cloud access request"));
        }
        assert!(
            !oauth_refused(OAUTH_WRITE_REFUSED, Some("clickhouse list"), None).contains("needs:")
        );
    }

    #[test]
    fn oauth_api_key_only_block_names_the_declared_needs_and_the_access_commands() {
        let message = oauth_refused(
            OAUTH_API_KEY_ONLY_REFUSED,
            Some("clickstack source list"),
            None,
        );
        assert!(!message.contains(OAUTH_WRITE_REFUSED), "{message}");
        assert!(
            message.contains(
                "`cloud clickstack source list` needs: control-plane:service:manage-clickstack-api"
            ),
            "{message}"
        );
        assert!(message.contains(grant::ACCESS_REQUEST), "{message}");
    }

    #[test]
    fn oauth_write_block_names_the_directory_only_when_no_project_was_found() {
        assert_eq!(
            oauth_refused(OAUTH_WRITE_REFUSED, None, Some("this directory")),
            "Write refused: the OAuth login is read-only.\n  \
             No API key in this directory or above. A key you already requested is active only \
             in its project: cd there and rerun.\n  \
             Get a key (user approves in browser):\n    \
             clickhousectl cloud access plan --for \"<command>\"\n    \
             clickhousectl cloud access request --perms role:<UUID> --purpose \"<what, why; max 200 chars>\""
        );
        let message = oauth_refused(OAUTH_WRITE_REFUSED, Some("clickhouse update"), None);
        assert!(!message.contains("No API key"), "{message}");
        let lines: Vec<_> = message.lines().collect();
        assert_eq!(lines[2], "  Get a key (user approves in browser):");
    }

    #[test]
    fn concrete_cloud_error_preserves_auth_kind() {
        assert!(matches!(
            cloud_error_to_top_level(CloudError::auth("nope")),
            Error::AuthRequired(_)
        ));
    }

    #[cfg(feature = "experimental-claimable")]
    #[test]
    fn unclaimed_trial_notice_formats_note_urgent_warning_and_expired_single_line() {
        let now: jiff::Timestamp = "2026-12-15T12:00:00Z".parse().unwrap();
        let future: jiff::Timestamp = "2026-12-17T11:12:00.762843173Z".parse().unwrap();
        let active = unclaimed_trial_notice(future, now);
        assert!(!active.contains('\n'), "{active}");
        assert!(
            active.starts_with("Note: using an unclaimed trial organization (47h 12m left, expires 2026-12-17T11:12:00Z)."),
            "{active}"
        );
        assert!(
            active.contains("clickhousectl cloud trial claim"),
            "{active}"
        );
        assert!(active.contains("$300"), "{active}");

        let soon: jiff::Timestamp = "2026-12-15T12:41:00.999999999Z".parse().unwrap();
        let urgent = unclaimed_trial_notice(soon, now);
        assert!(!urgent.contains('\n'), "{urgent}");
        assert!(
            urgent.starts_with(
                "WARNING: unclaimed trial organization expires in 41m (2026-12-15T12:41:00Z)"
            ),
            "{urgent}"
        );
        assert!(urgent.contains("permanently deleted"), "{urgent}");
        assert!(
            urgent.contains("clickhousectl cloud trial claim"),
            "{urgent}"
        );

        let past: jiff::Timestamp = "2026-12-15T11:00:00.123456789Z".parse().unwrap();
        let expired = unclaimed_trial_notice(past, now);
        assert!(!expired.contains('\n'), "{expired}");
        assert!(
            expired.starts_with(
                "WARNING: unclaimed trial organization expired at 2026-12-15T11:00:00Z"
            ),
            "{expired}"
        );
        assert!(
            expired.contains("clickhousectl cloud trial claim"),
            "{expired}"
        );
        assert!(
            expired.contains("clickhousectl cloud trial start"),
            "{expired}"
        );
    }
}
