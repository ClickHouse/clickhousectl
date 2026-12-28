//! Handlers for `cloud trial claim` — starts a claim of the organisation `cloud
//! trial start` created for this project — and `cloud trial status`, which reads it.
//!
//! Both commands authenticate only with the project's saved credentials file:
//! connection flags are rejected and environment credentials are never read.
//! `trial claim` makes one `POST` and prints the one-time claim link (a refused
//! claim past the saved expiry adds one `GET`); with `--wait` it then polls
//! the claim's state, as `trial status` reads it, until it is `claimed`;
//! `trial status` makes one `GET`. The claim link is never
//! saved and the key secret never appears on stdout, stderr or `--debug`.

use super::permissions::{Conditional, Declaration as Permission};
use crate::cloud::cli::NoCloudConnectionArgs;
use crate::cloud::client::{CloudClient, CloudError, CloudErrorKind, Result as CloudResult};
use crate::cloud::credentials::{self, Credentials};
use crate::cloud::output::{CloudErrorCode, CloudErrorDetail, NextStep, json_with_next};
use crate::cloud::wait::{Completion, Subject, WaitArgs};
use clap::Args;
use clickhouse_cloud_api::meta::operations as op;
use clickhouse_cloud_api::models::{Claim, ClaimPostRequest, ClaimStatus};
use serde::Serialize;

pub(super) const PERMISSIONS: &[Permission] = &[
    Permission::api("trial claim", &[&op::CLAIM_CREATE])
        .unscoped()
        .when(&[
            Conditional::flag("wait", &[&op::CLAIM_GET]),
            Conditional::tolerated(
                "If the claim is refused after the saved expiry",
                &[&op::CLAIM_GET],
            ),
        ])
        .authorization("The API key `cloud trial start` saved for this project."),
    Permission::api("trial status", &[&op::CLAIM_GET])
        .unscoped()
        .authorization("The API key `cloud trial start` saved for this project."),
];

#[derive(Args, Debug)]
pub struct ClaimArgs {
    /// Print the claim link without opening a browser
    #[arg(long)]
    pub no_browser: bool,

    #[command(flatten)]
    pub wait: WaitArgs,

    // Hidden twins of the global --org/--api-key/--api-secret: they keep
    // those flags out of `trial claim --help`; `no_connection_flag_conflict` rejects them.
    #[command(flatten)]
    pub no_connection: NoCloudConnectionArgs,
}

#[derive(Args, Debug)]
pub struct ClaimStatusArgs {
    // Hidden twins of the global --org/--api-key/--api-secret: they keep
    // those flags out of `trial status --help`; `no_connection_flag_conflict` rejects them.
    #[command(flatten)]
    pub no_connection: NoCloudConnectionArgs,
}

/// Take the credentials lock and read the saved credentials under it.
///
/// The preflight runs outside the lock: taking the lock creates
/// `.clickhouse/`, which would make a directory with nothing to claim a
/// project root. The lock is then held from the read through the request and
/// the save, so a concurrent credential write cannot interleave with the
/// expiry update.
fn lock_claimable_credentials() -> CloudResult<(std::fs::File, Option<Credentials>)> {
    claimable_credentials(&credentials::try_load_credentials()?)?;
    let lock = credentials::lock_credentials_mutation()?;
    Ok((lock, credentials::try_load_credentials()?))
}

/// Bounds each `cloud trial` request, body included. The handlers
/// hold the credentials lock across it, so a stalled API must not block every
/// other credential write for the project.
const CLAIMABLE_REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

pub(super) fn claimable_request_timeout() -> std::time::Duration {
    crate::timing::duration_override(
        crate::timing::CLAIMABLE_TIMEOUT_ENV,
        CLAIMABLE_REQUEST_TIMEOUT,
    )
}

fn saved_claim_client(
    creds: &Credentials,
    url: Option<&str>,
    debug: bool,
) -> CloudResult<CloudClient> {
    let client = CloudClient::for_saved_credentials(creds, url, claimable_request_timeout())?;
    if debug {
        eprintln!("[debug] api url: {}", client.base_url());
    }
    Ok(client)
}

/// Run `cloud trial claim`. `--debug` prints only the API URL.
pub async fn run_claim(
    args: ClaimArgs,
    url: Option<&str>,
    debug: bool,
    json: bool,
) -> CloudResult<()> {
    let ClaimArgs {
        no_browser, wait, ..
    } = args;
    let waiter = wait.waiter(json);
    let (lock, saved) = lock_claimable_credentials()?;
    let (creds, organization_id) = claimable_credentials(&saved)?;
    let client = saved_claim_client(creds, url, debug)?;

    let claim = match client.claim_create(organization_id).await {
        Ok(claim) => claim,
        // The API answers the same 409 for a claimed and for an expired
        // organisation. Before the saved expiry it can only be claimed. Past
        // it, the org may also have been claimed since the last `trial
        // status`, so ask the API once: `claimed` removes the expiry, as
        // `trial status` does; any other answer, or a failed check, reads as
        // expired. The 409 stays the error either way.
        Err(error) if has_code(&error, CloudErrorCode::AlreadyClaimed) => {
            if !conflict_may_be_expiry(creds.expires_at, jiff::Timestamp::now()) {
                return Err(error);
            }
            if reports_claimed(organization_id, client.claim_get(organization_id).await) {
                // Best effort: the 409 is the answer, and `trial status`
                // removes the expiry again.
                let _ = credentials::update_claimable_expiry(None);
                return Err(error);
            }
            return Err(claim_expired(error, organization_id));
        }
        Err(error) => return Err(error),
    };
    let claim_url = claim
        .claim_url
        .ok_or_else(|| CloudError::new("claim response missing claimUrl"))?;
    if claim.expires_at.is_some() {
        credentials::update_claimable_expiry(claim.expires_at)?;
    }
    // A `--wait` can last minutes: other credential writes for the project
    // must not queue behind it. A poll that sees `claimed` locks again.
    drop(lock);

    let browser_opened = {
        use std::io::IsTerminal;
        should_open_browser(
            no_browser,
            std::io::stdin().is_terminal(),
            std::io::stdout().is_terminal(),
        ) && open::that(&claim_url).is_ok()
    };
    let report = ClaimReport {
        organization_id,
        claim_url: &claim_url,
        expires_at: claim.expires_at.map(|expires_at| expires_at.to_string()),
        browser_opened,
        state: None,
        claimed_at: None,
    };
    // The link must reach the person while the command still waits: human
    // mode prints the report now, JSON mode an event on stderr, and the one
    // stdout object follows when the wait ends.
    if !json {
        crate::cloud::output::print_human(&report)?;
        eprintln!("\nOpen the claim URL to claim the organization; it replaces any earlier link.");
        if !waiter.requested() {
            eprintln!("Check the claim with `{CLAIM_STATUS_COMMAND}`.");
        }
    } else if waiter.requested() {
        eprintln!("{}", serde_json::to_string(&ClaimLinkEvent::new(&report))?);
    }

    let expires_at = claim.expires_at.or(creds.expires_at);
    let client = &client;
    let completion = Completion::new(
        Subject::new(
            "claim",
            organization_id,
            "claim",
            format!("the claim of organization {organization_id}"),
        ),
        claim_next(),
        move || async move {
            poll_claim(client, organization_id, expires_at, jiff::Timestamp::now()).await
        },
    )
    .note(
        &ClaimState::Pending,
        "waiting for a person to open the claim link",
    );
    let waited = waiter.requested();
    waiter
        .settle_with(report, completion, |report, status: ClaimStatusReport| {
            report.state = Some(status.state);
            report.claimed_at = status.claimed_at;
        })
        .await
        .print(|report, next| {
            if json {
                println!("{}", json_with_next(&report, next)?);
            } else if waited && next.is_none() {
                println!("\nOrganization {organization_id} is claimed.");
            }
            Ok(())
        })
}

/// `cloud trial status` as `next.command` gives it. `trial status` rejects
/// `--org`, so the hint carries none: the saved credentials name the org.
const CLAIM_STATUS_COMMAND: &str = "clickhousectl cloud trial status";

/// How `cloud trial claim` completes: `trial status` reads `claimed`. `denied`
/// fails; `unclaimed` and `pending` keep waiting.
fn claim_next() -> NextStep {
    NextStep {
        command: format!("{CLAIM_STATUS_COMMAND} --json"),
        field: "state",
        until: Vec::new(),
        fail_on: Vec::new(),
        until_error_code: None,
        interval_seconds: 5,
    }
    .until(&[ClaimState::Claimed])
    .fail_on(&[ClaimState::Denied])
}

/// One `--wait` probe: the claim's state as `trial status` reports it. A
/// `claimed` state removes the saved expiry, as `trial status` does. Once
/// the organisation's expiry has passed unclaimed, the wait ends with
/// `claim_expired` rather than running to its timeout. A failed read past
/// the expiry ends it the same way: the expiry revokes the saved key, so a
/// 401 there means the org expired, not that a login is needed.
async fn poll_claim<'a>(
    client: &CloudClient,
    organization_id: &'a str,
    expires_at: Option<jiff::Timestamp>,
    now: jiff::Timestamp,
) -> CloudResult<ClaimStatusReport<'a>> {
    let status = match client.claim_get(organization_id).await {
        Err(error) if conflict_may_be_expiry(expires_at, now) => {
            return Err(organization_expired(error, organization_id));
        }
        status => status?,
    };
    let report = ClaimStatusReport::new(organization_id, status, expires_at, now)?;
    if report.state == ClaimState::Claimed {
        let _lock = credentials::lock_credentials_mutation()?;
        credentials::update_claimable_expiry(None)?;
    } else if conflict_may_be_expiry(expires_at, now) {
        let message = organization_expired_message(organization_id);
        return Err(CloudError::new(message.clone())
            .with_details(CloudErrorDetail::new(CloudErrorCode::ClaimExpired, message)));
    }
    Ok(report)
}

/// Run `cloud trial status`. `--debug` prints only the API URL.
pub async fn run_status(url: Option<&str>, debug: bool, json: bool) -> CloudResult<()> {
    let (_lock, saved) = lock_claimable_credentials()?;
    let (creds, organization_id) = claimable_credentials(&saved)?;
    let client = saved_claim_client(creds, url, debug)?;

    let status = client.claim_get(organization_id).await?;
    let report = ClaimStatusReport::new(
        organization_id,
        status,
        creds.expires_at,
        jiff::Timestamp::now(),
    )?;
    // A claimed organisation no longer expires; removing it again is harmless.
    if report.state == ClaimState::Claimed {
        credentials::update_claimable_expiry(None)?;
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        crate::cloud::output::print_human(&report)?;
        if let Some(reminder) = status_reminder(&report) {
            eprintln!("\n{reminder}");
        }
    }
    Ok(())
}

fn status_reminder(report: &ClaimStatusReport<'_>) -> Option<String> {
    if report.state == ClaimState::Claimed {
        return None;
    }
    let expired = report.remaining_seconds == Some(0);
    let expiring_soon = report
        .remaining_seconds
        .is_some_and(|secs| secs > 0 && secs <= credentials::TRIAL_EXPIRY_WARNING_SECS);
    let remaining_clause = match report.remaining.as_deref() {
        Some(rem) if !expired => format!(" ({rem} remaining)"),
        _ => String::new(),
    };
    let text = if expired {
        let prefix = match report.state {
            ClaimState::Unclaimed => {
                "WARNING: no claim has been started and the trial has expired."
            }
            ClaimState::Pending => "WARNING: claim is pending, but the trial has expired.",
            ClaimState::Denied => "WARNING: the claim was denied and the trial has expired.",
            ClaimState::Claimed => unreachable!(),
        };
        format!(
            "{prefix} Run `clickhousectl cloud trial claim` (opens browser for the user) or start \
             a new trial in another directory with `clickhousectl cloud trial start`."
        )
    } else if expiring_soon {
        let rem = report.remaining.as_deref().unwrap_or("soon");
        let prefix = match report.state {
            ClaimState::Unclaimed => format!(
                "WARNING: unclaimed trial organization expires in {rem} — this organization, its \
                 services, and all data will be permanently deleted unless claimed."
            ),
            ClaimState::Pending => format!(
                "WARNING: claim is still pending and the trial expires in {rem} — this \
                 organization, its services, and all data will be permanently deleted unless \
                 claimed."
            ),
            ClaimState::Denied => format!(
                "WARNING: the claim was denied and the trial expires in {rem} — this organization, \
                 its services, and all data will be permanently deleted unless claimed."
            ),
            ClaimState::Claimed => unreachable!(),
        };
        format!(
            "{prefix} Run `clickhousectl cloud trial claim` (opens browser for the user) to keep \
             it, lift trial restrictions, and unlock $300 in credits."
        )
    } else {
        match report.state {
            ClaimState::Unclaimed => format!(
                "No claim has been started{remaining_clause}. Run `clickhousectl cloud trial claim` \
                 (opens browser for the user) to claim the organization, lift trial restrictions, \
                 and unlock $300 in credits."
            ),
            ClaimState::Pending => format!(
                "Claim is pending{remaining_clause}. Have the user open the claim link in their \
                 browser, or run `clickhousectl cloud trial claim` for a new link to lift trial \
                 restrictions and unlock $300 in credits."
            ),
            ClaimState::Denied => format!(
                "The claim was denied{remaining_clause}. Run `clickhousectl cloud trial claim` \
                 (opens browser for the user) for a new link to lift trial restrictions and unlock \
                 $300 in credits."
            ),
            ClaimState::Claimed => unreachable!(),
        }
    };
    Some(text)
}

/// What `cloud trial claim` reports. The claim URL is shown but never saved.
#[derive(Debug, Serialize)]
struct ClaimReport<'a> {
    organization_id: &'a str,
    claim_url: &'a str,
    expires_at: Option<String>,
    browser_opened: bool,
    /// Only after a `--wait` that saw the claim complete.
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<ClaimState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    claimed_at: Option<String>,
}

/// The stderr event that carries the claim link in JSON mode under
/// `--wait`, ahead of the wait's progress events.
#[derive(Debug, Serialize)]
struct ClaimLinkEvent<'a> {
    event: &'static str,
    organization_id: &'a str,
    claim_url: &'a str,
    expires_at: Option<&'a str>,
}

impl<'a> ClaimLinkEvent<'a> {
    fn new(report: &'a ClaimReport<'a>) -> Self {
        Self {
            event: "claim_link",
            organization_id: report.organization_id,
            claim_url: report.claim_url,
            expires_at: report.expires_at.as_deref(),
        }
    }
}

/// The state `cloud trial status` reports. `Unclaimed` means no claim was
/// started (the API answers 404), not the server's wider "unclaimed org".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ClaimState {
    Unclaimed,
    Pending,
    Claimed,
    Denied,
}

impl ClaimState {
    /// The API's open-set `status` string. An unknown value is an error that
    /// names it, rather than a guess.
    fn from_status(status: &str) -> CloudResult<Self> {
        match status {
            "pending" => Ok(Self::Pending),
            "claimed" => Ok(Self::Claimed),
            "denied" => Ok(Self::Denied),
            other => Err(CloudError::new(format!(
                "the API reported an unknown claim status `{other}`"
            ))),
        }
    }
}

/// What `cloud trial status` reports. `claimed_at` appears only for `claimed`,
/// when the API gave one. While not claimed, `expires_at`, `remaining`, and
/// `remaining_seconds` are reported from the saved trial expiry when present.
#[derive(Debug, Serialize)]
struct ClaimStatusReport<'a> {
    organization_id: &'a str,
    state: ClaimState,
    #[serde(skip_serializing_if = "Option::is_none")]
    claimed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expires_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remaining: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    remaining_seconds: Option<i64>,
}

impl<'a> ClaimStatusReport<'a> {
    /// `None` is the API's 404: no claim was started.
    fn new(
        organization_id: &'a str,
        status: Option<ClaimStatus>,
        saved_expires_at: Option<jiff::Timestamp>,
        now: jiff::Timestamp,
    ) -> CloudResult<Self> {
        let (state, claimed_at) =
            match status {
                None => (ClaimState::Unclaimed, None),
                Some(status) => {
                    let state =
                        ClaimState::from_status(status.status.as_deref().ok_or_else(|| {
                            CloudError::new("claim status response missing status")
                        })?)?;
                    let claimed_at = status
                        .claimed_at
                        .filter(|_| state == ClaimState::Claimed)
                        .map(|claimed_at| claimed_at.to_string());
                    (state, claimed_at)
                }
            };
        let (expires_at, remaining, remaining_seconds) = if state == ClaimState::Claimed {
            (None, None, None)
        } else if let Some(ts) = saved_expires_at {
            let rem = credentials::trial_remaining(ts, now);
            (Some(ts.to_string()), Some(rem.human), Some(rem.seconds))
        } else {
            (None, None, None)
        };
        Ok(Self {
            organization_id,
            state,
            claimed_at,
            expires_at,
            remaining,
            remaining_seconds,
        })
    }
}

/// The saved credentials and organisation a claim is made for. The project
/// credentials file is the only source: it must hold the key pair and the
/// `organization_id` that `cloud trial start` saved.
fn claimable_credentials(creds: &Option<Credentials>) -> CloudResult<(&Credentials, &str)> {
    let Some(creds) = creds else {
        return Err(not_claimable(
            "no credentials are saved for this project; run `clickhousectl cloud trial start` \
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
                 only the organization `clickhousectl cloud trial start` created can be claimed"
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

/// Whether a 409 from `claim_create` may mean the organisation has expired
/// rather than been claimed: the saved expiry is not after `now`. The API
/// refuses a claim once `expiresAt <= now`, but also once the org is claimed,
/// so the caller asks `claim_get` to tell them apart. With a future or no
/// saved expiry, the 409 reads as claimed.
fn conflict_may_be_expiry(saved_expires_at: Option<jiff::Timestamp>, now: jiff::Timestamp) -> bool {
    saved_expires_at.is_some_and(|expires_at| expires_at <= now)
}

/// Whether a `claim_get` answer says the organisation is claimed. Any other
/// state, no claim, an unknown status or a failed request is not a claim.
fn reports_claimed(organization_id: &str, status: CloudResult<Option<ClaimStatus>>) -> bool {
    status
        .and_then(|status| {
            ClaimStatusReport::new(organization_id, status, None, jiff::Timestamp::UNIX_EPOCH)
        })
        .is_ok_and(|report| report.state == ClaimState::Claimed)
}

/// Rewrite the 409 of an expired organisation as `claim_expired`, keeping
/// the conversion's failure classification. `cloud trial start` refuses to run in
/// a project that holds a key, so it points to another directory.
fn claim_expired(converted: CloudError, organization_id: &str) -> CloudError {
    let message = format!(
        "organization {organization_id} has expired and will be deleted; no claim link was \
         created. To create a new claimable organization, run `clickhousectl cloud trial start` in \
         another project directory"
    );
    with_claim_code(converted, CloudErrorCode::ClaimExpired, message)
}

/// `claim_expired` for a `--wait` that outlived the organisation's expiry.
fn organization_expired_message(organization_id: &str) -> String {
    format!(
        "organization {organization_id} has expired unclaimed and will be deleted. To create \
         a new claimable organization, run `clickhousectl cloud trial start` in another project \
         directory"
    )
}

/// `claim_expired` for a `--wait` probe that failed past the expiry, keeping
/// the probe's failure for telemetry. An auth failure becomes a plain error:
/// logging in again cannot bring the organisation back.
fn organization_expired(probe: CloudError, organization_id: &str) -> CloudError {
    CloudError {
        kind: CloudErrorKind::Generic,
        ..with_claim_code(
            probe,
            CloudErrorCode::ClaimExpired,
            organization_expired_message(organization_id),
        )
    }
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

    /// `Ok(None)` when the API answers 404: no claim was started (or the key
    /// belongs to another organisation, which reads the same).
    async fn claim_get(&self, organization_id: &str) -> CloudResult<Option<ClaimStatus>> {
        match self.api().claim_get(organization_id).await {
            Ok(response) => Self::unwrap_response(response).map(Some),
            Err(clickhouse_cloud_api::Error::Api { status: 404, .. }) => Ok(None),
            Err(error) => Err(self.convert_claim_get_error(error, organization_id)),
        }
    }

    /// 403 → `not_claimable`, 409 → `already_claimed`; any other HTTP
    /// status, a 401 included, keeps the organization-scoped conversion with
    /// a fixed message (see [`without_response_text`]).
    fn convert_claim_create_error(
        &self,
        error: clickhouse_cloud_api::Error,
        organization_id: &str,
    ) -> CloudError {
        let status = api_status(&error);
        let converted = self.convert_error_for_organization(error, organization_id);
        match status {
            Some(403) => refused_by_the_api(converted, organization_id),
            Some(409) => {
                let message = format!(
                    "organization {organization_id} is already claimed; no claim link was created"
                );
                with_claim_code(converted, CloudErrorCode::AlreadyClaimed, message)
            }
            Some(status) => {
                without_response_text(converted, "trial claim", organization_id, status)
            }
            None => converted,
        }
    }

    /// 403 → `not_claimable`; any other HTTP status but the 404 `claim_get`
    /// reads as unclaimed, a 401 included, keeps the organization-scoped
    /// conversion with a fixed message (see [`without_response_text`]).
    fn convert_claim_get_error(
        &self,
        error: clickhouse_cloud_api::Error,
        organization_id: &str,
    ) -> CloudError {
        let status = api_status(&error);
        let converted = self.convert_error_for_organization(error, organization_id);
        match status {
            Some(403) => refused_by_the_api(converted, organization_id),
            Some(status) => {
                without_response_text(converted, "trial status", organization_id, status)
            }
            None => converted,
        }
    }
}

/// The HTTP status of a failed request. A 429 arrives as `RateLimited`, and
/// must still get the fixed message: its body could echo the secret too.
fn api_status(error: &clickhouse_cloud_api::Error) -> Option<u16> {
    match error {
        clickhouse_cloud_api::Error::Api { status, .. } => Some(*status),
        clickhouse_cloud_api::Error::RateLimited { .. } => Some(429),
        _ => None,
    }
}

fn refused_by_the_api(converted: CloudError, organization_id: &str) -> CloudError {
    let message =
        format!("organization {organization_id} cannot be claimed with this project's API key");
    with_claim_code(converted, CloudErrorCode::NotClaimable, message)
}

/// Replace the message of a converted HTTP error with fixed text naming the
/// command, the organisation and the status. The response's error text is not
/// repeated: these requests carry the saved key secret and the answer may hold
/// a claim link, so a body that echoed either would leak it to stderr. The
/// kind (a 401 stays auth required) and the failure classification are kept.
fn without_response_text(
    converted: CloudError,
    command: &str,
    organization_id: &str,
    status: u16,
) -> CloudError {
    CloudError {
        message: format!(
            "the API refused `cloud {command}` for organization {organization_id} \
             (HTTP {status})"
        ),
        ..converted
    }
}

/// Rewrite a converted API error with a claim code. It keeps the conversion's
/// failure classification, and the message is fixed text: the response body
/// is not repeated.
fn with_claim_code(converted: CloudError, code: CloudErrorCode, message: String) -> CloudError {
    CloudError {
        message: message.clone(),
        ..converted
    }
    .with_details(CloudErrorDetail::new(code, message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::failure::FailureKind;
    use clap::{CommandFactory, Parser};

    fn claim_args(argv: &[&str]) -> (bool, ClaimArgs) {
        let mut full = vec!["chctl", "cloud", "trial", "claim"];
        full.extend_from_slice(argv);
        let Commands::Cloud(cloud) = Cli::try_parse_from(full).unwrap().command else {
            panic!("cloud")
        };
        let write = cloud.command.is_write_command();
        let crate::cloud::cli::CloudCommands::Trial(trial) = cloud.command else {
            panic!("trial")
        };
        let crate::cloud::cli::TrialCommands::Claim(args) = trial.command else {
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
    fn claim_wait_timeout_needs_wait_and_status_takes_neither() {
        let (_, args) = claim_args(&["--wait", "--wait-timeout", "60"]);
        assert!(args.wait.wait);
        assert_eq!(args.wait.wait_timeout, Some(60));
        let (_, args) = claim_args(&[]);
        assert_eq!(args.wait, WaitArgs::default());

        for argv in [
            &["chctl", "cloud", "trial", "claim", "--wait-timeout", "60"][..],
            &[
                "chctl",
                "cloud",
                "trial",
                "claim",
                "--wait",
                "--wait-timeout",
                "0",
            ],
            &["chctl", "cloud", "trial", "status", "--wait"],
        ] {
            let error = Cli::try_parse_from(argv).err().unwrap();
            assert_eq!(error.exit_code(), 2, "{argv:?}");
        }
    }

    #[test]
    fn claim_next_polls_trial_status_until_claimed() {
        let next = serde_json::to_value(claim_next()).unwrap();
        assert_eq!(next["field"], "state");
        assert_eq!(next["until"], serde_json::json!(["claimed"]));
        assert_eq!(next["fail_on"], serde_json::json!(["denied"]));
        let command = next["command"].as_str().unwrap();
        assert_eq!(command, "clickhousectl cloud trial status --json");
        let argv = shlex::split(command).unwrap();
        let parsed = Cli::try_parse_from(&argv).unwrap();
        let Commands::Cloud(cloud) = parsed.command else {
            panic!("cloud")
        };
        assert!(cloud.json);
        assert!(matches!(
            cloud.command,
            crate::cloud::cli::CloudCommands::Trial(crate::cloud::cli::TrialArgs {
                command: crate::cloud::cli::TrialCommands::Status(_),
                ..
            })
        ));
    }

    #[test]
    fn claim_link_event_carries_the_link() {
        let report = ClaimReport {
            organization_id: "org-1",
            claim_url: "https://console.example/claim/t",
            expires_at: None,
            browser_opened: false,
            state: None,
            claimed_at: None,
        };
        assert_eq!(
            serde_json::to_value(ClaimLinkEvent::new(&report)).unwrap(),
            serde_json::json!({
                "event": "claim_link",
                "organization_id": "org-1",
                "claim_url": "https://console.example/claim/t",
                "expires_at": null,
            })
        );
    }

    #[test]
    fn trial_status_parses_is_a_read_and_rejects_no_browser() {
        for argv in [
            &["chctl", "cloud", "trial", "status"][..],
            &["chctl", "cloud", "trial", "status", "--json", "--debug"],
        ] {
            let Commands::Cloud(cloud) = Cli::try_parse_from(argv).unwrap().command else {
                panic!("cloud")
            };
            assert!(!cloud.command.is_write_command());
            assert!(matches!(
                cloud.command,
                crate::cloud::cli::CloudCommands::Trial(crate::cloud::cli::TrialArgs {
                    command: crate::cloud::cli::TrialCommands::Status(_),
                    ..
                })
            ));
        }

        let error = Cli::try_parse_from(["chctl", "cloud", "trial", "status", "--no-browser"])
            .err()
            .unwrap();
        assert_eq!(error.exit_code(), 2);
        assert!(error.to_string().contains("--no-browser"));
    }

    #[test]
    fn trial_claim_and_status_hide_connection_flags_and_keep_connection_free_globals() {
        let mut command = Cli::command();
        command.build();
        let trial = command
            .find_subcommand("cloud")
            .and_then(|cloud| cloud.find_subcommand("trial"))
            .unwrap();
        let claim = trial.find_subcommand("claim").unwrap();
        let status = trial.find_subcommand("status").unwrap();
        for (name, command) in [("trial claim", claim), ("trial status", status)] {
            for id in ["api_key", "api_secret", "org"] {
                let arg = command
                    .get_arguments()
                    .find(|arg| arg.get_id() == id)
                    .unwrap();
                assert!(arg.is_hide_set() && !arg.is_global_set(), "{name} {id}");
            }
            for id in ["url", "json", "debug"] {
                let arg = command
                    .get_arguments()
                    .find(|arg| arg.get_id() == id)
                    .unwrap();
                assert!(arg.is_global_set(), "{name} {id}");
            }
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
    fn other_http_errors_drop_the_response_text_and_keep_the_failure() {
        for (status, kind) in [
            (400, CloudErrorKind::Generic),
            (401, CloudErrorKind::Auth),
            (500, CloudErrorKind::Generic),
        ] {
            for error in [convert(status), convert_get(status)] {
                assert_eq!(error.kind, kind, "{status}");
                assert!(!error.message.contains("by-the-api"), "{status}");
                assert!(error.message.contains("org-1"), "{status}");
                assert!(error.message.contains(&status.to_string()), "{status}");
                assert_eq!(error.failure.unwrap().http_status, Some(status));
            }
        }
        let refused = convert_get(409);
        assert!(!refused.message.contains("by-the-api"));
        assert!(refused.details.is_none());
    }

    #[test]
    fn a_conflict_may_be_an_expiry_only_once_the_saved_expiry_has_passed() {
        let now: jiff::Timestamp = "2026-06-01T12:00:00Z".parse().unwrap();
        let at = |s: &str| Some(s.parse::<jiff::Timestamp>().unwrap());
        assert!(conflict_may_be_expiry(at("2026-06-01T11:59:59Z"), now));
        assert!(conflict_may_be_expiry(Some(now), now));
        assert!(!conflict_may_be_expiry(at("2026-06-01T12:00:01Z"), now));
        assert!(!conflict_may_be_expiry(None, now));
    }

    #[test]
    fn only_a_claimed_status_reports_claimed() {
        assert!(reports_claimed(
            "org-1",
            Ok(Some(api_status("claimed", None)))
        ));
        for status in [
            Ok(None),
            Ok(Some(api_status("pending", None))),
            Ok(Some(api_status("denied", None))),
            Ok(Some(api_status("revoked", None))),
            Ok(Some(ClaimStatus::default())),
            Err(convert_get(401)),
            Err(convert_get(500)),
        ] {
            assert!(!reports_claimed("org-1", status));
        }
    }

    #[test]
    fn claim_expired_keeps_the_failure_and_points_to_trial_start() {
        let error = claim_expired(convert(409), "org-1");
        assert_eq!(error.kind, CloudErrorKind::Generic);
        assert_eq!(
            error.details.as_ref().unwrap().code,
            CloudErrorCode::ClaimExpired
        );
        assert!(error.message.contains("org-1"));
        assert!(error.message.contains("clickhousectl cloud trial start"));
        assert!(!error.message.contains("by-the-api"));
        let failure = error.failure.unwrap();
        assert_eq!(failure.kind, FailureKind::Http4xx);
        assert_eq!(failure.http_status, Some(409));
    }

    #[test]
    fn a_failed_probe_past_the_expiry_reads_as_claim_expired() {
        let auth = CloudError {
            kind: CloudErrorKind::Auth,
            ..convert(401)
        };
        for probe in [auth, convert(503)] {
            let status = probe.failure.unwrap().http_status;
            let error = organization_expired(probe, "org-1");
            assert_eq!(error.kind, CloudErrorKind::Generic);
            assert_eq!(error.code(), CloudErrorCode::ClaimExpired);
            assert!(error.message.contains("org-1"));
            assert!(error.message.contains("clickhousectl cloud trial start"));
            assert_eq!(error.failure.unwrap().http_status, status);
        }
    }

    #[test]
    fn claim_report_carries_the_link_and_expiry() {
        let report = ClaimReport {
            organization_id: "org-1",
            claim_url: "https://console.example/claim/t",
            expires_at: Some("2099-12-31T23:59:59Z".into()),
            browser_opened: false,
            state: None,
            claimed_at: None,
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

    fn convert_get(status: u16) -> CloudError {
        CloudClient::for_tests("http://127.0.0.1:1/v1", None).convert_claim_get_error(
            clickhouse_cloud_api::Error::Api {
                status,
                message: "refused by-the-api".into(),
            },
            "org-1",
        )
    }

    #[test]
    fn claim_status_errors_map_only_403_and_keep_the_failure() {
        let refused = convert_get(403);
        assert_eq!(refused.kind, CloudErrorKind::Generic);
        assert_eq!(
            refused.details.as_ref().unwrap().code,
            CloudErrorCode::NotClaimable
        );
        assert!(refused.message.contains("org-1"));
        assert!(!refused.message.contains("by-the-api"));
        assert_eq!(refused.failure.unwrap().http_status, Some(403));

        assert_eq!(convert_get(401).kind, CloudErrorKind::Auth);
        for status in [409, 500] {
            let error = convert_get(status);
            assert_eq!(error.kind, CloudErrorKind::Generic, "{status}");
            assert!(error.details.is_none(), "{status}");
        }
    }

    #[test]
    fn a_rate_limit_drops_the_response_text_and_keeps_its_retry_after() {
        let client = CloudClient::for_tests("http://127.0.0.1:1/v1", None);
        let rate_limited = || clickhouse_cloud_api::Error::RateLimited {
            message: "slow down by-the-api".into(),
            retry_after: Some(std::time::Duration::from_secs(7)),
        };
        for error in [
            client.convert_claim_create_error(rate_limited(), "org-1"),
            client.convert_claim_get_error(rate_limited(), "org-1"),
        ] {
            assert!(!error.message.contains("by-the-api"));
            assert!(error.message.contains("org-1"));
            assert!(error.details.is_none());
            assert_eq!(error.retry_after, Some(std::time::Duration::from_secs(7)));
            let failure = error.failure.unwrap();
            assert_eq!(failure.kind, FailureKind::RateLimited);
            assert_eq!(failure.http_status, Some(429));
        }
    }

    #[test]
    fn claim_status_strings_map_to_states_and_an_unknown_one_is_named() {
        for (status, state) in [
            ("pending", ClaimState::Pending),
            ("claimed", ClaimState::Claimed),
            ("denied", ClaimState::Denied),
        ] {
            assert_eq!(ClaimState::from_status(status).unwrap(), state);
        }
        let error = ClaimState::from_status("expired-ish").unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Generic);
        assert!(error.message.contains("expired-ish"));
    }

    fn status_report(
        status: Option<ClaimStatus>,
        saved_expires_at: Option<&str>,
        now: &str,
    ) -> serde_json::Value {
        let expires = saved_expires_at.map(|s| s.parse().unwrap());
        let now = now.parse().unwrap();
        serde_json::to_value(ClaimStatusReport::new("org-1", status, expires, now).unwrap())
            .unwrap()
    }

    fn api_status(status: &str, claimed_at: Option<&str>) -> ClaimStatus {
        ClaimStatus {
            status: Some(status.into()),
            claimed_at: claimed_at.map(|claimed_at| claimed_at.parse().unwrap()),
        }
    }

    #[test]
    fn claim_status_report_carries_expiry_when_unclaimed_and_claimed_at_only_for_claimed() {
        let now = "2026-12-15T12:00:00Z";
        let expires = Some("2026-12-17T11:12:00Z");
        let rem_secs = 47 * 3600 + 12 * 60;
        let at = Some("2099-01-02T03:04:05Z");
        let cases = [
            (
                None,
                expires,
                serde_json::json!({
                    "organization_id": "org-1",
                    "state": "unclaimed",
                    "expires_at": "2026-12-17T11:12:00Z",
                    "remaining": "47h 12m",
                    "remaining_seconds": rem_secs,
                }),
            ),
            (
                Some(api_status("pending", at)),
                expires,
                serde_json::json!({
                    "organization_id": "org-1",
                    "state": "pending",
                    "expires_at": "2026-12-17T11:12:00Z",
                    "remaining": "47h 12m",
                    "remaining_seconds": rem_secs,
                }),
            ),
            (
                Some(api_status("denied", at)),
                Some("2026-12-15T11:00:00Z"),
                serde_json::json!({
                    "organization_id": "org-1",
                    "state": "denied",
                    "expires_at": "2026-12-15T11:00:00Z",
                    "remaining": "expired",
                    "remaining_seconds": 0,
                }),
            ),
            (
                None,
                None,
                serde_json::json!({"organization_id": "org-1", "state": "unclaimed"}),
            ),
            (
                Some(api_status("claimed", at)),
                expires,
                serde_json::json!({
                    "organization_id": "org-1",
                    "state": "claimed",
                    "claimed_at": "2099-01-02T03:04:05Z",
                }),
            ),
            (
                Some(api_status("claimed", None)),
                expires,
                serde_json::json!({"organization_id": "org-1", "state": "claimed"}),
            ),
        ];
        for (status, saved_expires, expected) in cases {
            assert_eq!(status_report(status, saved_expires, now), expected);
        }
    }

    #[test]
    fn status_reminder_covers_unclaimed_pending_denied_and_omits_claimed() {
        let now: jiff::Timestamp = "2026-12-15T12:00:00Z".parse().unwrap();
        let later: jiff::Timestamp = "2026-12-17T11:52:00Z".parse().unwrap();
        let soon: jiff::Timestamp = "2026-12-15T12:52:00Z".parse().unwrap();
        let past: jiff::Timestamp = "2026-12-15T11:00:00Z".parse().unwrap();

        for status in [
            None,
            Some(api_status("pending", None)),
            Some(api_status("denied", None)),
        ] {
            let report = ClaimStatusReport::new("org-1", status.clone(), Some(later), now).unwrap();
            let reminder = status_reminder(&report).unwrap();
            assert!(!reminder.starts_with("WARNING:"), "{reminder}");
            assert!(reminder.contains("47h 52m remaining"), "{reminder}");
            assert!(
                reminder.contains("clickhousectl cloud trial claim"),
                "{reminder}"
            );
            assert!(reminder.contains("$300"), "{reminder}");

            let soon_report = ClaimStatusReport::new("org-1", status, Some(soon), now).unwrap();
            let soon_reminder = status_reminder(&soon_report).unwrap();
            assert!(soon_reminder.starts_with("WARNING:"), "{soon_reminder}");
            assert!(soon_reminder.contains("52m"), "{soon_reminder}");
            assert!(
                soon_reminder.contains("permanently deleted"),
                "{soon_reminder}"
            );
            assert!(
                soon_reminder.contains("clickhousectl cloud trial claim"),
                "{soon_reminder}"
            );
        }

        let expired_report = ClaimStatusReport::new("org-1", None, Some(past), now).unwrap();
        let expired_reminder = status_reminder(&expired_report).unwrap();
        assert!(expired_reminder.contains("expired"), "{expired_reminder}");
        assert!(
            expired_reminder.contains("clickhousectl cloud trial claim"),
            "{expired_reminder}"
        );
        assert!(
            expired_reminder.contains("clickhousectl cloud trial start"),
            "{expired_reminder}"
        );

        let claimed_report =
            ClaimStatusReport::new("org-1", Some(api_status("claimed", None)), Some(soon), now)
                .unwrap();
        assert!(status_reminder(&claimed_report).is_none());
    }

    #[test]
    fn claim_status_without_a_status_or_with_an_unknown_one_fails() {
        let now: jiff::Timestamp = "2026-12-15T12:00:00Z".parse().unwrap();
        for status in [ClaimStatus::default(), api_status("revoked", None)] {
            let error = ClaimStatusReport::new("org-1", Some(status), None, now).unwrap_err();
            assert_eq!(error.kind, CloudErrorKind::Generic);
        }
    }
}
