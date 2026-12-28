//! Privacy-safe runtime failure classification for telemetry.
//!
//! Every serialized field is a closed `&'static str` from an enum here or an
//! allowlisted HTTP status (`u16`), never an owned `String`, so user input and
//! API bodies are structurally excluded. Classification happens only at typed
//! error boundaries (never by parsing error text), and [`State::record`] is
//! first-write-wins so inner boundaries take precedence over outer fallbacks.
//!
//! Compiled unconditionally so call sites need no `cfg` gates; without the
//! `telemetry` feature nothing reads the recorded state.
#![cfg_attr(not(feature = "telemetry"), allow(dead_code))]

use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureStage {
    SqlInput,
    OrgResolution,
    ServiceResolution,
    QueryRequest,
    /// Identifying the caller's API key via `whoami` before binding it to a query endpoint.
    Whoami,
    EndpointGet,
    EndpointUpsert,
    ResponseStream,
}

impl FailureStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SqlInput => "sql_input",
            Self::OrgResolution => "org_resolution",
            Self::ServiceResolution => "service_resolution",
            Self::QueryRequest => "query_request",
            Self::Whoami => "whoami",
            Self::EndpointGet => "endpoint_get",
            Self::EndpointUpsert => "endpoint_upsert",
            Self::ResponseStream => "response_stream",
        }
    }

    #[cfg(test)]
    const ALL: &'static [Self] = &[
        Self::SqlInput,
        Self::OrgResolution,
        Self::ServiceResolution,
        Self::QueryRequest,
        Self::Whoami,
        Self::EndpointGet,
        Self::EndpointUpsert,
        Self::ResponseStream,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Io,
    /// No HTTP response received (DNS, TLS, connect, reset).
    Transport,
    Http4xx,
    Http5xx,
    SqlError,
    ServiceStopped,
    Timeout,
    RateLimited,
    Other,
}

impl FailureKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Io => "io",
            Self::Transport => "transport",
            Self::Http4xx => "http_4xx",
            Self::Http5xx => "http_5xx",
            Self::SqlError => "sql_error",
            Self::ServiceStopped => "service_stopped",
            Self::Timeout => "timeout",
            Self::RateLimited => "rate_limited",
            Self::Other => "other",
        }
    }

    #[cfg(test)]
    const ALL: &'static [Self] = &[
        Self::Io,
        Self::Transport,
        Self::Http4xx,
        Self::Http5xx,
        Self::SqlError,
        Self::ServiceStopped,
        Self::Timeout,
        Self::RateLimited,
        Self::Other,
    ];
}

/// Query API credential provisioning progress at the time of failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProvisioningState {
    Bearer,
    ManagementKey,
    /// Binding the caller's API key to the query endpoint was in flight.
    Provisioning,
    /// Caller's existing API key was bound to the query endpoint during this run.
    BoundCallerKey,
    /// Provisioning was needed but `--no-auto-enable` forbade it.
    Refused,
}

impl ProvisioningState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bearer => "bearer",
            Self::ManagementKey => "management_key",
            Self::Provisioning => "provisioning",
            Self::BoundCallerKey => "bound_caller_key",
            Self::Refused => "refused",
        }
    }

    #[cfg(test)]
    const ALL: &'static [Self] = &[
        Self::Bearer,
        Self::ManagementKey,
        Self::Provisioning,
        Self::BoundCallerKey,
        Self::Refused,
    ];
}

/// Allowlist of exact HTTP statuses sent in telemetry; anything else is
/// dropped (its class remains in [`FailureKind`]).
const REPORTABLE_STATUSES: &[u16] = &[
    206, 400, 401, 403, 404, 405, 408, 409, 413, 422, 429, 500, 501, 502, 503, 504,
];

pub fn bounded_status(status: u16) -> Option<u16> {
    REPORTABLE_STATUSES.contains(&status).then_some(status)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ApiFailure {
    pub kind: FailureKind,
    pub http_status: Option<u16>,
}

impl ApiFailure {
    pub fn new(kind: FailureKind) -> Self {
        Self {
            kind,
            http_status: None,
        }
    }

    pub fn with_status(kind: FailureKind, status: u16) -> Self {
        Self {
            kind,
            http_status: bounded_status(status),
        }
    }
}

/// Classify `clickhouse_cloud_api::Error` strictly by variant (never message
/// text). Shared across Cloud commands via `CloudClient::convert_error`.
pub fn classify_api_error(error: &clickhouse_cloud_api::Error) -> ApiFailure {
    use clickhouse_cloud_api::Error as E;
    match error {
        E::Api { status, .. } | E::UdfAttachmentUnavailable { status, .. } => {
            ApiFailure::with_status(status_kind(*status), *status)
        }
        E::RateLimited { .. } => ApiFailure::with_status(FailureKind::RateLimited, 429),
        E::ProofOfWork { .. } => ApiFailure::with_status(FailureKind::Http4xx, 400),
        E::Sql { status, .. } => ApiFailure::with_status(FailureKind::SqlError, *status),
        E::Http(error) => ApiFailure::new(if error.is_timeout() {
            FailureKind::Timeout
        } else {
            FailureKind::Transport
        }),
        E::ServiceStopped => ApiFailure::new(FailureKind::ServiceStopped),
        // Gateway query timeout arrives only as HTTP 500; classify as Timeout.
        E::QueryTimeout => ApiFailure::with_status(FailureKind::Timeout, 500),
        // Escaped idle errors (normally retried with wake confirmation) are state errors.
        E::ServiceIdle => ApiFailure::new(FailureKind::Other),
        E::Json(_) | E::AuthMismatch(_) => ApiFailure::new(FailureKind::Other),
        // `#[non_exhaustive]`: leave unknown variants unclassified rather than inspecting text.
        _ => ApiFailure::new(FailureKind::Other),
    }
}

pub(crate) fn status_kind(status: u16) -> FailureKind {
    match status {
        429 => FailureKind::RateLimited,
        408 | 504 => FailureKind::Timeout,
        400..=499 => FailureKind::Http4xx,
        500..=599 => FailureKind::Http5xx,
        _ => FailureKind::Other,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Record {
    stage: FailureStage,
    kind: FailureKind,
    http_status: Option<u16>,
}

/// Per-process accumulated failure state; pure methods allow unit testing
/// with injected time without touching [`STATE`].
#[derive(Debug, Default)]
struct State {
    record: Option<Record>,
    provisioning: Option<ProvisioningState>,
    retries: u32,
    span_start: Option<Instant>,
}

impl State {
    /// First write wins so inner boundaries are not overwritten by outer fallbacks.
    fn record(&mut self, stage: FailureStage, failure: ApiFailure) {
        if self.record.is_none() {
            self.record = Some(Record {
                stage,
                kind: failure.kind,
                http_status: failure.http_status,
            });
        }
    }

    /// Latest write wins as provisioning progresses.
    fn set_provisioning(&mut self, state: ProvisioningState) {
        self.provisioning = Some(state);
    }

    fn note_retry(&mut self) {
        self.retries = self.retries.saturating_add(1);
    }

    fn start_span(&mut self, now: Instant) {
        self.span_start = Some(now);
    }

    fn snapshot(&self, now: Instant) -> Option<Snapshot> {
        let record = self.record?;
        Some(Snapshot {
            failure_stage: record.stage.as_str(),
            failure_kind: record.kind.as_str(),
            http_status: record.http_status,
            retry_bucket: retry_bucket(self.retries),
            provisioning_state: self.provisioning.map(ProvisioningState::as_str),
            duration_bucket: self
                .span_start
                .map(|start| duration_bucket(now.saturating_duration_since(start))),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub failure_stage: &'static str,
    pub failure_kind: &'static str,
    pub http_status: Option<u16>,
    pub retry_bucket: &'static str,
    pub provisioning_state: Option<&'static str>,
    pub duration_bucket: Option<&'static str>,
}

/// Bucketed rather than exact to avoid fingerprinting individual runs.
fn retry_bucket(retries: u32) -> &'static str {
    match retries {
        0 => "0",
        1 => "1",
        2 => "2",
        3..=5 => "3_5",
        6..=10 => "6_10",
        _ => "gt_10",
    }
}

/// Bucketed to avoid exposing exact request timing.
fn duration_bucket(elapsed: Duration) -> &'static str {
    match elapsed.as_millis() {
        0..250 => "lt_250ms",
        250..1_000 => "lt_1s",
        1_000..5_000 => "lt_5s",
        5_000..30_000 => "lt_30s",
        30_000..120_000 => "lt_2m",
        _ => "ge_2m",
    }
}

static STATE: Mutex<State> = Mutex::new(State {
    record: None,
    provisioning: None,
    retries: 0,
    span_start: None,
});

/// Recovers from a poisoned mutex so telemetry never turns a command error into a panic.
fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut guard = STATE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    f(&mut guard)
}

/// Start the timing span for `duration_bucket` (omitted if never called).
pub fn start_span() {
    with_state(|state| state.start_span(Instant::now()));
}

/// Record a classified failure at its owning boundary (first write wins).
pub fn record(stage: FailureStage, failure: ApiFailure) {
    with_state(|state| state.record(stage, failure));
}

/// Update the provisioning state (latest write wins).
pub fn set_provisioning_state(state: ProvisioningState) {
    with_state(|current| current.set_provisioning(state));
}

pub fn note_retry() {
    with_state(State::note_retry);
}

#[cfg(feature = "telemetry")]
pub fn snapshot() -> Option<Snapshot> {
    let now = Instant::now();
    with_state(|state| state.snapshot(now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_vocabularies_are_closed_and_distinct() {
        let stages: Vec<&str> = FailureStage::ALL.iter().map(|s| s.as_str()).collect();
        assert_eq!(
            stages,
            [
                "sql_input",
                "org_resolution",
                "service_resolution",
                "query_request",
                "whoami",
                "endpoint_get",
                "endpoint_upsert",
                "response_stream",
            ]
        );
        let kinds: Vec<&str> = FailureKind::ALL.iter().map(|k| k.as_str()).collect();
        assert_eq!(
            kinds,
            [
                "io",
                "transport",
                "http_4xx",
                "http_5xx",
                "sql_error",
                "service_stopped",
                "timeout",
                "rate_limited",
                "other",
            ]
        );
        let provisioning: Vec<&str> = ProvisioningState::ALL.iter().map(|p| p.as_str()).collect();
        assert_eq!(
            provisioning,
            [
                "bearer",
                "management_key",
                "provisioning",
                "bound_caller_key",
                "refused",
            ]
        );

        for values in [stages, kinds, provisioning] {
            let unique: std::collections::BTreeSet<&str> = values.iter().copied().collect();
            assert_eq!(
                unique.len(),
                values.len(),
                "duplicate wire value in {values:?}"
            );
        }
    }

    #[test]
    fn api_errors_are_classified_from_the_variant_not_the_message() {
        use clickhouse_cloud_api::Error as E;

        let cases = [
            (
                E::Api {
                    status: 429,
                    message: "TOO_MANY_REQUESTS".into(),
                },
                FailureKind::RateLimited,
                Some(429),
            ),
            (
                E::RateLimited {
                    message: "TOO_MANY_REQUESTS".into(),
                    retry_after: None,
                },
                FailureKind::RateLimited,
                Some(429),
            ),
            (
                E::RateLimited {
                    message: "TOO_MANY_REQUESTS".into(),
                    retry_after: Some(Duration::from_secs(30)),
                },
                FailureKind::RateLimited,
                Some(429),
            ),
            (
                E::Api {
                    status: 401,
                    message: "unauthorized".into(),
                },
                FailureKind::Http4xx,
                Some(401),
            ),
            (
                E::ProofOfWork {
                    code: "proof_of_work_wrong".into(),
                    message: "BAD_REQUEST: proof_of_work_wrong: The solution is wrong.".into(),
                    retry_after: None,
                },
                FailureKind::Http4xx,
                Some(400),
            ),
            (
                E::Api {
                    status: 408,
                    message: "Request Timeout".into(),
                },
                FailureKind::Timeout,
                Some(408),
            ),
            (
                E::Api {
                    status: 504,
                    message: "gateway timeout".into(),
                },
                FailureKind::Timeout,
                Some(504),
            ),
            (
                E::Api {
                    status: 503,
                    message: "unavailable".into(),
                },
                FailureKind::Http5xx,
                Some(503),
            ),
            (
                E::Api {
                    status: 404,
                    message: "SQL error 60: Unknown table".into(),
                },
                FailureKind::Http4xx,
                Some(404),
            ),
            (
                E::Sql {
                    status: 400,
                    code: "62".into(),
                    details: "Syntax error".into(),
                },
                FailureKind::SqlError,
                Some(400),
            ),
            (E::ServiceStopped, FailureKind::ServiceStopped, None),
            (
                E::UdfAttachmentUnavailable {
                    status: 424,
                    message: "service unavailable".into(),
                    response: Box::default(),
                },
                FailureKind::Http4xx,
                bounded_status(424),
            ),
            (E::ServiceIdle, FailureKind::Other, None),
            (E::QueryTimeout, FailureKind::Timeout, Some(500)),
            (E::AuthMismatch("nope".into()), FailureKind::Other, None),
            (
                E::Api {
                    status: 418,
                    message: "teapot".into(),
                },
                FailureKind::Http4xx,
                None,
            ),
            (
                E::Api {
                    status: 0,
                    message: "no status".into(),
                },
                FailureKind::Other,
                None,
            ),
        ];

        for (error, kind, status) in cases {
            let failure = classify_api_error(&error);
            assert_eq!(failure.kind, kind, "wrong kind for {error:?}");
            assert_eq!(failure.http_status, status, "wrong status for {error:?}");
        }
    }

    #[tokio::test]
    async fn transport_errors_are_transport_and_timeouts_are_timeouts() {
        let transport = reqwest::Client::new()
            .get("http://127.0.0.1:1/never")
            .send()
            .await
            .unwrap_err();
        assert_eq!(
            classify_api_error(&clickhouse_cloud_api::Error::Http(transport)).kind,
            FailureKind::Transport
        );

        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_delay(Duration::from_millis(200)),
            )
            .mount(&server)
            .await;
        let timeout = reqwest::Client::builder()
            .timeout(Duration::from_millis(20))
            .build()
            .unwrap()
            .get(server.uri())
            .send()
            .await
            .unwrap_err();
        assert!(timeout.is_timeout(), "expected a timeout error: {timeout}");
        assert_eq!(
            classify_api_error(&clickhouse_cloud_api::Error::Http(timeout)).kind,
            FailureKind::Timeout
        );
    }

    #[test]
    fn only_allowlisted_statuses_are_reportable() {
        for status in REPORTABLE_STATUSES {
            assert_eq!(bounded_status(*status), Some(*status));
        }
        for status in [0, 100, 200, 302, 418, 451, 599, 999] {
            assert_eq!(
                bounded_status(status),
                None,
                "status {status} must not be reportable"
            );
        }
    }

    #[test]
    fn buckets_are_bounded_labels() {
        assert_eq!(retry_bucket(0), "0");
        assert_eq!(retry_bucket(1), "1");
        assert_eq!(retry_bucket(2), "2");
        assert_eq!(retry_bucket(3), "3_5");
        assert_eq!(retry_bucket(5), "3_5");
        assert_eq!(retry_bucket(6), "6_10");
        assert_eq!(retry_bucket(10), "6_10");
        assert_eq!(retry_bucket(11), "gt_10");
        assert_eq!(retry_bucket(u32::MAX), "gt_10");

        assert_eq!(duration_bucket(Duration::ZERO), "lt_250ms");
        assert_eq!(duration_bucket(Duration::from_millis(249)), "lt_250ms");
        assert_eq!(duration_bucket(Duration::from_millis(250)), "lt_1s");
        assert_eq!(duration_bucket(Duration::from_millis(999)), "lt_1s");
        assert_eq!(duration_bucket(Duration::from_secs(1)), "lt_5s");
        assert_eq!(duration_bucket(Duration::from_secs(4)), "lt_5s");
        assert_eq!(duration_bucket(Duration::from_secs(5)), "lt_30s");
        assert_eq!(duration_bucket(Duration::from_secs(29)), "lt_30s");
        assert_eq!(duration_bucket(Duration::from_secs(30)), "lt_2m");
        assert_eq!(duration_bucket(Duration::from_secs(119)), "lt_2m");
        assert_eq!(duration_bucket(Duration::from_secs(120)), "ge_2m");
        assert_eq!(duration_bucket(Duration::from_secs(86_400)), "ge_2m");
    }

    #[test]
    fn no_recorded_failure_means_no_snapshot() {
        let mut state = State::default();
        let now = Instant::now();
        state.start_span(now);
        state.note_retry();
        state.set_provisioning(ProvisioningState::ManagementKey);
        assert_eq!(
            state.snapshot(now),
            None,
            "buckets alone must not produce a snapshot: only a classified failure does"
        );
    }

    #[test]
    fn the_innermost_boundary_keeps_the_classification() {
        let mut state = State::default();
        state.record(
            FailureStage::EndpointUpsert,
            ApiFailure::with_status(FailureKind::Http5xx, 503),
        );
        state.record(
            FailureStage::QueryRequest,
            ApiFailure::new(FailureKind::Other),
        );
        let snapshot = state.snapshot(Instant::now()).unwrap();
        assert_eq!(snapshot.failure_stage, "endpoint_upsert");
        assert_eq!(snapshot.failure_kind, "http_5xx");
        assert_eq!(snapshot.http_status, Some(503));
    }

    #[test]
    fn snapshot_carries_the_buckets_and_the_latest_provisioning_state() {
        let mut state = State::default();
        let start = Instant::now();
        state.start_span(start);
        state.set_provisioning(ProvisioningState::ManagementKey);
        state.set_provisioning(ProvisioningState::Provisioning);
        for _ in 0..4 {
            state.note_retry();
        }
        state.record(
            FailureStage::EndpointUpsert,
            ApiFailure::with_status(FailureKind::RateLimited, 429),
        );

        let snapshot = state
            .snapshot(start + Duration::from_secs(7))
            .expect("a recorded failure produces a snapshot");
        assert_eq!(
            snapshot,
            Snapshot {
                failure_stage: "endpoint_upsert",
                failure_kind: "rate_limited",
                http_status: Some(429),
                retry_bucket: "3_5",
                provisioning_state: Some("provisioning"),
                duration_bucket: Some("lt_30s"),
            }
        );
    }

    #[test]
    fn duration_is_absent_until_a_span_starts() {
        let mut state = State::default();
        state.record_for_test(FailureStage::SqlInput, FailureKind::Other);
        let snapshot = state.snapshot(Instant::now()).unwrap();
        assert_eq!(snapshot.duration_bucket, None);
        assert_eq!(snapshot.provisioning_state, None);
        assert_eq!(snapshot.http_status, None);
        assert_eq!(snapshot.retry_bucket, "0");
    }

    impl State {
        fn record_for_test(&mut self, stage: FailureStage, kind: FailureKind) {
            self.record(stage, ApiFailure::new(kind));
        }
    }

    /// Asserts vocabulary membership rather than exact values because `STATE`
    /// is process-wide and other tests in this binary may have recorded first.
    #[test]
    #[cfg(feature = "telemetry")]
    fn the_global_recorders_reach_the_snapshot() {
        start_span();
        set_provisioning_state(ProvisioningState::Bearer);
        note_retry();
        record(
            FailureStage::QueryRequest,
            ApiFailure::with_status(FailureKind::SqlError, 400),
        );
        let snapshot = snapshot().expect("a recorded failure is visible globally");
        assert!(
            FailureStage::ALL
                .iter()
                .any(|stage| stage.as_str() == snapshot.failure_stage),
            "unexpected stage on the wire: {snapshot:?}"
        );
        assert!(
            FailureKind::ALL
                .iter()
                .any(|kind| kind.as_str() == snapshot.failure_kind),
            "unexpected kind on the wire: {snapshot:?}"
        );
        assert!(
            snapshot
                .http_status
                .is_none_or(|status| bounded_status(status) == Some(status))
        );
        assert_eq!(snapshot.duration_bucket, Some("lt_250ms"));
    }
}
