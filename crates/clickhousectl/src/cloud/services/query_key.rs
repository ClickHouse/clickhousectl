//! Binds the caller's own API key to a service's Query API endpoint on first
//! use (creating the endpoint with `sql_console_admin` if absent, or preserving
//! existing roles) without creating keys or writing local state.

use crate::backoff::Backoff;
use crate::cloud::client::{CloudClient, CloudError, Result as CloudResult};
use crate::cloud::credentials;
use crate::cloud::output::{CloudErrorCode, CloudErrorDetail};
use crate::failure::{ApiFailure, FailureKind, FailureStage, ProvisioningState};
use clickhouse_cloud_api::models::{
    ApiKey, InstanceServiceQueryApiEndpointsPostRequest, QueryEndpointRole,
    ServiceQueryAPIEndpoint, Whoami,
};
use std::time::Duration;

/// Required by the API on endpoint creation even though CLI calls are non-browser.
const ALLOWED_ORIGINS: &str = "*";

fn require_field<T>(value: Option<T>, field: &str) -> CloudResult<T> {
    value.ok_or_else(|| {
        CloudError::new(format!(
            "the API response is missing required field '{field}'"
        ))
    })
}

/// Retry policy for newly created API keys propagating to the query-endpoint
/// service (which briefly returns 400 until it sees the key). `timeout` bounds
/// starting new attempts without canceling an in-flight request.
#[derive(Debug, Clone, Copy)]
pub(crate) struct KeyPropagation {
    pub(crate) timeout: Duration,
    pub(crate) initial_backoff: Duration,
    pub(crate) max_backoff: Duration,
}

pub(crate) const KEY_PROPAGATION: KeyPropagation = KeyPropagation {
    timeout: Duration::from_secs(30),
    initial_backoff: Duration::from_secs(1),
    max_backoff: Duration::from_secs(8),
};

fn key_propagation() -> KeyPropagation {
    KeyPropagation {
        timeout: crate::timing::duration_override(
            crate::timing::KEY_PROPAGATION_TIMEOUT_ENV,
            KEY_PROPAGATION.timeout,
        ),
        ..KEY_PROPAGATION
    }
}

/// Retry any `400` during propagation: the missing-key response has no fixed
/// error code, and the request is built from just-read config so real 400s are rare.
fn key_propagation_error(error: &clickhouse_cloud_api::Error) -> bool {
    matches!(error, clickhouse_cloud_api::Error::Api { status: 400, .. })
}

const KEY_PROPAGATION_NOTICE: &str =
    "Waiting for the Query API endpoint to accept the API key binding...";

pub(super) async fn upsert_until_key_propagates<T, F, Fut>(
    propagation: KeyPropagation,
    mut upsert: F,
) -> Result<T, clickhouse_cloud_api::Error>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, clickhouse_cloud_api::Error>>,
{
    let mut backoff = Backoff::new(propagation.initial_backoff, propagation.max_backoff)
        .with_deadline(tokio::time::Instant::now() + propagation.timeout);
    let mut waiting = false;

    loop {
        let error = match upsert().await {
            Ok(value) => return Ok(value),
            Err(error) if key_propagation_error(&error) => error,
            Err(error) => return Err(error),
        };
        if backoff.expired() {
            return Err(error);
        }
        if !waiting {
            eprintln!("{KEY_PROPAGATION_NOTICE}");
            waiting = true;
        }
        crate::failure::note_retry();
        tokio::time::sleep(backoff.next_delay()).await;
    }
}

/// Require `openApiKeys` on an existing endpoint: upsert replaces the list
/// wholesale, so treating an omitted field as empty would revoke existing keys.
pub(crate) fn existing_open_api_keys(
    endpoint: ServiceQueryAPIEndpoint,
) -> CloudResult<Vec<String>> {
    endpoint.open_api_keys.ok_or_else(|| {
        CloudError::new(
            "the query endpoint response is missing field 'openApiKeys', so the keys currently \
             bound to the endpoint are unknown; binding a new key would revoke them",
        )
    })
}

/// Read an existing endpoint's fields to echo back on bind. Refuses an absent
/// `roles` field rather than overwriting endpoint-wide roles with defaults;
/// `allowedOrigins` is optional on both sides and passed through as-is.
async fn read_bind_endpoint(
    client: &CloudClient,
    org_id: &str,
    service_id: &str,
) -> CloudResult<Option<InstanceServiceQueryApiEndpointsPostRequest>> {
    let at_stage = |error: CloudError| error.at_stage(FailureStage::EndpointGet);
    let Some(mut endpoint) = client
        .get_query_endpoint_for_binding(org_id, service_id)
        .await
        .map_err(at_stage)?
    else {
        return Ok(None);
    };
    let roles = endpoint.roles.take();
    let allowed_origins = endpoint.allowed_origins.take();
    let open_api_keys = existing_open_api_keys(endpoint).map_err(at_stage)?;
    let roles = require_field(roles, "query endpoint roles").map_err(at_stage)?;
    Ok(Some(InstanceServiceQueryApiEndpointsPostRequest {
        roles,
        open_api_keys,
        allowed_origins,
    }))
}

fn same_key(a: &str, b: &str) -> bool {
    match (uuid::Uuid::parse_str(a), uuid::Uuid::parse_str(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

fn merged_open_api_keys(existing: Vec<String>, api_key_uuid: &str, gone: &[String]) -> Vec<String> {
    let mut merged: Vec<String> = Vec::with_capacity(existing.len() + 1);
    for key in existing {
        if !same_key(&key, api_key_uuid) && gone.contains(&key) {
            continue;
        }
        if !merged.contains(&key) {
            merged.push(key);
        }
    }
    if !merged.iter().any(|key| same_key(key, api_key_uuid)) {
        merged.push(api_key_uuid.to_string());
    }
    merged
}

fn build_bind_endpoint_request(
    existing: Option<&InstanceServiceQueryApiEndpointsPostRequest>,
    open_api_keys: Vec<String>,
) -> InstanceServiceQueryApiEndpointsPostRequest {
    match existing {
        Some(existing) => InstanceServiceQueryApiEndpointsPostRequest {
            roles: existing.roles.clone(),
            open_api_keys,
            allowed_origins: existing.allowed_origins.clone(),
        },
        None => InstanceServiceQueryApiEndpointsPostRequest {
            // Scoped to this service's Query API endpoint; does not grant an org-level role.
            roles: vec![QueryEndpointRole::SqlConsoleAdmin],
            open_api_keys,
            allowed_origins: Some(ALLOWED_ORIGINS.to_string()),
        },
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CallerKeyBinding {
    /// Key was merged or endpoint was created; still needs to propagate to the Query API.
    Bound,
    /// Key was already listed and nothing was pruned, so no upsert was sent;
    /// a concurrent bind may still be propagating.
    AlreadyBound { caller_uuid: String },
}

pub(crate) fn bound_caller_key_rejected_error(
    service_id: &str,
    org_id: &str,
    caller_uuid: &str,
    waited: Duration,
) -> CloudError {
    let inspect = format!(
        "clickhousectl cloud clickhouse query-endpoint get --clickhouse {service_id} --org {org_id}"
    );
    let message = format!(
        "the authenticated API key {caller_uuid} is already bound to the Query API endpoint of \
         service {service_id}, yet the Query API still rejected it after waiting {}s. Nothing \
         was changed. Likely causes: the endpoint's roles or allowed origins, the key's IP \
         access list not covering this machine, or the key's role. Inspect the endpoint \
         with\n  {inspect}\nand the key with\n  clickhousectl cloud key get --key {caller_uuid} \
         --org {org_id}",
        waited.as_secs()
    );
    CloudError::new(message.clone())
        .with_failure(ApiFailure::new(FailureKind::Timeout))
        .with_details(CloudErrorDetail {
            code: CloudErrorCode::QueryKeyBoundRejected,
            message,
            host: None,
            port: None,
            command: Some(inspect),
            api_key_id: Some(caller_uuid.to_string()),
        })
}

#[cfg(feature = "experimental-claimable")]
fn bind_forbidden_for_trial(
    error: CloudError,
    caller_uuid: &str,
    https_url: Option<&str>,
) -> CloudError {
    if error.failure.and_then(|failure| failure.http_status) != Some(403) {
        return error;
    }
    let trimmed = error.message.trim();
    let api_reason =
        (!trimmed.is_empty() && !trimmed.eq_ignore_ascii_case("FORBIDDEN")).then_some(trimmed);
    let message = crate::cloud::grant::trial_query_api_forbidden_message(api_reason, https_url);
    CloudError {
        message: message.clone(),
        details: Some(Box::new(CloudErrorDetail {
            code: CloudErrorCode::QueryKeyBindForbidden,
            message,
            host: None,
            port: None,
            command: Some("clickhousectl cloud trial claim".to_string()),
            api_key_id: Some(caller_uuid.to_string()),
        })),
        ..error
    }
}

fn bind_forbidden_or(
    error: CloudError,
    service_id: &str,
    org_id: &str,
    caller_uuid: &str,
) -> CloudError {
    if error.failure.and_then(|failure| failure.http_status) != Some(403) {
        return error;
    }
    let inspect = format!(
        "clickhousectl cloud clickhouse query-endpoint get --clickhouse {service_id} --org {org_id}"
    );
    let message = format!(
        "the authenticated API key {caller_uuid} must be bound to the Query API endpoint of \
         service {service_id} before it can query it, and the Cloud API refused the binding \
         ({}). Nothing was changed. Binding needs write access, so bind this key with an API \
         key that has it:\n  clickhousectl cloud clickhouse query-endpoint create --clickhouse {service_id} \
         --role <ROLE> --open-api-key {caller_uuid} --org {org_id}\n(add \
         --allowed-origins '*' when the service has no endpoint yet). --role replaces the \
         endpoint's roles for every bound key; read them first with\n  {inspect}",
        error.message
    );
    CloudError {
        message: message.clone(),
        details: Some(Box::new(CloudErrorDetail {
            code: CloudErrorCode::QueryKeyBindForbidden,
            message,
            host: None,
            port: None,
            command: Some(inspect),
            api_key_id: Some(caller_uuid.to_string()),
        })),
        ..error
    }
}

fn caller_key_uuid(identity: &Whoami, org_id: &str) -> CloudResult<String> {
    const PREFIX: &str = "cannot bind the caller's API key to the query endpoint";
    let key = match identity {
        Whoami::WhoamiApiKey(key) => key,
        Whoami::WhoamiUser(_) => {
            return Err(CloudError::new(format!(
                "{PREFIX}: the Cloud API identified the caller as a user, not an API key"
            )));
        }
        Whoami::Unknown(_) => {
            return Err(CloudError::new(format!(
                "{PREFIX}: the Cloud API identified the caller as an unrecognized actor type"
            )));
        }
    };
    let key_id = key
        .key_id
        .as_deref()
        .filter(|key_id| !key_id.is_empty())
        .ok_or_else(|| {
            CloudError::new(format!(
                "{PREFIX}: the identity response is missing field 'keyId'"
            ))
        })?;
    let key_org = key.organization_id.ok_or_else(|| {
        CloudError::new(format!(
            "{PREFIX}: the identity response is missing field 'organizationId'"
        ))
    })?;
    if uuid::Uuid::parse_str(org_id).ok() != Some(key_org) {
        return Err(CloudError::new(format!(
            "{PREFIX}: the API key belongs to organization {key_org}, not {org_id}"
        )));
    }
    Ok(key_id.to_string())
}

fn bound_key_is_gone(lookup: &CloudResult<Option<ApiKey>>) -> bool {
    matches!(lookup, Ok(None))
}

/// Find bound keys confirmed deleted so they can be pruned before upsert
/// (leaving a deleted key in `openApiKeys` causes subsequent upserts to fail
/// with 400). Failed lookups keep the binding rather than aborting or revoking.
async fn dangling_bound_keys(
    client: &CloudClient,
    org_id: &str,
    bound: &[String],
    caller_uuid: &str,
) -> Vec<String> {
    let mut gone: Vec<String> = Vec::new();
    for key in bound {
        if same_key(key, caller_uuid) || gone.contains(key) {
            continue;
        }
        let lookup = client.get_api_key_if_exists(org_id, key).await;
        if bound_key_is_gone(&lookup) {
            gone.push(key.clone());
        }
    }
    gone
}

/// Bind the caller's API key to the service's query endpoint (creating it if absent).
/// Read-merge-upsert is not serialized across processes: concurrent binds of the same
/// key write the same list, and a dropped sibling binding is restored on its next run.
pub(crate) async fn bind_caller_query_key(
    client: &CloudClient,
    org_id: &str,
    service_id: &str,
    https_url: Option<&str>,
) -> CloudResult<CallerKeyBinding> {
    #[cfg(not(feature = "experimental-claimable"))]
    let _ = https_url;
    let identity = client
        .get_whoami()
        .await
        .map_err(|error| error.at_stage(FailureStage::Whoami))?;
    let caller_uuid =
        caller_key_uuid(&identity, org_id).map_err(|error| error.at_stage(FailureStage::Whoami))?;

    let existing = match read_bind_endpoint(client, org_id, service_id).await {
        Ok(existing) => existing,
        #[cfg(feature = "experimental-claimable")]
        Err(error) if credentials::active_unclaimed_trial(client.auth_source()).is_some() => {
            return Err(bind_forbidden_for_trial(error, &caller_uuid, https_url));
        }
        Err(error) => return Err(error),
    };
    let bound = existing
        .as_ref()
        .map(|endpoint| endpoint.open_api_keys.clone())
        .unwrap_or_default();
    let gone = dangling_bound_keys(client, org_id, &bound, &caller_uuid).await;
    if gone.is_empty() && bound.iter().any(|key| same_key(key, &caller_uuid)) {
        return Ok(CallerKeyBinding::AlreadyBound { caller_uuid });
    }
    let request = build_bind_endpoint_request(
        existing.as_ref(),
        merged_open_api_keys(bound, &caller_uuid, &gone),
    );

    client
        .upsert_query_endpoint_binding(org_id, service_id, &request, key_propagation())
        .await
        .map_err(|error| {
            #[cfg(feature = "experimental-claimable")]
            if credentials::active_unclaimed_trial(client.auth_source()).is_some() {
                return bind_forbidden_for_trial(error, &caller_uuid, https_url)
                    .at_stage(FailureStage::EndpointUpsert);
            }
            bind_forbidden_or(error, service_id, org_id, &caller_uuid)
                .at_stage(FailureStage::EndpointUpsert)
        })?;
    crate::failure::set_provisioning_state(ProvisioningState::BoundCallerKey);
    Ok(CallerKeyBinding::Bound)
}

/// Best-effort removal of a legacy per-service query-key record from
/// `.clickhouse/credentials.json`, printing cleanup instructions to stderr
/// because the underlying org API key still exists until deleted.
pub(crate) fn retire_legacy_query_key_record(service_id: &str, org_id: &str) {
    if let Ok(Some(record)) = credentials::take_legacy_service_query_key(service_id) {
        eprintln!("{}", legacy_query_key_notice(&record, service_id, org_id));
    }
}

/// Format the cleanup notice from opaque legacy JSON without reading any key secret.
fn legacy_query_key_notice(record: &serde_json::Value, service_id: &str, org_id: &str) -> String {
    let org_id = record
        .get("organization_id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(org_id);
    let mut api_key_ids: Vec<&str> = record
        .get("api_key_id")
        .and_then(serde_json::Value::as_str)
        .into_iter()
        .collect();
    let pending = record
        .get("pending_cleanup_api_key_ids")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str);
    for id in pending {
        if !api_key_ids.contains(&id) {
            api_key_ids.push(id);
        }
    }
    let prefix = format!(
        "Note: the Query API key that an earlier clickhousectl stored for service {service_id} \
         is no longer used, and its local record was removed. The key still exists in \
         organization {org_id};"
    );
    if api_key_ids.is_empty() {
        let name = record
            .get("service_name")
            .and_then(serde_json::Value::as_str)
            .map(|name| format!(" (named clickhousectl-query-{name})"))
            .unwrap_or_default();
        return format!(
            "{prefix} find it{name} with\n  clickhousectl cloud key list --org {org_id}\nand \
             delete it with `clickhousectl cloud key delete --key <ID_OR_NAME> --org {org_id}`."
        );
    }
    let commands: String = api_key_ids
        .iter()
        .map(|id| format!("\n  clickhousectl cloud key delete --key {id} --org {org_id}"))
        .collect();
    format!("{prefix} delete it with{commands}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::client::CloudErrorKind;

    const FAST_PROPAGATION: KeyPropagation = KeyPropagation {
        timeout: Duration::from_millis(60),
        initial_backoff: Duration::from_millis(1),
        max_backoff: Duration::from_millis(4),
    };

    fn propagation_400() -> clickhouse_cloud_api::Error {
        clickhouse_cloud_api::Error::Api {
            status: 400,
            message: "OpenAPI key aaaa does not belong to the organization".into(),
        }
    }

    #[test]
    fn only_a_400_counts_as_key_propagation() {
        assert!(key_propagation_error(&propagation_400()));
        assert!(key_propagation_error(&clickhouse_cloud_api::Error::Api {
            status: 400,
            message: "invalid roles".into(),
        }));
        for status in [401, 403, 404, 409, 422, 429, 500, 503] {
            assert!(
                !key_propagation_error(&clickhouse_cloud_api::Error::Api {
                    status,
                    message: "OpenAPI key aaaa does not belong to the organization".into(),
                }),
                "{status} is not a propagation failure"
            );
        }
        assert!(!key_propagation_error(
            &clickhouse_cloud_api::Error::AuthMismatch("read-only".into())
        ));
        assert!(!key_propagation_error(&clickhouse_cloud_api::Error::Sql {
            status: 400,
            code: "62".into(),
            details: "syntax".into(),
        }));
    }

    #[tokio::test]
    async fn the_upsert_is_retried_on_400_and_stops_at_the_first_success() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let attempts = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&attempts);
        let result = upsert_until_key_propagates(FAST_PROPAGATION, move || {
            let attempt = counter.fetch_add(1, Ordering::SeqCst);
            std::future::ready(if attempt < 2 {
                Err(propagation_400())
            } else {
                Ok("bound")
            })
        })
        .await;
        assert_eq!(result.unwrap(), "bound");
        assert_eq!(attempts.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn a_non_400_failure_is_not_retried() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        for status in [401, 403, 404, 500] {
            let attempts = Arc::new(AtomicUsize::new(0));
            let counter = Arc::clone(&attempts);
            let result = upsert_until_key_propagates(FAST_PROPAGATION, move || {
                counter.fetch_add(1, Ordering::SeqCst);
                std::future::ready(Err::<(), _>(clickhouse_cloud_api::Error::Api {
                    status,
                    message: "no".into(),
                }))
            })
            .await;
            assert!(
                matches!(result, Err(clickhouse_cloud_api::Error::Api { status: s, .. }) if s == status)
            );
            assert_eq!(attempts.load(Ordering::SeqCst), 1, "{status} was retried");
        }
    }

    #[tokio::test]
    async fn a_persisting_400_fails_with_the_last_error_once_the_deadline_passes() {
        use std::sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        };
        let attempts = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&attempts);
        let started = std::time::Instant::now();
        let result = tokio::time::timeout(
            Duration::from_secs(5),
            upsert_until_key_propagates(FAST_PROPAGATION, move || {
                let attempt = counter.fetch_add(1, Ordering::SeqCst);
                std::future::ready(Err::<(), _>(clickhouse_cloud_api::Error::Api {
                    status: 400,
                    message: format!("attempt {attempt}"),
                }))
            }),
        )
        .await
        .expect("the deadline must bound the wait");
        let attempts = attempts.load(Ordering::SeqCst);
        assert!(attempts >= 2, "at least one retry before the deadline");
        assert!(started.elapsed() >= FAST_PROPAGATION.timeout);
        match result {
            Err(clickhouse_cloud_api::Error::Api { status, message }) => {
                assert_eq!(status, 400);
                assert_eq!(message, format!("attempt {}", attempts - 1));
            }
            other => panic!("expected the last 400, got {other:?}"),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_backoff_is_capped_and_never_sleeps_past_the_deadline() {
        use std::sync::{
            Arc, Mutex,
            atomic::{AtomicUsize, Ordering},
        };
        let propagation = KeyPropagation {
            timeout: Duration::from_millis(40),
            initial_backoff: Duration::from_millis(5),
            max_backoff: Duration::from_millis(10),
        };
        let attempts = Arc::new(AtomicUsize::new(0));
        let stamps = Arc::new(Mutex::new(Vec::new()));
        let counter = Arc::clone(&attempts);
        let recorder = Arc::clone(&stamps);
        // Must use `tokio::time::Instant` under `start_paused = true`; `std::time::Instant` ignores the pause.
        let started = tokio::time::Instant::now();
        let _ = upsert_until_key_propagates(propagation, move || {
            counter.fetch_add(1, Ordering::SeqCst);
            recorder.lock().unwrap().push(started.elapsed());
            std::future::ready(Err::<(), _>(propagation_400()))
        })
        .await;
        let stamps = stamps.lock().unwrap();
        let expected: Vec<Duration> = [0, 5, 15, 25, 35, 40]
            .into_iter()
            .map(Duration::from_millis)
            .collect();
        assert_eq!(*stamps, expected);
        assert_eq!(attempts.load(Ordering::SeqCst), expected.len());
    }

    fn endpoint(
        open_api_keys: Option<Vec<&str>>,
    ) -> clickhouse_cloud_api::models::ServiceQueryAPIEndpoint {
        clickhouse_cloud_api::models::ServiceQueryAPIEndpoint {
            allowed_origins: None,
            id: Some("ep-1".to_string()),
            open_api_keys: open_api_keys.map(|keys| keys.into_iter().map(str::to_string).collect()),
            roles: None,
        }
    }

    #[test]
    fn existing_keys_are_returned_when_the_endpoint_reports_them() {
        assert_eq!(
            existing_open_api_keys(endpoint(Some(vec!["uuid-a", "uuid-b"]))).unwrap(),
            vec!["uuid-a".to_string(), "uuid-b".to_string()],
        );
    }

    #[test]
    fn an_explicitly_empty_key_list_is_a_real_answer() {
        assert!(
            existing_open_api_keys(endpoint(Some(vec![])))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn absent_open_api_keys_is_refused_rather_than_treated_as_empty() {
        let err = existing_open_api_keys(endpoint(None)).unwrap_err();
        assert!(err.to_string().contains("'openApiKeys'"), "{err}");
    }

    const ORG: &str = "5fae43a3-0000-4000-8000-000000000001";

    fn whoami_key(key_id: Option<&str>, org: Option<&str>) -> Whoami {
        Whoami::WhoamiApiKey(clickhouse_cloud_api::models::WhoamiApiKey {
            actor_type: Some(clickhouse_cloud_api::models::WhoamiApiKeyActortype::ApiKey),
            key_id: key_id.map(str::to_string),
            name: Some("ci".into()),
            organization_id: org.map(|org| uuid::Uuid::parse_str(org).unwrap()),
            attrs: None,
        })
    }

    #[test]
    fn whoami_api_key_of_the_resolved_org_yields_its_resource_uuid() {
        let identity = whoami_key(Some("key-uuid-1"), Some(ORG));
        assert_eq!(caller_key_uuid(&identity, ORG).unwrap(), "key-uuid-1");
        assert_eq!(
            caller_key_uuid(&identity, &ORG.to_uppercase()).unwrap(),
            "key-uuid-1"
        );
    }

    #[test]
    fn whoami_identities_other_than_a_key_of_the_resolved_org_are_refused() {
        let other = "5fae43a3-0000-4000-8000-000000000002";
        let cases = [
            (
                Whoami::WhoamiUser(clickhouse_cloud_api::models::WhoamiUser::default()),
                ORG,
                vec!["user"],
            ),
            (
                Whoami::Unknown(serde_json::json!({ "actorType": "robot" })),
                ORG,
                vec!["unrecognized"],
            ),
            (whoami_key(None, Some(ORG)), ORG, vec!["'keyId'"]),
            (whoami_key(Some(""), Some(ORG)), ORG, vec!["'keyId'"]),
            (
                whoami_key(Some("key-uuid-1"), None),
                ORG,
                vec!["'organizationId'"],
            ),
            (
                whoami_key(Some("key-uuid-1"), Some(other)),
                ORG,
                vec![other, ORG],
            ),
            (whoami_key(Some("key-uuid-1"), Some(ORG)), "acme", vec![]),
        ];
        for (identity, org, needles) in cases {
            let error = caller_key_uuid(&identity, org).unwrap_err();
            assert_eq!(error.kind, CloudErrorKind::Generic, "{error}");
            for needle in needles {
                assert!(error.message.contains(needle), "{needle}: {error}");
            }
        }
    }

    #[test]
    fn only_a_confirmed_absence_prunes_a_bound_key() {
        assert!(bound_key_is_gone(&Ok(None)));
        assert!(!bound_key_is_gone(&Ok(Some(ApiKey::default()))));
        assert!(!bound_key_is_gone(&Err(CloudError::new("boom"))));
        assert!(!bound_key_is_gone(&Err(CloudError::auth("forbidden"))));
    }

    #[test]
    fn merging_drops_gone_keys_dedupes_and_appends_the_caller_once() {
        let existing = vec![
            "keep-a".to_string(),
            "gone-b".to_string(),
            "keep-a".to_string(),
            "keep-c".to_string(),
        ];
        assert_eq!(
            merged_open_api_keys(existing, "caller", &["gone-b".to_string()]),
            ["keep-a", "keep-c", "caller"]
        );
        assert_eq!(
            merged_open_api_keys(
                vec!["caller".to_string(), "keep-a".to_string()],
                "caller",
                &["caller".to_string()],
            ),
            ["caller", "keep-a"]
        );
    }

    #[test]
    fn bind_request_for_a_new_endpoint_binds_only_the_caller() {
        let request =
            build_bind_endpoint_request(None, merged_open_api_keys(vec![], "caller", &[]));
        assert_eq!(request.open_api_keys, ["caller"]);
        assert_eq!(request.roles, [QueryEndpointRole::SqlConsoleAdmin]);
        assert_eq!(request.allowed_origins.as_deref(), Some(ALLOWED_ORIGINS));
    }

    #[test]
    fn bind_request_for_an_existing_endpoint_keeps_live_keys_roles_and_origins() {
        let existing = InstanceServiceQueryApiEndpointsPostRequest {
            roles: vec![QueryEndpointRole::SqlConsoleReadOnly],
            open_api_keys: vec!["other-1".into(), "deleted".into(), "other-2".into()],
            allowed_origins: Some("https://app.example.com".into()),
        };
        let request = build_bind_endpoint_request(
            Some(&existing),
            merged_open_api_keys(
                existing.open_api_keys.clone(),
                "caller",
                &["deleted".to_string()],
            ),
        );
        assert_eq!(request.open_api_keys, ["other-1", "other-2", "caller"]);
        assert_eq!(request.roles, [QueryEndpointRole::SqlConsoleReadOnly]);
        assert_eq!(
            request.allowed_origins.as_deref(),
            Some("https://app.example.com")
        );
    }

    #[test]
    fn keys_compare_as_uuids_when_both_parse_and_as_strings_otherwise() {
        const LOWER: &str = "0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f0";
        const UPPER: &str = "0B1C2D3E-4F50-6172-8394-A5B6C7D8E9F0";
        assert!(same_key(LOWER, UPPER));
        assert!(same_key("caller", "caller"));
        assert!(!same_key("Caller", "caller"));
        assert!(!same_key(LOWER, "0b1c2d3e-4f50-6172-8394-a5b6c7d8e9f1"));
        assert_eq!(
            merged_open_api_keys(
                vec![UPPER.to_string(), "keep-a".to_string()],
                LOWER,
                &[UPPER.to_string()],
            ),
            [UPPER, "keep-a"]
        );
    }

    #[test]
    fn an_already_bound_rejection_names_the_key_the_wait_and_where_to_look() {
        let error = bound_caller_key_rejected_error(
            "svc-1",
            "org-1",
            "key-uuid-1",
            Duration::from_secs(120),
        );
        assert_eq!(error.kind, CloudErrorKind::Generic);
        for needle in [
            "key-uuid-1",
            "after waiting 120s",
            "cloud clickhouse query-endpoint get --clickhouse svc-1 --org org-1",
            "cloud key get --key key-uuid-1 --org org-1",
        ] {
            assert!(
                error.message.contains(needle),
                "{needle}: {}",
                error.message
            );
        }
        let details = error.details.as_deref().unwrap();
        assert_eq!(details.code, CloudErrorCode::QueryKeyBoundRejected);
        assert_eq!(details.api_key_id.as_deref(), Some("key-uuid-1"));
        assert_eq!(
            details.command.as_deref(),
            Some(
                "clickhousectl cloud clickhouse query-endpoint get --clickhouse svc-1 --org org-1"
            )
        );
        assert_eq!(error.failure.unwrap().kind, FailureKind::Timeout);
    }

    fn converted(status: u16) -> CloudError {
        CloudError::new("API error (403): FORBIDDEN").with_failure(
            crate::failure::classify_api_error(&clickhouse_cloud_api::Error::Api {
                status,
                message: "FORBIDDEN".into(),
            }),
        )
    }

    #[test]
    fn a_forbidden_bind_names_the_key_and_both_remedies_and_keeps_its_classification() {
        let error = bind_forbidden_or(converted(403), "svc-1", "org-1", "key-uuid-1");
        assert_eq!(error.kind, CloudErrorKind::Generic);
        let failure = error.failure.unwrap();
        assert_eq!(failure.kind, FailureKind::Http4xx);
        assert_eq!(failure.http_status, Some(403));
        for needle in [
            "key-uuid-1",
            "API error (403): FORBIDDEN",
            "cloud clickhouse query-endpoint create --clickhouse svc-1",
            "--open-api-key key-uuid-1 --org org-1",
        ] {
            assert!(
                error.message.contains(needle),
                "{needle}: {}",
                error.message
            );
        }
        let details = error.details.as_deref().unwrap();
        assert_eq!(details.code, CloudErrorCode::QueryKeyBindForbidden);
        assert_eq!(details.message, error.message);
        assert_eq!(details.api_key_id.as_deref(), Some("key-uuid-1"));
        assert_eq!(
            details.command.as_deref(),
            Some(
                "clickhousectl cloud clickhouse query-endpoint get --clickhouse svc-1 --org org-1"
            )
        );
    }

    #[test]
    fn only_a_403_bind_failure_is_re_presented() {
        for error in [
            converted(400),
            converted(401),
            converted(500),
            CloudError::new("unclassified"),
        ] {
            let before = (error.message.clone(), error.kind, error.failure);
            let after = bind_forbidden_or(error, "svc-1", "org-1", "key-uuid-1");
            assert_eq!((after.message, after.kind, after.failure), before);
            assert!(after.details.is_none());
        }
    }

    #[test]
    fn the_legacy_notice_names_every_stored_key_and_never_the_secret() {
        let record = serde_json::json!({
            "organization_id": "org-stored",
            "api_key_id": "key-active",
            "pending_cleanup_api_key_ids": ["key-retired", "key-active"],
            "key_id": "query-key-id",
            "key_secret": "query-key-secret",
            "service_name": "demo",
        });
        let notice = legacy_query_key_notice(&record, "svc-1", "org-now");
        assert!(notice.contains("svc-1"), "{notice}");
        for id in ["key-active", "key-retired"] {
            let command = format!("clickhousectl cloud key delete --key {id} --org org-stored");
            assert_eq!(notice.matches(&command).count(), 1, "{id}: {notice}");
        }
        assert!(!notice.contains("query-key-secret"), "{notice}");
        assert!(!notice.contains("query-key-id"), "{notice}");
        assert!(!notice.contains("org-now"), "{notice}");
    }

    #[test]
    fn a_legacy_record_without_key_ids_points_to_the_key_list() {
        let record =
            serde_json::json!({"key_id": "kid", "key_secret": "sec", "service_name": "demo"});
        let notice = legacy_query_key_notice(&record, "svc-1", "org-now");
        for needle in [
            "clickhousectl cloud key list --org org-now",
            "clickhousectl-query-demo",
        ] {
            assert!(notice.contains(needle), "{needle}: {notice}");
        }

        let notice = legacy_query_key_notice(&serde_json::json!("garbage"), "svc-1", "org-now");
        assert!(notice.contains("cloud key list --org org-now"), "{notice}");
    }

    #[cfg(feature = "experimental-claimable")]
    #[test]
    fn a_forbidden_bind_on_an_unclaimed_trial_explains_https_and_trial_claim() {
        let error = bind_forbidden_for_trial(
            converted(403),
            "key-uuid-1",
            Some("https://demo.clickhouse.cloud:8443/"),
        );
        assert_eq!(error.kind, CloudErrorKind::Generic);
        assert_eq!(error.failure.unwrap().http_status, Some(403));
        for needle in [
            "Query API is disabled on unclaimed trial organizations",
            "https://demo.clickhouse.cloud:8443/",
            "default",
            "cloud clickhouse create --dotenv",
            "clickhousectl cloud trial claim",
            "$300",
        ] {
            assert!(
                error.message.contains(needle),
                "missing `{needle}`: {}",
                error.message
            );
        }
        assert!(
            !error.message.contains("query-endpoint create"),
            "{}",
            error.message
        );
        assert!(!error.message.contains("cloud access"), "{}", error.message);
        let details = error.details.as_deref().unwrap();
        assert_eq!(details.code, CloudErrorCode::QueryKeyBindForbidden);
        assert_eq!(
            details.command.as_deref(),
            Some("clickhousectl cloud trial claim")
        );
    }
}
