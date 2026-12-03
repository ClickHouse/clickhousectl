use crate::cloud::client::{
    CloudClient, CloudError, ResourceKind, Result as CloudResult, Scope, name_not_found,
};
use crate::cloud::output::{CloudErrorCode, CloudErrorDetail};
use crate::failure::{ApiFailure, FailureKind};
use clap::builder::NonEmptyStringValueParser;
use clickhouse_cloud_api::models::{IpAccessListEntry, ResourceTagsV1};
use std::net::IpAddr;
use std::time::{Duration, Instant};

/// Resolve the shared cloud organization scope lazily.
pub(super) async fn resolve_org_id(client: &CloudClient) -> CloudResult<String> {
    client.resolve_organization_id().await
}

/// Collapses repeated states while a command polls, so a long wait prints
/// one line per transition (or every probe when `verbose`). The lines go to
/// stderr through the crate's non-panicking `eprintln!` (see `crate::stdout`).
#[derive(Default)]
pub(super) struct PollProgress {
    previous_state: Option<String>,
}

impl PollProgress {
    pub(super) fn render(&mut self, state: &str, verbose: bool) -> Option<String> {
        let changed = self.previous_state.as_deref() != Some(state);
        self.previous_state = Some(state.to_string());
        (verbose || changed).then(|| format!("  state: {state}"))
    }
}

/// Gap between probes while a command waits on a Cloud resource. Callers
/// resolve their own `crate::timing` override of it into [`Wait::interval`].
pub(super) const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// What one probe of a [`wait_for`] showed.
pub(super) enum Outcome {
    Done,
    /// Still on the way; the state is what the probe saw.
    Pending(String),
    /// The wait cannot succeed; the code is the JSON code it reports.
    Failed(String, CloudErrorCode),
}

/// How [`wait_for`] polls.
pub(super) struct Wait<'a> {
    /// Names the wait in its failure and timeout messages.
    pub what: &'a str,
    pub timeout: Duration,
    /// Ends the timeout message: what to check or rerun.
    pub hint: &'a str,
    pub interval: Duration,
    /// Sleep one interval before the first probe, for a change just requested.
    pub settle_first: bool,
}

/// Probe `fetch` every [`Wait::interval`] until `classify` says the wait is
/// over or [`Wait::timeout`] passes. `observe` sees every probe that
/// classified, so the caller renders its own progress.
pub(super) async fn wait_for<T, Fut, F, C, O>(
    wait: Wait<'_>,
    mut fetch: F,
    classify: C,
    mut observe: O,
) -> CloudResult<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = CloudResult<T>>,
    C: Fn(&T) -> CloudResult<Outcome>,
    O: FnMut(&T, &Outcome),
{
    let started = Instant::now();
    if wait.settle_first {
        tokio::time::sleep(wait.interval.min(wait.timeout)).await;
    }
    loop {
        let value = fetch().await?;
        let outcome = classify(&value)?;
        observe(&value, &outcome);
        let state = match outcome {
            Outcome::Done => return Ok(value),
            Outcome::Failed(reason, code) => {
                let message = format!("{} failed: {reason}", wait.what);
                return Err(CloudError::new(message.clone())
                    .with_details(CloudErrorDetail::new(code, message)));
            }
            Outcome::Pending(state) => state,
        };
        let elapsed = started.elapsed();
        if elapsed >= wait.timeout {
            return Err(wait_timeout_error(
                wait.what,
                wait.timeout,
                &state,
                wait.hint,
            ));
        }
        tokio::time::sleep(wait.interval.min(wait.timeout - elapsed)).await;
    }
}

/// What timed out, the bound, the last state seen, then the caller's hint.
pub(super) fn wait_timeout_error(
    what: &str,
    timeout: Duration,
    last_state: &str,
    hint: &str,
) -> CloudError {
    CloudError::new(format!(
        "{what} did not finish within {}s (last state: {last_state}); {hint}",
        timeout.as_secs()
    ))
    .with_failure(ApiFailure::new(FailureKind::Timeout))
}

/// An existing resource is selected by its opaque positional ID or exact name.
#[derive(clap::Args, Debug, Clone)]
#[group(skip)]
pub struct NameSelector {
    /// Existing resource ID
    #[arg(
        id = "resource_id",
        value_name = "ID",
        required_unless_present = "name",
        conflicts_with = "name",
        value_parser = NonEmptyStringValueParser::new(),
    )]
    pub id: Option<String>,
    /// Exact resource name within the selected scope
    #[arg(long)]
    pub name: Option<String>,
}

#[derive(clap::Args, Debug, Clone)]
#[group(id = "source_selector", required = true, multiple = false)]
pub struct SourceSelector {
    /// Source Postgres service ID
    #[arg(value_name = "POSTGRES_ID", value_parser = NonEmptyStringValueParser::new())]
    pub id: Option<String>,
    /// Exact source Postgres service name
    #[arg(long = "source-name")]
    pub source_name: Option<String>,
}

#[derive(clap::Args, Debug, Clone)]
#[group(id = "email_selector", required = true, multiple = false)]
pub struct EmailSelector {
    /// Existing resource ID
    #[arg(value_name = "ID", value_parser = NonEmptyStringValueParser::new())]
    pub id: Option<String>,
    /// Exact stored email address (case-sensitive, without normalization)
    #[arg(long)]
    pub email: Option<String>,
}

/// Resolve only after the caller has loaded every relevant page. Missing names
/// could hide a duplicate, so an incomplete collection cannot prove uniqueness.
///
/// No match is a `resource_not_found` failure whose command lists `kind` in
/// `scope`, the same as a by-identifier miss (#1237).
pub(super) fn select_named_id<'a, I: std::fmt::Display>(
    kind: ResourceKind,
    scope: Scope<'_>,
    name: &str,
    records: impl IntoIterator<Item = (Option<&'a str>, Option<I>)>,
) -> CloudResult<String> {
    select_named_id_or(kind, scope, name, records, |_| {
        "supply a positional ID".to_string()
    })
}

/// [`select_named_id`] for a resource with no positional ID: `ambiguous`
/// turns the matching IDs into the advice that ends the ambiguity error.
pub(super) fn select_named_id_or<'a, I: std::fmt::Display>(
    kind: ResourceKind,
    scope: Scope<'_>,
    name: &str,
    records: impl IntoIterator<Item = (Option<&'a str>, Option<I>)>,
    ambiguous: impl FnOnce(&[String]) -> String,
) -> CloudResult<String> {
    let noun = kind.noun();
    let mut matches = Vec::new();
    for (candidate, id) in records {
        let candidate = candidate.ok_or_else(|| {
            CloudError::new(format!(
                "cannot resolve {noun}: list contains an entry without a name or email"
            ))
        })?;
        if candidate == name {
            let id = id
                .map(|id| id.to_string())
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| CloudError::new(format!("matching {noun} has no usable ID")))?;
            matches.push(id);
        }
    }
    match matches.len() {
        0 => Err(name_not_found(kind, scope, name)),
        1 => Ok(matches.remove(0)),
        count => Err(CloudError::new(format!(
            "found {count} {noun} resources matching '{name}'; {}",
            ambiguous(&matches)
        ))),
    }
}

#[derive(Clone, Copy)]
pub(super) enum NamedResource {
    Service,
    Postgres,
    Key,
    Role,
    Byoc,
}

impl NameSelector {
    pub(super) async fn resolve(
        &self,
        client: &CloudClient,
        resource: NamedResource,
    ) -> CloudResult<String> {
        match (&self.id, &self.name) {
            (Some(id), None) => return Ok(id.clone()),
            (None, Some(_)) => {}
            _ => {
                return Err(CloudError::usage(
                    "supply exactly one positional ID or --name",
                ));
            }
        }
        let name = self.name.as_deref().expect("selector checked above");
        let org = resolve_org_id(client).await?;
        match resource {
            NamedResource::Service => {
                let rows = client.list_services(&org).await?;
                select_named_id(
                    ResourceKind::Service,
                    Scope::Organization(&org),
                    name,
                    rows.iter().map(|r| (r.name.as_deref(), r.id.as_ref())),
                )
            }
            NamedResource::Postgres => {
                let rows = client.list_postgres_services(&org).await?;
                select_named_id(
                    ResourceKind::PostgresService,
                    Scope::Organization(&org),
                    name,
                    rows.iter().map(|r| (r.name.as_deref(), r.id.as_ref())),
                )
            }
            NamedResource::Key => {
                let rows = client.list_api_keys(&org, None).await?;
                select_named_id(
                    ResourceKind::ApiKey,
                    Scope::Organization(&org),
                    name,
                    rows.iter().map(|r| (r.name.as_deref(), r.id.as_ref())),
                )
            }
            NamedResource::Role => {
                let rows = client.list_organization_roles(&org, None).await?;
                select_named_id(
                    ResourceKind::OrganizationRole,
                    Scope::Organization(&org),
                    name,
                    rows.iter().map(|r| (r.name.as_deref(), r.id.as_ref())),
                )
            }
            NamedResource::Byoc => {
                let rows = client
                    .get_organization(&org)
                    .await?
                    .byoc_config
                    .ok_or_else(|| {
                        CloudError::new("organization response is missing byocConfig")
                    })?;
                select_named_id(
                    ResourceKind::Byoc,
                    Scope::Organization(&org),
                    name,
                    rows.iter()
                        .map(|r| (r.display_name.as_deref(), r.id.as_ref())),
                )
            }
        }
    }
}

impl SourceSelector {
    pub(super) async fn resolve(&self, client: &CloudClient) -> CloudResult<String> {
        NameSelector {
            id: self.id.clone(),
            name: self.source_name.clone(),
        }
        .resolve(client, NamedResource::Postgres)
        .await
    }
}

impl EmailSelector {
    pub(super) async fn resolve_member(&self, client: &CloudClient) -> CloudResult<String> {
        let email = match (&self.id, &self.email) {
            (Some(id), None) => return Ok(id.clone()),
            (None, Some(email)) => email,
            _ => {
                return Err(CloudError::usage(
                    "supply exactly one positional ID or --email",
                ));
            }
        };
        let org = resolve_org_id(client).await?;
        let rows = client.list_members(&org).await?;
        select_named_id(
            ResourceKind::Member,
            Scope::Organization(&org),
            email,
            rows.iter()
                .map(|r| (r.email.as_deref(), r.user_id.as_ref())),
        )
    }

    pub(super) async fn resolve_invitation(&self, client: &CloudClient) -> CloudResult<String> {
        let email = match (&self.id, &self.email) {
            (Some(id), None) => return Ok(id.clone()),
            (None, Some(email)) => email,
            _ => {
                return Err(CloudError::usage(
                    "supply exactly one positional ID or --email",
                ));
            }
        };
        let org = resolve_org_id(client).await?;
        let rows = client.list_invitations(&org).await?;
        select_named_id(
            ResourceKind::Invitation,
            Scope::Organization(&org),
            email,
            rows.iter().map(|r| (r.email.as_deref(), r.id.as_ref())),
        )
    }
}

/// Parse a string into a library enum after validating its known wire values.
pub(super) fn parse_serde_enum<T: serde::de::DeserializeOwned>(
    value: &str,
    field: &str,
    known_values: &[&str],
) -> CloudResult<T> {
    if !known_values.contains(&value) {
        return Err(CloudError::usage(format!(
            "invalid {}: unknown value '{}', expected one of: {}",
            field,
            value,
            known_values.join(", ")
        )));
    }
    serde_json::from_value(serde_json::Value::String(value.to_string()))
        .map_err(|e| CloudError::usage(format!("invalid {}: {}", field, e)))
}

pub(super) fn parse_tag(value: &str) -> CloudResult<ResourceTagsV1> {
    match value.split_once('=') {
        Some((key, tag_value)) => {
            let key = key.trim();
            if key.is_empty() {
                Err(CloudError::usage(format!(
                    "invalid tag '{}': tag key cannot be empty",
                    value
                )))
            } else {
                Ok(ResourceTagsV1 {
                    key: key.to_string(),
                    value: Some(tag_value.to_string()),
                })
            }
        }
        None => {
            let key = value.trim();
            if key.is_empty() {
                Err(CloudError::usage(format!(
                    "invalid tag '{}': tag key cannot be empty",
                    value
                )))
            } else {
                Ok(ResourceTagsV1 {
                    key: key.to_string(),
                    value: None,
                })
            }
        }
    }
}

pub(super) fn parse_tags(values: &[String]) -> CloudResult<Option<Vec<ResourceTagsV1>>> {
    if values.is_empty() {
        Ok(None)
    } else {
        Ok(Some(
            values
                .iter()
                .map(|value| parse_tag(value))
                .collect::<Result<Vec<_>, _>>()?,
        ))
    }
}

/// Validate the API's equality and existence tag filters without changing the
/// key or value sent on the wire. Tag values may be empty or contain `=`.
pub(super) fn parse_tag_filter(value: &str) -> Result<String, String> {
    let key = value
        .strip_prefix("tag:")
        .map(|tag| tag.split_once('=').map_or(tag, |(key, _)| key));
    if key.is_none_or(|key| key.trim().is_empty()) {
        return Err(
            "expected tag:KEY=VALUE or tag:KEY with a nonempty key (e.g. tag:env=production)"
                .to_string(),
        );
    }
    Ok(value.to_string())
}

/// Parse an IP allowlist argument in `SOURCE[=DESCRIPTION]` form.
///
/// `=` keeps the description delimiter unambiguous for IPv6 sources. The
/// description is kept byte-for-byte, including an explicitly empty value.
fn parse_ip_access_entry(value: &str) -> CloudResult<IpAccessListEntry> {
    let (source, description) = value
        .split_once('=')
        .map_or((value, None), |(source, description)| {
            (source, Some(description.to_string()))
        });
    let source = source.trim();
    parse_ip_or_cidr(source).ok_or_else(|| invalid_ip_access_entry(value))?;

    Ok(IpAccessListEntry {
        source: source.to_string(),
        description,
    })
}

/// Parse an `ADDRESS[/PREFIX]` source, returning its address when the address
/// and any prefix length are valid for the address family.
pub(super) fn parse_ip_or_cidr(source: &str) -> Option<IpAddr> {
    let (address, prefix) = match source.split_once('/') {
        Some((address, prefix)) if !prefix.contains('/') => (address, Some(prefix)),
        Some(_) => return None,
        None => (source, None),
    };
    let address = address.parse::<IpAddr>().ok()?;
    if let Some(prefix) = prefix {
        let prefix = prefix.parse::<u8>().ok()?;
        let max_prefix = if address.is_ipv4() { 32 } else { 128 };
        if prefix > max_prefix {
            return None;
        }
    }
    Some(address)
}

fn invalid_ip_access_entry(value: &str) -> CloudError {
    CloudError::usage(format!(
        "invalid IP allowlist entry '{}': expected IP_OR_CIDR[=DESCRIPTION]",
        value
    ))
}

pub(super) fn parse_ip_access_entries(
    values: &[String],
) -> CloudResult<Option<Vec<IpAccessListEntry>>> {
    if values.is_empty() {
        Ok(None)
    } else {
        values
            .iter()
            .map(|value| parse_ip_access_entry(value))
            .collect::<CloudResult<Vec<_>>>()
            .map(Some)
    }
}

pub(super) fn parse_date_only(value: &str) -> Result<String, String> {
    if jiff::civil::Date::strptime("%Y-%m-%d", value).is_err() {
        return Err(format!("invalid date '{}': expected YYYY-MM-DD", value));
    }

    Ok(value.to_string())
}

/// Parse an RFC 3339 timestamp.
///
/// jiff also reads wider ISO 8601 and RFC 9557 forms (no seconds, basic format,
/// `[zone]` annotations) that the Cloud API rejects, so check the shape first.
/// Fraction digits beyond nanoseconds are dropped, not rejected.
pub(super) fn parse_rfc3339(value: &str) -> Result<jiff::Timestamp, String> {
    let fraction_end = rfc3339_fraction_end(value)
        .ok_or_else(|| "expected a date, a time and a UTC offset".to_string())?;
    let kept = fraction_end.min(RFC3339_SECONDS_END + 1 + 9);
    let trimmed = [&value[..kept], &value[fraction_end..]].concat();
    trimmed
        .parse::<jiff::Timestamp>()
        .map_err(|error| error.to_string())
}

/// Length of `YYYY-MM-DDTHH:MM:SS`.
const RFC3339_SECONDS_END: usize = 19;

/// The byte offset where the fraction ends (where the offset starts), if
/// `value` has the RFC 3339 shape. Field ranges are left to jiff.
fn rfc3339_fraction_end(value: &str) -> Option<usize> {
    let bytes = value.as_bytes();
    let shape = b"dddd-dd-ddTdd:dd:dd";
    if bytes.len() <= shape.len() {
        return None;
    }
    for (byte, expected) in bytes.iter().zip(shape) {
        let matches = match expected {
            b'd' => byte.is_ascii_digit(),
            b'T' => matches!(byte, b'T' | b't' | b' '),
            other => byte == other,
        };
        if !matches {
            return None;
        }
    }
    let mut end = shape.len();
    if bytes[end] == b'.' {
        let digits = bytes[end + 1..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        end += 1 + digits;
    }
    let offset = &bytes[end..];
    let numeric = offset.len() == 6
        && matches!(offset[0], b'+' | b'-')
        && offset[3] == b':'
        && [1, 2, 4, 5].iter().all(|&i| offset[i].is_ascii_digit());
    (numeric || matches!(offset, b"Z" | b"z")).then_some(end)
}

/// A timestamp as RFC 3339 in UTC, with 0, 3, 6 or 9 fraction digits.
pub(super) fn format_rfc3339(timestamp: jiff::Timestamp) -> String {
    match timestamp.subsec_nanosecond() {
        0 => format!("{timestamp:.0}"),
        nanos if nanos % 1_000_000 == 0 => format!("{timestamp:.3}"),
        nanos if nanos % 1_000 == 0 => format!("{timestamp:.6}"),
        _ => format!("{timestamp:.9}"),
    }
}

pub(super) fn parse_datetime(value: &str) -> Result<String, String> {
    if parse_rfc3339(value).is_err() {
        return Err(format!(
            "invalid datetime '{}': expected ISO 8601 / RFC 3339",
            value
        ));
    }

    Ok(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloud::client::CloudErrorKind;

    #[test]
    fn parse_rfc3339_accepts_only_the_rfc_3339_shape() {
        let instant = parse_rfc3339("2026-04-16T12:00:00Z").unwrap();
        for same in [
            "2026-04-16t12:00:00z",
            "2026-04-16 12:00:00Z",
            "2026-04-16T14:00:00+02:00",
            "2026-04-16T12:00:00.000000000000Z",
        ] {
            assert_eq!(parse_rfc3339(same).unwrap(), instant, "{same}");
        }
        // Forms jiff reads but RFC 3339 does not allow, and plain junk.
        for rejected in [
            "",
            "2026-04-16",
            "2026-04-16T12:00:00",
            "2026-04-16T12:00Z",
            "20260416T120000Z",
            "2026-04-16T12:00:00.Z",
            "2026-04-16T12:00:00+0200",
            "2026-04-16T12:00:00+02",
            "2026-04-16T12:00:00Z[UTC]",
            "2026-13-16T12:00:00Z",
            "2026-04-16T12:00:00Zé",
        ] {
            assert!(parse_rfc3339(rejected).is_err(), "{rejected}");
        }
    }

    #[test]
    fn format_rfc3339_uses_utc_and_whole_groups_of_fraction_digits() {
        for (input, expected) in [
            ("2026-09-15T10:34:56+02:00", "2026-09-15T08:34:56Z"),
            ("2026-09-15T08:34:56.1Z", "2026-09-15T08:34:56.100Z"),
            ("2026-09-15T08:34:56.1234Z", "2026-09-15T08:34:56.123400Z"),
            (
                "2026-09-15T08:34:56.1234567Z",
                "2026-09-15T08:34:56.123456700Z",
            ),
        ] {
            assert_eq!(format_rfc3339(parse_rfc3339(input).unwrap()), expected);
        }
    }

    #[test]
    fn parse_tag_rejects_empty_keys() {
        // With and without `=`, the error quotes the rejected tag.
        for value in ["=value", "   "] {
            let err = parse_tag(value).unwrap_err();
            assert!(err.message.contains(&format!("'{value}'")), "{err}");
            assert_eq!(err.kind, CloudErrorKind::Usage);
        }
    }

    #[test]
    fn parse_serde_enum_rejects_unknown_values_as_usage_errors() {
        let error = parse_serde_enum::<clickhouse_cloud_api::models::PgProvider>(
            "ibm",
            "provider",
            clickhouse_cloud_api::models::PgProvider::VALUES,
        )
        .unwrap_err();
        assert_eq!(error.kind, CloudErrorKind::Usage);
    }

    #[test]
    fn parse_ip_access_entries_supports_bare_ipv4_ipv6_and_descriptions() {
        let values = vec![
            "192.0.2.7".to_string(),
            "10.0.0.0/8=office".to_string(),
            "2001:db8::/32=\u{6771}\u{4eac} \u{1f5fc}".to_string(),
            "2001:db8::1=".to_string(),
        ];
        let entries = parse_ip_access_entries(&values).unwrap().unwrap();

        assert_eq!(entries[0].source, "192.0.2.7");
        assert!(entries[0].description.is_none());
        assert_eq!(entries[1].source, "10.0.0.0/8");
        assert_eq!(entries[1].description.as_deref(), Some("office"));
        assert_eq!(entries[2].source, "2001:db8::/32");
        assert_eq!(
            entries[2].description.as_deref(),
            Some("\u{6771}\u{4eac} \u{1f5fc}")
        );
        assert_eq!(entries[3].source, "2001:db8::1");
        assert_eq!(entries[3].description.as_deref(), Some(""));
    }

    #[test]
    fn parse_date_only_accepts_calendar_dates_and_rejects_everything_else() {
        for value in ["2026-04-16", "2024-02-29"] {
            assert_eq!(parse_date_only(value).unwrap(), value);
        }
        for value in [
            "",
            "yesterday",
            "2026-4-16x",
            "2026/04/16",
            "2026-02-30",
            "2026-13-01",
            "2026-04-16T12:00:00Z",
        ] {
            // The rejected value and the format to use instead.
            let error = parse_date_only(value).unwrap_err();
            assert!(error.contains(&format!("'{value}'")), "{value}: {error}");
            assert!(error.contains("YYYY-MM-DD"), "{value}: {error}");
        }
    }

    #[test]
    fn parse_datetime_keeps_rfc3339_input_and_rejects_other_forms() {
        for value in ["2026-04-16T12:00:00Z", "2026-04-16T12:00:00.123456+05:30"] {
            assert_eq!(parse_datetime(value).unwrap(), value);
        }
        for value in ["", "yesterday", "2026-04-16", "2026-04-16T12:00:00"] {
            let error = parse_datetime(value).unwrap_err();
            assert!(error.contains(&format!("'{value}'")), "{value}: {error}");
            assert!(error.contains("RFC 3339"), "{value}: {error}");
        }
    }

    #[test]
    fn parse_ip_access_entries_rejects_invalid_sources() {
        for value in [
            "",
            "=office",
            "not-an-ip",
            "10.0.0.0/nope",
            "10.0.0.0/33",
            "2001:db8::/129",
            "10.0.0.0/8/9",
        ] {
            let error = parse_ip_access_entries(&[value.to_string()]).unwrap_err();
            assert!(error.to_string().contains(value), "{error}");
            assert_eq!(error.kind, CloudErrorKind::Usage);
        }
    }
}

#[cfg(test)]
mod selector_tests {
    use super::*;
    use crate::cli::{Cli, Commands};
    use crate::cloud::cli::CloudCommands;
    use crate::cloud::services::{ServiceCommands, ServiceSettingsCommands};
    use clap::{CommandFactory, Parser, error::ErrorKind};

    #[test]
    fn named_target_operations_require_one_selector() {
        // Each row is a leaf with an existing named target. Required options
        // follow the selector; child parent IDs are part of the prefix.
        let cases: &[(&[&str], &[&str])] = &[
            (&["clickhouse", "get"], &[]),
            (&["clickhouse", "delete"], &[]),
            (&["clickhouse", "start"], &[]),
            (&["clickhouse", "wake"], &[]),
            (&["clickhouse", "stop"], &[]),
            (&["clickhouse", "update"], &["--new-name", "replacement"]),
            (&["clickhouse", "scale"], &[]),
            (&["clickhouse", "reset-password"], &[]),
            (&["clickhouse", "prometheus"], &[]),
            (&["clickhouse", "settings", "list"], &[]),
            (&["clickhouse", "settings", "schema"], &[]),
            (
                &["clickhouse", "settings", "set"],
                &["--setting", "max_threads=4"],
            ),
            (&["clickhouse", "scaling-schedule", "get"], &[]),
            (
                &["clickhouse", "scaling-schedule", "set"],
                &["--file", "schedule.json"],
            ),
            (&["clickhouse", "scaling-schedule", "delete"], &[]),
            (&["clickhouse", "query-endpoint", "get"], &[]),
            (
                &["clickhouse", "query-endpoint", "create"],
                &["--role", "sql_console_read_only"],
            ),
            (&["clickhouse", "query-endpoint", "delete"], &[]),
            (&["clickhouse", "private-endpoint", "get-config"], &[]),
            (
                &["clickhouse", "private-endpoint", "create"],
                &["--endpoint-id", "endpoint"],
            ),
            (&["clickhouse", "backup-config", "get"], &[]),
            (
                &["clickhouse", "backup-config", "update"],
                &["--backup-period-hours", "24"],
            ),
            (&["clickhouse", "upgrade-window", "get"], &[]),
            (
                &["clickhouse", "upgrade-window", "set"],
                &["--weekday", "1", "--start-hour", "0"],
            ),
            (&["clickhouse", "upgrade-window", "delete"], &[]),
            (&["postgres", "get"], &[]),
            (
                &["postgres", "logs"],
                &[
                    "--from-date",
                    "2026-01-01T00:00:00Z",
                    "--to-date",
                    "2026-01-02T00:00:00Z",
                ],
            ),
            (&["postgres", "update"], &["--new-name", "replacement"]),
            (&["postgres", "delete"], &[]),
            (&["postgres", "certs", "get"], &[]),
            (&["postgres", "config", "get"], &[]),
            (
                &["postgres", "config", "replace"],
                &["--file", "config.json"],
            ),
            (
                &["postgres", "config", "patch"],
                &["--set", "max_connections=200"],
            ),
            (&["postgres", "reset-password"], &["--generate"]),
            (
                &["postgres", "metrics"],
                &[
                    "--from-date",
                    "2026-01-01T00:00:00Z",
                    "--to-date",
                    "2026-01-02T00:00:00Z",
                ],
            ),
            (&["postgres", "prometheus", "service"], &[]),
            (&["postgres", "restart"], &[]),
            (&["postgres", "promote"], &[]),
            (&["postgres", "switchover"], &[]),
            (&["key", "get"], &[]),
            (&["key", "update"], &["--new-name", "replacement"]),
            (&["key", "delete"], &[]),
            (&["org", "role", "get"], &[]),
            (&["org", "role", "update"], &["--file", "role.json"]),
            (&["org", "role", "delete"], &[]),
            (
                &["org", "byoc", "update"],
                &["--display-name", "replacement"],
            ),
            (&["org", "byoc", "delete"], &[]),
            (&["clickpipe", "get", "parent"], &[]),
            (&["clickpipe", "update", "parent"], &["--file", "pipe.json"]),
            (&["clickpipe", "delete", "parent"], &[]),
            (&["clickpipe", "start", "parent"], &[]),
            (&["clickpipe", "stop", "parent"], &[]),
            (&["clickpipe", "resync", "parent"], &[]),
            (&["clickpipe", "scale", "parent"], &["--replicas", "2"]),
            (&["clickpipe", "settings", "get", "parent"], &[]),
            (
                &["clickpipe", "settings", "update", "parent"],
                &["--streaming-max-insert-wait-ms", "1000"],
            ),
            (&["query-api-endpoint", "get", "parent"], &[]),
            (
                &["query-api-endpoint", "update", "parent"],
                &["--file", "endpoint.json"],
            ),
            (&["query-api-endpoint", "delete", "parent"], &[]),
            (&["saved-query", "get", "parent"], &[]),
            (
                &["saved-query", "update", "parent"],
                &[
                    "--new-name",
                    "q",
                    "--sql",
                    "SELECT 1",
                    "--database",
                    "default",
                ],
            ),
            (&["saved-query", "delete", "parent"], &[]),
        ];
        for (prefix, suffix) in cases {
            let parse = |selector: &[&str]| {
                Cli::try_parse_from(
                    ["chctl", "cloud"]
                        .into_iter()
                        .chain(prefix.iter().copied())
                        .chain(selector.iter().copied())
                        .chain(suffix.iter().copied()),
                )
            };
            assert!(
                parse(&["opaque-not-a-uuid"]).is_ok(),
                "ID {prefix:?}: {:?}",
                parse(&["opaque-not-a-uuid"]).err()
            );
            assert!(
                parse(&["--name", "Exact Name"]).is_ok(),
                "name {prefix:?}: {:?}",
                parse(&["--name", "Exact Name"]).err()
            );
            assert_eq!(
                parse(&[]).err().unwrap().kind(),
                ErrorKind::MissingRequiredArgument,
                "{prefix:?}"
            );
            assert_eq!(
                parse(&["id", "--name", "Exact Name"]).err().unwrap().kind(),
                ErrorKind::ArgumentConflict,
                "{prefix:?}"
            );
        }
    }

    #[test]
    fn setting_natural_key_cannot_be_consumed_as_service_id() {
        for operation in ["get", "unset"] {
            let prefix = ["chctl", "cloud", "clickhouse", "settings", operation];
            let cli = Cli::try_parse_from(prefix.into_iter().chain([
                "--name",
                "analytics",
                "max_threads",
            ]))
            .unwrap();
            let Commands::Cloud(args) = cli.command else {
                panic!()
            };
            let CloudCommands::Service {
                command: ServiceCommands::Settings { command },
            } = args.command
            else {
                panic!()
            };
            let (selector, key) = match command {
                ServiceSettingsCommands::Get { target }
                | ServiceSettingsCommands::Unset { target } => {
                    let (selector, key) = target.parts();
                    (selector, key.to_string())
                }
                _ => panic!(),
            };
            assert_eq!(selector.name.as_deref(), Some("analytics"));
            assert!(selector.id.is_none());
            assert_eq!(key, "max_threads");
            assert!(Cli::try_parse_from(prefix.into_iter().chain(["id", "max_threads"])).is_ok());
            for suffix in [
                vec!["max_threads"],
                vec!["--name", "analytics"],
                vec!["id", "max_threads", "--name", "analytics"],
            ] {
                assert!(Cli::try_parse_from(prefix.into_iter().chain(suffix)).is_err());
            }
        }
    }

    #[test]
    fn query_positional_id_and_legacy_id_are_exclusive_and_legacy_is_hidden() {
        let prefix = ["chctl", "cloud", "clickhouse", "query"];
        for selector in [
            vec!["opaque-id"],
            vec!["--id", "opaque-id"],
            vec!["--name", "analytics"],
        ] {
            assert!(Cli::try_parse_from(prefix.into_iter().chain(selector)).is_ok());
        }
        for selector in [
            vec![],
            vec!["id", "--id", "id"],
            vec!["id", "--name", "name"],
            vec!["--id", "id", "--name", "name"],
        ] {
            assert!(Cli::try_parse_from(prefix.into_iter().chain(selector)).is_err());
        }
        let mut root = Cli::command();
        root.build();
        let query = root
            .find_subcommand("cloud")
            .unwrap()
            .find_subcommand("clickhouse")
            .unwrap()
            .find_subcommand("query")
            .unwrap();
        assert!(
            query
                .get_arguments()
                .find(|arg| arg.get_id() == "id")
                .unwrap()
                .is_hide_set()
        );
    }

    #[test]
    fn exact_resolution_rejects_incomplete_or_ambiguous_collections() {
        let rows = [
            (Some("Analytics"), Some("id-1")),
            (Some("analytics"), Some("opaque-id")),
        ];
        let select = |rows| {
            select_named_id(
                ResourceKind::Service,
                Scope::Organization("org-1"),
                "analytics",
                rows,
            )
        };
        assert_eq!(select(rows.to_vec()).unwrap(), "opaque-id");
        for (rows, missing) in [
            (vec![], true),
            (vec![(Some("other"), Some("id"))], true),
            (vec![(Some("analytics"), None)], false),
            (vec![(Some("analytics"), Some(" "))], false),
            (vec![(None, Some("id"))], false),
            (
                vec![
                    (Some("analytics"), Some("one")),
                    (Some("analytics"), Some("two")),
                ],
                false,
            ),
        ] {
            let error = select(rows).unwrap_err();
            // Only a name that matches nothing is a missing resource (#1237).
            let detail = error.details.as_deref();
            assert_eq!(
                detail.map(|detail| detail.code),
                missing.then_some(crate::cloud::output::CloudErrorCode::ResourceNotFound)
            );
            if missing {
                assert_eq!(
                    detail.unwrap().command.as_deref(),
                    Some("clickhousectl cloud clickhouse list --org-id org-1")
                );
            }
        }
    }
}

#[cfg(test)]
mod scoped_selector_tests {
    use crate::cli::{Cli, Commands};
    use crate::cloud::cli::CloudCommands;
    use crate::cloud::postgres::PostgresCommands;
    use clap::{Parser, error::ErrorKind};

    #[test]
    fn organization_selector_conflicts_across_every_command_depth() {
        let path = ["clickhouse", "settings", "get", "service-id", "setting"];
        for org_id_at in 0..=path.len() {
            for org_name_at in 0..=path.len() {
                let mut args = vec!["chctl", "cloud"];
                for i in 0..=path.len() {
                    if i == org_id_at {
                        args.extend(["--org-id", "org-id"]);
                    }
                    if i == org_name_at {
                        args.extend(["--org-name", "production"]);
                    }
                    if let Some(token) = path.get(i) {
                        args.push(token);
                    }
                }
                let mut command = <Cli as clap::CommandFactory>::command();
                let error = match Cli::try_parse_from(&args) {
                    Err(error) => error,
                    Ok(cli) => crate::validate_post_parse(&cli, &mut command)
                        .expect_err("global selectors must conflict after propagation"),
                };
                assert_eq!(error.kind(), ErrorKind::ArgumentConflict, "{args:?}");
            }
        }
        for position in 0..=path.len() {
            let mut args = vec!["chctl", "cloud"];
            args.extend_from_slice(&path[..position]);
            args.extend(["--org-name", "production"]);
            args.extend_from_slice(&path[position..]);
            let Commands::Cloud(cloud) = Cli::try_parse_from(&args).unwrap().command else {
                panic!()
            };
            assert_eq!(cloud.org_name.as_deref(), Some("production"));
        }
    }

    #[test]
    fn source_and_creation_names_are_independent_and_creation_name_stays_required() {
        for prefix in [
            vec!["postgres", "restore"],
            vec!["postgres", "read-replica", "create"],
        ] {
            let extra = if prefix.contains(&"restore") {
                vec!["--restore-target", "2026-09-01T12:00:00Z"]
            } else {
                vec![]
            };
            let parse = |selection: &[&str]| {
                Cli::try_parse_from(
                    ["chctl", "cloud"]
                        .into_iter()
                        .chain(prefix.iter().copied())
                        .chain(selection.iter().copied())
                        .chain(extra.iter().copied()),
                )
            };
            for selection in [
                vec!["source-id", "--name", "new"],
                vec!["--source-name", "source", "--name", "new"],
            ] {
                assert!(parse(&selection).is_ok());
            }
            for selection in [
                vec!["--name", "new"],
                vec!["source-id"],
                vec!["--source-name", "source"],
                vec!["source-id", "--source-name", "source", "--name", "new"],
            ] {
                assert!(parse(&selection).is_err());
            }
        }
        let cli = Cli::try_parse_from([
            "chctl",
            "cloud",
            "postgres",
            "restore",
            "--source-name",
            "source",
            "--name",
            "new",
            "--restore-target",
            "2026-09-01T12:00:00Z",
        ])
        .unwrap();
        let Commands::Cloud(args) = cli.command else {
            panic!()
        };
        let CloudCommands::Postgres {
            command: PostgresCommands::Restore {
                postgres_id, name, ..
            },
        } = args.command
        else {
            panic!()
        };
        assert_eq!(postgres_id.source_name.as_deref(), Some("source"));
        assert!(postgres_id.id.is_none());
        assert_eq!(name, "new");
    }

    #[test]
    fn email_selectors_are_required_exclusive_and_never_use_display_names() {
        for prefix in [
            vec!["member", "get"],
            vec!["member", "update"],
            vec!["member", "remove"],
            vec!["invitation", "get"],
            vec!["invitation", "delete"],
        ] {
            let parse = |selection: &[&str]| {
                Cli::try_parse_from(
                    ["chctl", "cloud"]
                        .into_iter()
                        .chain(prefix.iter().copied())
                        .chain(selection.iter().copied()),
                )
            };
            assert!(parse(&["opaque-id"]).is_ok());
            assert!(parse(&["--email", "Person@example.com"]).is_ok());
            for selection in [
                vec![],
                vec!["id", "--email", "Person@example.com"],
                vec!["--name", "Person"],
            ] {
                assert!(parse(&selection).is_err());
            }
        }
    }

    #[test]
    fn settings_keep_both_keys_across_options_and_reject_incomplete_forms() {
        for operation in ["get", "unset"] {
            let prefix = ["chctl", "cloud", "clickhouse", "settings", operation];
            for args in [
                vec!["id", "--org-id", "org", "key"],
                vec!["id", "--json", "key"],
                vec!["--name", "analytics", "key"],
                vec!["key", "--name", "analytics"],
                vec!["id", "--", "-key"],
            ] {
                assert!(
                    Cli::try_parse_from(prefix.into_iter().chain(args.iter().copied())).is_ok(),
                    "{operation} {args:?}"
                );
            }
            for args in [
                vec![],
                vec!["id"],
                vec!["--name", "analytics"],
                vec!["id", "key", "extra"],
                vec!["analytics", "key", "--name", "analytics"],
                vec!["--name", "analytics", "-key"],
            ] {
                assert!(
                    Cli::try_parse_from(prefix.into_iter().chain(args.iter().copied())).is_err(),
                    "{operation} {args:?}"
                );
            }
        }
    }
}

#[cfg(test)]
mod selector_usage_tests {
    use crate::cli::Cli;
    use clap::CommandFactory;

    #[test]
    fn scoped_child_usage_and_argument_indices_put_service_before_target() {
        let mut root = Cli::command();
        root.build();
        for path in [
            vec!["cloud", "clickpipe", "get"],
            vec!["cloud", "clickpipe", "settings", "get"],
            vec!["cloud", "query-api-endpoint", "get"],
            vec!["cloud", "saved-query", "get"],
            vec!["cloud", "clickstack", "alert", "delete"],
            vec!["cloud", "clickstack", "webhook", "delete"],
            vec!["cloud", "clickstack", "source", "get"],
            vec!["cloud", "clickstack", "role", "get"],
            vec!["cloud", "clickstack", "dashboard", "get"],
            vec!["cloud", "clickstack", "saved-search", "get"],
        ] {
            let mut command = &root;
            for part in path {
                command = command.find_subcommand(part).unwrap();
            }
            let service = command
                .get_arguments()
                .find(|arg| arg.get_id() == "service_id")
                .unwrap();
            let target = command
                .get_arguments()
                .find(|arg| arg.get_id() == "resource_id")
                .unwrap();
            assert_eq!(service.get_index(), Some(1));
            assert!(service.is_required_set());
            assert_eq!(target.get_index(), Some(2));
            let usage = command.clone().render_usage().to_string();
            assert!(
                usage.find("<SERVICE_ID>").unwrap() < usage.find("[ID]").unwrap(),
                "{usage}"
            );
        }
    }
}

#[cfg(test)]
mod poll_progress_tests {
    use super::PollProgress;

    #[test]
    fn poll_progress_collapses_repeats_but_keeps_transitions() {
        let mut progress = PollProgress::default();
        assert_eq!(
            progress.render("stopping", false).as_deref(),
            Some("  state: stopping")
        );
        assert_eq!(progress.render("stopping", false), None);
        assert_eq!(
            progress.render("running", false).as_deref(),
            Some("  state: running")
        );
        assert_eq!(
            progress.render("stopped", false).as_deref(),
            Some("  state: stopped")
        );
    }

    #[test]
    fn poll_progress_keeps_repeats_in_verbose_mode() {
        let mut progress = PollProgress::default();
        assert!(progress.render("stopping", true).is_some());
        assert!(progress.render("stopping", true).is_some());
    }
}

#[cfg(test)]
mod wait_tests {
    use super::{Outcome, Wait, wait_for};
    use crate::cloud::client::Result as CloudResult;
    use crate::cloud::output::CloudErrorCode;
    use crate::failure::FailureKind;
    use std::time::Duration;

    /// Probes answer `states` in order (the last one repeats); "done" and
    /// "failed" end the wait. Returns the result and the probes it made.
    async fn run(states: &[&'static str], timeout: Duration) -> (CloudResult<&'static str>, usize) {
        let mut probes = 0;
        let mut observed = Vec::new();
        let result = wait_for(
            Wait {
                what: "the test wait",
                timeout,
                hint: "check `clickhousectl cloud clickhouse get svc-1`",
                interval: Duration::ZERO,
                settle_first: false,
            },
            || {
                let state = states[probes.min(states.len() - 1)];
                probes += 1;
                async move { Ok(state) }
            },
            |state| {
                Ok(match *state {
                    "done" => Outcome::Done,
                    "failed" => Outcome::Failed("it broke".into(), CloudErrorCode::Other),
                    pending => Outcome::Pending(pending.into()),
                })
            },
            |state, _| observed.push(*state),
        )
        .await;
        assert_eq!(observed.len(), probes, "every probe is observed");
        (result, probes)
    }

    #[tokio::test]
    async fn wait_for_returns_the_value_that_finished_it() {
        let long = Duration::from_secs(600);
        let (result, probes) = run(&["stopping", "stopping", "done"], long).await;
        assert_eq!(result.unwrap(), "done");
        assert_eq!(probes, 3);
    }

    #[tokio::test]
    async fn wait_for_stops_at_a_failed_state_with_its_code() {
        let (result, probes) = run(&["stopping", "failed"], Duration::from_secs(600)).await;
        let error = result.unwrap_err();
        assert_eq!(probes, 2);
        assert!(error.message.starts_with("the test wait"), "{error}");
        assert_eq!(error.details.unwrap().code, CloudErrorCode::Other);
    }

    #[tokio::test]
    async fn wait_for_times_out_naming_the_last_state_and_the_hint() {
        let (result, probes) = run(&["starting", "stopping"], Duration::ZERO).await;
        let error = result.unwrap_err();
        assert_eq!(probes, 1, "a spent deadline still probes once");
        assert_eq!(error.failure.unwrap().kind, FailureKind::Timeout);
        assert!(error.message.starts_with("the test wait"), "{error}");
        assert!(error.message.contains("starting"), "{error}");
        assert!(
            error
                .message
                .ends_with("`clickhousectl cloud clickhouse get svc-1`"),
            "{error}"
        );
    }
}
