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
use clickhouse_cloud_api::models::{
    ApiResponse, ClaimableChallenge, ClaimableChallengePostRequest, ClaimableOrganization,
    ClaimableOrganizationPostRequest, ClaimableProofOfWork, ClaimableVdfChallengeAlgorithm,
    ClaimableVdfProofOfWork, ClaimableVdfProofOfWorkAlgorithm,
};
use std::time::Duration;

pub(super) const PERMISSIONS: &[Permission] = &[Permission::api(
    "trial start",
    &[
        &op::CLAIMABLE_ORGANIZATION_CREATE,
        &op::CLAIMABLE_CHALLENGE_CREATE,
    ],
)
.unauthenticated("None; creates a new organization without credentials.")];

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
/// 4. Calls `POST /v1/claimable` on the library client (no auth header sent),
///    solving a proof of work when the server asks for one.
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

    let response = create_organization(&client, json).await?;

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

/// What `cloud trial start` does after `POST /v1/claimable` rejects a proof of work.
#[derive(Debug, PartialEq, Eq)]
enum ProofOfWorkStep {
    /// Get a challenge and solve it.
    Solve,
    /// Send the same solution again after this wait.
    Resend(Duration),
    /// Give up with this error.
    Fail,
}

/// Bounds the retries, so a server that keeps rejecting can't loop forever.
#[derive(Debug, Default)]
struct ProofOfWorkAttempts {
    solved: u32,
    resent: u32,
}

const MAX_SOLVES: u32 = 2;
const MAX_RESENDS: u32 = 3;
/// The server's minimum solve time is at most 300 seconds.
const MAX_SEND_WAIT: Duration = Duration::from_secs(300);
const DEFAULT_RESEND_WAIT: Duration = Duration::from_secs(5);

impl ProofOfWorkAttempts {
    fn next_step(&mut self, code: &str, retry_after: Option<Duration>) -> ProofOfWorkStep {
        match code {
            "proof_of_work_required" if self.solved == 0 => {
                self.solved += 1;
                ProofOfWorkStep::Solve
            }
            "proof_of_work_expired" | "proof_of_work_reused" if self.solved < MAX_SOLVES => {
                self.solved += 1;
                ProofOfWorkStep::Solve
            }
            "proof_of_work_too_early" if self.resent < MAX_RESENDS => {
                self.resent += 1;
                let wait = retry_after
                    .unwrap_or(DEFAULT_RESEND_WAIT)
                    .min(MAX_SEND_WAIT);
                ProofOfWorkStep::Resend(wait)
            }
            _ => ProofOfWorkStep::Fail,
        }
    }
}

/// Calls `POST /v1/claimable`. When the server asks for a proof of work, gets
/// a challenge, solves it and sends the request again with the solution.
async fn create_organization(
    client: &clickhouse_cloud_api::Client,
    json: bool,
) -> CloudResult<ApiResponse<ClaimableOrganization>> {
    let mut request = ClaimableOrganizationPostRequest::default();
    let mut attempts = ProofOfWorkAttempts::default();
    loop {
        let error = match client.claimable_organization_create(&request).await {
            Ok(response) => return Ok(response),
            Err(error) => error,
        };
        let clickhouse_cloud_api::Error::ProofOfWork {
            code, retry_after, ..
        } = &error
        else {
            return Err(convert_claimable_error(error));
        };
        match attempts.next_step(code, *retry_after) {
            ProofOfWorkStep::Solve => {
                request.proof_of_work = Some(solve_challenge(client, json).await?);
            }
            ProofOfWorkStep::Resend(wait) => tokio::time::sleep(proof_of_work_wait(wait)).await,
            ProofOfWorkStep::Fail => return Err(proof_of_work_rejected_error(error)),
        }
    }
}

fn proof_of_work_wait(wait: Duration) -> Duration {
    crate::timing::duration_override(crate::timing::PROOF_OF_WORK_WAIT_ENV, wait)
}

/// How long to wait before sending a solution, so it doesn't arrive before the
/// challenge's `notBefore`. A client clock ahead of the server's can still send
/// it early: the server then answers `proof_of_work_too_early` and the
/// solution is sent again.
fn wait_until(not_before: Option<jiff::Timestamp>, now: jiff::Timestamp) -> Duration {
    not_before
        .and_then(|not_before| Duration::try_from(not_before.duration_since(now)).ok())
        .unwrap_or(Duration::ZERO)
        .min(MAX_SEND_WAIT)
}

/// Gets a challenge from `POST /v1/claimable/challenge`, solves it off the
/// async runtime with a progress bar on stderr in human mode, and waits until
/// the challenge's `notBefore`.
async fn solve_challenge(
    client: &clickhouse_cloud_api::Client,
    json: bool,
) -> CloudResult<ClaimableProofOfWork> {
    let request = ClaimableChallengePostRequest {
        algorithms: Some(vec![super::proof_of_work::ALGORITHM.to_string()]),
    };
    let challenge = client
        .claimable_challenge_create(&request)
        .await
        .map_err(convert_challenge_error)?
        .result
        .ok_or_else(|| CloudError::new("proof-of-work challenge response was empty"))?;
    let challenge = match challenge {
        ClaimableChallenge::ClaimableVdfChallenge(challenge) => challenge,
        ClaimableChallenge::Unknown(value) => {
            let algorithm = value
                .get("algorithm")
                .and_then(|algorithm| algorithm.as_str())
                .unwrap_or("unknown");
            return Err(unknown_algorithm_error(algorithm));
        }
    };
    let missing =
        |field: &str| CloudError::new(format!("proof-of-work challenge response missing {field}"));
    match challenge.algorithm {
        Some(ClaimableVdfChallengeAlgorithm::VdfWesolowskiRsa2048V1) => {}
        Some(ClaimableVdfChallengeAlgorithm::Unknown(algorithm)) => {
            return Err(unknown_algorithm_error(&algorithm));
        }
        None => return Err(missing("algorithm")),
    }
    let token = challenge.challenge.ok_or_else(|| missing("challenge"))?;
    let seed = challenge.seed.ok_or_else(|| missing("seed"))?;
    let t = challenge.t.ok_or_else(|| missing("t"))?;

    let progress = indicatif::ProgressBar::new(u64::try_from(t).unwrap_or(0).saturating_mul(2));
    if json {
        progress.set_draw_target(indicatif::ProgressDrawTarget::hidden());
    }
    progress.set_style(
        indicatif::ProgressStyle::default_bar()
            .template("Solving a one-time proof of work [{bar:30}] {percent}% ({eta} left)")
            .expect("valid progress template")
            .progress_chars("#>-"),
    );
    let bar = progress.clone();
    let solution = tokio::task::spawn_blocking(move || {
        super::proof_of_work::solve(&seed, t, |done| bar.set_position(done))
    })
    .await
    .map_err(|error| CloudError::new(format!("proof-of-work solver failed: {error}")))?
    .map_err(|error| {
        CloudError::new(format!("cannot solve the proof-of-work challenge: {error}"))
    })?;
    progress.finish_and_clear();

    let wait = proof_of_work_wait(wait_until(challenge.not_before, jiff::Timestamp::now()));
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }

    Ok(ClaimableProofOfWork::ClaimableVdfProofOfWork(
        ClaimableVdfProofOfWork {
            algorithm: ClaimableVdfProofOfWorkAlgorithm::VdfWesolowskiRsa2048V1,
            challenge: token,
            y: solution.y,
            pi: solution.pi,
        },
    ))
}

fn unknown_algorithm_error(algorithm: &str) -> CloudError {
    proof_of_work_unsupported_error(format!(
        "the server asks for a proof of work with algorithm {algorithm}, which this \
         clickhousectl cannot solve. Update clickhousectl and run `cloud trial start` again"
    ))
}

fn proof_of_work_unsupported_error(message: String) -> CloudError {
    CloudError::new(message.clone()).with_details(CloudErrorDetail::new(
        CloudErrorCode::ProofOfWorkUnsupported,
        message,
    ))
}

/// Errors from `POST /v1/claimable/challenge`: `proof_of_work_unsupported`
/// means the server allows none of the algorithms this build can solve.
fn convert_challenge_error(error: clickhouse_cloud_api::Error) -> CloudError {
    match &error {
        clickhouse_cloud_api::Error::ProofOfWork { code, .. }
            if code == "proof_of_work_unsupported" =>
        {
            proof_of_work_unsupported_error(format!(
                "the server needs a proof-of-work algorithm this clickhousectl cannot \
                 solve: {error}. Update clickhousectl and run `cloud trial start` again"
            ))
        }
        clickhouse_cloud_api::Error::ProofOfWork { .. } => proof_of_work_rejected_error(error),
        _ => convert_claimable_error(error),
    }
}

fn proof_of_work_rejected_error(error: clickhouse_cloud_api::Error) -> CloudError {
    let failure = classify_api_error(&error);
    let message = format!("the server rejected the proof of work: {error}");
    CloudError::new(message.clone())
        .with_failure(failure)
        .with_details(CloudErrorDetail::new(
            CloudErrorCode::ProofOfWorkRejected,
            message,
        ))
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
    fn proof_of_work_is_solved_once_when_required() {
        let mut attempts = ProofOfWorkAttempts::default();
        assert_eq!(
            attempts.next_step("proof_of_work_required", None),
            ProofOfWorkStep::Solve
        );
        assert_eq!(
            attempts.next_step("proof_of_work_required", None),
            ProofOfWorkStep::Fail
        );
    }

    #[test]
    fn an_expired_or_reused_challenge_gets_one_new_challenge() {
        for code in ["proof_of_work_expired", "proof_of_work_reused"] {
            let mut attempts = ProofOfWorkAttempts::default();
            attempts.next_step("proof_of_work_required", None);
            assert_eq!(
                attempts.next_step(code, None),
                ProofOfWorkStep::Solve,
                "{code}"
            );
            assert_eq!(
                attempts.next_step(code, None),
                ProofOfWorkStep::Fail,
                "{code}"
            );
        }
    }

    #[test]
    fn a_solution_sent_too_early_is_resent_after_the_retry_after_wait() {
        let mut attempts = ProofOfWorkAttempts::default();
        let code = "proof_of_work_too_early";
        assert_eq!(
            attempts.next_step(code, Some(Duration::from_secs(7))),
            ProofOfWorkStep::Resend(Duration::from_secs(7))
        );
        assert_eq!(
            attempts.next_step(code, None),
            ProofOfWorkStep::Resend(DEFAULT_RESEND_WAIT)
        );
        assert_eq!(
            attempts.next_step(code, Some(Duration::from_secs(3600))),
            ProofOfWorkStep::Resend(MAX_SEND_WAIT)
        );
        assert_eq!(attempts.next_step(code, None), ProofOfWorkStep::Fail);
    }

    #[test]
    fn the_solution_waits_until_not_before_and_at_most_the_maximum() {
        let now: jiff::Timestamp = "2026-12-15T12:00:00Z".parse().unwrap();
        let at = |at: &str| Some(at.parse::<jiff::Timestamp>().unwrap());
        assert_eq!(
            wait_until(at("2026-12-15T12:00:07.5Z"), now),
            Duration::from_millis(7500)
        );
        assert_eq!(wait_until(at("2026-12-15T11:59:00Z"), now), Duration::ZERO);
        assert_eq!(wait_until(None, now), Duration::ZERO);
        assert_eq!(wait_until(at("2026-12-15T13:00:00Z"), now), MAX_SEND_WAIT);
    }

    #[test]
    fn a_wrong_invalid_or_unknown_rejection_fails_at_once() {
        for code in [
            "proof_of_work_wrong",
            "proof_of_work_invalid",
            "proof_of_work_new_code",
        ] {
            let mut attempts = ProofOfWorkAttempts::default();
            assert_eq!(
                attempts.next_step(code, None),
                ProofOfWorkStep::Fail,
                "{code}"
            );
        }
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
