//! Error types for the ClickHouse Cloud API client.

use std::time::Duration;

/// Errors that can occur when using the client.
///
/// `#[non_exhaustive]`: a new failure mode a caller must tell apart gets its
/// own variant (see `Error::Sql`), and that must not be a breaking change for
/// every downstream `match`. Callers keep a `_` arm and treat what they do not
/// recognise as an unclassified error.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// HTTP transport error.
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    /// JSON serialization/deserialization error.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// API returned an error response.
    #[error("API error (status {status}): {message}")]
    Api { status: u16, message: String },

    /// The API rate-limited the request (HTTP 429).
    ///
    /// `retry_after` is the delay the response's `Retry-After` header asked
    /// for, given either as delay-seconds or as an HTTP-date (measured from
    /// when the response arrived, and zero once that date has passed). It is
    /// `None` when the header is absent or unreadable; back off on your own
    /// then.
    #[error("API error (status 429): {message}")]
    RateLimited {
        message: String,
        retry_after: Option<Duration>,
    },

    /// Attaching a UDF failed because the service is unavailable (HTTP 424).
    /// Inspect `response.code`, `response.service_state`, and `response.can_wake`
    /// before deciding how to retry. Unknown enum values are preserved.
    #[error("API error (status {status}): {message}")]
    UdfAttachmentUnavailable {
        status: u16,
        message: String,
        response: Box<crate::models::UdfAttachResponse424>,
    },

    /// The Query API reported a ClickHouse SQL-level error: the request
    /// reached the service, which rejected the statement itself and answered
    /// with a `{"error": {"code": …, "details": …}}` body.
    ///
    /// Distinct from [`Error::Api`] so callers can tell a SQL rejection from a
    /// transport or gateway failure structurally.
    #[error("SQL error {code}: {details}")]
    Sql {
        status: u16,
        /// ClickHouse error code as the query host reported it (numeric codes
        /// arrive as numbers, named ones as strings, so it stays a string).
        code: String,
        details: String,
    },

    /// `POST /v1/claimable` rejected the request's proof of work: an HTTP 400
    /// whose message starts with a `proof_of_work_*` code.
    ///
    /// `code` is the code as sent: `proof_of_work_required`,
    /// `proof_of_work_invalid`, `proof_of_work_wrong`, `proof_of_work_too_early`,
    /// `proof_of_work_expired` or `proof_of_work_reused`. A code added later
    /// lands here too. `retry_after` is the `Retry-After` delay, which comes
    /// with `proof_of_work_too_early`.
    #[error("API error (status 400): {message}")]
    ProofOfWork {
        code: String,
        message: String,
        retry_after: Option<Duration>,
    },

    /// A path parameter cannot be sent as a single URL path segment: it is
    /// empty, `.` or `..`, which URL parsing would drop or resolve and so
    /// re-target the request. Returned before any request is made. Any other
    /// value is percent-encoded into its own segment.
    #[error("invalid path parameter {0:?}: it cannot be empty, \".\" or \"..\"")]
    InvalidPathParameter(String),

    /// Operation requires a different auth mode than the client was configured with.
    #[error("auth mismatch: {0}")]
    AuthMismatch(String),

    /// The Query API reported the service is idled and asked for an explicit
    /// wake confirmation (HTTP 206 `Confirm wake service`). Retry the query
    /// with `wake_service` set to wake the service and run it.
    #[error("service is idle; retry the query with wake_service to wake it")]
    ServiceIdle,

    /// The Query API reported the service is stopped (HTTP 206 `Service is
    /// stopped`, or its HTTP 404 unavailable-service response). A stopped
    /// service is never woken by the Query API; it must be started explicitly.
    #[error("service is stopped; it must be started before it can be queried")]
    ServiceStopped,

    /// The Query API gateway stopped waiting for the statement (HTTP 500 with
    /// the body `{"error": "Timeout error."}`).
    ///
    /// Only the HTTP response is lost: the statement keeps running on the
    /// service. That is why this is a variant of its own rather than an
    /// [`Error::Api`] a caller would have to recognise by its status — a
    /// caller that treats it as a transient 500 and resends the request runs
    /// the statement twice, which for an `INSERT` means loading the data
    /// twice.
    #[error(
        "the query timed out at the Query API gateway; the statement may still be running on the service"
    )]
    QueryTimeout,
}

impl Error {
    /// The error for a non-success HTTP `status`: [`Error::RateLimited`] for a
    /// 429, else [`Error::Api`]. The single place a status becomes a variant.
    pub(crate) fn from_status(status: u16, message: String, retry_after: Option<Duration>) -> Self {
        if status == 429 {
            Error::RateLimited {
                message,
                retry_after,
            }
        } else {
            Error::Api { status, message }
        }
    }
}
