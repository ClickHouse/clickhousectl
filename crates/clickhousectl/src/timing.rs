//! Hidden overrides for production waits.
//!
//! Subprocess tests set these so they do not sit out real timeouts and poll
//! intervals. They are not a user interface: no help text or user guide
//! mentions them (see `docs/development.md`).

use std::time::Duration;

/// Bounds how long `local udf deploy` keeps asking a server to reload.
pub const UDF_LOAD_TIMEOUT_ENV: &str = "CHCTL_UDF_LOAD_TIMEOUT_MS";
/// Gap between probes in every Cloud wait (`src/cloud/wait.rs`); also scales its back-off cap.
pub const WAIT_POLL_INTERVAL_ENV: &str = "CHCTL_WAIT_POLL_INTERVAL_MS";
/// Replaces the built-in bound of a Cloud wait; a timeout given on the command line still wins.
pub const WAIT_TIMEOUT_ENV: &str = "CHCTL_WAIT_TIMEOUT_MS";
/// How long a SIGTERMed local server is given before SIGKILL.
pub const TERM_TIMEOUT_ENV: &str = "CHCTL_TERM_TIMEOUT_MS";
/// Bounds the Query API readiness wait after a key is bound.
pub const QUERY_READINESS_TIMEOUT_ENV: &str = "CHCTL_QUERY_READINESS_TIMEOUT_MS";
/// Bounds how long a key-binding upsert is retried while a new key propagates.
pub const KEY_PROPAGATION_TIMEOUT_ENV: &str = "CHCTL_KEY_PROPAGATION_TIMEOUT_MS";
/// Bounds the background and `--version` update checks; `0` skips them.
pub const UPDATE_CHECK_TIMEOUT_ENV: &str = "CHCTL_UPDATE_CHECK_TIMEOUT_MS";
/// Bounds how long `local install --binary` waits for the file's `--version`.
pub const BINARY_VERSION_TIMEOUT_ENV: &str = "CHCTL_BINARY_VERSION_TIMEOUT_MS";
/// Bounds the `skills` archive download.
pub const SKILLS_DOWNLOAD_TIMEOUT_ENV: &str = "CHCTL_SKILLS_DOWNLOAD_TIMEOUT_MS";
/// Bounds each OAuth request: device login, its polls, and token refresh.
pub const OAUTH_TIMEOUT_ENV: &str = "CHCTL_OAUTH_TIMEOUT_MS";
/// Bounds each `cloud trial start`, `cloud trial claim` and `cloud trial status` request.
#[cfg(feature = "experimental-claimable")]
pub const CLAIMABLE_TIMEOUT_ENV: &str = "CHCTL_CLAIMABLE_TIMEOUT_MS";
/// Replaces the waits `cloud trial start` takes before sending a proof of work: until
/// the challenge's `notBefore`, and after the server says it came too early.
#[cfg(feature = "experimental-claimable")]
pub const PROOF_OF_WORK_WAIT_ENV: &str = "CHCTL_PROOF_OF_WORK_WAIT_MS";
/// Bounds the `feedback` send.
#[cfg(feature = "feedback")]
pub const FEEDBACK_SEND_TIMEOUT_ENV: &str = "CHCTL_FEEDBACK_SEND_TIMEOUT_MS";
/// Bounds the `feedback` whoami lookup for Cloud organization IDs.
#[cfg(feature = "feedback")]
pub const FEEDBACK_WHOAMI_TIMEOUT_ENV: &str = "CHCTL_FEEDBACK_WHOAMI_TIMEOUT_MS";

/// Returns `env` parsed as whole milliseconds, or `default` on any missing or
/// unparseable value so a stray override never fails a command.
pub fn duration_override(env: &str, default: Duration) -> Duration {
    parse_override(std::env::var(env).ok().as_deref(), default)
}

fn parse_override(value: Option<&str>, default: Duration) -> Duration {
    value
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map_or(default, Duration::from_millis)
}

#[cfg(test)]
mod tests {
    use super::parse_override;
    use std::time::Duration;

    #[test]
    fn overrides_are_whole_milliseconds_and_anything_else_keeps_the_default() {
        let default = Duration::from_secs(7);
        for (value, expected) in [
            (None, default),
            (Some("250"), Duration::from_millis(250)),
            (Some(" 0 "), Duration::ZERO),
            (Some(""), default),
            (Some("1.5"), default),
            (Some("-1"), default),
            (Some("soon"), default),
        ] {
            assert_eq!(parse_override(value, default), expected, "{value:?}");
        }
    }
}
