//! Cloud human-readable rendering, structured `--json` errors, and polling hints.
//!
//! [`print_human`] renders through `serde_json::Value` (with `preserve_order`) so
//! field order stays stable and `deprecated-fields` gating matches `--json`.

use serde::Serialize;
use serde_json::{Map, Value};

const INDENT: &str = "  ";

/// Placeholder for an absent (`None`) response field in human output.
pub(crate) const ABSENT: &str = "-";

pub(crate) fn or_absent<T: std::fmt::Display>(value: Option<T>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| ABSENT.to_string())
}

/// Closed vocabulary of machine-readable error codes for `--json` output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CloudErrorCode {
    AuthRequired,
    Cancelled,
    Io,
    Transport,
    #[serde(rename = "http_4xx")]
    Http4xx,
    #[serde(rename = "http_5xx")]
    Http5xx,
    SqlError,
    ServiceStopped,
    Timeout,
    RateLimited,
    Other,
    /// The Query API gateway stopped waiting for the statement.
    QueryTimeout,
    /// Query API rejected an API key already bound to the endpoint; no upsert was made.
    QueryKeyBoundRejected,
    /// Cloud API refused (`403`) binding the active API key to the Query API endpoint.
    QueryKeyBindForbidden,
    /// Target resource was not found (404, nonexistent UUID, or unmatched `--name`/`--email`).
    ResourceNotFound,
    /// UDF definition JSON failed parsing or validation.
    UdfDefinitionInvalid,
    /// UDF source directory cannot be packaged (missing `udf.json`/entrypoint or symlink).
    UdfSourceInvalid,
    /// Target service is idle (e.g., UDF attach/deploy without waking).
    ServiceIdle,
    /// Target service is neither running, idle, nor stopped (e.g., starting/provisioning).
    ServiceNotRunning,
    /// `cloud clickpipe start` answered 200 while a CDC pipe is still `Pausing` and was not applied.
    #[serde(rename = "clickpipe_still_pausing")]
    ClickPipeStillPausing,
    /// `cloud clickpipe start` answered with `Paused` immediately after pausing and was not applied.
    #[serde(rename = "clickpipe_start_not_applied")]
    ClickPipeStartNotApplied,
    /// `cloud clickpipe start` accepted on a `Completed` pipe without re-running it.
    #[serde(rename = "clickpipe_start_no_effect")]
    ClickPipeStartNoEffect,
    /// `update` detected a package-manager install (npm/pip/uv/pipx) and made no changes.
    PackageManaged,
    /// `update` archive failed `SHA256SUMS` verification; nothing was replaced.
    VerificationFailed,
    /// Service deletion blocked by deletion protection; nothing was stopped or deleted.
    DeletionProtected,
    /// A `--wait` saw the resource reach a `fail_on` state of its `next` hint.
    OperationFailed,
    /// Malformed local ClickHouse version string.
    InvalidVersion,
    /// Requested or default local ClickHouse build is not installed.
    VersionNotInstalled,
    /// Multiple local ClickHouse builds installed with no default selected.
    VersionSelectionRequired,
    /// Installed local ClickHouse binary cannot be executed.
    BinaryNotLaunchable,
    /// Selected local ClickHouse client predates `--login`.
    UnsupportedClientVersion,
    /// `cloud trial start` found existing credentials. Use a fresh project directory or
    /// delete `.clickhouse/credentials.json` to reinitialise.
    #[cfg(feature = "experimental-claimable")]
    #[serde(rename = "already_initialized")]
    AlreadyInitialized,
    /// `POST /v1/claimable` returned 503: the feature is off on the server.
    #[cfg(feature = "experimental-claimable")]
    #[serde(rename = "claimable_unavailable")]
    ClaimableUnavailable,
    /// `POST /v1/claimable` asked for a proof of work this build cannot
    /// solve: update clickhousectl.
    #[cfg(feature = "experimental-claimable")]
    #[serde(rename = "proof_of_work_unsupported")]
    ProofOfWorkUnsupported,
    /// `POST /v1/claimable` rejected the proof of work, after one retry with a
    /// new challenge where that can help. The message has the server's code.
    #[cfg(feature = "experimental-claimable")]
    #[serde(rename = "proof_of_work_rejected")]
    ProofOfWorkRejected,
    /// `POST /v1/claimable` answered 2xx, but the response lacks a field the
    /// project needs or could not be read: the organisation exists, nothing was
    /// saved, and running `command` again creates a new one.
    #[cfg(feature = "experimental-claimable")]
    #[serde(rename = "claimable_response_incomplete")]
    ClaimableResponseIncomplete,
    /// `cloud trial claim` / `cloud trial status` found no organisation to claim: the project
    /// has no saved key pair or `organization_id` from `cloud trial start`, or the API refused
    /// the key for that organisation.
    #[cfg(feature = "experimental-claimable")]
    #[serde(rename = "not_claimable")]
    NotClaimable,
    /// `cloud trial claim` found the organisation already claimed; no link was made.
    #[cfg(feature = "experimental-claimable")]
    #[serde(rename = "already_claimed")]
    AlreadyClaimed,
    /// `cloud trial claim` got a 409 after the saved expiry: the organisation has
    /// expired and will be deleted; no link was made.
    #[cfg(feature = "experimental-claimable")]
    #[serde(rename = "claim_expired")]
    ClaimExpired,
}

impl CloudErrorCode {
    pub fn from_failure(kind: crate::failure::FailureKind) -> Self {
        use crate::failure::FailureKind;
        match kind {
            FailureKind::Io => Self::Io,
            FailureKind::Transport => Self::Transport,
            FailureKind::Http4xx => Self::Http4xx,
            FailureKind::Http5xx => Self::Http5xx,
            FailureKind::SqlError => Self::SqlError,
            FailureKind::ServiceStopped => Self::ServiceStopped,
            FailureKind::Timeout => Self::Timeout,
            FailureKind::RateLimited => Self::RateLimited,
            FailureKind::Other => Self::Other,
        }
    }

    fn from_local(code: crate::local::output::LocalErrorCode) -> Self {
        use crate::local::output::LocalErrorCode;
        match code {
            LocalErrorCode::InvalidVersion => Self::InvalidVersion,
            LocalErrorCode::VersionNotInstalled => Self::VersionNotInstalled,
            LocalErrorCode::VersionSelectionRequired => Self::VersionSelectionRequired,
            LocalErrorCode::BinaryNotLaunchable => Self::BinaryNotLaunchable,
            LocalErrorCode::UnsupportedClientVersion => Self::UnsupportedClientVersion,
            _ => Self::Other,
        }
    }

    #[cfg(test)]
    const ALL: &'static [Self] = &[
        Self::AuthRequired,
        Self::Cancelled,
        Self::Io,
        Self::Transport,
        Self::Http4xx,
        Self::Http5xx,
        Self::SqlError,
        Self::ServiceStopped,
        Self::Timeout,
        Self::RateLimited,
        Self::Other,
        Self::QueryTimeout,
        Self::QueryKeyBoundRejected,
        Self::QueryKeyBindForbidden,
        Self::ResourceNotFound,
        Self::UdfDefinitionInvalid,
        Self::UdfSourceInvalid,
        Self::ServiceIdle,
        Self::ServiceNotRunning,
        Self::ClickPipeStillPausing,
        Self::ClickPipeStartNotApplied,
        Self::ClickPipeStartNoEffect,
        Self::PackageManaged,
        Self::VerificationFailed,
        Self::DeletionProtected,
        Self::OperationFailed,
        Self::InvalidVersion,
        Self::VersionNotInstalled,
        Self::VersionSelectionRequired,
        Self::BinaryNotLaunchable,
        Self::UnsupportedClientVersion,
        #[cfg(feature = "experimental-claimable")]
        Self::AlreadyInitialized,
        #[cfg(feature = "experimental-claimable")]
        Self::ClaimableUnavailable,
        #[cfg(feature = "experimental-claimable")]
        Self::ProofOfWorkUnsupported,
        #[cfg(feature = "experimental-claimable")]
        Self::ProofOfWorkRejected,
        #[cfg(feature = "experimental-claimable")]
        Self::ClaimableResponseIncomplete,
        #[cfg(feature = "experimental-claimable")]
        Self::NotClaimable,
        #[cfg(feature = "experimental-claimable")]
        Self::AlreadyClaimed,
        #[cfg(feature = "experimental-claimable")]
        Self::ClaimExpired,
    ];
}

/// Structured error payload for `--json` stderr output.
/// `message` matches human mode; optional hint fields are omitted when `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CloudErrorDetail {
    pub code: CloudErrorCode,
    pub message: String,
    /// Native-protocol host to reconnect to, when the API returned one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// Native-protocol port paired with `host`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<i64>,
    /// Suggested recovery command; must never contain user SQL or credentials.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Management resource ID of the API key (never the key/secret credential pair).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub api_key_id: Option<String>,
}

impl CloudErrorDetail {
    pub fn new(code: CloudErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            host: None,
            port: None,
            command: None,
            api_key_id: None,
        }
    }

    /// Maps top-level errors into `CloudErrorDetail`; never infers codes by parsing message text.
    fn from_error(error: &crate::error::Error) -> std::borrow::Cow<'_, Self> {
        use crate::error::Error;
        let code = match error {
            Error::CloudDetailed(detail) => return std::borrow::Cow::Borrowed(detail),
            Error::AuthRequired(_) => CloudErrorCode::AuthRequired,
            Error::Cancelled => CloudErrorCode::Cancelled,
            Error::Io(_) | Error::SqlInputOpen { .. } | Error::SqlInputRead(_) => {
                CloudErrorCode::Io
            }
            Error::Http(error) if error.is_timeout() => CloudErrorCode::Timeout,
            Error::Http(_) => CloudErrorCode::Transport,
            Error::UpdateCheck { failure, .. } => CloudErrorCode::from_failure(*failure),
            Error::PackageManagedInstall { command, .. } => {
                let mut detail = Self::new(CloudErrorCode::PackageManaged, error.to_string());
                detail.command = Some((*command).to_owned());
                return std::borrow::Cow::Owned(detail);
            }
            Error::ArchiveVerification(_) => CloudErrorCode::VerificationFailed,
            _ => match crate::local::output::installed_client_error(error) {
                Some((code, command)) => {
                    let mut detail = Self::new(CloudErrorCode::from_local(code), error.to_string());
                    detail.command = command;
                    return std::borrow::Cow::Owned(detail);
                }
                None => CloudErrorCode::Other,
            },
        };
        std::borrow::Cow::Owned(Self::new(code, error.to_string()))
    }
}

#[cfg(test)]
type CloudErrorOutput<'a> = crate::stdout::ErrorEnvelope<'a, CloudErrorDetail>;

pub fn print_error(error: &crate::error::Error) {
    let detail = CloudErrorDetail::from_error(error);
    crate::stdout::eprint_error_envelope(detail.as_ref());
}

/// How an asynchronous Cloud command completes: serialized as `next` in its
/// `--json` output for the caller to poll, and run by the command itself under
/// `--wait` (`src/cloud/wait.rs`), so the hint and the wait cannot drift apart.
/// Shape documented in `docs/reference/automation.md`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct NextStep {
    /// Poll command with resolved IDs, `--org`, and `--json`.
    pub(crate) command: String,
    pub(crate) field: &'static str,
    pub(crate) until: Vec<Value>,
    pub(crate) fail_on: Vec<Value>,
    /// Error code from `command` that also signals completion (e.g., `resource_not_found` after delete).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) until_error_code: Option<CloudErrorCode>,
    pub(crate) interval_seconds: u64,
}

impl NextStep {
    pub(crate) fn poll(args: &[&str], org_id: &str, field: &'static str) -> Self {
        Self {
            command: format!("{} --json", cloud_command(args, org_id)),
            field,
            until: Vec::new(),
            fail_on: Vec::new(),
            until_error_code: None,
            interval_seconds: 10,
        }
    }

    pub(crate) fn until<T: Serialize>(mut self, values: &[T]) -> Self {
        self.until = hint_values(values);
        self
    }

    pub(crate) fn fail_on<T: Serialize>(mut self, values: &[T]) -> Self {
        self.fail_on = hint_values(values);
        self
    }

    pub(crate) fn until_error_code(mut self, code: CloudErrorCode) -> Self {
        self.until_error_code = Some(code);
        self
    }

    pub(crate) fn every(mut self, seconds: u64) -> Self {
        self.interval_seconds = seconds;
        self
    }
}

pub(crate) fn yes_no(value: Option<bool>) -> String {
    match value {
        Some(true) => "yes".to_string(),
        Some(false) => "no".to_string(),
        None => ABSENT.to_string(),
    }
}

pub(crate) fn cloud_command(args: &[&str], org_id: &str) -> String {
    let quote = |arg: &str| {
        shlex::try_quote(arg)
            .map(std::borrow::Cow::into_owned)
            .unwrap_or_else(|_| arg.to_string())
    };
    let mut command = String::from("clickhousectl cloud");
    for arg in args.iter().copied().chain(["--org", org_id]) {
        command.push(' ');
        command.push_str(&quote(arg));
    }
    command
}

pub(crate) fn eprint_background_change(change: &str, check: &str) {
    eprintln!(
        "{change} applies in the background and can take several minutes; the values shown \
         may not include it yet. Check progress with: {check}"
    );
}

/// Serializes model enums/scalars via serde so poll hints match wire values.
fn hint_values<T: Serialize>(values: &[T]) -> Vec<Value> {
    values
        .iter()
        .filter_map(|value| serde_json::to_value(value).ok())
        .collect()
}

pub(crate) fn json_with_next<T: Serialize>(
    value: &T,
    next: Option<NextStep>,
) -> serde_json::Result<String> {
    let mut value = serde_json::to_value(value)?;
    if let (Some(next), Some(object)) = (next, value.as_object_mut()) {
        object.insert("next".to_string(), serde_json::to_value(next)?);
    }
    serde_json::to_string_pretty(&value)
}

/// Renders any `Serialize` value as an indented `key: value` tree (camelCase keys,
/// nulls omitted, empty collections/strings kept visible, PEM blocks summarized).
pub fn print_human<T: Serialize>(value: &T) -> Result<(), serde_json::Error> {
    let value = serde_json::to_value(value)?;
    let mut lines = Vec::new();
    render(&mut lines, 0, &value);
    for line in &lines {
        println!("{line}");
    }
    Ok(())
}

fn pad(indent: usize) -> String {
    INDENT.repeat(indent)
}

fn is_empty(value: &Value) -> bool {
    matches!(value, Value::Null)
}

fn is_scalar(value: &Value) -> bool {
    matches!(value, Value::String(_) | Value::Number(_) | Value::Bool(_))
}

fn scalar_string(value: &Value) -> Option<String> {
    match value {
        // All string scalars pass through here, covering fields, nested objects, and arrays.
        Value::String(s) if s.is_empty() => Some("\"\"".to_string()),
        Value::String(s) => Some(pem_summary(s).unwrap_or_else(|| s.clone())),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

const PEM_BEGIN: &str = "-----BEGIN ";
const PEM_DASHES: &str = "-----";
/// Caps how much untrusted label text can appear in a summary line.
const PEM_LABEL_MAX_LEN: usize = 64;
/// X.509 labels fingerprinted with SHA-256 (matching `openssl ... -fingerprint -sha256`).
/// Other labels—especially private keys—report byte length only to avoid leaving a
/// stable digest of secret material in terminal scrollback.
const PEM_CERTIFICATE_LABELS: &[&str] = &[
    "CERTIFICATE",
    "TRUSTED CERTIFICATE",
    "CERTIFICATE REQUEST",
    "NEW CERTIFICATE REQUEST",
    "X509 CRL",
];

struct PemBlock<'a> {
    span: std::ops::Range<usize>,
    label: &'a str,
    body: &'a str,
}

/// Restricts PEM labels to bounded printable ASCII (no leading/trailing space or `-`)
/// because the label is echoed verbatim into the human summary line.
fn is_pem_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= PEM_LABEL_MAX_LEN
        && label.chars().all(|c| c == ' ' || c.is_ascii_graphic())
        && !label.starts_with([' ', '-'])
        && !label.ends_with([' ', '-'])
}

fn pem_blocks(text: &str) -> Vec<PemBlock<'_>> {
    let mut blocks = Vec::new();
    let mut cursor = 0;
    while let Some(offset) = text[cursor..].find(PEM_BEGIN) {
        let begin = cursor + offset;
        let label_start = begin + PEM_BEGIN.len();
        // Advance past this BEGIN marker so a malformed frame cannot hide later blocks.
        cursor = label_start;
        let Some(label_len) = text[label_start..].find(PEM_DASHES) else {
            continue;
        };
        let label = &text[label_start..label_start + label_len];
        if !is_pem_label(label) {
            continue;
        }
        let body_start = label_start + label_len + PEM_DASHES.len();
        let end_marker = format!("{PEM_DASHES}END {label}{PEM_DASHES}");
        let Some(body_len) = text[body_start..].find(&end_marker) else {
            continue;
        };
        let body_end = body_start + body_len;
        blocks.push(PemBlock {
            span: begin..body_end + end_marker.len(),
            label,
            body: &text[body_start..body_end],
        });
        cursor = body_end + end_marker.len();
    }
    blocks
}

/// Decodes base64 DER bytes; returns `None` for empty or undecodable bodies (e.g., RFC 1421 headers).
fn pem_body_der(body: &str) -> Option<Vec<u8>> {
    let base64: String = body.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let der = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, &base64).ok()?;
    if der.is_empty() { None } else { Some(der) }
}

fn sha256_fingerprint(der: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(der)
        .iter()
        .map(|byte| format!("{byte:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

fn pem_block_summary(block: &PemBlock<'_>) -> String {
    let label = block.label;
    if PEM_CERTIFICATE_LABELS.contains(&label)
        && let Some(der) = pem_body_der(block.body)
    {
        return format!(
            "<PEM {label}, SHA-256 fingerprint {}>",
            sha256_fingerprint(&der)
        );
    }
    format!("<PEM {label}, {} bytes>", block.body.len())
}

fn pem_blocks_are_the_whole_value(value: &str, blocks: &[PemBlock<'_>]) -> bool {
    let mut cursor = 0;
    for block in blocks {
        if !value[cursor..block.span.start].trim().is_empty() {
            return false;
        }
        cursor = block.span.end;
    }
    value[cursor..].trim().is_empty()
}

/// Summarizes PEM blocks in human output; returns `None` if none are present.
/// Blocks-only values collapse onto one line; surrounding text is preserved verbatim.
fn pem_summary(value: &str) -> Option<String> {
    let blocks = pem_blocks(value);
    if blocks.is_empty() {
        return None;
    }
    let summaries = blocks.iter().map(pem_block_summary);
    if pem_blocks_are_the_whole_value(value, &blocks) {
        return Some(summaries.collect::<Vec<_>>().join(", "));
    }
    let mut summarized = String::new();
    let mut cursor = 0;
    for (block, summary) in blocks.iter().zip(summaries) {
        summarized.push_str(&value[cursor..block.span.start]);
        summarized.push_str(&summary);
        cursor = block.span.end;
    }
    summarized.push_str(&value[cursor..]);
    Some(summarized)
}

fn render(lines: &mut Vec<String>, indent: usize, value: &Value) {
    match value {
        Value::Object(map) if map.is_empty() => lines.push(format!("{}{{}}", pad(indent))),
        Value::Array(items) if items.is_empty() => lines.push(format!("{}[]", pad(indent))),
        Value::Object(map) => render_object(lines, indent, map),
        Value::Array(items) => render_array(lines, indent, items),
        scalar => {
            if let Some(s) = scalar_string(scalar) {
                lines.push(format!("{}{}", pad(indent), s));
            }
        }
    }
}

fn render_object(lines: &mut Vec<String>, indent: usize, map: &Map<String, Value>) {
    for (key, value) in map {
        if is_empty(value) {
            continue;
        }
        match value {
            Value::Object(inner) if inner.is_empty() => {
                lines.push(format!("{}{}: {{}}", pad(indent), key));
            }
            Value::Object(inner) => {
                let start = lines.len();
                lines.push(format!("{}{}:", pad(indent), key));
                render_object(lines, indent + 1, inner);
                // Drop the header if every field underneath was empty.
                if lines.len() == start + 1 {
                    lines.pop();
                }
            }
            Value::Array(items) => render_array_field(lines, indent, key, items),
            scalar => lines.push(format!(
                "{}{}: {}",
                pad(indent),
                key,
                scalar_string(scalar).unwrap_or_default()
            )),
        }
    }
}

fn render_array_field(lines: &mut Vec<String>, indent: usize, key: &str, items: &[Value]) {
    if items.iter().all(is_scalar) {
        let joined = items
            .iter()
            .filter_map(scalar_string)
            .collect::<Vec<_>>()
            .join(", ");
        lines.push(format!("{}{}: [{}]", pad(indent), key, joined));
    } else {
        let start = lines.len();
        lines.push(format!("{}{}:", pad(indent), key));
        render_array(lines, indent + 1, items);
        // Drop the header if every item rendered empty.
        if lines.len() == start + 1 {
            lines.pop();
        }
    }
}

fn render_array(lines: &mut Vec<String>, indent: usize, items: &[Value]) {
    for item in items {
        if is_empty(item) {
            continue;
        }
        let start = lines.len();
        render(lines, indent + 1, item);
        // Replace the item's leading indent slot with `- ` on its first line.
        if lines.len() > start {
            let bullet_pos = indent * INDENT.len();
            let line = &mut lines[start];
            if line.len() >= bullet_pos + INDENT.len()
                && &line[bullet_pos..bullet_pos + INDENT.len()] == INDENT
            {
                line.replace_range(bullet_pos..bullet_pos + INDENT.len(), "- ");
            } else {
                line.insert_str(bullet_pos, "- ");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn render_to_string(value: &Value) -> String {
        let mut lines = Vec::new();
        render(&mut lines, 0, value);
        lines.join("\n")
    }

    #[test]
    fn renders_flat_object() {
        let v = json!({"name": "svc", "port": 9000, "secure": true});
        assert_eq!(render_to_string(&v), "name: svc\nport: 9000\nsecure: true");
    }

    #[test]
    fn omits_null_but_renders_present_empty_values() {
        let v = json!({
            "name": "svc",
            "note": null,
            "empty": "",
            "tags": [],
            "meta": {},
            "count": 0,
            "flag": false
        });
        assert_eq!(
            render_to_string(&v),
            "name: svc\nempty: \"\"\ntags: []\nmeta: {}\ncount: 0\nflag: false"
        );
    }

    #[test]
    fn renders_explicit_empty_objects_at_every_depth() {
        assert_eq!(render_to_string(&json!({})), "{}");
        assert_eq!(render_to_string(&json!([])), "[]");
        assert_eq!(render_to_string(&json!("")), "\"\"");
        assert_eq!(
            render_to_string(&json!({"pgConfig": {}, "pgBouncerConfig": {}})),
            "pgConfig: {}\npgBouncerConfig: {}"
        );
        assert_eq!(render_to_string(&json!({"items": [{}]})), "items:\n  - {}");
        assert_eq!(render_to_string(&json!({"absent": {"value": null}})), "");
    }

    #[test]
    fn renders_nested_object_indented() {
        let v = json!({"service": {"name": "svc", "region": "us-east-1"}});
        assert_eq!(
            render_to_string(&v),
            "service:\n  name: svc\n  region: us-east-1"
        );
    }

    #[test]
    fn renders_scalar_array_inline() {
        let v = json!({"providers": ["aws", "gcp", "azure"]});
        assert_eq!(render_to_string(&v), "providers: [aws, gcp, azure]");
    }

    #[test]
    fn renders_object_array_as_bullets() {
        let v = json!({
            "endpoints": [
                {"protocol": "https", "port": 8443},
                {"protocol": "nativesecure", "port": 9440}
            ]
        });
        assert_eq!(
            render_to_string(&v),
            "endpoints:\n  - protocol: https\n    port: 8443\n  - protocol: nativesecure\n    port: 9440"
        );
    }

    #[test]
    fn renders_nested_object_under_bullet() {
        let v = json!({
            "columns": [
                {"name": "id", "type": {"kind": "UInt64", "nullable": false}}
            ]
        });
        assert_eq!(
            render_to_string(&v),
            "columns:\n  - name: id\n    type:\n      kind: UInt64\n      nullable: false"
        );
    }

    // Deprecated fields are compiled in under `deprecated-fields`, so this only holds by default.
    #[cfg(not(feature = "deprecated-fields"))]
    #[test]
    fn service_get_render_omits_deprecated_tier() {
        let svc: clickhouse_cloud_api::models::Service = serde_json::from_str(
            r#"{
                "name": "analytics",
                "provider": "aws",
                "region": "us-east-1",
                "tier": "production",
                "minTotalMemoryGb": 24,
                "maxTotalMemoryGb": 48,
                "numReplicas": 3
            }"#,
        )
        .unwrap();
        let rendered = render_to_string(&serde_json::to_value(&svc).unwrap());
        assert!(rendered.contains("name: analytics"));
        assert!(rendered.contains("numReplicas: 3"));
        assert!(
            !rendered.contains("tier"),
            "deprecated tier leaked: {rendered}"
        );
        assert!(!rendered.contains("minTotalMemoryGb"));
        assert!(!rendered.contains("maxTotalMemoryGb"));
    }

    #[test]
    fn byoc_get_render_shows_access_model_and_connector_health() {
        let details: clickhouse_cloud_api::models::ByocInfrastructureDetails =
            serde_json::from_value(json!({
                "id": "byoc-1",
                "accessModel": "restricted",
                "connector": {
                    "platformState": "waiting-on-customer",
                    "platformDetail": "admit the storage role",
                    "lastHeartbeatAt": "2026-11-23T10:00:00Z",
                    "components": [
                        {"name": "executor", "state": "healthy", "version": "1.2.3",
                         "lastHeartbeatAt": "2026-11-23T09:59:00Z"}
                    ]
                },
                "restrictedFacts": {"clusterName": "eks-1"}
            }))
            .unwrap();
        let rendered = render_to_string(&serde_json::to_value(&details).unwrap());
        for line in [
            "accessModel: restricted",
            "  platformState: waiting-on-customer",
            "  platformDetail: admit the storage role",
            "  lastHeartbeatAt: 2026-11-23T10:00:00Z",
            "    - lastHeartbeatAt: 2026-11-23T09:59:00Z",
            "      name: executor",
            "      state: healthy",
            "      version: 1.2.3",
            "  clusterName: eks-1",
        ] {
            assert!(
                rendered.lines().any(|rendered| rendered == line),
                "{line:?} missing from:\n{rendered}"
            );
        }
    }

    #[test]
    fn org_get_render_shows_ai_settings() {
        let organization: clickhouse_cloud_api::models::Organization =
            serde_json::from_value(json!({
                "name": "acme",
                "aiDataUseForProductImprovementEnabled": false,
                "knowledgeBasedAiSupportEnabled": true
            }))
            .unwrap();
        let rendered = render_to_string(&serde_json::to_value(&organization).unwrap());
        for line in [
            "aiDataUseForProductImprovementEnabled: false",
            "knowledgeBasedAiSupportEnabled: true",
        ] {
            assert!(
                rendered.lines().any(|rendered| rendered == line),
                "{line:?} missing from:\n{rendered}"
            );
        }
    }

    #[test]
    fn cloud_error_codes_are_stable_snake_case_literals() {
        let wire: Vec<String> = CloudErrorCode::ALL
            .iter()
            .map(|code| {
                serde_json::to_value(code)
                    .unwrap()
                    .as_str()
                    .unwrap()
                    .to_string()
            })
            .collect();
        assert_eq!(
            wire,
            [
                "auth_required",
                "cancelled",
                "io",
                "transport",
                "http_4xx",
                "http_5xx",
                "sql_error",
                "service_stopped",
                "timeout",
                "rate_limited",
                "other",
                "query_timeout",
                "query_key_bound_rejected",
                "query_key_bind_forbidden",
                "resource_not_found",
                "udf_definition_invalid",
                "udf_source_invalid",
                "service_idle",
                "service_not_running",
                "clickpipe_still_pausing",
                "clickpipe_start_not_applied",
                "clickpipe_start_no_effect",
                "package_managed",
                "verification_failed",
                "deletion_protected",
                "operation_failed",
                "invalid_version",
                "version_not_installed",
                "version_selection_required",
                "binary_not_launchable",
                "unsupported_client_version",
                #[cfg(feature = "experimental-claimable")]
                "already_initialized",
                #[cfg(feature = "experimental-claimable")]
                "claimable_unavailable",
                #[cfg(feature = "experimental-claimable")]
                "proof_of_work_unsupported",
                #[cfg(feature = "experimental-claimable")]
                "proof_of_work_rejected",
                #[cfg(feature = "experimental-claimable")]
                "claimable_response_incomplete",
                #[cfg(feature = "experimental-claimable")]
                "not_claimable",
                #[cfg(feature = "experimental-claimable")]
                "already_claimed",
                #[cfg(feature = "experimental-claimable")]
                "claim_expired",
            ]
        );
    }

    #[test]
    fn package_managed_update_names_the_upgrade_command() {
        let error = crate::error::Error::PackageManagedInstall {
            manager: "npm",
            command: "npm install -g clickhousectl@latest",
        };
        let detail = CloudErrorDetail::from_error(&error);
        let value = serde_json::to_value(CloudErrorOutput { error: &detail }).unwrap();
        assert_eq!(
            value,
            json!({"error": {
                "code": "package_managed",
                "message": error.to_string(),
                "command": "npm install -g clickhousectl@latest",
            }})
        );
        assert_eq!(error.exit_code(), 1);
    }

    #[test]
    fn cloud_runtime_errors_preserve_the_message_and_exit_code() {
        use crate::error::Error;
        for (error, code, exit_code) in [
            (
                Error::AuthRequired("login required".into()),
                "auth_required",
                4,
            ),
            (Error::Cancelled, "cancelled", 3),
            (Error::Skills("validation failed".into()), "other", 1),
            (
                Error::UpdateCheck {
                    message: "timed out".into(),
                    failure: crate::failure::FailureKind::Timeout,
                },
                "timeout",
                1,
            ),
            (
                Error::UpdateCheck {
                    message: "unreachable".into(),
                    failure: crate::failure::FailureKind::Transport,
                },
                "transport",
                1,
            ),
            (Error::Io(std::io::Error::other("read failed")), "io", 1),
            (
                Error::ArchiveVerification("digest differs".into()),
                "verification_failed",
                1,
            ),
        ] {
            let detail = CloudErrorDetail::from_error(&error);
            let value = serde_json::to_value(CloudErrorOutput { error: &detail }).unwrap();
            assert_eq!(
                value,
                json!({"error": {"code": code, "message": error.to_string()}})
            );
            assert_eq!(error.exit_code(), exit_code);
        }
    }

    #[test]
    fn local_client_preflight_errors_carry_a_typed_code_and_runnable_command() {
        use crate::error::{BinaryLaunchProblem, Error};
        let not_launchable = |problem| Error::BinaryNotLaunchable {
            version: "25.12.1.1".into(),
            problem,
            path: "/home/u/.clickhouse/versions/25.12.1.1/clickhouse".into(),
        };
        for (error, code, command) in [
            (
                Error::InvalidVersion("bad".into()),
                "invalid_version",
                "clickhousectl local install --help",
            ),
            (
                Error::VersionNotFound("25.12.1.1".into()),
                "version_not_installed",
                "clickhousectl local list",
            ),
            (
                Error::StaleDefaultVersion("25.12.1.1".into()),
                "version_not_installed",
                "clickhousectl local list",
            ),
            (
                Error::NoClientVersionInstalled,
                "version_not_installed",
                "clickhousectl local install latest",
            ),
            (
                Error::ClientVersionNotInstalled("25.12".into()),
                "version_not_installed",
                "clickhousectl local install 25.12",
            ),
            (
                Error::NoDefaultVersion,
                "version_selection_required",
                "clickhousectl local list",
            ),
            (
                Error::AmbiguousClientVersion,
                "version_selection_required",
                "clickhousectl local list",
            ),
            (
                not_launchable(BinaryLaunchProblem::NotExecutable),
                "binary_not_launchable",
                "clickhousectl local install --force 25.12.1.1",
            ),
            (
                not_launchable(BinaryLaunchProblem::NotAFile),
                "binary_not_launchable",
                "clickhousectl local remove 25.12.1.1 && clickhousectl local install 25.12.1.1",
            ),
            (
                Error::ClientLoginUnsupported {
                    version: "25.11.1.1".into(),
                    minimum: "25.12",
                },
                "unsupported_client_version",
                "clickhousectl local install latest",
            ),
        ] {
            let detail = CloudErrorDetail::from_error(&error);
            let value = serde_json::to_value(CloudErrorOutput { error: &detail }).unwrap();
            assert_eq!(
                value,
                json!({"error": {
                    "code": code,
                    "message": error.to_string(),
                    "command": command,
                }}),
                "{error:?}"
            );
            assert_eq!(error.exit_code(), 1);
            for step in command.split(" && ") {
                let argv = shlex::split(step).expect("shell-quoted command");
                match <crate::cli::Cli as clap::Parser>::try_parse_from(&argv) {
                    Ok(cli) => assert!(
                        matches!(cli.command, crate::cli::Commands::Local(_)),
                        "{step}"
                    ),
                    Err(e) => assert_eq!(e.kind(), clap::error::ErrorKind::DisplayHelp, "{step}"),
                }
            }
        }
    }

    #[test]
    fn cloud_error_detail_omits_absent_fields() {
        let detail = CloudErrorDetail {
            code: CloudErrorCode::QueryKeyBoundRejected,
            message: "rejected".into(),
            host: None,
            port: None,
            command: Some(
                "clickhousectl cloud clickhouse query-endpoint get --clickhouse svc-1".into(),
            ),
            api_key_id: Some("key-1".into()),
        };
        let value = serde_json::to_value(CloudErrorOutput { error: &detail }).unwrap();
        assert_eq!(
            value,
            json!({
                "error": {
                    "code": "query_key_bound_rejected",
                    "message": "rejected",
                    "command": "clickhousectl cloud clickhouse query-endpoint get --clickhouse svc-1",
                    "api_key_id": "key-1",
                }
            })
        );
    }

    #[test]
    fn next_step_serializes_a_runnable_poll() {
        let next = NextStep::poll(
            &["clickhouse", "get", "--clickhouse", "svc 1"],
            "org-1",
            "state",
        )
        .until(&["running"])
        .every(5);
        assert_eq!(
            serde_json::to_value(&next).unwrap(),
            json!({
                "command": "clickhousectl cloud clickhouse get --clickhouse 'svc 1' --org org-1 --json",
                "field": "state",
                "until": ["running"],
                "fail_on": [],
                "interval_seconds": 5,
            })
        );
        let gone = next.until_error_code(CloudErrorCode::ResourceNotFound);
        assert_eq!(
            serde_json::to_value(&gone).unwrap()["until_error_code"],
            "resource_not_found"
        );
    }

    #[test]
    fn json_with_next_adds_next_to_objects_only() {
        let next = NextStep::poll(
            &["clickhouse", "get", "--clickhouse", "svc-1"],
            "org-1",
            "state",
        );
        let with: Value = serde_json::from_str(
            &json_with_next(&json!({"id": "svc-1"}), Some(next.clone())).unwrap(),
        )
        .unwrap();
        assert_eq!(with["id"], "svc-1");
        assert_eq!(with["next"]["field"], "state");
        for (value, next) in [(json!({"id": "svc-1"}), None), (json!(["a"]), Some(next))] {
            let printed: Value =
                serde_json::from_str(&json_with_next(&value, next).unwrap()).unwrap();
            assert_eq!(printed, value);
        }
    }

    /// Self-signed EC cert; fingerprint verified with `openssl x509 -fingerprint -sha256`.
    const PEM_FIXTURE: &str = "\
-----BEGIN CERTIFICATE-----
MIIBjDCCATOgAwIBAgIUajES1wl65zexYYPuWX8ShldYw4YwCgYIKoZIzj0EAwIw
HDEaMBgGA1UEAwwRY2hjdGwtcGVtLWZpeHR1cmUwHhcNMjYwOTAyMTc1NDI3WhcN
NDYwODI4MTc1NDI3WjAcMRowGAYDVQQDDBFjaGN0bC1wZW0tZml4dHVyZTBZMBMG
ByqGSM49AgEGCCqGSM49AwEHA0IABNTPygUG2umVvTqod5jJXCgp1o9qwrx2wLf7
p+2PyHYm5ZdIS+kqT25Xm2SGM3th4dB43l3fd5kF0g6CzvGNt42jUzBRMB0GA1Ud
DgQWBBQcL9JNezOJ8vzT0lR1Pj4sMoH2STAfBgNVHSMEGDAWgBQcL9JNezOJ8vzT
0lR1Pj4sMoH2STAPBgNVHRMBAf8EBTADAQH/MAoGCCqGSM49BAMCA0cAMEQCIAhv
iLjfMqcnJ10gmKoyEIMDDRJP2UwtGRcJZU/FnaIEAiBeUmN+nJBGIq0tFHIxz1Xl
LaBMf6qZANMrXRQaETxhIA==
-----END CERTIFICATE-----
";

    const PEM_FIXTURE_FINGERPRINT: &str = "5A:6D:67:FD:14:1B:1E:61:4A:F4:E2:7D:F1:F8:67:E2:75:85:DF:92:E3:66:31:85:75:AB:2C:C3:F4:8C:9A:D8";

    const PEM_FIXTURE_BODY_MARKER: &str =
        "ByqGSM49AgEGCCqGSM49AwEHA0IABNTPygUG2umVvTqod5jJXCgp1o9qwrx2wLf7";

    /// Private key fixture over bytes `01 02 03 04` (SHA-256 below) to verify keys are never fingerprinted.
    const PEM_KEY_FIXTURE: &str =
        "-----BEGIN EC PRIVATE KEY-----\nAQIDBA==\n-----END EC PRIVATE KEY-----\n";
    const FINGERPRINT_OF_01020304: &str = "9F:64:A7:47:E1:B9:7F:13:1F:AB:B6:B4:47:29:6C:9B:6F:02:01:E7:9F:B3:C5:35:6E:6C:77:E8:9B:6A:80:6A";

    fn fixture_summary() -> String {
        format!("<PEM CERTIFICATE, SHA-256 fingerprint {PEM_FIXTURE_FINGERPRINT}>")
    }

    #[test]
    fn pem_summary_reports_the_label_and_the_openssl_fingerprint() {
        assert_eq!(pem_summary(PEM_FIXTURE).unwrap(), fixture_summary());
    }

    #[test]
    fn pem_summary_never_contains_the_body() {
        let summary = pem_summary(PEM_FIXTURE).unwrap();
        assert!(
            !summary.contains(PEM_FIXTURE_BODY_MARKER),
            "body leaked: {summary}"
        );
        assert!(!summary.contains(PEM_DASHES), "framing leaked: {summary}");
    }

    #[test]
    fn pem_summary_puts_a_whitespace_separated_chain_on_one_line() {
        let chain = format!("{PEM_FIXTURE}\n{PEM_FIXTURE}\n{PEM_FIXTURE}");
        let summary = pem_summary(&chain).unwrap();
        let expected = fixture_summary();
        assert_eq!(summary, format!("{expected}, {expected}, {expected}"));
        assert!(!summary.contains('\n'), "chain spans lines: {summary}");
    }

    #[test]
    fn pem_summary_never_fingerprints_a_key_in_a_mixed_bundle() {
        let bundle = format!("{PEM_FIXTURE}{PEM_KEY_FIXTURE}");
        let summary = pem_summary(&bundle).unwrap();
        assert_eq!(
            summary,
            format!("{}, <PEM EC PRIVATE KEY, 10 bytes>", fixture_summary())
        );
        assert!(
            !summary.contains(FINGERPRINT_OF_01020304),
            "the key was fingerprinted: {summary}"
        );
    }

    #[test]
    fn pem_summary_keeps_text_before_a_block() {
        let bundle = format!(
            "## Bundle of CA Root Certificates\n## Certificate data from Mozilla\n\n{PEM_FIXTURE}"
        );
        assert_eq!(
            pem_summary(&bundle).unwrap(),
            format!(
                "## Bundle of CA Root Certificates\n## Certificate data from Mozilla\n\n{}\n",
                fixture_summary()
            )
        );
    }

    #[test]
    fn pem_summary_keeps_text_between_two_blocks() {
        let bundle = format!(
            "{}\nissued by the internal CA\n{}\n",
            PEM_FIXTURE.trim(),
            PEM_FIXTURE.trim()
        );
        let expected = fixture_summary();
        assert_eq!(
            pem_summary(&bundle).unwrap(),
            format!("{expected}\nissued by the internal CA\n{expected}\n")
        );
    }

    #[test]
    fn pem_summary_keeps_a_byte_order_mark() {
        let bom_prefixed = format!("\u{feff}{PEM_FIXTURE}");
        assert_eq!(
            pem_summary(&bom_prefixed).unwrap(),
            format!("\u{feff}{}\n", fixture_summary())
        );
    }

    #[test]
    fn a_frame_whose_label_is_not_a_label_is_not_a_block() {
        let long_label = "A".repeat(200);
        for value in [
            "-----BEGIN CERTIFICATE\nx-----\nAQIDBA==\n-----END CERTIFICATE\nx-----".to_string(),
            "-----BEGIN \u{1b}[31mCERTIFICATE-----\nAQIDBA==\n-----END \u{1b}[31mCERTIFICATE-----"
                .to_string(),
            format!("-----BEGIN {long_label}-----\nAQIDBA==\n-----END {long_label}-----"),
        ] {
            assert_eq!(
                pem_summary(&value),
                None,
                "unexpectedly summarized {value:?}"
            );
            let rendered = render_to_string(&json!({ "caCertificate": value }));
            assert!(
                !rendered.contains("<PEM"),
                "synthesized a summary: {rendered}"
            );
            assert_eq!(rendered, format!("caCertificate: {value}"));
        }
    }

    #[test]
    fn pem_summary_handles_crlf_line_endings() {
        let crlf = PEM_FIXTURE.replace('\n', "\r\n");
        assert_eq!(pem_summary(&crlf).unwrap(), fixture_summary());
    }

    #[test]
    fn pem_summary_tolerates_surrounding_whitespace() {
        let padded = format!("\n  {}\n\n", PEM_FIXTURE.trim());
        assert_eq!(pem_summary(&padded).unwrap(), fixture_summary());
    }

    #[test]
    fn pem_summary_falls_back_to_a_byte_count_when_the_body_is_not_base64() {
        let broken = "-----BEGIN CERTIFICATE-----\n**not base64**\n-----END CERTIFICATE-----";
        assert_eq!(pem_summary(broken).unwrap(), "<PEM CERTIFICATE, 16 bytes>");
    }

    #[test]
    fn pem_summary_reports_rfc_1421_headers_as_a_byte_count_only() {
        let encrypted = "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,0123456789ABCDEF\n\nAQIDBA==\n-----END RSA PRIVATE KEY-----";
        let summary = pem_summary(encrypted).unwrap();
        assert_eq!(summary, "<PEM RSA PRIVATE KEY, 73 bytes>");
        assert!(!summary.contains("Proc-Type"), "header leaked: {summary}");
        assert!(!summary.contains("DEK-Info"), "header leaked: {summary}");
    }

    #[test]
    fn pem_summary_leaves_non_pem_strings_alone() {
        for value in [
            "",
            "running",
            "us-east-1",
            "-----BEGIN CERTIFICATE-----\nAQIDBA==\n",
            "-----BEGIN CERTIFICATE-----\nAQIDBA==\n-----END PRIVATE KEY-----",
            "-----BEGIN -----\nAQIDBA==\n-----END -----",
            "-----BEGIN-----\nAQIDBA==\n-----END-----",
        ] {
            assert_eq!(
                pem_summary(value),
                None,
                "unexpectedly summarized {value:?}"
            );
        }
    }

    #[test]
    fn render_summarizes_a_certificate_field_and_keeps_its_siblings() {
        let v = json!({
            "source": {
                "postgres": {
                    "host": "db.example.com",
                    "caCertificate": PEM_FIXTURE,
                    "database": "postgres",
                }
            }
        });
        let rendered = render_to_string(&v);
        assert_eq!(
            rendered,
            format!(
                "source:\n  postgres:\n    host: db.example.com\n    caCertificate: {}\n    database: postgres",
                fixture_summary()
            )
        );
        assert!(
            !rendered.contains(PEM_BEGIN),
            "certificate body rendered: {rendered}"
        );
    }

    #[test]
    fn render_summarizes_certificates_inside_arrays_and_bullets() {
        let v = json!({
            "trustChain": [PEM_FIXTURE, PEM_FIXTURE],
            "endpoints": [{ "clientCertificate": PEM_FIXTURE }],
        });
        let rendered = render_to_string(&v);
        assert!(!rendered.contains(PEM_BEGIN), "body rendered: {rendered}");
        assert_eq!(rendered.matches(&fixture_summary()).count(), 3);
    }

    #[test]
    fn deprecated_field_absent_means_omitted() {
        let v = json!({"name": "svc", "state": "running"});
        let out = render_to_string(&v);
        assert!(!out.contains("tier"));
        assert_eq!(out, "name: svc\nstate: running");
    }
}
