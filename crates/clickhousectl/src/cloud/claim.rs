//! Handler for `cloud claim` — starts a claim of the organisation `cloud init`
//! created for this project.
//!
//! The command authenticates only with the project's saved credentials file:
//! connection flags are rejected and environment credentials are never read.
//! It makes one `POST`, prints the one-time claim link and returns without
//! waiting. The claim link is never saved and the key secret never appears on
//! stdout, stderr or `--debug`.

use super::permissions::Declaration as Permission;
use crate::cloud::cli::NoCloudConnectionArgs;
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::credentials::{self, Credentials};
use crate::cloud::output::{CloudErrorCode, CloudErrorDetail};
use clap::Args;
use clickhouse_cloud_api::meta::operations as op;
use clickhouse_cloud_api::models::{Claim, ClaimPostRequest};
use serde::Serialize;

pub(super) const PERMISSIONS: &[Permission] = &[Permission::api("claim", &[&op::CLAIM_CREATE])
    .unscoped()
    .authorization("The API key `cloud init` saved for this project.")];

#[derive(Args, Debug)]
pub struct ClaimArgs {
    /// Print the claim link without opening a browser
    #[arg(long)]
    pub no_browser: bool,

    // Hidden twins of the global --org-id/--org-name/--api-key/--api-secret: they keep
    // those flags out of `claim --help`; `no_connection_flag_conflict` rejects them.
    #[command(flatten)]
    pub no_connection: NoCloudConnectionArgs,
}

/// Run `cloud claim`. `--debug` prints only the API URL.
pub async fn run(args: ClaimArgs, url: Option<&str>, debug: bool, json: bool) -> CloudResult<()> {
    // Preflight outside the lock: taking the lock creates `.clickhouse/`,
    // which would make a directory with nothing to claim a project root.
    claimable_credentials(&credentials::try_load_credentials()?)?;

    // Held from the read through the POST and the save, so a concurrent
    // credential write cannot interleave with the expiry update.
    let _lock = credentials::lock_credentials_mutation()?;
    let saved = credentials::try_load_credentials()?;
    let (creds, organization_id) = claimable_credentials(&saved)?;
    let client = CloudClient::for_saved_credentials(creds, url)?;
    if debug {
        eprintln!("[debug] api url: {}", client.base_url());
    }

    let claim = match client.claim_create(organization_id).await {
        Ok(claim) => claim,
        // The API answers the same 409 for a claimed and for an expired
        // organisation; the saved expiry tells them apart. The file is left
        // as it is either way: the local clock can be behind the server's, so
        // the 409 does not prove a claim. Only `claim status` seeing `claimed`
        // removes the expiry.
        Err(error) if has_code(&error, CloudErrorCode::AlreadyClaimed) => {
            if conflict_is_expiry(creds.expires_at, jiff::Timestamp::now()) {
                return Err(claim_expired(error, organization_id));
            }
            return Err(error);
        }
        Err(error) => return Err(error),
    };
    let claim_url = claim
        .claim_url
        .ok_or_else(|| CloudError::new("claim response missing claimUrl"))?;
    if claim.expires_at.is_some() {
        credentials::update_claimable_expiry(claim.expires_at)?;
    }

    let browser_opened = {
        use std::io::IsTerminal;
        should_open_browser(
            args.no_browser,
            std::io::stdin().is_terminal(),
            std::io::stdout().is_terminal(),
        ) && open::that(&claim_url).is_ok()
    };
    let report = ClaimReport {
        organization_id,
        claim_url: &claim_url,
        expires_at: claim.expires_at.map(|expires_at| expires_at.to_string()),
        browser_opened,
    };
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        crate::cloud::output::print_human(&report)?;
        eprintln!(
            "\nOpen the claim URL to claim the organization; it replaces any earlier link.\n\
             Check the claim with `clickhousectl cloud claim status`."
        );
    }
    Ok(())
}

/// What `cloud claim` reports. The claim URL is shown but never saved.
#[derive(Debug, Serialize)]
struct ClaimReport<'a> {
    organization_id: &'a str,
    claim_url: &'a str,
    expires_at: Option<String>,
    browser_opened: bool,
}

/// The saved credentials and organisation a claim is made for. The project
/// credentials file is the only source: it must hold the key pair and the
/// `organization_id` that `cloud init` saved.
fn claimable_credentials(creds: &Option<Credentials>) -> CloudResult<(&Credentials, &str)> {
    let Some(creds) = creds else {
        return Err(not_claimable(
            "no credentials are saved for this project; run `clickhousectl cloud init` \
             to create a claimable organization"
                .into(),
        ));
    };
    let organization_id = creds
        .api_credentials()
        .and(creds.organization_id.as_deref())
        .filter(|organization_id| !organization_id.is_empty())
        .ok_or_else(|| {
            not_claimable(
                "this project's credentials do not belong to a claimable organization; \
                 only the organization `clickhousectl cloud init` created can be claimed"
                    .into(),
            )
        })?;
    Ok((creds, organization_id))
}

/// Whether to open the claim link in a browser: only for a person at a
/// terminal (stdin and stdout both), never when `--no-browser` is passed.
fn should_open_browser(
    no_browser: bool,
    stdin_is_terminal: bool,
    stdout_is_terminal: bool,
) -> bool {
    !no_browser && stdin_is_terminal && stdout_is_terminal
}

fn has_code(error: &CloudError, code: CloudErrorCode) -> bool {
    error
        .details
        .as_ref()
        .is_some_and(|details| details.code == code)
}

/// Whether a 409 from `claim_create` means the organisation has expired
/// rather than been claimed: the saved expiry is not after `now`. The API
/// refuses a claim once `expiresAt <= now`. With no saved expiry, the 409
/// reads as claimed.
fn conflict_is_expiry(saved_expires_at: Option<jiff::Timestamp>, now: jiff::Timestamp) -> bool {
    saved_expires_at.is_some_and(|expires_at| expires_at <= now)
}

/// Rewrite the 409 of an expired organisation as `claim_expired`, keeping
/// the conversion's failure classification. `cloud init` refuses to run in
/// a project that holds a key, so it points to another directory.
fn claim_expired(converted: CloudError, organization_id: &str) -> CloudError {
    let message = format!(
        "organization {organization_id} has expired and will be deleted; no claim link was \
         created. To create a new claimable organization, run `clickhousectl cloud init` in \
         another project directory"
    );
    CloudError {
        message: message.clone(),
        ..converted
    }
    .with_details(CloudErrorDetail::new(CloudErrorCode::ClaimExpired, message))
}

fn not_claimable(message: String) -> CloudError {
    CloudError::new(message.clone())
        .with_details(CloudErrorDetail::new(CloudErrorCode::NotClaimable, message))
}

impl CloudClient {
    async fn claim_create(&self, organization_id: &str) -> CloudResult<Claim> {
        let response = self
            .api()
            .claim_create(organization_id, &ClaimPostRequest::default())
            .await
            .map_err(|error| self.convert_claim_create_error(error, organization_id))?;
        Self::unwrap_response(response)
    }

    /// 403 → `not_claimable`, 409 → `already_claimed`; anything else, a 401
    /// included, keeps the organization-scoped conversion. The rewritten
    /// errors keep the conversion's failure classification, and their messages
    /// are fixed text: the response body is not repeated.
    fn convert_claim_create_error(
        &self,
        error: clickhouse_cloud_api::Error,
        organization_id: &str,
    ) -> CloudError {
        let status = match &error {
            clickhouse_cloud_api::Error::Api { status, .. } => Some(*status),
            _ => None,
        };
        let converted = self.convert_error_for_organization(error, organization_id);
        let (code, message) = match status {
            Some(403) => (
                CloudErrorCode::NotClaimable,
                format!(
                    "organization {organization_id} cannot be claimed with this project's API key"
                ),
            ),
            Some(409) => (
                CloudErrorCode::AlreadyClaimed,
                format!(
                    "organization {organization_id} is already claimed; no claim link was created"
                ),
            ),
            _ => return converted,
        };
        CloudError {
            message: message.clone(),
            ..converted
        }
        .with_details(CloudErrorDetail::new(code, message))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::client::CloudErrorKind;
    use crate::failure::FailureKind;
    use clap::{CommandFactory, Parser};

    fn claim_args(argv: &[&str]) -> (bool, ClaimArgs) {
        let mut full = vec!["chctl", "cloud", "claim"];
        full.extend_from_slice(argv);
        let Commands::Cloud(cloud) = Cli::try_parse_from(full).unwrap().command else {
            panic!("cloud")
        };
        let write = cloud.command.is_write_command();
        let crate::cloud::cli::CloudCommands::Claim(args) = cloud.command else {
            panic!("claim")
        };
        (write, args)
    }

    #[test]
    fn claim_parses_no_browser_and_is_a_write() {
        let (write, args) = claim_args(&[]);
        assert!(write);
        assert!(!args.no_browser);
        let (_, args) = claim_args(&["--no-browser"]);
        assert!(args.no_browser);
    }

    #[test]
    fn claim_hides_connection_flags_and_keeps_connection_free_globals() {
        let mut command = Cli::command();
        command.build();
        let claim = command
            .find_subcommand("cloud")
            .and_then(|cloud| cloud.find_subcommand("claim"))
            .unwrap();
        for id in ["api_key", "api_secret", "org_id", "org_name"] {
            let arg = claim
                .get_arguments()
                .find(|arg| arg.get_id() == id)
                .unwrap();
            assert!(arg.is_hide_set() && !arg.is_global_set(), "{id}");
        }
        for id in ["url", "json", "debug"] {
            let arg = claim
                .get_arguments()
                .find(|arg| arg.get_id() == id)
                .unwrap();
            assert!(arg.is_global_set(), "{id}");
        }
    }

    fn creds(key: bool, organization_id: Option<&str>) -> Option<Credentials> {
        Some(Credentials {
            api_key: key.then(|| "key-id".to_string()),
            api_secret: Some("key-secret".to_string()),
            organization_id: organization_id.map(str::to_string),
            ..Default::default()
        })
    }

    fn code(result: CloudResult<(&Credentials, &str)>) -> CloudErrorCode {
        result.err().unwrap().details.unwrap().code
    }

    #[test]
    fn only_saved_key_and_organization_are_claimable() {
        assert_eq!(
            code(claimable_credentials(&None)),
            CloudErrorCode::NotClaimable
        );
        assert_eq!(
            code(claimable_credentials(&creds(false, Some("org-1")))),
            CloudErrorCode::NotClaimable
        );
        assert_eq!(
            code(claimable_credentials(&creds(true, None))),
            CloudErrorCode::NotClaimable
        );
        assert_eq!(
            code(claimable_credentials(&creds(true, Some("")))),
            CloudErrorCode::NotClaimable
        );
        let saved = creds(true, Some("org-1"));
        let (_, organization_id) = claimable_credentials(&saved).unwrap();
        assert_eq!(organization_id, "org-1");
    }

    #[test]
    fn browser_opens_only_on_a_terminal_without_no_browser() {
        for no_browser in [false, true] {
            for stdin in [false, true] {
                for stdout in [false, true] {
                    assert_eq!(
                        should_open_browser(no_browser, stdin, stdout),
                        !no_browser && stdin && stdout,
                        "{no_browser} {stdin} {stdout}"
                    );
                }
            }
        }
    }

    fn convert(status: u16) -> CloudError {
        CloudClient::for_tests("http://127.0.0.1:1/v1", None).convert_claim_create_error(
            clickhouse_cloud_api::Error::Api {
                status,
                message: "refused by-the-api".into(),
            },
            "org-1",
        )
    }

    #[test]
    fn claim_errors_map_403_and_409_and_keep_the_failure() {
        for (status, expected) in [
            (403, CloudErrorCode::NotClaimable),
            (409, CloudErrorCode::AlreadyClaimed),
        ] {
            let error = convert(status);
            assert_eq!(error.kind, CloudErrorKind::Generic, "{status}");
            assert_eq!(error.details.as_ref().unwrap().code, expected, "{status}");
            assert!(error.message.contains("org-1"), "{status}");
            assert!(!error.message.contains("by-the-api"), "{status}");
            let failure = error.failure.unwrap();
            assert_eq!(failure.kind, FailureKind::Http4xx, "{status}");
            assert_eq!(failure.http_status, Some(status));
        }

        let unauthorized = convert(401);
        assert_eq!(unauthorized.kind, CloudErrorKind::Auth);
        assert!(unauthorized.details.is_none());

        let server = convert(500);
        assert_eq!(server.kind, CloudErrorKind::Generic);
        assert!(server.details.is_none());
        assert_eq!(server.failure.unwrap().kind, FailureKind::Http5xx);
    }

    #[test]
    fn a_conflict_is_an_expiry_only_once_the_saved_expiry_has_passed() {
        let now: jiff::Timestamp = "2026-06-01T12:00:00Z".parse().unwrap();
        let at = |s: &str| Some(s.parse::<jiff::Timestamp>().unwrap());
        assert!(conflict_is_expiry(at("2026-06-01T11:59:59Z"), now));
        assert!(conflict_is_expiry(Some(now), now));
        assert!(!conflict_is_expiry(at("2026-06-01T12:00:01Z"), now));
        assert!(!conflict_is_expiry(None, now));
    }

    #[test]
    fn claim_expired_keeps_the_failure_and_points_to_init() {
        let error = claim_expired(convert(409), "org-1");
        assert_eq!(error.kind, CloudErrorKind::Generic);
        assert_eq!(
            error.details.as_ref().unwrap().code,
            CloudErrorCode::ClaimExpired
        );
        assert!(error.message.contains("org-1"));
        assert!(error.message.contains("clickhousectl cloud init"));
        assert!(!error.message.contains("by-the-api"));
        let failure = error.failure.unwrap();
        assert_eq!(failure.kind, FailureKind::Http4xx);
        assert_eq!(failure.http_status, Some(409));
    }

    #[test]
    fn claim_report_carries_the_link_and_expiry() {
        let report = ClaimReport {
            organization_id: "org-1",
            claim_url: "https://console.example/claim/t",
            expires_at: Some("2099-12-31T23:59:59Z".into()),
            browser_opened: false,
        };
        assert_eq!(
            serde_json::to_value(&report).unwrap(),
            serde_json::json!({
                "organization_id": "org-1",
                "claim_url": "https://console.example/claim/t",
                "expires_at": "2099-12-31T23:59:59Z",
                "browser_opened": false,
            })
        );
    }
}
