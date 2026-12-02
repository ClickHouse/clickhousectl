#[cfg(feature = "experimental-access-negotiation")]
pub mod access;
pub mod activity;
pub mod api_keys;
pub mod auth;
pub mod backups;
pub mod cli;
pub mod clickpipe_endpoints;
pub mod clickpipes;
pub mod clickstack;
pub mod client;
pub(crate) mod config;
pub mod context;
pub mod credentials;
#[cfg(feature = "experimental-access-negotiation")]
pub(crate) mod grant;
pub mod organizations;
pub mod output;
pub(crate) mod permissions;
pub mod postgres;
pub mod query_api_endpoints;
pub(crate) mod saved_key;
pub mod saved_queries;
pub mod services;
mod shared;
pub mod types;
pub mod udfs;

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

/// Explain when a configured environment credential cannot participate in
/// authentication because a higher-precedence source won. Keep this notice on
/// stderr so it does not contaminate JSON output.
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
    // Local auth subcommands don't need a client; `whoami` takes the normal path.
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
        // Showing or clearing the pin is local; pinning resolves the org.
        CloudCommands::Use(use_args) if args.org_id.is_none() && args.org_name.is_none() => {
            return context::run_local(&use_args, json).map_err(cloud_error_to_top_level);
        }
        // Fail fast before credential resolution on platforms without a native
        // clickhouse client binary.
        #[cfg(not(unix))]
        CloudCommands::Service {
            command: ServiceCommands::Client(_),
        } => {
            return Err(services::service_client_unsupported());
        }
        // Access negotiation refreshes and uses only the OAuth user identity,
        // bypassing normal API-key precedence and the ordinary OAuth write gate.
        #[cfg(feature = "experimental-access-negotiation")]
        CloudCommands::Access { command, org } => {
            return access::run(
                command,
                args.url.as_deref(),
                org.or(args.org_id),
                args.org_name,
                args.debug,
                json,
            )
            .await
            .map_err(cloud_error_to_top_level);
        }
        command => command,
    };

    // Input files that decide whether the invocation is usable are read before
    // credentials, so their usage (exit 2) and I/O (exit 1) errors never turn
    // into an auth failure (#1456).
    if let CloudCommands::ClickPipe { command } = &mut command {
        command
            .prepare_create_before_credentials()
            .map_err(cloud_error_to_top_level)?;
    }

    // Explicit key flags select API-key auth (even an incomplete pair must fail
    // validation without touching OAuth). Otherwise refresh only when no higher
    // tier wins. Expired OAuth tokens resolve to None, so include that case;
    // ensure_fresh_tokens is a no-op when no tokens exist or they are still fresh.
    if args.api_key.is_none()
        && args.api_secret.is_none()
        && matches!(
            resolve_active_auth_source(None, None),
            None | Some(AuthSource::OAuthTokens)
        )
    {
        // A failed refresh keeps the saved login (#1224) and the resolver below
        // reports it as expired; returned errors are storage failures.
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
    .with_organization_id(args.org_id)
    .with_organization_name(args.org_name);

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

    if args.debug {
        print_client_diagnostics(&client);
    }

    // A saved key whose `cloud access request` grant has expired would only
    // earn a bare 401, and it outranks the OAuth login: stop before the call
    // and say how to replace or clear it.
    #[cfg(feature = "experimental-access-negotiation")]
    grant::refuse_expired_saved_key(client.auth_source())
        .await
        .map_err(cloud_error_to_top_level)?;

    // OAuth (Bearer) tokens are read-only. Block write commands early
    // to avoid fail loops where agents repeatedly hit 403 errors.
    if client.is_bearer_auth() && command.is_write_command() {
        #[cfg(feature = "experimental-access-negotiation")]
        return Err(Error::AuthRequired(oauth_write_refused(
            permissions::running_command(),
            credentials::no_key_search_dir().as_deref(),
        )));
        #[cfg(not(feature = "experimental-access-negotiation"))]
        const BASE: &str = "This command requires API key authentication. \
             OAuth (browser login) provides read-only access.\n\n\
             To authenticate with an API key:\n  \
             clickhousectl cloud auth login --api-key YOUR_KEY --api-secret YOUR_SECRET\n\n\
             Or set environment variables:\n  \
             export CLICKHOUSE_CLOUD_API_KEY=your-key\n  \
             export CLICKHOUSE_CLOUD_API_SECRET=your-secret\n\n\
             Learn how to create API keys:\n  \
             https://clickhouse.com/docs/cloud/manage/openapi?referrer=clickhousectl";
        // The scoped-access flow exists only when compiled with the
        // `experimental-access-negotiation` feature, so a default binary must
        // not advertise commands it does not carry.
        #[cfg(not(feature = "experimental-access-negotiation"))]
        return Err(Error::AuthRequired(BASE.to_string()));
    }

    // `clickhouse client` ends in an `exec()` of the local client, and its
    // failures before that are local ones (no installed build, too old), so it
    // returns the top-level error itself.
    #[cfg(unix)]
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
            // A bare `FORBIDDEN` under an API key names no permission: say what
            // the running command declares and what the saved grant lacks.
            #[cfg(feature = "experimental-access-negotiation")]
            let error = grant::explain_forbidden(&client, error);
            // A bare 401 under the saved key hides that it outranks the OAuth
            // login: name the file and how to replace or clear it.
            let error = saved_key::explain_unauthorized(&client, error).await;
            Err(cloud_error_to_top_level(error))
        }
    }
}

/// The OAuth write block: what the running command (`path`, without the
/// `cloud ` prefix) declares it needs, where no key was found (`searched`,
/// from [`credentials::no_key_search_dir`]; `None` names no directory), and
/// how to get a key that has it.
#[cfg(feature = "experimental-access-negotiation")]
fn oauth_write_refused(path: Option<&str>, searched: Option<&str>) -> String {
    let mut message = String::from("Write refused: the OAuth login is read-only.");
    if let Some(path) = path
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
    message.push_str(
        "\n  Get a key (user approves in browser):\n    clickhousectl cloud access roles\n    ",
    );
    message.push_str(grant::ACCESS_REQUEST);
    message
}

fn print_client_diagnostics(client: &CloudClient) {
    eprintln!("[debug] auth source: {}", client.auth_source().describe());
    eprintln!("[debug] api url: {}", client.base_url());
}

fn cloud_error_to_top_level(e: CloudError) -> Error {
    match (e.kind, e.details) {
        // Auth failures own the exit code (4) and have their own remediation
        // text, so a structured detail never displaces them.
        (CloudErrorKind::Auth, _) => Error::AuthRequired(e.message),
        // Input-dependent validation keeps clap's usage format and exit 2,
        // even when the invalid value could only be found after parsing.
        (CloudErrorKind::Usage, _) => {
            Error::usage(clap::error::ErrorKind::ValueValidation, e.message)
        }
        // A structured detail replaces the prose *only* in JSON mode; its
        // `message` is the same text, so human output is unchanged (#644).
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
        CloudCommands::Auth { command } => auth::run_with_client(client, command, json).await,
        CloudCommands::Use(args) => context::run(client, args, json).await,
        #[cfg(feature = "experimental-access-negotiation")]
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

        // Each notice names exactly the variables that are set, and --debug.
        for (key, secret) in [(true, true), (true, false), (false, true)] {
            let text = notice(AuthSource::CredentialsFile, key, secret);
            assert!(text.starts_with("note: "), "{text}");
            assert_eq!(text.contains(KEY), key, "{text}");
            assert_eq!(text.contains(SECRET), secret, "{text}");
            assert!(text.contains("--debug"), "{text}");
        }
        // The winning source is named, so the two winners read differently.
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
        // Rendered like clap's own errors, so the next stderr line starts fresh.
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

    /// A structured detail travels to the top level, where JSON mode emits
    /// it; human mode keeps rendering the same message (#644).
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
        // Human output is unchanged, and the exit code is the ordinary 1.
        assert_eq!(error.to_string(), "timed out");
        assert_eq!(error.exit_code(), 1);
    }

    /// An auth failure owns exit code 4 and its own remediation, so a detail
    /// never displaces it.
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

    #[cfg(feature = "experimental-access-negotiation")]
    #[test]
    fn oauth_write_block_names_the_declared_needs_and_the_access_commands() {
        let message = oauth_write_refused(Some("clickhouse update"), Some("/work/dir"));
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
        // Conditional needs follow in the help's `(<condition>): <permission>` style.
        assert!(
            lines[1].contains("(Removing IPs/endpoints/tags): control-plane:service:view"),
            "{message}"
        );
        assert!(message.contains("    clickhousectl cloud access roles\n"));
        assert!(message.contains(
            "    clickhousectl cloud access request --perms role:<UUID> --purpose \"<what, why; max 200 chars>\""
        ));
        assert!(!message.contains("--api-secret"), "{message}");
        // No declaration (or an unknown command): no `needs:` line.
        for path in [None, Some("no such command")] {
            let message = oauth_write_refused(path, Some("/work/dir"));
            assert!(!message.contains("needs:"), "{message}");
            assert!(message.contains("cloud access request"));
        }
        // A command that declares no named permission has no `needs:` line.
        assert!(!oauth_write_refused(Some("clickhouse list"), None).contains("needs:"));
    }

    #[cfg(feature = "experimental-access-negotiation")]
    #[test]
    fn oauth_write_block_names_the_directory_only_when_no_project_was_found() {
        // No needs line: the directory line follows the header directly.
        assert_eq!(
            oauth_write_refused(None, Some("this directory")),
            "Write refused: the OAuth login is read-only.\n  \
             No API key in this directory or above. A key you already requested is active only \
             in its project: cd there and rerun.\n  \
             Get a key (user approves in browser):\n    \
             clickhousectl cloud access roles\n    \
             clickhousectl cloud access request --perms role:<UUID> --purpose \"<what, why; max 200 chars>\""
        );
        // A found or named project: no directory line at all.
        let message = oauth_write_refused(Some("clickhouse update"), None);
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

    #[cfg(not(unix))]
    #[tokio::test]
    async fn service_client_fails_fast_as_unsupported_platform_without_credentials() {
        use clap::Parser;
        let cli = crate::cli::Cli::try_parse_from([
            "clickhousectl",
            "cloud",
            "clickhouse",
            "client",
            "svc-1",
        ])
        .unwrap();
        let crate::cli::Commands::Cloud(args) = cli.command else {
            panic!("expected cloud command");
        };
        let error = run(*args, true).await.unwrap_err();
        assert_eq!(error.exit_code(), 1);
        let Error::CloudDetailed(detail) = &error else {
            panic!("expected CloudDetailed, got {error:?}");
        };
        assert_eq!(detail.code, CloudErrorCode::UnsupportedPlatform);
        assert!(
            detail
                .message
                .contains("clickhousectl cloud clickhouse query")
        );
    }
}
