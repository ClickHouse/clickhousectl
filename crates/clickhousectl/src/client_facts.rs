//! Client environment facts shared by `crate::telemetry` and `crate::feedback`.
//!
//! Every field comes from a closed vocabulary (compiled-in version, target
//! constants, `is_ai_agent::detect()`, and boolean `CI`), never user input.
//! [`ClientFacts`] is flattened into both wire payloads, so field names and
//! order are part of both wire contracts.

const CI_ENV: &str = "CI";

/// Flattened into telemetry and feedback payloads; set client-side as structured
/// fields rather than parsed on ingest from `User-Agent`.
#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct ClientFacts {
    pub is_agent: bool,
    /// Canonical agent id from `is_ai_agent`'s closed vocabulary, or `None` for humans.
    pub agent: Option<&'static str>,
    pub ci: bool,
    pub version: &'static str,
    pub os: &'static str,
    pub arch: &'static str,
}

impl ClientFacts {
    pub fn detect(env: &dyn Fn(&str) -> Option<String>) -> Self {
        let detected = is_ai_agent::detect();
        Self {
            is_agent: detected.is_some(),
            agent: detected.map(|a| a.id.as_str()),
            ci: env_truthy(env(CI_ENV)),
            version: crate::build_info::VERSION,
            os: std::env::consts::OS,
            arch: std::env::consts::ARCH,
        }
    }
}

pub(crate) fn real_env_lookup(key: &str) -> Option<String> {
    // Use `var_os` + lossy conversion instead of `var` so a set-but-non-UTF-8
    // `DO_NOT_TRACK` still counts as set rather than failing open as `None`.
    std::env::var_os(key).map(|v| v.to_string_lossy().into_owned())
}

/// donottrack.sh-style truthiness: set, and not `""`/`"0"`/`"false"`.
pub(crate) fn env_truthy(value: Option<String>) -> bool {
    matches!(value.as_deref(), Some(v) if !v.is_empty() && v != "0" && v != "false")
}
