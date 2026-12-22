//! Handler for `cloud trial start` — creates an unclaimed ClickHouse Cloud organisation.
//!
//! The command is unauthenticated: it calls `POST /v1/claimable` without any
//! credentials and saves the returned API key pair to the project's
//! `.clickhouse/credentials.json`. The key secret never appears on stdout or
//! stderr.

use super::permissions::Declaration as Permission;
use crate::cloud::cli::NoCloudConnectionArgs;
use crate::cloud::client::{CloudError, Result as CloudResult};
use crate::cloud::credentials::{self, Credentials};
use crate::cloud::output::{CloudErrorCode, CloudErrorDetail};
use crate::failure::classify_api_error;
use clap::Args;
use clickhouse_cloud_api::meta::operations as op;

pub(super) const PERMISSIONS: &[Permission] =
    &[
        Permission::api("trial start", &[&op::CLAIMABLE_ORGANIZATION_CREATE])
            .unauthenticated("None; creates a new organization without credentials."),
    ];

#[derive(Args, Debug)]
pub struct InitArgs {
    // Hidden twins of the global --org/--api-key/--api-secret: they keep
    // those flags out of `trial start --help`; `no_connection_flag_conflict` rejects them.
    #[command(flatten)]
    pub no_connection: NoCloudConnectionArgs,
}

/// Run `cloud trial start`. `--debug` prints only the API URL: no credential source
/// is ever resolved.
pub async fn run(_args: InitArgs, url: Option<&str>, debug: bool, json: bool) -> CloudResult<()> {
    if debug {
        eprintln!("[debug] api url: {}", resolve_base_url(url));
    }
    run_unauthenticated(url, json).await
}

fn resolve_base_url(url: Option<&str>) -> String {
    url.map(crate::cloud::auth::normalize_api_url)
        .unwrap_or_else(|| crate::cloud::client::DEFAULT_BASE_URL.to_string())
}

/// Run `cloud trial start` without any existing credentials.
///
/// 1. Refuses the home directory, then checks that credentials are not already
///    set (preflight outside the lock).
///    Inside the lock, also refuses a context file the org pin could not update.
/// 2. Acquires the credential mutation lock.
/// 3. Re-checks inside the lock (TOCTOU guard).
/// 4. Calls `POST /v1/claimable` on the library client (no auth header sent).
/// 5. Extracts required fields. A 2xx response missing one, or one that could
///    not be read, fails as `claimable_response_incomplete`: nothing is saved,
///    so `cloud trial start` can run again in the same directory.
/// 6. Persists via `save_claimable_credentials` (key secret never on stdout/stderr).
/// 7. Prints the result.
async fn run_unauthenticated(base_url: Option<&str>, json: bool) -> CloudResult<()> {
    // The key and the org pin are project state: refuse the global `~/.clickhouse/`
    // before creating an organization, as `cloud use` does.
    let state_dir = crate::cloud::context::project_state_dir("trial start")?;

    // Preflight: reject immediately when credentials already exist.
    let existing = credentials::try_load_credentials()?;
    if let Some(err) = check_already_initialized(&existing) {
        return Err(err);
    }

    // Acquire the credential lock before the API call so no other process can
    // write credentials between the check and the save.
    let _lock = credentials::lock_credentials_mutation()?;

    // Re-check inside the lock (TOCTOU guard).
    let existing = credentials::try_load_credentials()?;
    if let Some(err) = check_already_initialized(&existing) {
        return Err(err);
    }

    // The org pin is written after the key: refuse a context file that could not
    // be updated now, before an organization exists.
    crate::cloud::context::check_updatable(&state_dir)?;

    let resolved_base_url = resolve_base_url(base_url);

    // Build a library client with no credentials on the CLI's HTTP client, so
    // the request carries the User-Agent and agent correlation headers, and is
    // bounded while the lock is held. The `claimable_organization_create`
    // method skips the per-request auth helper, so the empty strings are never
    // sent as an Authorization header. Strip /v1 because the library client
    // appends the full path template (including /v1) to the base URL.
    let lib_url = resolved_base_url
        .strip_suffix("/v1")
        .unwrap_or(&resolved_base_url)
        .to_string();
    let http = crate::http::clickhouse_client_builder()
        .timeout(super::claim::claimable_request_timeout())
        .build()
        .map_err(|e| CloudError::new(format!("Failed to create HTTP client: {e}")))?;
    let client = clickhouse_cloud_api::Client::with_http_client(http, lib_url, "", "");

    let response = client
        .claimable_organization_create(
            &clickhouse_cloud_api::models::ClaimableOrganizationPostRequest::default(),
        )
        .await
        .map_err(convert_claimable_error)?;

    let CreatedOrganization {
        org_id,
        key_id,
        key_secret,
        expires_at,
        limits,
    } = required_fields(response.result)?;

    // Persist. The key secret lives only in this call; `save_claimable_credentials`
    // moves it into the credentials file. It is never stored in a variable
    // that outlives this point.
    credentials::save_claimable_credentials(
        org_id.clone(),
        key_id,
        key_secret,
        expires_at,
        &resolved_base_url,
    )?;

    // Pin the new org so that subsequent commands resolve the right
    // organization without requiring a `cloud use` call. This overwrites any
    // stale pin that may have been left by a previous `cloud use` for the
    // same API URL.
    crate::cloud::context::save_org_in(&state_dir, &resolved_base_url, &org_id)
        .map_err(|error| pin_failed_error(&org_id, error))?;

    print_init_result(&org_id, expires_at, &limits, json)?;

    Ok(())
}

/// The command a user runs again after an incomplete create response.
const INIT_COMMAND: &str = "clickhousectl cloud trial start";

/// The fields of a create response that the project needs.
struct CreatedOrganization {
    org_id: String,
    key_id: String,
    key_secret: String,
    expires_at: jiff::Timestamp,
    limits: Option<serde_json::Value>,
}

/// Takes every required field out of a 2xx create response, or names the
/// first one missing, in response order.
fn required_fields(
    result: Option<clickhouse_cloud_api::models::ClaimableOrganization>,
) -> CloudResult<CreatedOrganization> {
    let missing = |org_id: Option<&str>, field| incomplete_response_error(org_id, Some(field));
    let result = result.ok_or_else(|| missing(None, "result"))?;
    let org_id = result
        .organization_id
        .ok_or_else(|| missing(None, "organizationId"))?;
    let org = Some(org_id.as_str());
    let api_key = result.api_key.ok_or_else(|| missing(org, "apiKey"))?;
    let key_id = api_key.key_id.ok_or_else(|| missing(org, "apiKey.keyId"))?;
    let key_secret = api_key
        .key_secret
        .ok_or_else(|| missing(org, "apiKey.keySecret"))?;
    let expires_at = result.expires_at.ok_or_else(|| missing(org, "expiresAt"))?;
    Ok(CreatedOrganization {
        org_id,
        key_id,
        key_secret,
        expires_at,
        limits: result.limits,
    })
}

/// The organisation exists but the response cannot set up the project. Names
/// the organisation when the response did, and the missing field, or says the
/// response could not be read when `missing` is `None`; never the body, which
/// may hold the key secret.
fn incomplete_response_error(org_id: Option<&str>, missing: Option<&str>) -> CloudError {
    let created = match org_id {
        Some(org_id) => format!("organization {org_id} was created"),
        None => "an organization was created".to_string(),
    };
    let problem = match missing {
        Some(field) => format!("the API response is missing {field}"),
        None => "the API response could not be read".to_string(),
    };
    let message = format!(
        "{created}, but {problem}, so it can't be used and nothing was saved. \
         Run `{INIT_COMMAND}` again in this directory to create a new organization; \
         the unused one expires on its own"
    );
    CloudError::new(message.clone()).with_details(CloudErrorDetail {
        command: Some(INIT_COMMAND.to_string()),
        ..CloudErrorDetail::new(CloudErrorCode::ClaimableResponseIncomplete, message)
    })
}

/// Returns an error when `creds` already has both `api_key` and `api_secret`
/// set. Returns `None` when no credentials file exists or when the file is
/// incomplete (only one of the pair present).
pub(crate) fn check_already_initialized(creds: &Option<Credentials>) -> Option<CloudError> {
    let creds = creds.as_ref()?;
    creds.api_credentials()?;
    Some(already_initialized_error())
}

fn already_initialized_error() -> CloudError {
    let message = "credentials are already saved — delete .clickhouse/credentials.json \
                   to reinitialise, or use a different project directory"
        .to_string();
    CloudError::new(message.clone()).with_details(CloudErrorDetail::new(
        CloudErrorCode::AlreadyInitialized,
        message,
    ))
}

/// The key is saved but the pin is not: name the new organization and the command
/// that pins it, so a retry (refused as already initialized) is not the only way out.
fn pin_failed_error(org_id: &str, error: CloudError) -> CloudError {
    CloudError {
        message: format!(
            "organization {org_id} was created and its API key saved, but pinning it failed: \
             {}. Pin it with `clickhousectl cloud use --org {org_id}`",
            error.message
        ),
        ..error
    }
}

fn convert_claimable_error(err: clickhouse_cloud_api::Error) -> CloudError {
    let failure = classify_api_error(&err);
    match &err {
        clickhouse_cloud_api::Error::Api { status: 503, .. } => {
            let message = format!("claimable organisations are not available: {err}");
            CloudError::new(message.clone())
                .with_failure(failure)
                .with_details(CloudErrorDetail::new(
                    CloudErrorCode::ClaimableUnavailable,
                    message,
                ))
        }
        // Only a 2xx body fails to decode here. Its serde message can quote
        // values from the body, the key secret among them, so it is dropped.
        clickhouse_cloud_api::Error::Json(_) => {
            incomplete_response_error(None, None).with_failure(failure)
        }
        _ => CloudError::new(err.to_string()).with_failure(failure),
    }
}

fn print_init_result(
    org_id: &str,
    expires_at: jiff::Timestamp,
    limits: &Option<serde_json::Value>,
    json: bool,
) -> CloudResult<()> {
    if json {
        let mut obj = serde_json::json!({
            "organization_id": org_id,
            "expires_at": expires_at.to_string(),
        });
        if let Some(limits) = limits {
            obj["limits"] = limits.clone();
        }
        println!("{}", serde_json::to_string_pretty(&obj)?);
    } else {
        use crate::cloud::output::print_human;
        let mut fields = serde_json::json!({
            "organization_id": org_id,
            "expires_at": expires_at.to_string(),
        });
        if let Some(limits) = limits {
            fields["limits"] = limits.clone();
        }
        print_human(&fields)?;
        eprintln!(
            "\nWARNING: This organisation will be permanently deleted unless claimed before {expires_at}.\n\
             To claim it, lift trial restrictions, and unlock $300 in credits, run `clickhousectl cloud trial claim` and open the link it prints."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn creds_with_key_and_secret() -> Option<Credentials> {
        Some(Credentials {
            api_key: Some("key-id".to_string()),
            api_secret: Some("key-secret".to_string()),
            ..Default::default()
        })
    }

    fn creds_with_key_only() -> Option<Credentials> {
        Some(Credentials {
            api_key: Some("key-id".to_string()),
            api_secret: None,
            ..Default::default()
        })
    }

    #[test]
    fn guard_fires_with_existing_api_credentials() {
        let result = check_already_initialized(&creds_with_key_and_secret());
        assert!(result.is_some(), "expected error when creds are present");
        let err = result.unwrap();
        let details = err.details.unwrap();
        assert_eq!(details.code, CloudErrorCode::AlreadyInitialized);
    }

    #[test]
    fn a_pin_failure_names_the_new_org_and_keeps_the_failure() {
        use crate::failure::{ApiFailure, FailureKind};
        let cause = CloudError::new("disk full").with_failure(ApiFailure::new(FailureKind::Io));
        let error = pin_failed_error("org-new", cause);
        assert!(
            error
                .message
                .contains("clickhousectl cloud use --org org-new"),
            "{}",
            error.message
        );
        assert_eq!(error.failure, Some(ApiFailure::new(FailureKind::Io)));
    }

    fn organization(
        body: serde_json::Value,
    ) -> clickhouse_cloud_api::models::ClaimableOrganization {
        serde_json::from_value(body).unwrap()
    }

    fn complete_body() -> serde_json::Value {
        serde_json::json!({
            "organizationId": "org-new",
            "apiKey": { "keyId": "key-id", "keySecret": "key-secret" },
            "expiresAt": "2099-12-31T23:59:59Z",
            "limits": { "tier": "BASIC" }
        })
    }

    #[test]
    fn a_complete_response_yields_every_field() {
        let created = required_fields(Some(organization(complete_body()))).unwrap();
        assert_eq!(created.org_id, "org-new");
        assert_eq!(created.key_id, "key-id");
        assert_eq!(created.key_secret, "key-secret");
        assert_eq!(
            created.expires_at,
            "2099-12-31T23:59:59Z".parse::<jiff::Timestamp>().unwrap()
        );
        assert_eq!(created.limits, Some(serde_json::json!({ "tier": "BASIC" })));
    }

    #[test]
    fn an_incomplete_response_names_the_first_missing_field() {
        let without = |pointer: &str| {
            let mut body = complete_body();
            let (parent, key) = pointer.rsplit_once('/').unwrap();
            body.pointer_mut(parent)
                .and_then(serde_json::Value::as_object_mut)
                .unwrap()
                .remove(key);
            Some(organization(body))
        };
        for (result, field, org_named) in [
            (None, "result", false),
            (without("/organizationId"), "organizationId", false),
            (without("/apiKey"), "apiKey", true),
            (without("/apiKey/keyId"), "apiKey.keyId", true),
            (without("/apiKey/keySecret"), "apiKey.keySecret", true),
            (without("/expiresAt"), "expiresAt", true),
        ] {
            let error = required_fields(result).err().unwrap();
            assert_eq!(error.code(), CloudErrorCode::ClaimableResponseIncomplete);
            assert!(error.message.contains(field), "{field}: {}", error.message);
            assert_eq!(error.message.contains("org-new"), org_named, "{field}");
            assert!(!error.message.contains("key-secret"), "{field}");
            assert_eq!(error.failure, None, "{field}");
        }
    }

    #[test]
    fn an_unreadable_response_drops_the_decode_error() {
        // serde quotes the offending string value.
        let decode = serde_json::from_str::<u64>("\"key-secret\"").unwrap_err();
        assert!(decode.to_string().contains("key-secret"));
        let error = convert_claimable_error(clickhouse_cloud_api::Error::Json(decode));
        assert_eq!(error.code(), CloudErrorCode::ClaimableResponseIncomplete);
        assert!(!error.message.contains("key-secret"), "{}", error.message);
        assert_eq!(
            error.failure,
            Some(crate::failure::ApiFailure::new(
                crate::failure::FailureKind::Other
            ))
        );
    }

    #[test]
    fn the_incomplete_response_command_parses_as_cloud_trial_start() {
        use crate::cli::{Cli, Commands};
        use crate::cloud::cli::{CloudCommands, TrialArgs, TrialCommands};
        use clap::Parser;
        let error = incomplete_response_error(Some("org-new"), Some("expiresAt"));
        let command = error.details.unwrap().command.unwrap();
        let argv = shlex::split(&command).unwrap();
        let Commands::Cloud(cloud) = Cli::try_parse_from(argv).unwrap().command else {
            panic!("cloud")
        };
        assert!(matches!(
            cloud.command,
            CloudCommands::Trial(TrialArgs {
                command: TrialCommands::Start(_),
                ..
            })
        ));
    }

    #[test]
    fn guard_does_not_fire_with_no_credentials_file() {
        assert!(check_already_initialized(&None).is_none());
    }

    #[test]
    fn guard_does_not_fire_with_incomplete_credentials() {
        // Only api_key set, no api_secret — not a usable credential pair.
        assert!(check_already_initialized(&creds_with_key_only()).is_none());
    }
}
