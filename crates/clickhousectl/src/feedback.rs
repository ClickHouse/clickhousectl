//! Explicit free-text feedback (`clickhousectl feedback`).
//!
//! Running the command is explicit consent, so it is not gated by telemetry
//! preferences or `DO_NOT_TRACK`. Sends synchronously via
//! [`crate::http::clickhouse_client_builder`] and decides delivery from the
//! HTTP status alone. When Cloud credentials are active, performs a quiet
//! best-effort `whoami` to attach only auth kind and organization IDs (never
//! user/key PII or organization names).

use std::time::Duration;

use clickhouse_cloud_api::models::Whoami;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::cli::FeedbackArgs;
use crate::client_facts::{ClientFacts, real_env_lookup};
use crate::cloud::client::{AuthSource, CloudClient};
use crate::error::{Error, Result};

const DEFAULT_ENDPOINT: &str = "https://chctl.clickhouse.com/v1/feedback";
/// Overrides the ingest endpoint for integration tests and local worker dev.
const URL_ENV: &str = "CHCTL_FEEDBACK_URL";
const SEND_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum message length in Unicode scalar values after trim + NFC, matching
/// the ingest worker's cap.
const MAX_MESSAGE_CHARS: usize = 500;

#[derive(serde::Serialize)]
struct Payload<'a> {
    message: &'a str,
    #[serde(flatten)]
    client: ClientFacts,
    #[serde(flatten)]
    cloud: CloudIdentity,
}

#[derive(serde::Serialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum CloudAuth {
    #[default]
    None,
    ApiKey,
    Oauth,
}

impl From<AuthSource> for CloudAuth {
    fn from(source: AuthSource) -> Self {
        match source {
            AuthSource::CliFlags | AuthSource::CredentialsFile | AuthSource::EnvVars => {
                Self::ApiKey
            }
            AuthSource::OAuthTokens => Self::Oauth,
        }
    }
}

/// Privacy boundary: carries only auth kind and org IDs extracted by
/// [`organization_ids`], never serialized `Whoami` fields.
#[derive(serde::Serialize, Debug, Default, PartialEq, Eq)]
struct CloudIdentity {
    cloud_auth: CloudAuth,
    org_ids: Vec<Uuid>,
}

/// Matches the ingest worker's `MAX_ORG_IDS` cap after deduplication.
const MAX_ORG_IDS: usize = 100;

fn organization_ids(identity: &Whoami) -> Vec<Uuid> {
    let ids: Vec<Uuid> = match identity {
        Whoami::WhoamiApiKey(key) => key.organization_id.into_iter().collect(),
        Whoami::WhoamiUser(user) => user
            .organizations
            .iter()
            .flatten()
            .filter_map(|organization| organization.organization_id)
            .collect(),
        Whoami::Unknown(_) => Vec::new(),
    };
    let mut seen = std::collections::HashSet::new();
    ids.into_iter()
        .filter(|id| seen.insert(*id))
        .take(MAX_ORG_IDS)
        .collect()
}

fn whoami_timeout() -> Duration {
    crate::timing::duration_override(
        crate::timing::FEEDBACK_WHOAMI_TIMEOUT_ENV,
        crate::cloud::auth::VERIFY_TIMEOUT,
    )
}

/// Best-effort single `whoami` lookup when credentials exist: never prompts,
/// refreshes tokens, retries, or modifies credential files.
async fn cloud_identity() -> CloudIdentity {
    let Ok(client) = CloudClient::new_with_timeout(None, None, None, whoami_timeout()) else {
        return CloudIdentity::default();
    };
    let org_ids = match client.get_whoami().await {
        Ok(identity) => organization_ids(&identity),
        Err(_) => Vec::new(),
    };
    CloudIdentity {
        cloud_auth: client.auth_source().into(),
        org_ids,
    }
}

#[derive(Debug, PartialEq, Eq)]
enum InvalidMessage {
    Empty,
    TooLong(usize),
    ControlCharacter,
}

impl std::fmt::Display for InvalidMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("the feedback message is empty"),
            Self::TooLong(chars) => write!(
                f,
                "the feedback message is {chars} characters long; the limit is {MAX_MESSAGE_CHARS}"
            ),
            Self::ControlCharacter => f.write_str(
                "the feedback message contains a control character; only newline and tab are allowed",
            ),
        }
    }
}

/// Trim, NFC-normalize (matching how the worker stores and counts length),
/// and validate control characters and length.
fn validate(message: &str) -> std::result::Result<String, InvalidMessage> {
    let message: String = message.trim().nfc().collect();
    if message.is_empty() {
        return Err(InvalidMessage::Empty);
    }
    if message
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(InvalidMessage::ControlCharacter);
    }
    let chars = message.chars().count();
    if chars > MAX_MESSAGE_CHARS {
        return Err(InvalidMessage::TooLong(chars));
    }
    Ok(message)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rejection {
    Invalid,
    /// Worker returns 413 for both oversized bodies and over-length messages.
    TooLarge,
    RateLimited,
    Unavailable,
    Refused,
}

impl Rejection {
    fn from_status(status: u16) -> Self {
        match status {
            400 => Self::Invalid,
            413 => Self::TooLarge,
            429 => Self::RateLimited,
            500.. => Self::Unavailable,
            _ => Self::Refused,
        }
    }
}

impl std::fmt::Display for Rejection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "the feedback service rejected the message as invalid",
            Self::TooLarge => "the request was too large for the feedback service",
            Self::RateLimited => "too many feedback messages were sent recently; try again later",
            Self::Unavailable => "the feedback service is unavailable; try again later",
            Self::Refused => "the feedback service refused the request",
        })
    }
}

fn rejection(status: u16) -> Error {
    let reason = Rejection::from_status(status);
    Error::Feedback(format!("Feedback was not sent: {reason} (HTTP {status})"))
}

fn describe_timeout(timeout: Duration) -> String {
    if timeout.subsec_nanos() == 0 {
        format!("{}s", timeout.as_secs())
    } else {
        format!("{}ms", timeout.as_millis())
    }
}

pub async fn run(args: FeedbackArgs, json: bool) -> Result<()> {
    let joined = args.message.join(" ");
    let message = validate(&joined).map_err(|invalid| {
        Error::Usage(Box::new(clap::Error::raw(
            clap::error::ErrorKind::ValueValidation,
            format!("{invalid}\n"),
        )))
    })?;
    let payload = Payload {
        message: &message,
        client: ClientFacts::detect(&real_env_lookup),
        cloud: cloud_identity().await,
    };
    let url = std::env::var(URL_ENV).unwrap_or_else(|_| DEFAULT_ENDPOINT.to_string());
    send(&url, &payload).await?;

    let length = message.chars().count();
    if json {
        #[derive(serde::Serialize)]
        struct Output {
            sent: bool,
            length: usize,
        }
        let output = Output { sent: true, length };
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("Thanks! Your feedback was sent to the clickhousectl team.");
    }
    Ok(())
}

async fn send(url: &str, payload: &Payload<'_>) -> Result<()> {
    let timeout =
        crate::timing::duration_override(crate::timing::FEEDBACK_SEND_TIMEOUT_ENV, SEND_TIMEOUT);
    let client = crate::http::clickhouse_client_builder()
        .timeout(timeout)
        .build()?;
    let response = client.post(url).json(payload).send().await.map_err(|e| {
        Error::Feedback(if e.is_timeout() {
            format!(
                "Feedback was not sent: the feedback service did not respond within {}",
                describe_timeout(timeout)
            )
        } else {
            format!("Feedback was not sent: could not reach the feedback service: {e}")
        })
    })?;
    let status = response.status();
    if status.is_success() {
        Ok(())
    } else {
        Err(rejection(status.as_u16()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_whitespace_only_messages_are_refused() {
        for message in ["", " ", "   \n\t  "] {
            assert_eq!(validate(message), Err(InvalidMessage::Empty), "{message:?}");
        }
    }

    #[test]
    fn the_message_is_trimmed_before_it_is_checked() {
        assert_eq!(
            validate("  needs a wait flag \n").as_deref(),
            Ok("needs a wait flag")
        );
        let padded = format!("  {}  ", "a".repeat(MAX_MESSAGE_CHARS));
        assert_eq!(validate(&padded).map(|m| m.len()), Ok(MAX_MESSAGE_CHARS));
    }

    #[test]
    fn the_cap_counts_unicode_scalar_values_not_bytes() {
        for unit in ["a", "é", "日", "😀"] {
            let at_cap = unit.repeat(MAX_MESSAGE_CHARS);
            assert_eq!(validate(&at_cap).as_deref(), Ok(at_cap.as_str()), "{unit}");
            let over = unit.repeat(MAX_MESSAGE_CHARS + 1);
            assert_eq!(
                validate(&over),
                Err(InvalidMessage::TooLong(MAX_MESSAGE_CHARS + 1)),
                "{unit}"
            );
        }
    }

    #[test]
    fn control_characters_other_than_newline_and_tab_are_refused() {
        for c in [
            '\0', '\u{7}', '\u{8}', '\r', '\u{b}', '\u{1b}', '\u{7f}', '\u{85}', '\u{9b}',
        ] {
            let message = format!("before{c}after");
            assert_eq!(
                validate(&message),
                Err(InvalidMessage::ControlCharacter),
                "{c:?}"
            );
        }
        assert_eq!(
            validate("line one\nline two\tindented").as_deref(),
            Ok("line one\nline two\tindented")
        );
    }

    #[test]
    fn a_control_character_is_refused_even_in_an_overlong_message() {
        let message = format!("{}\u{1b}", "a".repeat(MAX_MESSAGE_CHARS + 1));
        assert_eq!(validate(&message), Err(InvalidMessage::ControlCharacter));
    }

    #[test]
    fn the_cap_is_measured_after_nfc_expansion() {
        // Composition exclusions: NFC leaves each of these decomposed, so
        // U+0958 becomes two scalar values and U+FB2C three.
        for (unit, expanded) in [("\u{0958}", 2), ("\u{FB2C}", 3)] {
            assert_eq!(
                validate(unit).map(|m| m.chars().count()),
                Ok(expanded),
                "{unit:?}"
            );
            let fits = unit.repeat(MAX_MESSAGE_CHARS / expanded);
            let fits_chars = MAX_MESSAGE_CHARS / expanded * expanded;
            assert_eq!(
                validate(&fits).map(|m| m.chars().count()),
                Ok(fits_chars),
                "{unit:?}"
            );
            let over = unit.repeat(MAX_MESSAGE_CHARS / expanded + 1);
            assert_eq!(
                validate(&over),
                Err(InvalidMessage::TooLong(fits_chars + expanded)),
                "{unit:?}"
            );
        }
    }

    #[test]
    fn decomposed_text_is_composed_before_it_is_counted_and_sent() {
        let decomposed = "e\u{301}";
        assert_eq!(decomposed.chars().count(), 2);
        assert_eq!(validate(decomposed).as_deref(), Ok("\u{e9}"));
        let at_cap = decomposed.repeat(MAX_MESSAGE_CHARS);
        assert_eq!(
            validate(&at_cap).map(|m| m.chars().count()),
            Ok(MAX_MESSAGE_CHARS)
        );
    }

    #[test]
    fn each_unsuccessful_status_maps_to_its_rejection() {
        for (status, expected) in [
            (400, Rejection::Invalid),
            (413, Rejection::TooLarge),
            (429, Rejection::RateLimited),
            (500, Rejection::Unavailable),
            (502, Rejection::Unavailable),
            (503, Rejection::Unavailable),
            (599, Rejection::Unavailable),
            (401, Rejection::Refused),
            (403, Rejection::Refused),
            (404, Rejection::Refused),
            (302, Rejection::Refused),
        ] {
            assert_eq!(Rejection::from_status(status), expected, "{status}");
        }
    }

    const ORG_A: &str = "0b1c2d3e-1211-4000-8000-00000000000a";
    const ORG_B: &str = "4f5a6b7c-1211-4000-8000-00000000000b";
    const USER_ID: &str = "5fae43a3-1211-4000-8000-0000000000aa";
    const KEY_ID: &str = "c0ffee00-1211-4000-8000-0000000000cc";
    const EMAIL: &str = "ada@example.com";
    const PERSON: &str = "Ada Lovelace";
    const KEY_NAME: &str = "ci-deploy-key";
    const ORG_NAME: &str = "Analytical Engines Ltd";

    fn whoami(value: serde_json::Value) -> Whoami {
        serde_json::from_value(value).unwrap()
    }

    fn api_key_identity() -> Whoami {
        whoami(serde_json::json!({
            "actorType": "apiKey",
            "keyId": KEY_ID,
            "name": KEY_NAME,
            "organizationId": ORG_A,
        }))
    }

    fn user_identity() -> Whoami {
        whoami(serde_json::json!({
            "actorType": "user",
            "userId": USER_ID,
            "email": EMAIL,
            "name": PERSON,
            "organizations": [
                {"organizationId": ORG_A, "organizationName": ORG_NAME},
                {"organizationName": "no id"},
                {"organizationId": ORG_B, "organizationName": "Second"},
            ],
        }))
    }

    fn uuids(ids: &[&str]) -> Vec<Uuid> {
        ids.iter().map(|id| Uuid::parse_str(id).unwrap()).collect()
    }

    #[test]
    fn an_api_key_names_only_the_organization_that_owns_it() {
        assert!(matches!(api_key_identity(), Whoami::WhoamiApiKey(_)));
        assert_eq!(organization_ids(&api_key_identity()), uuids(&[ORG_A]));
        let without_org = whoami(serde_json::json!({"actorType": "apiKey", "keyId": KEY_ID}));
        assert_eq!(organization_ids(&without_org), Vec::<Uuid>::new());
    }

    #[test]
    fn a_user_names_every_organization_it_belongs_to() {
        assert!(matches!(user_identity(), Whoami::WhoamiUser(_)));
        assert_eq!(organization_ids(&user_identity()), uuids(&[ORG_A, ORG_B]));
        let no_orgs = whoami(serde_json::json!({"actorType": "user", "userId": USER_ID}));
        assert_eq!(organization_ids(&no_orgs), Vec::<Uuid>::new());
    }

    #[test]
    fn org_ids_are_deduplicated_and_capped_at_the_worker_limit() {
        let ids: Vec<Uuid> = (0..MAX_ORG_IDS as u128 + 20).map(Uuid::from_u128).collect();
        let organizations: Vec<serde_json::Value> = ids
            .iter()
            .flat_map(|id| [id, id])
            .map(|id| serde_json::json!({"organizationId": id}))
            .collect();
        let identity = whoami(serde_json::json!({
            "actorType": "user",
            "userId": USER_ID,
            "organizations": organizations,
        }));
        assert_eq!(organization_ids(&identity), ids[..MAX_ORG_IDS]);
    }

    #[test]
    fn an_unrecognised_caller_names_no_organization() {
        let robot = whoami(serde_json::json!({
            "actorType": "robot",
            "organizationId": ORG_A,
            "organizations": [{"organizationId": ORG_B}],
        }));
        assert!(matches!(robot, Whoami::Unknown(_)));
        assert_eq!(organization_ids(&robot), Vec::<Uuid>::new());
    }

    #[test]
    fn every_credential_source_maps_to_the_closed_vocabulary() {
        for (source, expected) in [
            (AuthSource::CliFlags, "api_key"),
            (AuthSource::CredentialsFile, "api_key"),
            (AuthSource::EnvVars, "api_key"),
            (AuthSource::OAuthTokens, "oauth"),
        ] {
            let kind = CloudAuth::from(source);
            assert_eq!(serde_json::to_value(kind).unwrap(), expected, "{source:?}");
        }
        assert_eq!(serde_json::to_value(CloudAuth::None).unwrap(), "none");
    }

    #[test]
    fn the_payload_carries_org_ids_but_never_who_the_caller_is() {
        for (identity, kind, expected) in [
            (api_key_identity(), CloudAuth::ApiKey, vec![ORG_A]),
            (user_identity(), CloudAuth::Oauth, vec![ORG_A, ORG_B]),
        ] {
            let payload = Payload {
                message: "needs a wait flag",
                client: ClientFacts::detect(&|_| None),
                cloud: CloudIdentity {
                    cloud_auth: kind,
                    org_ids: organization_ids(&identity),
                },
            };
            let wire = serde_json::to_string(&payload).unwrap();
            for secret in [USER_ID, KEY_ID, EMAIL, PERSON, KEY_NAME, ORG_NAME] {
                assert!(!wire.contains(secret), "{secret} leaked into {wire}");
            }
            for field in ["userId", "keyId", "email", "name", "actorType"] {
                assert!(!wire.contains(&format!("\"{field}\"")), "{field} in {wire}");
            }
            let value: serde_json::Value = serde_json::from_str(&wire).unwrap();
            assert_eq!(value["org_ids"], serde_json::json!(expected));
            assert_eq!(value["cloud_auth"], serde_json::to_value(kind).unwrap());
        }
    }

    #[test]
    fn a_rejection_is_a_feedback_error_naming_the_status() {
        for status in [400, 403, 413, 429, 503] {
            let Error::Feedback(message) = rejection(status) else {
                panic!("{status} is not a feedback error");
            };
            assert!(message.contains(&format!("HTTP {status}")), "{message}");
        }
    }

    #[test]
    fn without_credentials_the_payload_says_none_and_names_no_org() {
        let payload = Payload {
            message: "needs a wait flag",
            client: ClientFacts::detect(&|_| None),
            cloud: CloudIdentity::default(),
        };
        let value = serde_json::to_value(&payload).unwrap();
        assert_eq!(value["cloud_auth"], "none");
        assert_eq!(value["org_ids"], serde_json::json!([]));
    }

    #[test]
    fn the_payload_keys_follow_the_wire_contract() {
        let payload = Payload {
            message: "m",
            client: ClientFacts::detect(&|_| None),
            cloud: CloudIdentity::default(),
        };
        let value = serde_json::to_value(&payload).unwrap();
        let keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "message",
                "is_agent",
                "agent",
                "ci",
                "version",
                "os",
                "arch",
                "cloud_auth",
                "org_ids"
            ]
        );
        assert_eq!(value["message"], "m");
        assert_eq!(value["version"], crate::build_info::VERSION);
        assert_eq!(value["os"], std::env::consts::OS);
        assert_eq!(value["arch"], std::env::consts::ARCH);
        assert_eq!(value["ci"], false);
    }
}
