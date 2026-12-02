//! Outbound HTTP client builders.
//!
//! - [`client_builder`]: `User-Agent` only. Use for third-party hosts (GitHub,
//!   etc.) and anonymous telemetry (must not be correlated with an agent session).
//! - [`clickhouse_client_builder`]: `User-Agent` plus `agent-session-id` and
//!   `traceparent`. Use only for ClickHouse-operated hosts (Cloud API, OAuth, `feedback`).
//!
//! Presigned storage uploads (`crate::cloud::udfs`) and loopback probes
//! (`crate::local::server`, `crate::local::udf`) intentionally use bare `reqwest` clients.

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};

const AGENT_SESSION_ID: HeaderName = HeaderName::from_static("agent-session-id");
const TRACEPARENT: HeaderName = HeaderName::from_static("traceparent");

/// Agent session/trace correlation headers for ClickHouse-operated hosts, or an
/// empty map when no agent or correlation id is present.
pub fn agent_headers() -> HeaderMap {
    match is_ai_agent::detect() {
        Some(agent) => {
            agent_headers_from(agent.session_id.as_deref(), agent.traceparent.as_deref())
        }
        None => HeaderMap::new(),
    }
}

// Split out for testing because `is_ai_agent::Agent` is `#[non_exhaustive]`.
fn agent_headers_from(session_id: Option<&str>, traceparent: Option<&str>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    // Session ids / traceparent are opaque vendor strings; an invalid header
    // value is dropped rather than panicking.
    if let Some(value) = session_id.and_then(|s| HeaderValue::from_str(s).ok()) {
        headers.insert(AGENT_SESSION_ID, value);
    }
    if let Some(value) = traceparent.and_then(|s| HeaderValue::from_str(s).ok()) {
        headers.insert(TRACEPARENT, value);
    }
    headers
}

/// Default outbound HTTP builder (`User-Agent` only).
pub fn client_builder() -> reqwest::ClientBuilder {
    builder_with_headers(HeaderMap::new())
}

/// Outbound HTTP builder for ClickHouse-operated hosts only (`User-Agent` plus
/// agent correlation headers). Do not use if requests can reach third parties,
/// including via redirects.
pub fn clickhouse_client_builder() -> reqwest::ClientBuilder {
    builder_with_headers(agent_headers())
}

fn builder_with_headers(headers: HeaderMap) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(crate::user_agent::user_agent())
        .default_headers(headers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ids_present_yields_both_headers() {
        let headers = agent_headers_from(Some("sess-123"), Some("00-abc-def-01"));
        assert_eq!(headers.get("agent-session-id").unwrap(), "sess-123");
        assert_eq!(headers.get("traceparent").unwrap(), "00-abc-def-01");
        assert_eq!(headers.len(), 2);
    }

    #[test]
    fn no_ids_yields_empty_map() {
        let headers = agent_headers_from(None, None);
        assert!(headers.is_empty());
    }

    #[test]
    fn session_only_yields_single_header() {
        let headers = agent_headers_from(Some("sess-123"), None);
        assert_eq!(headers.get("agent-session-id").unwrap(), "sess-123");
        assert!(headers.get("traceparent").is_none());
        assert_eq!(headers.len(), 1);
    }

    #[test]
    fn traceparent_only_yields_single_header() {
        let headers = agent_headers_from(None, Some("00-abc-def-01"));
        assert_eq!(headers.get("traceparent").unwrap(), "00-abc-def-01");
        assert!(headers.get("agent-session-id").is_none());
        assert_eq!(headers.len(), 1);
    }

    #[test]
    fn invalid_header_value_is_dropped_without_panic() {
        let headers = agent_headers_from(Some("bad\nvalue"), Some("00-ok-01"));
        assert!(headers.get("agent-session-id").is_none());
        assert_eq!(headers.get("traceparent").unwrap(), "00-ok-01");
    }

    async fn received_headers(builder: reqwest::ClientBuilder) -> reqwest::header::HeaderMap {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::any())
            .respond_with(wiremock::ResponseTemplate::new(200))
            .mount(&server)
            .await;
        builder
            .build()
            .unwrap()
            .get(server.uri())
            .send()
            .await
            .unwrap();
        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 1);
        requests[0].headers.clone()
    }

    #[tokio::test]
    async fn plain_builder_sends_user_agent_without_correlation_headers() {
        let headers = received_headers(client_builder()).await;
        assert_eq!(
            headers.get("user-agent").unwrap(),
            crate::user_agent::user_agent().as_str()
        );
        assert!(headers.get("agent-session-id").is_none());
        assert!(headers.get("traceparent").is_none());
    }

    #[tokio::test]
    async fn clickhouse_builder_sends_user_agent_and_correlation_headers() {
        let builder = builder_with_headers(agent_headers_from(Some("sess-123"), Some("00-abc-01")));
        let headers = received_headers(builder).await;
        assert_eq!(
            headers.get("user-agent").unwrap(),
            crate::user_agent::user_agent().as_str()
        );
        assert_eq!(headers.get("agent-session-id").unwrap(), "sess-123");
        assert_eq!(headers.get("traceparent").unwrap(), "00-abc-01");
    }
}
